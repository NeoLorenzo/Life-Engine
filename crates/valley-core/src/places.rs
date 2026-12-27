//! Plants, loose stones and the 50 m patches people know them by, with seasonal berry and hazel
//! crops, harvest draws and daily regrowth.
//!
//! Every plant has its own position and stock. A *place* is all the plants of one kind in one patch:
//! people see, remember and choose between places, then work from plant to plant inside one.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::bracken::comes_up;
use crate::calendar::{
    arrival_day, daily_share, day_of_year, run_day_of, window_day_index, window_days, year_of,
    years_to_days,
};
use crate::config::ValleyConfig;
use crate::gathering::Picking;
use crate::geometry::{distance_sq, distance_sq_xy};
use crate::rng::{StreamKind, derive_stream_seed, random_int};
use crate::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};
use crate::view::PlaceKind;
use crate::wild_foods::{crop_rule, root_capacity, root_growth};
use crate::year::{MILLION, REAL_DAYS, daily_loss, share_of_year};

/// Year-to-year crop outcome class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CropClass {
    Poor,
    Normal,
    Good,
}

/// Calendar year's drawn crop classes, in the order they are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Harvest {
    pub year: i64,
    pub berries: CropClass,
    pub hazel: CropClass,
    pub acorns: CropClass,
    pub mushrooms: CropClass,
}

impl Harvest {
    /// How plants of `kind` bear this year.
    pub(crate) const fn class_of(&self, kind: PlaceKind) -> CropClass {
        match kind {
            PlaceKind::BerryThicket => self.berries,
            PlaceKind::Oak => self.acorns,
            PlaceKind::Mushrooms => self.mushrooms,
            _ => self.hazel,
        }
    }
}

/// Side of the square patches people know the land by.
pub const PATCH_CM: i32 = 5_000;
/// How near someone stands to a plant to work at it, trunk and all.
const BESIDE_CM: u64 = 160;

/// The kinds of place in the order the table holds them: all that bear food come first.
pub const KINDS: [PlaceKind; PlaceKind::COUNT] = [
    PlaceKind::BerryThicket,
    PlaceKind::HazelThicket,
    PlaceKind::Burdock,
    PlaceKind::Reedmace,
    PlaceKind::Oak,
    PlaceKind::Mushrooms,
    PlaceKind::WoodStand,
    PlaceKind::StoneOutcrop,
    PlaceKind::Bracken,
];

/// What sort of tree one is. Only a broad-leaved one, such as a lime, has bark that peels off in
/// strips long and tough enough to tie with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TreeKind {
    Pine,
    Birch,
    Broadleaf,
}

// `PlaceTable::patch_kinds` has a bit for each kind.
const _: () = assert!(PlaceKind::COUNT <= u16::BITS as usize);

/// Every plant and loose stone, grouped by place. Places and plants are both in the order of
/// [`KINDS`], so those that bear food are the first plants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceTable {
    pub count: usize,
    pub kind: Vec<PlaceKind>,
    /// Where people walk to: the place's plant nearest the middle of its patch.
    pub x: Vec<i32>,
    pub y: Vec<i32>,
    pub patch: Vec<u32>,
    /// Patches along one side of the valley.
    pub patches: usize,
    /// Patches divided by water, where being in the patch is not being at each place in it.
    pub split: Vec<bool>,
    /// First entry of each patch in `patch_places`.
    patch_start: Vec<u32>,
    /// Places people can walk to, by patch and then kind.
    patch_places: Vec<u32>,
    /// The kinds of the places in each patch that people can walk to, a bit for each.
    patch_kinds: Vec<u16>,
    /// First plant of each place, and the plant count at the end.
    plant_start: Vec<u32>,
    pub plant_x: Vec<i32>,
    pub plant_y: Vec<i32>,
    /// First tree of each patch, and the end of the last one's. Trees are in order of patch.
    tree_start: Vec<u32>,
    /// The first plant that is a tree, and the sort of each tree from there on.
    pub(crate) first_tree: usize,
    tree_kinds: Vec<TreeKind>,
    /// The first plant that is the ground under an oak, and the tree over each from there on.
    first_oak: usize,
    oak_trees: Vec<u32>,
    /// Where the mushrooms are of a sort that makes people ill.
    harmful: BTreeSet<u32>,
    /// The water that each place of reedmace stands beside.
    reed_waters: BTreeMap<u32, i32>,
    /// Broad-leaved trees in each place.
    broadleaves: Vec<i32>,
    /// Birches in each place.
    birches: Vec<i32>,
    /// The most plants any one place of each kind has.
    pub(crate) most_plants: [i32; PlaceKind::COUNT],
}

impl PlaceTable {
    /// The sort of a tree. Every plant of a stand is one.
    #[inline]
    pub fn tree_kind(&self, tree: usize) -> TreeKind {
        self.tree_kinds[tree - self.first_tree]
    }

    /// Whether what grows at place `id` makes whoever eats it ill.
    #[inline]
    pub fn is_harmful(&self, id: usize) -> bool {
        self.kind[id] == PlaceKind::Mushrooms && self.harmful.contains(&(id as u32))
    }

    /// Marks the places of mushrooms for which `harmful` says so.
    pub(crate) fn set_harmful(&mut self, mut harmful: impl FnMut() -> bool) {
        self.harmful = (0..self.count)
            .filter(|&id| self.kind[id] == PlaceKind::Mushrooms && harmful())
            .map(|id| id as u32)
            .collect();
    }

    /// The water that the reedmace of place `id` stands beside, or `None` for anything else.
    #[inline]
    pub fn reed_water(&self, id: usize) -> Option<i32> {
        self.reed_waters.get(&(id as u32)).copied()
    }

    /// Notes for each place of reedmace the water that `beside` gives for one of its plants.
    pub(crate) fn set_reed_waters(&mut self, beside: impl Fn(PointCm) -> Option<i32>) {
        self.reed_waters = (0..self.count)
            .filter(|&id| self.kind[id] == PlaceKind::Reedmace)
            .filter_map(|id| {
                let water = self.plants(id).find_map(|p| beside(self.plant_point(p)))?;
                Some((id as u32, water))
            })
            .collect();
    }

    /// Every tree of the valley.
    #[inline]
    pub fn trees(&self) -> Range<usize> {
        self.first_tree..self.first_tree + self.tree_kinds.len()
    }

    /// Whether a tree is an oak, one of the broad-leaved ones.
    #[inline]
    pub fn is_oak(&self, tree: usize) -> bool {
        self.oak_trees.binary_search(&(tree as u32)).is_ok()
    }

    /// The oak over the ground where its acorns fall, or `None` for any other plant.
    #[inline]
    pub fn oak_over(&self, plant: usize) -> Option<usize> {
        let oak = plant.checked_sub(self.first_oak)?;
        self.oak_trees.get(oak).map(|&tree| tree as usize)
    }

    /// Broad-leaved trees in one place.
    #[inline]
    pub fn broadleaves(&self, id: usize) -> i32 {
        self.broadleaves[id]
    }

    /// Birches in one place.
    #[inline]
    pub fn birches(&self, id: usize) -> i32 {
        self.birches[id]
    }

    /// Makes each tree the sort that `kind_at` gives for where it stands.
    pub(crate) fn set_tree_kinds(&mut self, kind_at: impl Fn(PointCm) -> TreeKind) {
        for i in 0..self.tree_kinds.len() {
            self.tree_kinds[i] = kind_at(self.plant_point(self.first_tree + i));
        }
        self.broadleaves = self.count_trees(TreeKind::Broadleaf);
        self.birches = self.count_trees(TreeKind::Birch);
    }

    /// Trees of one sort in each place.
    fn count_trees(&self, kind: TreeKind) -> Vec<i32> {
        (0..self.count)
            .map(|id| {
                if self.kind[id] != PlaceKind::WoodStand {
                    return 0;
                }
                self.plants(id)
                    .filter(|&tree| self.tree_kind(tree) == kind)
                    .count() as i32
            })
            .collect()
    }

    /// Every tree in a patch, those nobody can walk to among them.
    #[inline]
    pub fn trees_in(&self, patch: usize) -> Range<usize> {
        self.tree_start[patch] as usize..self.tree_start[patch + 1] as usize
    }

    /// The plants of one place.
    #[inline]
    pub fn plants(&self, id: usize) -> Range<usize> {
        self.plant_start[id] as usize..self.plant_start[id + 1] as usize
    }

    #[inline]
    pub fn plant_count(&self, id: usize) -> i32 {
        (self.plant_start[id + 1] - self.plant_start[id]) as i32
    }

    #[inline]
    pub fn plant_point(&self, plant: usize) -> PointCm {
        PointCm::new(Cm(self.plant_x[plant]), Cm(self.plant_y[plant]))
    }

    /// The place a plant belongs to.
    #[inline]
    pub fn place_of(&self, plant: usize) -> usize {
        self.plant_start
            .partition_point(|&start| start as usize <= plant)
            - 1
    }

    /// The most a place can hold: food, fallen wood or stones.
    #[inline]
    pub fn capacity(&self, config: &ValleyConfig, id: usize) -> i32 {
        self.plant_count(id) * capacity_of(config, self.kind[id])
    }

    #[inline]
    fn patch_xy(&self, x: i32, y: i32) -> (i32, i32) {
        let last = self.patches as i32 - 1;
        (
            x.div_euclid(PATCH_CM).clamp(0, last),
            y.div_euclid(PATCH_CM).clamp(0, last),
        )
    }

    /// The patch holding `(x, y)`.
    #[inline]
    pub fn patch_at(&self, x: i32, y: i32) -> usize {
        let (col, row) = self.patch_xy(x, y);
        row as usize * self.patches + col as usize
    }

    /// The places in one patch that people can walk to.
    pub fn places_in(&self, patch: usize) -> impl Iterator<Item = usize> + '_ {
        self.patch_places[self.patch_start[patch] as usize..self.patch_start[patch + 1] as usize]
            .iter()
            .map(|&id| id as usize)
    }

    /// The places of one kind in one patch: one for each bank where water divides it.
    pub fn places_of(&self, patch: usize, kind: PlaceKind) -> impl Iterator<Item = usize> + '_ {
        self.places_in(patch)
            .filter(move |&id| self.kind[id] == kind)
    }

    /// Whether a patch holds a place of `kind` that people can walk to.
    #[inline]
    pub fn holds(&self, patch: usize, kind: PlaceKind) -> bool {
        self.patch_kinds[patch] & (1 << kind as u8) != 0
    }

    /// Whether someone at `point` can start work at a place: anywhere in its patch, since they work
    /// from plant to plant, unless water divides the patch. Then they must be beside one of its plants.
    pub fn is_at(&self, point: PointCm, id: usize) -> bool {
        let patch = self.patch[id] as usize;
        self.patch_at(point.x.0, point.y.0) == patch
            && (!self.split.get(patch).is_some_and(|&split| split)
                || self
                    .plants(id)
                    .any(|p| distance_sq(self.plant_point(p), point) <= BESIDE_CM * BESIDE_CM))
    }

    /// Visits the patches whose middle lies within `radius_cm` of `(x, y)`, and the one holding it.
    pub fn for_each_patch_within(&self, x: i32, y: i32, radius_cm: i32, mut f: impl FnMut(usize)) {
        let r_sq = i64::from(radius_cm).pow(2) as u64;
        let (col0, row0) = self.patch_xy(x.saturating_sub(radius_cm), y.saturating_sub(radius_cm));
        let (col1, row1) = self.patch_xy(x.saturating_add(radius_cm), y.saturating_add(radius_cm));
        let here = self.patch_at(x, y);
        for row in row0..=row1 {
            for col in col0..=col1 {
                let patch = row as usize * self.patches + col as usize;
                let (cx, cy) = (col * PATCH_CM + PATCH_CM / 2, row * PATCH_CM + PATCH_CM / 2);
                if patch == here || distance_sq_xy(cx, cy, x, y) <= r_sq {
                    f(patch);
                }
            }
        }
    }

    pub(crate) fn patch_middle(&self, patch: usize) -> PointCm {
        let middle = |k: usize| Cm(k as i32 * PATCH_CM + PATCH_CM / 2);
        PointCm::new(middle(patch % self.patches), middle(patch / self.patches))
    }

    /// Visits patches ring by ring outwards from `(x, y)` with the least distance in cm that a plant
    /// in the ring can lie at, until `visit` returns false.
    pub fn patches_outwards(&self, x: i32, y: i32, mut visit: impl FnMut(i64, usize) -> bool) {
        let n = self.patches as i32;
        let (cx, cy) = self.patch_xy(x, y);
        let rings = cx.max(cy).max(n - 1 - cx).max(n - 1 - cy);
        for ring in 0..=rings {
            let floor = i64::from((ring - 1).max(0)) * i64::from(PATCH_CM);
            for row in (cy - ring).max(0)..=(cy + ring).min(n - 1) {
                let edge = row == cy - ring || row == cy + ring;
                let step = if edge || ring == 0 { 1 } else { 2 * ring };
                let mut col = cx - ring;
                while col <= cx + ring {
                    if col >= 0
                        && col < n
                        && !visit(floor, row as usize * self.patches + col as usize)
                    {
                        return;
                    }
                    col += step;
                }
            }
        }
    }

    /// The plants of one place, nearest to `from` first.
    pub fn plants_from(&self, id: usize, from: PointCm) -> Vec<usize> {
        let mut plants: Vec<usize> = self.plants(id).collect();
        plants
            .sort_by_key(|&p| distance_sq_xy(self.plant_x[p], self.plant_y[p], from.x.0, from.y.0));
        plants
    }

    /// True when no plant or stone stands within `margin_cm` of `point`.
    pub fn is_clear(&self, point: PointCm, margin_cm: i32) -> bool {
        let sq = i64::from(margin_cm).pow(2) as u64;
        let (x, y) = (point.x.0, point.y.0);
        let (col0, row0) = self.patch_xy(x - margin_cm, y - margin_cm);
        let (col1, row1) = self.patch_xy(x + margin_cm, y + margin_cm);
        (row0..=row1).all(|row| {
            (col0..=col1).all(|col| {
                self.places_in(row as usize * self.patches + col as usize)
                    .flat_map(|id| self.plants(id))
                    .all(|p| distance_sq_xy(self.plant_x[p], self.plant_y[p], x, y) >= sq)
            })
        })
    }
}

/// One tree that has been used: the logs left in it, the wood on the ground under it, and when it
/// was felled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeState {
    pub logs: i32,
    pub wood: i32,
    pub felled: Option<Minute>,
    /// Leaves of this year taken from its low branches or from under it.
    pub leaves_taken: i32,
    /// Strip peeled off it, in cm, where the wound has not closed.
    pub bark_taken: i32,
    /// When it was last peeled.
    pub peeled: Option<Minute>,
}

impl TreeState {
    /// Whole bark again, on a wound that has closed or a new trunk. Returns how much that is.
    fn shed_scar(&mut self) -> i32 {
        self.peeled = None;
        std::mem::take(&mut self.bark_taken)
    }

    /// Leaves still within reach of the `per_tree` an untouched one has now.
    #[inline]
    pub fn leaves_left(&self, per_tree: Kg) -> i32 {
        if self.felled.is_some() {
            0
        } else {
            (per_tree.0 - self.leaves_taken).max(0)
        }
    }
}

/// What a person took from a place, and the plant they ended at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Taken {
    pub amount: i32,
    pub last: Option<usize>,
}

/// One log cut from a tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogCut {
    pub tree: usize,
    pub felled: bool,
}

/// What every plant holds, and the totals of each place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceStocks {
    pub food_stock: Vec<i32>,
    pub wood_stock: Vec<i32>,
    pub log_stock: Vec<i32>,
    pub stone_stock: Vec<i32>,
    /// Food on or under each plant that bears any.
    pub food: Vec<i32>,
    /// Trees that are not standing whole over all the fallen wood the ground keeps.
    pub trees: BTreeMap<u32, TreeState>,
    pub taken_stones: BTreeSet<u32>,
    /// Stems of nettle cut this year at each berry clump.
    pub nettles_cut: BTreeMap<u32, i32>,
    /// Kg of bracken pulled from each clump since its fronds came up.
    pub bracken_cut: BTreeMap<u32, i32>,
    /// Those picking berries or nuts now.
    pub pickers: BTreeMap<usize, Picking>,
}

impl PlaceStocks {
    /// Bare berries and hazels, full-grown roots, whole trees over their fallen wood, and every
    /// stone.
    pub fn untouched(config: &ValleyConfig, places: &PlaceTable) -> Self {
        let per_place = |kind: PlaceKind, each: i32| -> Vec<i32> {
            (0..places.count)
                .map(|id| {
                    if places.kind[id] == kind {
                        places.plant_count(id) * each
                    } else {
                        0
                    }
                })
                .collect()
        };
        let food_places = places.kind.partition_point(|&k| k.bears_food());
        let mut stocks = Self {
            food_stock: vec![0; places.count],
            wood_stock: per_place(PlaceKind::WoodStand, fallen_wood(config).0),
            log_stock: per_place(PlaceKind::WoodStand, config.logs_per_tree),
            stone_stock: per_place(PlaceKind::StoneOutcrop, 1),
            food: vec![0; places.plant_start[food_places] as usize],
            trees: BTreeMap::new(),
            taken_stones: BTreeSet::new(),
            nettles_cut: BTreeMap::new(),
            bracken_cut: BTreeMap::new(),
            pickers: BTreeMap::new(),
        };
        for id in (0..food_places).filter(|&id| places.kind[id].is_root()) {
            stocks.set_food(places, id, places.capacity(config, id));
        }
        stocks
    }

    /// An untouched valley with every bush bearing all it can.
    pub fn full(config: &ValleyConfig, places: &PlaceTable) -> Self {
        let mut stocks = Self::untouched(config, places);
        for id in 0..places.count {
            if places.kind[id].bears_food() {
                stocks.set_food(places, id, places.capacity(config, id));
            }
        }
        stocks
    }

    /// Spreads `kcal` evenly over the bushes of one place.
    pub fn set_food(&mut self, places: &PlaceTable, id: usize, kcal: i32) {
        let count = places.plant_count(id);
        for (i, plant) in places.plants(id).enumerate() {
            self.food[plant] = kcal / count + i32::from((i as i32) < kcal % count);
        }
        self.food_stock[id] = kcal;
    }

    #[inline]
    pub fn tree(&self, config: &ValleyConfig, tree: usize) -> TreeState {
        self.trees
            .get(&(tree as u32))
            .copied()
            .unwrap_or(whole_tree(config))
    }

    pub(crate) fn set_tree(&mut self, config: &ValleyConfig, tree: usize, state: TreeState) {
        if state == whole_tree(config) {
            self.trees.remove(&(tree as u32));
        } else {
            self.trees.insert(tree as u32, state);
        }
    }

    /// Gathers up to `wanted` kg of fallen wood, clearing under the nearest tree before the next.
    pub fn take_wood(
        &mut self,
        config: &ValleyConfig,
        places: &PlaceTable,
        id: usize,
        wanted: i32,
        from: PointCm,
    ) -> Taken {
        let mut taken = Taken::default();
        for tree in places.plants_from(id, from) {
            if taken.amount >= wanted {
                break;
            }
            let mut state = self.tree(config, tree);
            let some = (wanted - taken.amount).min(state.wood);
            if some > 0 {
                state.wood -= some;
                self.set_tree(config, tree, state);
                taken.amount += some;
                taken.last = Some(tree);
            }
        }
        self.wood_stock[id] -= taken.amount;
        taken
    }

    /// Picks up the nearest loose stone.
    pub fn take_stone(&mut self, places: &PlaceTable, id: usize, from: PointCm) -> Taken {
        let stone = places
            .plants_from(id, from)
            .into_iter()
            .find(|&s| !self.taken_stones.contains(&(s as u32)));
        if let Some(s) = stone {
            self.taken_stones.insert(s as u32);
            self.stone_stock[id] -= 1;
        }
        Taken {
            amount: i32::from(stone.is_some()),
            last: stone,
        }
    }

    /// The tree an axe goes to: the nearest one already lying, or else the nearest standing.
    pub fn tree_to_cut(
        &self,
        config: &ValleyConfig,
        places: &PlaceTable,
        id: usize,
        from: PointCm,
    ) -> Option<usize> {
        let mut standing = None;
        for tree in places.plants_from(id, from) {
            let state = self.tree(config, tree);
            if state.felled.is_some() {
                if state.logs > 0 {
                    return Some(tree);
                }
            } else if standing.is_none() {
                standing = Some(tree);
            }
        }
        standing
    }

    /// Cuts one log, felling a tree if none lies there. A felled crown drops its wood.
    pub fn cut_log(
        &mut self,
        config: &ValleyConfig,
        places: &PlaceTable,
        id: usize,
        from: PointCm,
        minute: Minute,
    ) -> Option<LogCut> {
        let tree = self.tree_to_cut(config, places, id, from)?;
        let mut state = self.tree(config, tree);
        let felled = state.felled.is_none();
        if felled {
            state.felled = Some(minute);
            state.wood += config.fell_wood.0;
            self.wood_stock[id] += config.fell_wood.0;
        }
        state.logs -= 1;
        self.log_stock[id] -= 1;
        self.set_tree(config, tree, state);
        Some(LogCut { tree, felled })
    }

    /// Places whose totals differ from the sum of their plants.
    pub fn mismatches(&self, config: &ValleyConfig, places: &PlaceTable) -> Vec<usize> {
        (0..places.count)
            .filter(|&id| {
                let plants = places.plants(id);
                match places.kind[id] {
                    PlaceKind::BerryThicket
                    | PlaceKind::HazelThicket
                    | PlaceKind::Burdock
                    | PlaceKind::Reedmace
                    | PlaceKind::Oak
                    | PlaceKind::Mushrooms => {
                        self.food[plants].iter().sum::<i32>() != self.food_stock[id]
                    }
                    PlaceKind::WoodStand => {
                        let whole = whole_tree(config);
                        let used = self.trees.range(plants.start as u32..plants.end as u32);
                        let (logs, wood) = used.fold((0, 0), |(l, w), (_, t)| {
                            (l + t.logs - whole.logs, w + t.wood - whole.wood)
                        });
                        let n = places.plant_count(id);
                        n * whole.logs + logs != self.log_stock[id]
                            || n * whole.wood + wood != self.wood_stock[id]
                    }
                    PlaceKind::StoneOutcrop => {
                        let gone = self
                            .taken_stones
                            .range(plants.start as u32..plants.end as u32)
                            .count() as i32;
                        places.plant_count(id) - gone != self.stone_stock[id]
                    }
                    PlaceKind::Bracken => self
                        .bracken_cut
                        .range(plants.start as u32..plants.end as u32)
                        .any(|(_, cut)| !(1..=config.bracken.clump_kg.0).contains(cut)),
                }
            })
            .collect()
    }
}

/// Fallen wood that lies under a tree nobody has used: as many years' fall as in life. Fires burn it
/// by the day, so a short year has its share of both.
#[inline]
pub const fn fallen_wood(config: &ValleyConfig) -> Kg {
    let kg = share_of_year(config.days_per_year, config.tree_wood_kg.0 as i64);
    Kg(if kg > 1 { kg as i32 } else { 1 })
}

/// A tree nobody has used.
#[inline]
pub const fn whole_tree(config: &ValleyConfig) -> TreeState {
    TreeState {
        logs: config.logs_per_tree,
        wood: fallen_wood(config).0,
        felled: None,
        leaves_taken: 0,
        bark_taken: 0,
        peeled: None,
    }
}

/// What one place lost, grew, and turned away above capacity at midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlaceGrowth {
    pub kcal: i32,
    pub lost: i32,
    pub overflow: i32,
    pub wood: i32,
    pub logs: i32,
}

/// Totals across all places for one midnight regrowth pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RegrowSummary {
    pub kcal: i64,
    pub wood: i64,
    pub logs: i64,
    /// Food by [`PlaceKind`].
    pub lost: [i64; PlaceKind::COUNT],
    pub crop: [i64; PlaceKind::COUNT],
    pub overflow: [i64; PlaceKind::COUNT],
    /// Picked leaves that grew back.
    pub leaves: i64,
    /// Bracken that came up again where it had been pulled.
    pub bracken: i64,
    /// Bark that grew back, as strip in cm.
    pub bark: i64,
}

/// Patches along one side of a valley.
#[inline]
pub fn patches_across(valley_size_cm: Cm) -> usize {
    ((valley_size_cm.0 + PATCH_CM - 1) / PATCH_CM).max(1) as usize
}

/// [`group_places`] for land that bears only berry clumps, hazels, trees and stones.
pub fn build_places(
    valley_size_cm: Cm,
    [berries, hazels, trees, stones]: [&[PointCm]; 4],
    split: Vec<bool>,
    bank_of: &dyn Fn(usize, PointCm) -> Option<i32>,
) -> PlaceTable {
    let plants = [berries, hazels, trees, stones, &[], &[], &[], &[], &[]];
    group_places(valley_size_cm, plants, split, bank_of)
}

/// Groups plants and stones, given by [`PlaceKind`], into one place for each patch, kind and bank.
/// `bank_of` gives the bank a plant in a patch stands on, or `None` where nobody can walk to it;
/// `split` marks the patches that water divides. People walk to the plant of a place that is
/// nearest the middle of its patch. Every tree is broad-leaved until `set_tree_kinds` tells them
/// apart. Oaks are given among the trees and once more, in the same order, as the ground under them.
pub(crate) fn group_places(
    valley_size_cm: Cm,
    plants: [&[PointCm]; PlaceKind::COUNT],
    split: Vec<bool>,
    bank_of: &dyn Fn(usize, PointCm) -> Option<i32>,
) -> PlaceTable {
    let patches = patches_across(valley_size_cm);
    let mut table = PlaceTable {
        count: 0,
        kind: Vec::new(),
        x: Vec::new(),
        y: Vec::new(),
        patch: Vec::new(),
        patches,
        split,
        patch_start: Vec::with_capacity(patches * patches + 1),
        patch_places: Vec::new(),
        patch_kinds: vec![0; patches * patches],
        plant_start: vec![0],
        tree_start: Vec::new(),
        plant_x: Vec::new(),
        plant_y: Vec::new(),
        first_tree: KINDS
            .into_iter()
            .filter(|kind| kind.bears_food())
            .map(|kind| plants[kind as usize].len())
            .sum(),
        tree_kinds: vec![TreeKind::Broadleaf; plants[PlaceKind::WoodStand as usize].len()],
        first_oak: KINDS
            .into_iter()
            .take_while(|&kind| kind != PlaceKind::Oak)
            .map(|kind| plants[kind as usize].len())
            .sum(),
        oak_trees: Vec::new(),
        harmful: BTreeSet::new(),
        reed_waters: BTreeMap::new(),
        broadleaves: Vec::new(),
        birches: Vec::new(),
        most_plants: [0; PlaceKind::COUNT],
    };
    let mut in_patch: Vec<Vec<u32>> = vec![Vec::new(); patches * patches];
    for kind in KINDS {
        let mut sorted: Vec<((usize, Option<i32>), PointCm)> = plants[kind as usize]
            .iter()
            .map(|&p| {
                let patch = table.patch_at(p.x.0, p.y.0);
                ((patch, bank_of(patch, p)), p)
            })
            .collect();
        sorted.sort_by_key(|&(key, _)| key);
        for group in sorted.chunk_by(|a, b| a.0 == b.0) {
            let (patch, bank) = group[0].0;
            let cx = (patch % patches) as i32 * PATCH_CM + PATCH_CM / 2;
            let cy = (patch / patches) as i32 * PATCH_CM + PATCH_CM / 2;
            let target = group
                .iter()
                .map(|&(_, p)| p)
                .min_by_key(|p| distance_sq_xy(p.x.0, p.y.0, cx, cy))
                .expect("a patch with plants");
            if bank.is_some() {
                in_patch[patch].push(table.count as u32);
                table.patch_kinds[patch] |= 1 << kind as u8;
            }
            table.kind.push(kind);
            table.x.push(target.x.0);
            table.y.push(target.y.0);
            table.patch.push(patch as u32);
            for &(_, p) in group {
                table.plant_x.push(p.x.0);
                table.plant_y.push(p.y.0);
            }
            table.plant_start.push(table.plant_x.len() as u32);
            let most = &mut table.most_plants[kind as usize];
            *most = (*most).max(group.len() as i32);
            table.count += 1;
        }
    }
    for ids in in_patch {
        table.patch_start.push(table.patch_places.len() as u32);
        table.patch_places.extend(ids);
    }
    table.patch_start.push(table.patch_places.len() as u32);
    let trees = &table.plant_x[table.first_tree..][..table.tree_kinds.len()];
    let mut in_order = trees
        .iter()
        .zip(&table.plant_y[table.first_tree..])
        .peekable();
    let mut next = table.first_tree as u32;
    let mut tree_start = Vec::with_capacity(patches * patches + 1);
    for patch in 0..patches * patches {
        tree_start.push(next);
        while in_order
            .next_if(|&(&x, &y)| table.patch_at(x, y) == patch)
            .is_some()
        {
            next += 1;
        }
    }
    tree_start.push(next);
    table.tree_start = tree_start;
    // Both are sorted alike, so the oaks come up in the same order among the trees.
    let mut grounds = (table.first_oak..)
        .take(plants[PlaceKind::Oak as usize].len())
        .map(|plant| table.plant_point(plant))
        .peekable();
    table.oak_trees = table
        .trees()
        .filter(|&tree| {
            let at = table.plant_point(tree);
            grounds.next_if_eq(&at).is_some()
        })
        .map(|tree| tree as u32)
        .collect();
    table.set_tree_kinds(|_| TreeKind::Broadleaf);
    table
}

/// Returns the configured crop multiplier per mille for a thicket kind and year class.
#[inline]
pub const fn crop_factor(config: &ValleyConfig, kind: PlaceKind, class: CropClass) -> PerMille {
    let Some(crop) = crop_rule(config, kind) else {
        return PerMille::ZERO;
    };
    match class {
        CropClass::Poor => crop.factors.poor,
        CropClass::Normal => crop.factors.normal,
        CropClass::Good => crop.factors.good,
    }
}

/// One bush's crop in a year of factor `factor` per mille: as much for each day as in a real year.
#[inline]
pub fn crop_of(config: &ValleyConfig, kind: PlaceKind, factor: PerMille) -> Kcal {
    let Some(crop) = crop_rule(config, kind) else {
        return Kcal::ZERO;
    };
    let per_year = i128::from(crop.per_year.0);
    let num = per_year * i128::from(config.days_per_year) * i128::from(factor.0);
    Kcal(num.div_euclid(i128::from(REAL_DAYS) * 1_000) as i32)
}

/// Maximum kcal one bush holds: its good-year crop, at least 1 kcal. For roots, a full-grown clump.
/// Mushrooms rot so soon that no more of them stand than come up in a few days.
#[inline]
pub fn thicket_capacity(config: &ValleyConfig, kind: PlaceKind) -> Kcal {
    match crop_rule(config, kind) {
        Some(crop) => Kcal(crop_of(config, kind, crop.factors.good).0.max(1)),
        None => root_capacity(config, kind),
    }
}

/// The most that ever hangs on one bush at once, in thousandths of a kcal: at the peak of a good year,
/// with the crop ripening day by day while rot and animals take their share. Roots stand there all
/// year, so theirs is a full-grown clump.
pub fn laden_bush(config: &ValleyConfig, kind: PlaceKind) -> i64 {
    let Some(crop) = crop_rule(config, kind) else {
        return i64::from(thicket_capacity(config, kind).0) * 1_000;
    };
    let (start, end) = window_days(config.days_per_year, crop.season);
    let ripens = i64::from(thicket_capacity(config, kind).0) * 1_000 / (end - start).max(1);
    let (mut hangs, mut most) = (0, 1);
    for day in start..end {
        let minute = Minute::from_days(run_day_of(config, 1, day));
        hangs -=
            hangs * daily_loss(config, minute, i64::from(crop.loss_per_day.0) * 1_000) / MILLION;
        hangs += ripens;
        most = most.max(hangs);
    }
    most
}

/// What someone picks in an hour where `plants` bushes hold `stock` kcal, if they pick `full` at
/// bushes as laden as they ever are ([`laden_bush`]).
#[inline]
pub fn pick_rate(full: i32, stock: i64, plants: i64, laden: i64) -> i32 {
    let most = (plants * laden).max(1);
    (i128::from(full) * i128::from((stock * 1_000).min(most)) / i128::from(most)) as i32
}

/// The most one plant holds: kcal of food, kg of fallen wood under a tree, or the stone itself.
#[inline]
pub fn capacity_of(config: &ValleyConfig, kind: PlaceKind) -> i32 {
    match kind {
        PlaceKind::WoodStand => fallen_wood(config).0,
        PlaceKind::StoneOutcrop => 1,
        PlaceKind::Bracken => config.bracken.clump_kg.0,
        _ => thicket_capacity(config, kind).0,
    }
}

/// Maps a draw in `0..1_000` to poor, normal, or good.
#[inline]
pub const fn crop_class_of(config: &ValleyConfig, draw: u32) -> CropClass {
    let d = draw as i32;
    if d < config.poor_year_per_mille.0 {
        CropClass::Poor
    } else if d >= 1_000 - config.good_year_per_mille.0 {
        CropClass::Good
    } else {
        CropClass::Normal
    }
}

/// Calendar year's crop classes from its deterministic `Harvest` stream.
pub fn harvest_of(config: &ValleyConfig, year: i64) -> Harvest {
    let seed = derive_stream_seed(config.seed, StreamKind::Harvest { year: year as u32 });
    let (berries_draw, next) = random_int(seed, 1_000);
    let (hazel_draw, next) = random_int(next, 1_000);
    let (acorn_draw, next) = random_int(next, 1_000);
    let (mushroom_draw, _) = random_int(next, 1_000);
    Harvest {
        year,
        berries: crop_class_of(config, berries_draw),
        hazel: crop_class_of(config, hazel_draw),
        acorns: crop_class_of(config, acorn_draw),
        mushrooms: crop_class_of(config, mushroom_draw),
    }
}

/// Midnight land regrowth: each bush first loses its share to rot and animals, then gains today's
/// slice of its crop inside the season, up to what it can hold. Used trees regain fallen wood while
/// they stand, and grow back whole some years after the last log was cut.
pub fn regrow_places(
    config: &ValleyConfig,
    places: &PlaceTable,
    stocks: &mut PlaceStocks,
    minute: Minute,
    mut on_place: Option<&mut dyn FnMut(usize, PlaceGrowth)>,
) -> RegrowSummary {
    let day = day_of_year(config, minute);
    let harvest = harvest_of(config, year_of(config, minute));

    // What each plant of a kind that bears a crop gains today, can hold, and loses.
    let season_info = |kind: PlaceKind| -> Option<(i32, i32, i64)> {
        let rule = crop_rule(config, kind)?;
        let factor = crop_factor(config, kind, harvest.class_of(kind));
        let w = window_day_index(config, rule.season, minute);
        let crop = i128::from(crop_of(config, kind, factor).0);
        let gain = match w.index {
            None => 0i32,
            Some(idx) => {
                let d = i128::from(w.days);
                let ii = i128::from(idx);
                ((crop * (ii + 1)).div_euclid(d) - (crop * ii).div_euclid(d)) as i32
            }
        };
        let loss = daily_loss(config, minute, i64::from(rule.loss_per_day.0) * 1_000);
        Some((gain, thicket_capacity(config, kind).0, loss))
    };
    let mut seasons = [None; PlaceKind::COUNT];
    for kind in KINDS {
        seasons[kind as usize] = season_info(kind);
    }

    let mut summary = RegrowSummary::default();
    let add_capped = |slot: &mut i32, amount: i32, capacity: i32| -> i32 {
        let gain = amount.min(capacity - *slot).max(0);
        *slot += gain;
        gain
    };
    let log_delay = years_to_days(config.days_per_year, i64::from(config.tree_regrowth_years))
        * MINUTES_PER_DAY;
    let bark_delay = years_to_days(config.days_per_year, i64::from(config.bark_regrowth_years))
        * MINUTES_PER_DAY;

    for id in 0..places.count {
        let kind = places.kind[id];
        if !kind.bears_food() {
            break;
        }
        let idx = kind as usize;
        // A plant holds too little for a whole share each day, so the rounding falls on different
        // days for different plants.
        let phase_of = |plant: usize| (plant as i64 * 619 + minute.day() * 383).rem_euclid(1_000);
        let mut growth = PlaceGrowth::default();
        let Some((gain, cap, loss)) = seasons[idx] else {
            if stocks.food_stock[id] < places.capacity(config, id) {
                let cap = capacity_of(config, kind);
                for plant in places.plants(id) {
                    let slot = &mut stocks.food[plant];
                    let grown = root_growth(config, *slot, cap, day, phase_of(plant));
                    *slot += grown;
                    growth.kcal += grown;
                }
            }
            if growth.kcal > 0 {
                stocks.food_stock[id] += growth.kcal;
                summary.crop[idx] += i64::from(growth.kcal);
                summary.kcal += i64::from(growth.kcal);
                if let Some(cb) = on_place.as_mut() {
                    cb(id, growth);
                }
            }
            continue;
        };
        if gain == 0 && stocks.food_stock[id] == 0 {
            continue;
        }
        for plant in places.plants(id) {
            let slot = &mut stocks.food[plant];
            let phase = phase_of(plant) * (MILLION / 1_000);
            let lost = (i64::from(*slot) * loss + phase).div_euclid(MILLION) as i32;
            *slot -= lost;
            // Nothing falls where the oak lies felled.
            let felled = places
                .oak_over(plant)
                .and_then(|tree| stocks.trees.get(&(tree as u32)))
                .is_some_and(|tree| tree.felled.is_some());
            let gain = if felled { 0 } else { gain };
            let grown = add_capped(slot, gain, cap);
            growth.lost += lost;
            growth.kcal += grown;
            growth.overflow += gain - grown;
        }
        stocks.food_stock[id] += growth.kcal - growth.lost;
        summary.lost[idx] += i64::from(growth.lost);
        summary.crop[idx] += i64::from(growth.kcal);
        summary.overflow[idx] += i64::from(growth.overflow);
        summary.kcal += i64::from(growth.kcal);
        if let Some(cb) = on_place.as_mut() {
            cb(id, growth);
        }
    }

    if comes_up(config, minute) {
        let cut = std::mem::take(&mut stocks.bracken_cut);
        summary.bracken = cut.values().map(|&kg| i64::from(kg)).sum();
    }

    let whole = whole_tree(config);
    let fall_from = minute.day() + arrival_day(config);
    // Trees leaf anew each spring. A wound takes far longer to close.
    let new_year = day == 0;
    let (wood_stock, log_stock) = (&mut stocks.wood_stock, &mut stocks.log_stock);
    stocks.trees.retain(|&tree, state| {
        let mut growth = PlaceGrowth::default();
        if new_year {
            summary.leaves += i64::from(state.leaves_taken);
            state.leaves_taken = 0;
        }
        if state.peeled.is_some_and(|at| minute.0 - at.0 >= bark_delay) {
            summary.bark += i64::from(state.shed_scar());
        }
        if let Some(felled) = state.felled {
            if state.logs == 0 && minute.0 - felled.0 >= log_delay {
                growth.logs = whole.logs;
                state.logs = whole.logs;
                state.felled = None;
                summary.bark += i64::from(state.shed_scar());
            }
        } else {
            // Each day brings the fall of a real day, a kg at a time and at another time for each tree,
            // far from the time of its neighbours.
            let kg = i64::from(config.tree_deadfall_kg_per_year.0);
            let fall_day = (fall_from + i64::from(tree) * 226).rem_euclid(REAL_DAYS);
            let fall = daily_share(kg, fall_day, REAL_DAYS) as i32;
            growth.wood = add_capped(&mut state.wood, fall, whole.wood);
        }
        if growth != PlaceGrowth::default() {
            let id = places.place_of(tree as usize);
            wood_stock[id] += growth.wood;
            log_stock[id] += growth.logs;
            summary.wood += i64::from(growth.wood);
            summary.logs += i64::from(growth.logs);
            if let Some(cb) = on_place.as_mut() {
                cb(id, growth);
            }
        }
        *state != whole
    });
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::run_day_of;
    use crate::layout::generate_layout;
    use std::collections::BTreeSet;

    #[test]
    fn untouched_land_gains_the_arrival_days_berries_on_every_clump() {
        let cfg = ValleyConfig::flat_land();
        let layout = generate_layout(&cfg).expect("flat layout");
        let mut stocks = PlaceStocks::untouched(&cfg, &layout.places);
        regrow_places(&cfg, &layout.places, &mut stocks, Minute::ZERO, None);

        let harvest = harvest_of(&cfg, year_of(&cfg, Minute::ZERO));
        let crop = crop_of(
            &cfg,
            PlaceKind::BerryThicket,
            crop_factor(&cfg, PlaceKind::BerryThicket, harvest.berries),
        );
        let days = window_day_index(&cfg, cfg.berry_season, Minute::ZERO).days as i32;
        for id in 0..layout.places.count {
            let each = match layout.places.kind[id] {
                PlaceKind::BerryThicket => crop.0 / days,
                kind if kind.is_root() => capacity_of(&cfg, kind),
                _ => 0,
            };
            let plants = layout.places.plant_count(id);
            assert_eq!(stocks.food_stock[id], plants * each);
            if layout.places.kind[id] == PlaceKind::WoodStand {
                assert_eq!(stocks.log_stock[id], plants * cfg.logs_per_tree);
            }
        }
        assert_eq!(
            thicket_capacity(&cfg, PlaceKind::BerryThicket),
            crop_of(&cfg, PlaceKind::BerryThicket, cfg.berry_year_factors.good)
        );
        assert!(stocks.mismatches(&cfg, &layout.places).is_empty());
    }

    /// The most that hangs on the bushes of `kind` in `year` if nobody picks, against [`laden_bush`],
    /// as what someone who picks `full` an hour at laden bushes picks there.
    fn best_rate(cfg: &ValleyConfig, kind: PlaceKind, year: i64, full: i32) -> i32 {
        let layout = generate_layout(cfg).expect("flat layout");
        let mut stocks = PlaceStocks::untouched(cfg, &layout.places);
        let ids = || (0..layout.places.count).filter(|&id| layout.places.kind[id] == kind);
        let plants = ids()
            .map(|id| i64::from(layout.places.plant_count(id)))
            .sum();
        stocks.food.fill(0);
        stocks.food_stock.fill(0);
        let first = run_day_of(cfg, year, 0);
        let days = first..first + i64::from(cfg.days_per_year);
        let most = days.map(|day| {
            regrow_places(
                cfg,
                &layout.places,
                &mut stocks,
                Minute::from_days(day),
                None,
            );
            ids()
                .map(|id| i64::from(stocks.food_stock[id]))
                .sum::<i64>()
        });
        let laden = laden_bush(cfg, kind);
        pick_rate(full, most.max().expect("a year"), plants, laden)
    }

    #[test]
    fn picking_reaches_the_known_rate_at_the_peak_of_a_good_year() {
        for dpy in [90, 180, 365] {
            let cfg = ValleyConfig {
                days_per_year: dpy,
                ..ValleyConfig::flat_land()
            };
            for (kind, full) in [
                (PlaceKind::HazelThicket, cfg.nut_kcal_per_hour.0),
                (PlaceKind::BerryThicket, cfg.berry_kcal_per_hour.0),
            ] {
                let of = |class| {
                    let year = (1..100).find(|&y| {
                        let harvest = harvest_of(&cfg, y);
                        class
                            == if kind == PlaceKind::HazelThicket {
                                harvest.hazel
                            } else {
                                harvest.berries
                            }
                    });
                    best_rate(&cfg, kind, year.expect("such a year"), full)
                };
                let good = of(CropClass::Good);
                assert!(
                    (full * 97 / 100..=full).contains(&good),
                    "{dpy} {kind:?} {good}"
                );
                // The other years stay as much worse as their crops are.
                for class in [CropClass::Normal, CropClass::Poor] {
                    let share = |class| crop_factor(&cfg, kind, class).0;
                    let due = full * share(class) / share(CropClass::Good);
                    assert!(
                        (of(class) - due).abs() <= full * 3 / 100,
                        "{dpy} {kind:?} {class:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn picking_slows_as_the_bushes_empty() {
        let laden = laden_bush(&ValleyConfig::default(), PlaceKind::HazelThicket);
        let stock = 4 * laden / 1_000;
        let rate = |stock| pick_rate(3_500, stock, 4, laden);
        assert!((3_490..=3_500).contains(&rate(stock)));
        assert!((1_740..=1_750).contains(&rate(stock / 2)));
        assert_eq!(rate(0), 0);
        // Nobody picks faster than that.
        assert_eq!(rate(stock * 2), 3_500);
    }

    #[test]
    fn delivers_annual_crop_over_window_across_year_lengths() {
        for dpy in [8, 90, 365] {
            let cfg = ValleyConfig {
                days_per_year: dpy,
                berry_loss_per_mille_per_day: PerMille::ZERO,
                nut_loss_per_mille_per_day: PerMille::ZERO,
                ..ValleyConfig::flat_land()
            };
            let layout = generate_layout(&cfg).expect("flat layout");
            let mut stocks = PlaceStocks::untouched(&cfg, &layout.places);
            let hazel = first(&layout.places, PlaceKind::HazelThicket);
            let plants = |kind| {
                (0..layout.places.count)
                    .filter(|&id| layout.places.kind[id] == kind)
                    .map(|id| i64::from(layout.places.plant_count(id)))
                    .sum::<i64>()
            };
            let mut grown = [0i64; 2];
            let first = run_day_of(&cfg, 1, 0);
            for day in first..(first + i64::from(dpy)) {
                let before = stocks.food_stock.clone();
                let minute = Minute::from_days(day);
                let g = regrow_places(&cfg, &layout.places, &mut stocks, minute, None);
                grown[0] += g.crop[0];
                grown[1] += g.crop[1];
                if window_day_index(&cfg, cfg.berry_season, minute)
                    .index
                    .is_none()
                {
                    assert_eq!(stocks.food_stock[0], before[0]);
                }
                if window_day_index(&cfg, cfg.nut_season, minute)
                    .index
                    .is_none()
                {
                    assert_eq!(stocks.food_stock[hazel], before[hazel]);
                }
            }
            let year = harvest_of(&cfg, 1);
            assert_eq!(
                grown[0],
                plants(PlaceKind::BerryThicket)
                    * i64::from(
                        crop_of(
                            &cfg,
                            PlaceKind::BerryThicket,
                            crop_factor(&cfg, PlaceKind::BerryThicket, year.berries)
                        )
                        .0
                    )
            );
            assert_eq!(
                grown[1],
                plants(PlaceKind::HazelThicket)
                    * i64::from(
                        crop_of(
                            &cfg,
                            PlaceKind::HazelThicket,
                            crop_factor(&cfg, PlaceKind::HazelThicket, year.hazel)
                        )
                        .0
                    )
            );
        }
    }

    #[test]
    fn anchors_crops_to_days_and_draws_harvest_classes_deterministically() {
        let short = ValleyConfig {
            days_per_year: 90,
            ..ValleyConfig::default()
        };
        let long = ValleyConfig {
            days_per_year: 365,
            ..ValleyConfig::default()
        };
        let short_crop = crop_of(&short, PlaceKind::HazelThicket, PerMille::ONE).0;
        let long_crop = crop_of(&long, PlaceKind::HazelThicket, PerMille::ONE).0;
        assert!((short_crop - (long_crop * 90) / 365).abs() <= 1);

        let c = ValleyConfig::default();
        assert_eq!(
            crop_class_of(&c, (c.poor_year_per_mille.0 - 1) as u32),
            CropClass::Poor
        );
        assert_eq!(
            crop_class_of(&c, c.poor_year_per_mille.0 as u32),
            CropClass::Normal
        );
        assert_eq!(
            crop_class_of(&c, (999 - c.good_year_per_mille.0) as u32),
            CropClass::Normal
        );
        assert_eq!(
            crop_class_of(&c, (1_000 - c.good_year_per_mille.0) as u32),
            CropClass::Good
        );

        let years: Vec<Harvest> = (0..12).map(|y| harvest_of(&c, y)).collect();
        assert_eq!(
            years,
            (0..12).map(|y| harvest_of(&c, y)).collect::<Vec<_>>()
        );
        let unique_hazel: BTreeSet<u8> = years.iter().map(|h| h.hazel as u8).collect();
        assert!(unique_hazel.len() > 1);
    }

    #[test]
    fn nuts_left_on_the_bush_halve_in_a_fortnight() {
        let cfg = ValleyConfig {
            days_per_year: 365,
            ..ValleyConfig::flat_land()
        };
        let layout = generate_layout(&cfg).expect("flat layout");
        let mut stocks = PlaceStocks::full(&cfg, &layout.places);
        let nuts = |stocks: &PlaceStocks| -> i64 {
            (0..layout.places.count)
                .filter(|&id| layout.places.kind[id] == PlaceKind::HazelThicket)
                .map(|id| i64::from(stocks.food_stock[id]))
                .sum()
        };
        let start = nuts(&stocks);
        for day in 23..=36 {
            let minute = Minute::from_days(day);
            regrow_places(&cfg, &layout.places, &mut stocks, minute, None);
        }
        // Half remaining within 1% after 14 days at 48 per mille a day.
        let ratio_pm = nuts(&stocks) * 1_000 / start;
        assert!((ratio_pm - 500).abs() < 10, "ratio_pm={ratio_pm}");
    }

    #[test]
    fn felled_trees_grow_back_after_twenty_years_and_crown_wood_stays() {
        let cfg = ValleyConfig {
            days_per_year: 8,
            ..ValleyConfig::flat_land()
        };
        let layout = generate_layout(&cfg).expect("short layout");
        let places = &layout.places;
        let mut stocks = PlaceStocks::untouched(&cfg, places);
        let id = first(places, PlaceKind::WoodStand);
        let (logs, wood) = (stocks.log_stock[id], stocks.wood_stock[id]);
        let from = places.plant_point(places.plants(id).start);
        for _ in 0..cfg.logs_per_tree {
            stocks.cut_log(&cfg, places, id, from, Minute::ZERO);
        }
        let crown = wood + cfg.fell_wood.0;
        assert_eq!(
            (stocks.log_stock[id], stocks.wood_stock[id]),
            (logs - cfg.logs_per_tree, crown)
        );
        regrow_places(&cfg, places, &mut stocks, Minute::from_days(159), None);
        assert_eq!(stocks.log_stock[id], logs - cfg.logs_per_tree);
        regrow_places(&cfg, places, &mut stocks, Minute::from_days(160), None);
        // Crown wood above what the ground usually keeps is preserved.
        assert_eq!((stocks.log_stock[id], stocks.wood_stock[id]), (logs, crown));
        assert!(stocks.mismatches(&cfg, places).is_empty());
    }

    fn first(places: &PlaceTable, kind: PlaceKind) -> usize {
        places
            .kind
            .iter()
            .position(|&k| k == kind)
            .expect("a place")
    }
}
