//! Flakes struck off a stone, strips of bark, twisted cord, and what people tie together with
//! them. A person's flakes and cord are plain amounts, used through [`Gear::cut_with`] and
//! [`Gear::tie_with`], so any other craft can draw on them.

use crate::axes::nearest_known;
use crate::bank_search::nearest_bank_cm;
use crate::calendar::{day_of_year, last_window_start_minute, window_days, years_to_days};
use crate::config::ValleyConfig;
use crate::cooking::Structure;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::food::{FoodKind, FoodLot, add_lots, kcal_per_kg_of, ready_kcal, take_oldest};
use crate::forager::ceil_div;
use crate::huts::{Tier, added_ties, hut_ties};
use crate::kin::closeness;
use crate::nature::wood_armful;
use crate::places::{PlaceStocks, PlaceTable, Taken, TreeKind};
use crate::routes::NavMap;
use crate::stones::{use_one, within_reach};
use crate::stores::day_kcal;
use crate::ties::{Tie, goodwill_covers, put_tie, tie_of};
use crate::trade::night_wood;
use crate::units::{Cm, Kg, MINUTES_PER_DAY, Minute, PointCm};
use crate::view::PlaceKind;

/// Strip that rolls together into one length of two-ply cord.
const PLIES: i32 = 2;

/// Strip cut and knotted in a minute's use of a flake, in cm.
const CUT_TO_LENGTH_CM: i32 = 400;

/// Strips of inner bark peeled at one time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strips {
    pub length: Cm,
    pub peeled: Minute,
}

/// What someone has for cutting and tying. All of it together weighs well under a kilogram.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Gear {
    /// Flakes with an edge, one of them perhaps in use.
    pub flakes: i32,
    /// Minutes the flake in use has cut.
    pub cut_minutes: i64,
    /// Flakes still to be had from the stone they are working down.
    pub core: i32,
    /// The oldest first.
    pub strips: Vec<Strips>,
    /// Nettle fibre, as the length of cord it makes.
    pub fibre: Cm,
    pub cord: Cm,
    /// Birch bark in sheets, as the length of strip it would have made.
    pub birch: Cm,
    /// When they made the bark tray they carry food in.
    pub tray: Option<Minute>,
    /// When they made the strap they carry sticks with.
    pub strap: Option<Minute>,
}

/// What a job takes, besides wood and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Needs {
    /// Something to cut with.
    pub edge: bool,
    /// Ties: strips, or cord if there are none.
    pub ties: Cm,
    /// Twisted cord, where something pulls hard.
    pub cord: Cm,
    /// Bark in one sheet, as the length of strip it would have made.
    pub sheet: Cm,
    /// The same of birch, which holds water.
    pub birch: Cm,
}

impl Needs {
    /// All the bark and cord that goes into it.
    pub const fn tied(self) -> Cm {
        Cm(self.ties.0 + self.cord.0 + self.sheet.0 + self.birch.0)
    }
}

/// Work that people need a flake or something to tie with for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Job {
    Build(Structure),
    /// A shelter for one or more sleepers, or places more in one that stands.
    Shelter {
        from: i32,
        to: i32,
    },
    /// The shelter they have, made into the next kind.
    Better {
        tier: Tier,
        sleeps: i32,
    },
    /// The shelter they have, mended with ties of this length.
    Mend {
        ties: Cm,
    },
    /// Sheets of bark for one.
    PeelSheets,
    Axe,
    SplitFish,
    SkinHares,
    /// Cutting a pole and pointing it, or cutting a stave or shafts, or making an arrow.
    Spear,
    /// Shaping a stave into a bow and stringing it.
    Bow,
    /// Cutting up a deer.
    Butcher,
    /// Cutting rods for a basket trap.
    Basket,
    /// Knotting a square metre of net.
    NetPiece,
    /// Tying a row of nooses for ducks.
    Nooses,
}

impl Job {
    pub const fn needs(self, config: &ValleyConfig) -> Needs {
        let none = Needs {
            edge: true,
            ties: Cm(0),
            cord: Cm(0),
            sheet: Cm(0),
            birch: Cm(0),
        };
        match self {
            // Charred wood scrapes to a point on any rough stone.
            Self::Build(
                Structure::Spit | Structure::Spear | Structure::DiggingStick | Structure::Hut,
            ) => Needs {
                edge: false,
                ..none
            },
            Self::Build(Structure::Floor) => Needs {
                ties: config.floor_ties_cm,
                ..none
            },
            Self::Build(Structure::Crib) => Needs {
                ties: config.crib_ties_cm,
                ..none
            },
            Self::Build(Structure::Rack) => Needs {
                ties: config.rack_ties_cm,
                ..none
            },
            Self::Shelter { from, to } => Needs {
                ties: Cm(hut_ties(config, to).0 - hut_ties(config, from).0),
                ..none
            },
            Self::Better { tier, sleeps } => Needs {
                ties: added_ties(config, tier, sleeps),
                ..none
            },
            Self::Mend { ties } => Needs { ties, ..none },
            Self::Build(Structure::Tray) => Needs {
                cord: config.tray_cord_cm,
                sheet: config.tray_bark_cm,
                ..none
            },
            Self::Build(Structure::Bucket) => Needs {
                cord: config.bucket_cord_cm,
                birch: config.bucket_bark_cm,
                ..none
            },
            Self::Build(Structure::Strap) => Needs {
                cord: config.strap_cord_cm,
                ..none
            },
            Self::Axe => Needs {
                cord: config.axe_cord_cm,
                ..none
            },
            Self::Bow => Needs {
                cord: config.bow_cord_cm,
                ..none
            },
            Self::NetPiece => Needs {
                edge: false,
                cord: config.nets.net_cord,
                ..none
            },
            Self::Nooses => Needs {
                edge: false,
                cord: config.nets.noose_cord,
                ..none
            },
            Self::PeelSheets
            | Self::SplitFish
            | Self::SkinHares
            | Self::Spear
            | Self::Butcher
            | Self::Basket => none,
        }
    }
}

/// What someone still lacks for a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lacks {
    pub edge: bool,
    /// Bark for a sheet.
    pub sheet: Cm,
    /// Bark of birch for one.
    pub birch: Cm,
    /// Strips that would do for all of it.
    pub strips: Cm,
    /// Cord to twist, whether from what they have or not.
    pub cord: Cm,
    /// Cord they can twist from the strips and fibre they have to spare.
    pub twistable: Cm,
}

impl Lacks {
    pub fn nothing(self) -> bool {
        !self.edge && self.sheet.0 == 0 && self.birch.0 == 0 && self.cord.0 == 0
    }
}

impl Gear {
    pub fn strips_cm(&self) -> Cm {
        Cm(self.strips.iter().map(|s| s.length.0).sum())
    }

    /// What is missing for a job that takes `needs`. Cord does for ties when there are no strips.
    pub fn lacks(&self, needs: Needs) -> Lacks {
        let strips = self.strips_cm().0;
        let spare = (strips - needs.sheet.0).max(0);
        let untied = (needs.ties.0 - spare).max(0);
        let cord = (needs.cord.0 + untied - self.cord.0).max(0);
        let to_twist = (needs.cord.0 - self.cord.0 - self.fibre.0).max(0);
        Lacks {
            edge: needs.edge && self.flakes == 0,
            sheet: Cm((needs.sheet.0 - strips).max(0)),
            birch: Cm((needs.birch.0 - self.birch.0).max(0)),
            strips: Cm((needs.sheet.0 + needs.ties.0 + PLIES * to_twist - strips).max(0)),
            cord: Cm(cord),
            twistable: Cm(self.fibre.0 + (spare - needs.ties.0).max(0) / PLIES),
        }
    }

    /// Minutes the flakes they have will still cut.
    pub fn edge_minutes(&self, config: &ValleyConfig) -> i64 {
        i64::from(self.flakes) * config.flake_cut_minutes.0 - self.cut_minutes
    }

    /// Cuts for `minutes`. Returns the flakes that went blunt.
    pub fn cut_with(&mut self, config: &ValleyConfig, minutes: i64) -> i32 {
        self.cut_minutes += minutes;
        let mut blunt = 0;
        while self.flakes > 0 && self.cut_minutes >= config.flake_cut_minutes.0 {
            self.cut_minutes -= config.flake_cut_minutes.0;
            self.flakes -= 1;
            blunt += 1;
        }
        if self.flakes == 0 {
            self.cut_minutes = 0;
        }
        blunt
    }

    /// Takes up to `length` of strips, the oldest first, and says how much there was.
    fn take_strips(&mut self, length: Cm) -> Cm {
        let mut left = length.0.max(0);
        for lot in &mut self.strips {
            let some = lot.length.0.min(left);
            lot.length.0 -= some;
            left -= some;
        }
        self.strips.retain(|lot| lot.length.0 > 0);
        Cm(length.0.max(0) - left)
    }

    /// Uses up what a job `needs`, strips before cord. Returns the strips and the cord it took, or
    /// `None`, with nothing used, if there is too little.
    pub fn tie_with(&mut self, needs: Needs) -> Option<(Cm, Cm)> {
        if !self.lacks(needs).nothing() {
            return None;
        }
        let strips = self.take_strips(Cm(needs.sheet.0 + needs.ties.0));
        let cord = Cm(needs.tied().0 - needs.birch.0 - strips.0);
        self.cord.0 -= cord.0;
        self.birch.0 -= needs.birch.0;
        Some((Cm(strips.0 + needs.birch.0), cord))
    }

    fn put_strips(&mut self, length: Cm, peeled: Minute) {
        if length.0 <= 0 {
            return;
        }
        match self.strips.iter_mut().find(|lot| lot.peeled == peeled) {
            Some(lot) => lot.length.0 += length.0,
            None => {
                self.strips.push(Strips { length, peeled });
                self.strips.sort_by_key(|lot| lot.peeled);
            }
        }
    }
}

/// Everything ever cut, tied and lost, to check that nothing comes from nowhere. Lengths in cm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CordTotals {
    pub stones_flaked: i64,
    pub flakes_blunt: i64,
    pub flakes_lost: i64,
    pub bark_cut: i64,
    pub bark_regrown: i64,
    pub strips_twisted: i64,
    pub strips_tied: i64,
    pub strips_lost: i64,
    /// Stems of nettle.
    pub nettles_cut: i64,
    pub nettles_regrown: i64,
    pub fibre_twisted: i64,
    pub fibre_lost: i64,
    pub cord_made: i64,
    pub cord_tied: i64,
    pub cord_lost: i64,
    /// Ties in things worn out, left behind or handed over as part of an axe.
    pub ties_gone: i64,
}

impl CordTotals {
    pub fn all(&self) -> [i64; 16] {
        [
            self.stones_flaked,
            self.flakes_blunt,
            self.flakes_lost,
            self.bark_cut,
            self.bark_regrown,
            self.strips_twisted,
            self.strips_tied,
            self.strips_lost,
            self.nettles_cut,
            self.nettles_regrown,
            self.fibre_twisted,
            self.fibre_lost,
            self.cord_made,
            self.cord_tied,
            self.cord_lost,
            self.ties_gone,
        ]
    }
}

/// Someone gave another a flake, strips or cord, for food or for goodwill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GearEvent {
    pub minute: Minute,
    pub giver_id: usize,
    pub receiver_id: usize,
    pub flakes: i32,
    pub strips: Cm,
    pub cord: Cm,
    /// Food paid for it, or 0 for a gift.
    pub kcal: i64,
}

/// Whether the bark of trees comes off at this time of year.
pub fn bark_peels(config: &ValleyConfig, minute: Minute) -> bool {
    let (start, end) = window_days(config.days_per_year, config.bark_season);
    (start..end).contains(&day_of_year(config, minute))
}

/// Whether nettles stand with fibre in them: this year's once they are tall, and through the winter
/// until the trees come into leaf.
pub fn nettles_stand(config: &ValleyConfig, minute: Minute) -> bool {
    let day = day_of_year(config, minute);
    let (leaf, _) = window_days(config.days_per_year, config.leaf_season);
    let (tall, _) = window_days(config.days_per_year, config.nettle_season);
    day < leaf || day >= tall
}

/// The first minute after which what was taken of this kind of place has not grown back yet.
pub fn fibre_grown_since(config: &ValleyConfig, kind: PlaceKind, minute: Minute) -> Minute {
    if kind == PlaceKind::BerryThicket {
        return last_window_start_minute(config, config.leaf_season, minute);
    }
    let years = i64::from(config.bark_regrowth_years);
    Minute(minute.0 - years_to_days(config.days_per_year, years) * MINUTES_PER_DAY)
}

/// Bark strip in cm, or stems of nettle, that a place has when nobody has cut any.
pub fn fibre_of(config: &ValleyConfig, places: &PlaceTable, id: usize) -> i32 {
    match places.kind[id] {
        PlaceKind::WoodStand => places.broadleaves(id) * config.bark_cm_per_tree.0,
        PlaceKind::BerryThicket => places.plant_count(id) * config.nettles_per_bush,
        _ => 0,
    }
}

impl PlaceStocks {
    fn bark_left(&self, config: &ValleyConfig, places: &PlaceTable, tree: usize) -> i32 {
        let state = self.tree(config, tree);
        if places.tree_kind(tree) != TreeKind::Broadleaf || state.felled.is_some() {
            return 0;
        }
        (config.bark_cm_per_tree.0 - state.bark_taken).max(0)
    }

    /// Bark strip in cm, or stems of nettle, still to be had from one plant.
    pub fn fibre_left(&self, config: &ValleyConfig, places: &PlaceTable, plant: usize) -> i32 {
        match places.kind[places.place_of(plant)] {
            PlaceKind::WoodStand => self.bark_left(config, places, plant),
            PlaceKind::BerryThicket => {
                config.nettles_per_bush - self.nettles_cut.get(&(plant as u32)).unwrap_or(&0)
            }
            _ => 0,
        }
    }

    /// Leaves missing and bark lost, of broad-leaved trees and of birches, for a wood stand in a single range pass over `self.trees`.
    pub(crate) fn wood_stand_gone(
        &self,
        config: &ValleyConfig,
        places: &PlaceTable,
        id: usize,
        per_tree: Kg,
    ) -> (i32, i32, i32) {
        if self.trees.is_empty() {
            return (0, 0, 0);
        }
        let plants = places.plants(id);
        let range = plants.start as u32..plants.end as u32;
        let full_bark = config.bark_cm_per_tree.0;
        let mut leaves_gone = 0i32;
        let (mut fibre_gone, mut birch_gone) = (0i32, 0i32);
        for (&tree, state) in self.trees.range(range) {
            leaves_gone += per_tree.0 - state.leaves_left(per_tree);
            let gone = match places.tree_kind(tree as usize) {
                TreeKind::Broadleaf => &mut fibre_gone,
                TreeKind::Birch => &mut birch_gone,
                TreeKind::Pine => continue,
            };
            let left = if state.felled.is_some() {
                0
            } else {
                (full_bark - state.bark_taken).max(0)
            };
            *gone += full_bark - left;
        }
        (leaves_gone, fibre_gone, birch_gone)
    }

    /// What has been cut at a place and has not grown back, or is lost with its felled trees.
    pub fn fibre_gone(&self, config: &ValleyConfig, places: &PlaceTable, id: usize) -> i32 {
        let plants = places.plants(id);
        let range = plants.start as u32..plants.end as u32;
        match places.kind[id] {
            PlaceKind::WoodStand => {
                if self.trees.is_empty() {
                    return 0;
                }
                let full_bark = config.bark_cm_per_tree.0;
                self.trees
                    .range(range)
                    .filter(|&(&tree, _)| places.tree_kind(tree as usize) == TreeKind::Broadleaf)
                    .map(|(_, state)| {
                        let left = if state.felled.is_some() {
                            0
                        } else {
                            (full_bark - state.bark_taken).max(0)
                        };
                        full_bark - left
                    })
                    .sum()
            }
            PlaceKind::BerryThicket => {
                if self.nettles_cut.is_empty() {
                    return 0;
                }
                self.nettles_cut.range(range).map(|(_, &n)| n).sum()
            }
            _ => 0,
        }
    }

    /// Peels up to `wanted` cm of bark, or cuts that many stems of nettle, from the plant nearest to
    /// `from` first.
    pub fn take_fibre(
        &mut self,
        config: &ValleyConfig,
        places: &PlaceTable,
        id: usize,
        wanted: i32,
        from: PointCm,
        minute: Minute,
    ) -> Taken {
        let bark = places.kind[id] == PlaceKind::WoodStand;
        let mut taken = Taken::default();
        for plant in places.plants_from(id, from) {
            if taken.amount >= wanted {
                break;
            }
            let left = self.fibre_left(config, places, plant);
            let some = (wanted - taken.amount).min(left);
            if some <= 0 {
                continue;
            }
            if bark {
                let mut state = self.tree(config, plant);
                state.bark_taken += some;
                state.peeled = Some(minute);
                self.set_tree(config, plant, state);
            } else {
                *self.nettles_cut.entry(plant as u32).or_insert(0) += some;
            }
            taken.amount += some;
            taken.last = Some(plant);
        }
        taken
    }
}

/// Cord someone twists in an hour, in cm. Working with their hands at other crafts makes them
/// quicker.
pub fn cord_per_hour(config: &ValleyConfig, person: &Forager) -> i32 {
    config.cord_cm_per_hour.0 * person.skills.craft_skill.max(100) / 100
}

/// Minutes it takes someone with `gear` to gather and make the rest of what `job` needs. Without a
/// sheet of bark in winter it takes until spring.
pub fn gear_minutes(config: &ValleyConfig, gear: &Gear, job: Job, minute: Minute) -> i64 {
    let needs = job.needs(config);
    let lacks = gear.lacks(needs);
    let twist = |cm: i32| i64::from(cm) * 60 / i64::from(config.cord_cm_per_hour.0);
    let edge = i64::from(lacks.edge) * config.flake_minutes.0;
    if bark_peels(config, minute) {
        let cord = (needs.cord.0 - gear.cord.0).max(0);
        let bark = lacks.strips.0 + lacks.birch.0;
        return edge + i64::from(bark / config.strip_cm_per_minute.0) + twist(cord);
    }
    if lacks.sheet.0 > 0 || lacks.birch.0 > 0 {
        return i64::from(config.days_per_year) * MINUTES_PER_DAY;
    }
    let to_cut = (lacks.cord.0 - lacks.twistable.0).max(0);
    let stems = ceil_div(i128::from(to_cut), i128::from(config.nettle_cord_cm.0));
    edge + stems * config.nettle_minutes.0 + twist(lacks.cord.0)
}

/// Food someone can carry: what fits in a bark tray, or in two hands and the crook of an arm.
pub fn food_load(config: &ValleyConfig, person: &Forager) -> Kg {
    let holds = if person.gear.tray.is_some() {
        config.tray_kg
    } else {
        config.hands_food_kg
    };
    holds.min(person.nature.load_capacity_kg)
}

/// Grams of food more that someone can carry. The least crumb weighs a gram, or there would be room
/// for one more for ever.
fn food_room_grams(config: &ValleyConfig, person: &Forager) -> i64 {
    let grams = |lot: &FoodLot| {
        let kcal_per_kg = i128::from(kcal_per_kg_of(config, lot.food).0);
        ceil_div(i128::from(lot.kcal.0) * 1_000, kcal_per_kg)
    };
    let held: i64 = person.carried.iter().map(grams).sum();
    (i64::from(food_load(config, person).0) * 1_000 - held).max(0)
}

/// How much more of `food` someone can carry, in kcal.
pub fn food_room_kcal(config: &ValleyConfig, person: &Forager, food: FoodKind) -> i64 {
    food_room_grams(config, person) * i64::from(kcal_per_kg_of(config, food).0) / 1_000
}

/// Whether someone can carry one more fish of average weight.
pub fn fits_a_fish(config: &ValleyConfig, person: &Forager) -> bool {
    food_room_kcal(config, person, FoodKind::Fish) >= i64::from(config.mean_fish_kcal())
}

/// Whether someone has about all the food they can carry.
pub fn hands_full(config: &ValleyConfig, person: &Forager) -> bool {
    food_room_grams(config, person) * 10 < i64::from(food_load(config, person).0) * 1_000
}

/// Sticks someone can carry: a full load on their back with a strap, or an armful.
pub fn stick_load(config: &ValleyConfig, person: &Forager) -> Kg {
    if person.gear.strap.is_some() {
        person.nature.load_capacity_kg
    } else {
        wood_armful(config, &person.nature)
    }
}

/// Further than any place in the valley.
const ANYWHERE_CM: i64 = i32::MAX as i64;

/// Minutes to walk to the nearest food `person` knows and back, from their hearth.
fn food_walk(config: &ValleyConfig, places: &PlaceTable, nav: &NavMap, person: &Forager) -> i64 {
    let near = [PlaceKind::BerryThicket, PlaceKind::HazelThicket]
        .into_iter()
        .filter_map(|kind| {
            let any = |_, _| true;
            nearest_known(
                places,
                &person.memory,
                person.hearth,
                kind,
                ANYWHERE_CM,
                any,
            )
        })
        .map(|(_, cm)| cm)
        .min();
    let water = nearest_bank_cm(nav, &person.memory.known_banks, person.hearth);
    let cm = near.into_iter().chain(water).min().unwrap_or(0);
    2 * i64::from(cm) / (60 * i64::from(config.walk_cm_per_second.0))
}

/// Whether a tray saves more walking over its life than it takes to make. `family_kcal` is what
/// others eat of the food they bring home in a day.
pub fn tray_pays(
    config: &ValleyConfig,
    places: &PlaceTable,
    nav: &NavMap,
    person: &Forager,
    family_kcal: i64,
    minute: Minute,
) -> bool {
    let grams = (day_kcal(config, person.nature.weight_kg) + family_kcal) * 1_000
        / i64::from(config.fish_kcal_per_kg.0);
    let trips = grams / i64::from(config.hands_food_kg.0) - grams / i64::from(config.tray_kg.0);
    let job = Job::Build(Structure::Tray);
    trips * food_walk(config, places, nav, person) * i64::from(config.tray_days) / 1_000
        > config.tray_build_minutes.0 + gear_minutes(config, &person.gear, job, minute)
}

/// Whether a strap saves more walking for the wood of the nights ahead than it takes to make.
pub fn strap_pays(
    config: &ValleyConfig,
    places: &PlaceTable,
    person: &Forager,
    minute: Minute,
) -> bool {
    let Some((_, cm)) = nearest_known(
        places,
        &person.memory,
        person.hearth,
        PlaceKind::WoodStand,
        ANYWHERE_CM,
        |_, _| true,
    ) else {
        return false;
    };
    // Loads each night's wood would take in their arms, less those on their back.
    let grams = i64::from(night_wood(config).0) * 1_000;
    let trips = grams / i64::from(config.wood_armful.0.max(1))
        - grams / i64::from(config.wood_load.0.max(1));
    let walk = 2 * i64::from(cm) / (60 * i64::from(config.walk_cm_per_second.0));
    let job = Job::Build(Structure::Strap);
    trips * walk * i64::from(config.strap_days) / 1_000
        > config.strap_build_minutes.0 + gear_minutes(config, &person.gear, job, minute)
}

/// Strikes one flake, opening a stone if none is begun.
pub(crate) fn knap(state: &mut ValleyState, id: usize) {
    let person = &mut state.foragers[id];
    if person.gear.core == 0 {
        if within_reach(person) == 0 {
            return;
        }
        use_one(person);
        person.gear.core = state.config.flakes_per_stone;
        state.totals.cord.stones_flaked += 1;
    }
    person.gear.core -= 1;
    person.gear.flakes += 1;
}

/// Uses a flake for `minutes`.
pub(crate) fn cut(state: &mut ValleyState, id: usize, minutes: i64) {
    let blunt = state.foragers[id].gear.cut_with(&state.config, minutes);
    state.totals.cord.flakes_blunt += i64::from(blunt);
}

/// Peels bark or cuts nettles where `id` stands. Returns the plant they ended at. `sheets` of bark
/// for a hut stay whole, and make a load of their own.
pub(crate) fn strip(
    state: &mut ValleyState,
    id: usize,
    place: usize,
    wanted: i32,
    sheets: bool,
    minutes: i64,
    minute: Minute,
) -> Option<usize> {
    cut(state, id, minutes);
    let from = state.foragers[id].position;
    let places = &state.layout.places;
    let taken = state
        .stocks
        .take_fibre(&state.config, places, place, wanted, from, minute);
    let person = &mut state.foragers[id];
    let gear = &mut person.gear;
    if places.kind[place] == PlaceKind::WoodStand {
        if sheets {
            person.bark.0 += taken.amount;
        } else {
            gear.put_strips(Cm(taken.amount), minute);
        }
        state.totals.cord.bark_cut += i64::from(taken.amount);
    } else {
        gear.fibre.0 += taken.amount * state.config.nettle_cord_cm.0;
        state.totals.cord.nettles_cut += i64::from(taken.amount);
    }
    taken.last
}

/// Twists up to `length` of cord, from nettle fibre first, as nothing else is made of it.
pub(crate) fn twist(state: &mut ValleyState, id: usize, length: Cm) {
    let gear = &mut state.foragers[id].gear;
    let fibre = gear.fibre.0.min(length.0);
    let plies = (length.0 - fibre).min(gear.strips_cm().0 / PLIES);
    gear.fibre.0 -= fibre;
    let strips = gear.take_strips(Cm(plies * PLIES));
    gear.cord.0 += fibre + plies;
    let totals = &mut state.totals.cord;
    totals.fibre_twisted += i64::from(fibre);
    totals.strips_twisted += i64::from(strips.0);
    totals.cord_made += i64::from(fibre + plies);
}

/// Cuts and ties what `job` needs into the thing they are making.
pub(crate) fn tie_up(state: &mut ValleyState, id: usize, job: Job) {
    let needs = job.needs(&state.config);
    state.foragers[id].job = None;
    let used = state.foragers[id].gear.tie_with(needs);
    let (strips, cord) = used.expect("whoever begins a job has what it needs");
    state.totals.cord.strips_tied += i64::from(strips.0);
    state.totals.cord.cord_tied += i64::from(cord.0);
    if needs.tied().0 > 0 {
        let minutes = ceil_div(i128::from(needs.tied().0), i128::from(CUT_TO_LENGTH_CM));
        cut(state, id, minutes);
    }
}

/// Binds the head of an axe. The cord goes with the axe wherever that ends up.
pub(crate) fn bind_axe(state: &mut ValleyState, id: usize) {
    tie_up(state, id, Job::Axe);
    state.totals.cord.ties_gone += i64::from(state.config.axe_cord_cm.0);
}

/// Gives back the cord of an axe that broke in the making or was taken apart again.
pub(crate) fn unbind_axe(state: &mut ValleyState, id: usize) {
    let cord = state.config.axe_cord_cm.0;
    state.foragers[id].gear.cord.0 += cord;
    state.totals.cord.cord_tied -= i64::from(cord);
    state.totals.cord.ties_gone -= i64::from(cord);
}

/// The bark and cord in `what` is of no more use to anyone.
pub(crate) fn lose_ties(state: &mut ValleyState, what: Structure) {
    let tied = Job::Build(what).needs(&state.config).tied();
    state.totals.cord.ties_gone += i64::from(tied.0);
}

/// Midnight: strips dry out, trays and straps wear out, and what was cut grows back.
pub(crate) fn wear_gear(state: &mut ValleyState, minute: Minute) {
    let worn = |made: Minute, days: i32| minute.0 - made.0 >= i64::from(days) * MINUTES_PER_DAY;
    for id in 0..state.foragers.len() {
        // What they were at yesterday is over.
        state.foragers[id].job = None;
        let gear = &mut state.foragers[id].gear;
        let before = gear.strips_cm().0;
        gear.strips
            .retain(|lot| !worn(lot.peeled, state.config.strip_days));
        state.totals.cord.strips_lost += i64::from(before - gear.strips_cm().0);
        let tray = gear
            .tray
            .take_if(|made| worn(*made, state.config.tray_days));
        let strap = gear
            .strap
            .take_if(|made| worn(*made, state.config.strap_days));
        if tray.is_some() {
            lose_ties(state, Structure::Tray);
        }
        if strap.is_some() {
            lose_ties(state, Structure::Strap);
        }
    }
    let (leaf, _) = window_days(state.config.days_per_year, state.config.leaf_season);
    if day_of_year(&state.config, minute) == leaf {
        let cut = std::mem::take(&mut state.stocks.nettles_cut);
        state.totals.cord.nettles_regrown += cut.values().map(|&n| i64::from(n)).sum::<i64>();
    }
}

/// The gear of someone who has died goes to `heir`, or is lost.
pub(crate) fn pass_on_gear(state: &mut ValleyState, id: usize, heir: Option<usize>) {
    let old = std::mem::take(&mut state.foragers[id].gear);
    state.foragers[id].job = None;
    let Some(heir) = heir else {
        let totals = &mut state.totals.cord;
        totals.flakes_lost += i64::from(old.flakes + old.core);
        totals.strips_lost += i64::from(old.strips_cm().0 + old.birch.0);
        totals.fibre_lost += i64::from(old.fibre.0);
        totals.cord_lost += i64::from(old.cord.0);
        if old.tray.is_some() {
            lose_ties(state, Structure::Tray);
        }
        if old.strap.is_some() {
            lose_ties(state, Structure::Strap);
        }
        return;
    };
    let gear = &mut state.foragers[heir].gear;
    gear.flakes += old.flakes;
    gear.core += old.core;
    for lot in old.strips {
        gear.put_strips(lot.length, lot.peeled);
    }
    gear.fibre.0 += old.fibre.0;
    gear.cord.0 += old.cord.0;
    gear.birch.0 += old.birch.0;
    let (two_trays, two_straps) = (
        gear.tray.is_some() && old.tray.is_some(),
        gear.strap.is_some() && old.strap.is_some(),
    );
    // They keep the newer.
    gear.tray = gear.tray.max(old.tray);
    gear.strap = gear.strap.max(old.strap);
    if two_trays {
        lose_ties(state, Structure::Tray);
    }
    if two_straps {
        lose_ties(state, Structure::Strap);
    }
}

/// What `giver` can spare of what `asker` lacks for the job they are at.
fn spare_for(config: &ValleyConfig, giver: &Forager, asker: &Forager) -> (i32, Cm, Cm) {
    let Some(job) = asker.job else {
        return (0, Cm(0), Cm(0));
    };
    let lacks = asker.gear.lacks(job.needs(config));
    let mut own = giver.job.map_or(Needs::default(), |job| job.needs(config));
    // Whoever has the stave of a bow to make keeps the string for it.
    let arms = &giver.weapons;
    if arms.staves > 0 && arms.bows == 0 && giver.job != Some(Job::Bow) {
        own.cord.0 += config.bow_cord_cm.0;
    }
    // A house on posts takes logs, so whoever has no axe keeps the cord to bind one.
    let posts = matches!(giver.job, Some(Job::Better { tier, .. }) if tier == Tier::PostHouse);
    if posts && giver.axe.is_none() && giver.spare_axe.is_none() && giver.making.is_none() {
        own.cord.0 += config.axe_cord_cm.0;
    }
    // Nobody gives away the flake they cut with.
    let edge =
        lacks.edge && asker.gear.core == 0 && within_reach(asker) == 0 && giver.gear.flakes > 1;
    let cord = (giver.gear.cord.0 - own.cord.0).clamp(0, lacks.cord.0);
    let mut helped = asker.gear.clone();
    helped.cord.0 += cord;
    let still = helped.lacks(job.needs(config));
    let short = if still.cord.0 > still.twistable.0 || still.sheet.0 > 0 {
        still.strips.0
    } else {
        0
    };
    let kept = own.sheet.0 + own.ties.0 + PLIES * own.cord.0;
    let strips = (giver.gear.strips_cm().0 - kept).clamp(0, short);
    (i32::from(edge), Cm(strips), Cm(cord))
}

/// `id` asks those of `near` for what they lack for the job they are at: a flake, strips or cord.
/// People give to those they owe or trust, and to others for ready food worth as much work.
pub(crate) fn ask_for_gear(
    state: &mut ValleyState,
    id: usize,
    near: &[usize],
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    for &giver in near {
        if giver == id || state.foragers[id].job.is_none() {
            continue;
        }
        let config = &state.config;
        let (from, to) = (&state.foragers[giver], &state.foragers[id]);
        let (flakes, strips, cord) = spare_for(config, from, to);
        if flakes == 0 && strips.0 == 0 && cord.0 == 0 {
            continue;
        }
        let bark = strips.0 + PLIES * cord.0;
        let work = i64::from(flakes) * config.flake_minutes.0
            + i64::from(bark / config.strip_cm_per_minute.0)
            + i64::from(cord.0) * 60 / i64::from(cord_per_hour(config, from));
        let work = work.max(1);
        let kin = closeness(&state.foragers, from, to);
        let tie = tie_of(&from.ties, id);
        let kcal = if goodwill_covers(config, from.nature.give_goodwill_per_mille, tie, kin) {
            0
        } else {
            let price = (work * i64::from(from.skills.forage_rate) / 60).max(1);
            if to.hungry || ready_kcal(&to.carried) < price {
                continue;
            }
            price
        };
        let cap = config.ties_remembered as usize;
        if kcal > 0 {
            let paid = take_oldest(&state.foragers[id].carried, kcal);
            state.foragers[id].carried = paid.rest;
            let carried = add_lots(&state.foragers[giver].carried, &paid.taken);
            state.foragers[giver].carried = carried;
        } else {
            for (one, other, credit) in [(giver, id, work), (id, giver, -work)] {
                let ties = &mut state.foragers[one].ties;
                let held = tie_of(ties, other);
                let credit = held.credit + credit;
                put_tie(ties, cap, other, Tie { credit, ..held });
            }
        }
        let gear = &mut state.foragers[giver].gear;
        gear.flakes -= flakes;
        gear.cord.0 -= cord.0;
        let mut moved = Vec::new();
        let mut left = strips.0;
        for lot in &mut gear.strips {
            let some = lot.length.0.min(left);
            lot.length.0 -= some;
            left -= some;
            moved.push((Cm(some), lot.peeled));
        }
        gear.strips.retain(|lot| lot.length.0 > 0);
        let gear = &mut state.foragers[id].gear;
        gear.flakes += flakes;
        gear.cord.0 += cord.0;
        for (length, peeled) in moved {
            gear.put_strips(length, peeled);
        }
        events.push(ValleyEvent::Gear(GearEvent {
            minute,
            giver_id: giver,
            receiver_id: id,
            flakes,
            strips,
            cord,
            kcal,
        }));
    }
}

/// Bark and cord in everything people have tied together and still use, in cm.
pub fn tied_cm(state: &ValleyState) -> i64 {
    let tied = |what: Structure| i64::from(Job::Build(what).needs(&state.config).tied().0);
    let people: i64 = state
        .foragers
        .iter()
        .map(|p| {
            i64::from(p.larder.racks) * tied(Structure::Rack)
                + p.larder.tier.parts().map(tied).sum::<i64>()
                + i64::from(p.gear.tray.is_some()) * tied(Structure::Tray)
                + i64::from(p.gear.strap.is_some()) * tied(Structure::Strap)
                + p.building.map_or(0, |b| tied(b.what))
        })
        .sum();
    let huts: i64 = state.huts.iter().map(|h| i64::from(h.ties.0)).sum();
    people + huts + crate::nets::tied_in_sets(state) + crate::vessels::tied_in_buckets(state)
}

/// What does not add up in all that was ever cut, twisted and tied, as text for the invariants.
pub fn gear_faults(state: &ValleyState) -> Vec<String> {
    let t = &state.totals.cord;
    let config = &state.config;
    let sum = |of: &dyn Fn(&Gear) -> i32| -> i64 {
        state.foragers.iter().map(|p| i64::from(of(&p.gear))).sum()
    };
    let on_trees: i64 = state
        .stocks
        .trees
        .values()
        .map(|t| i64::from(t.bark_taken))
        .sum();
    let nettles: i64 = state
        .stocks
        .nettles_cut
        .values()
        .map(|&n| i64::from(n))
        .sum();
    let sheets: i64 = state
        .foragers
        .iter()
        .map(|p| i64::from(p.bark.0))
        .chain(state.huts.iter().map(|h| i64::from(h.bark.0)))
        .sum();
    let checks = [
        (
            "flakes",
            t.stones_flaked * i64::from(config.flakes_per_stone),
            sum(&|g| g.flakes + g.core) + t.flakes_blunt + t.flakes_lost,
        ),
        ("bark on trees", t.bark_cut, t.bark_regrown + on_trees),
        (
            "strips",
            t.bark_cut,
            sum(&|g| g.strips_cm().0 + g.birch.0)
                + sheets
                + t.strips_twisted
                + t.strips_tied
                + t.strips_lost,
        ),
        ("nettles", t.nettles_cut, t.nettles_regrown + nettles),
        (
            "nettle fibre",
            t.nettles_cut * i64::from(config.nettle_cord_cm.0),
            sum(&|g| g.fibre.0) + t.fibre_twisted + t.fibre_lost,
        ),
        (
            "cord twisted",
            t.cord_made * i64::from(PLIES),
            t.strips_twisted + t.fibre_twisted * i64::from(PLIES),
        ),
        (
            "cord",
            t.cord_made,
            sum(&|g| g.cord.0) + t.cord_tied + t.cord_lost,
        ),
        (
            "ties in what people made",
            t.strips_tied + t.cord_tied,
            tied_cm(state) + t.ties_gone,
        ),
    ];
    let mut faults: Vec<String> = checks
        .into_iter()
        .filter(|(_, had, have)| had != have)
        .map(|(what, had, have)| format!("{what}: {had} came in, {have} accounted for"))
        .collect();
    for p in &state.foragers {
        let g = &p.gear;
        let held = [g.flakes, g.core, g.fibre.0, g.cord.0, g.birch.0];
        if held.iter().any(|&n| n < 0) || g.cut_minutes < 0 {
            faults.push(format!("person {} holds less than nothing: {g:?}", p.id));
        }
    }
    faults
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gear(strips: i32, cord: i32) -> Gear {
        let mut gear = Gear {
            flakes: 1,
            cord: Cm(cord),
            ..Gear::default()
        };
        gear.put_strips(Cm(strips), Minute(0));
        gear
    }

    #[test]
    fn a_flake_goes_blunt_and_the_next_takes_over() {
        let c = ValleyConfig::default();
        let mut held = Gear {
            flakes: 2,
            ..Gear::default()
        };
        assert_eq!(held.edge_minutes(&c), 120);
        assert_eq!(held.cut_with(&c, 59), 0);
        assert_eq!(held.cut_with(&c, 2), 1);
        assert_eq!((held.flakes, held.edge_minutes(&c)), (1, 59));
        assert_eq!(held.cut_with(&c, 500), 1);
        assert_eq!((held.flakes, held.edge_minutes(&c)), (0, 0));
    }

    #[test]
    fn strips_tie_before_cord_and_too_little_ties_nothing() {
        let c = ValleyConfig::default();
        let rack = Job::Build(Structure::Rack).needs(&c);
        let mut held = gear(1_000, 100);
        assert_eq!(held.tie_with(rack), None);
        assert_eq!(held, gear(1_000, 100));
        held.cord = Cm(300);
        assert_eq!(held.tie_with(rack), Some((Cm(1_000), Cm(200))));
        assert_eq!((held.strips_cm(), held.cord), (Cm(0), Cm(100)));
    }

    #[test]
    fn a_tray_takes_a_sheet_that_cord_cannot_stand_in_for() {
        let c = ValleyConfig::default();
        let tray = Job::Build(Structure::Tray).needs(&c);
        let lacks = gear(0, 5_000).lacks(tray);
        assert_eq!((lacks.sheet, lacks.cord), (Cm(400), Cm(0)));
        // A sheet, and twice the length of the cord to twist.
        assert_eq!(gear(0, 0).lacks(tray).strips, Cm(600));
        let ready_to_twist = gear(600, 0).lacks(tray);
        assert_eq!(ready_to_twist.twistable, Cm(100));
        assert_eq!(ready_to_twist.cord, Cm(100));
    }

    #[test]
    fn bark_peels_from_spring_to_summer_and_nettles_do_the_rest_of_the_year() {
        let c = ValleyConfig::default();
        for day in 0..i64::from(c.days_per_year) {
            let at = Minute::from_days(crate::calendar::run_day_of(&c, 1, day));
            assert!(bark_peels(&c, at) || nettles_stand(&c, at), "day {day}");
        }
        let midwinter = i64::from(c.days_per_year) * 3 / 4;
        let at = Minute::from_days(crate::calendar::run_day_of(&c, 1, midwinter));
        assert!(!bark_peels(&c, at) && nettles_stand(&c, at));
    }

    #[test]
    fn a_tree_seen_peeled_counts_as_peeled_until_its_wound_has_closed() {
        let c = ValleyConfig::default();
        let day = |year: i64, day: i64| {
            Minute((year * i64::from(c.days_per_year) + day) * MINUTES_PER_DAY)
        };
        let years = i64::from(c.bark_regrowth_years);
        let since = |now| fibre_grown_since(&c, PlaceKind::WoodStand, now);
        assert!(day(0, 20) > since(day(1, 10)));
        assert!(day(0, 20) > since(day(years, 19)));
        assert!(day(0, 20) <= since(day(years, 20)));
        // Nettles come up anew every spring.
        let nettles = fibre_grown_since(&c, PlaceKind::BerryThicket, day(1, 40));
        assert!(day(0, 40) < nettles);
    }

    #[test]
    fn a_rack_takes_a_morning_at_most_while_bark_peels() {
        let c = ValleyConfig::default();
        let spring = i64::from(c.days_per_year) / 4;
        let at = Minute::from_days(crate::calendar::run_day_of(&c, 1, spring));
        let ties = |at| gear_minutes(&c, &Gear::default(), Job::Build(Structure::Rack), at);
        assert!(
            ties(at) + c.rack_build_minutes.0 < 4 * 60,
            "{} minutes",
            ties(at)
        );
        // Out of season they cut and twist nettles all day for the same rack.
        let midwinter = i64::from(c.days_per_year) * 3 / 4;
        let at = Minute::from_days(crate::calendar::run_day_of(&c, 1, midwinter));
        assert!(ties(at) > 8 * 60, "{} minutes", ties(at));
    }

    /// Two people in an empty valley; the second has a flake, 5 m of strips and 3 m of cord to spare.
    fn two_people() -> ValleyState {
        let mut c = ValleyConfig::flat_land().skilled();
        c.founders = 2;
        let mut s = crate::engine::create_valley(c).expect("create valley");
        s.foragers[1].gear = gear(500, 300);
        s.foragers[1].gear.flakes = 2;
        s
    }

    fn knows_well(s: &mut ValleyState, one: usize, other: usize) {
        let tie = Tie {
            familiarity: 200_000,
            ..crate::ties::NO_TIE
        };
        s.foragers[one].ties.insert(other, tie);
    }

    #[test]
    fn whoever_needs_an_axe_for_a_house_on_posts_keeps_the_cord_for_it() {
        let given = |has_axe: bool| {
            let mut s = two_people();
            knows_well(&mut s, 1, 0);
            let cord = s.config.axe_cord_cm;
            s.foragers[1].gear = gear(0, cord.0);
            s.foragers[1].axe = has_axe.then_some(crate::axes::Axe {
                id: 0,
                technique: 0,
                quality: 100,
                logs_left: 9,
                maker_id: 1,
                made_minute: Minute(0),
            });
            s.foragers[1].job = Some(Job::Better {
                tier: Tier::PostHouse,
                sleeps: 2,
            });
            s.foragers[0].job = Some(Job::Axe);
            ask_for_gear(&mut s, 0, &[1], Minute(0), &mut Vec::new());
            s.foragers[0].gear.cord
        };
        assert_eq!(given(false), Cm(0));
        assert!(given(true) > Cm(0));
    }

    #[test]
    fn someone_at_a_job_gets_what_it_lacks_from_a_friend_and_owes_them_for_it() {
        let mut s = two_people();
        knows_well(&mut s, 1, 0);
        let mut events = Vec::new();
        // With nothing to make they ask for nothing.
        ask_for_gear(&mut s, 0, &[1], Minute(0), &mut events);
        assert!(events.is_empty());

        s.foragers[0].job = Some(Job::Axe);
        ask_for_gear(&mut s, 0, &[0, 1], Minute(0), &mut events);
        let needs = Job::Axe.needs(&s.config);
        assert!(s.foragers[0].gear.lacks(needs).nothing());
        // Only what they lacked, and the giver keeps a flake to cut with.
        assert_eq!(s.foragers[0].gear.cord, s.config.axe_cord_cm);
        assert_eq!(s.foragers[1].gear.flakes, 1);
        assert_eq!(s.foragers[1].gear.cord, Cm(300) - s.config.axe_cord_cm);
        assert!(matches!(&events[..], [ValleyEvent::Gear(e)] if e.kcal == 0));
        assert!(tie_of(&s.foragers[1].ties, 0).credit > 0);
    }

    #[test]
    fn whoever_has_a_bow_to_make_keeps_the_string_for_it() {
        for staves in [0, 1] {
            let mut s = two_people();
            knows_well(&mut s, 1, 0);
            let string = s.config.bow_cord_cm;
            s.foragers[1].gear = gear(0, string.0 + 100);
            s.foragers[1].weapons.staves = staves;
            s.foragers[0].job = Some(Job::Shelter { from: 0, to: 4 });
            ask_for_gear(&mut s, 0, &[1], Minute(0), &mut Vec::new());
            let left = if staves > 0 { string } else { Cm(0) };
            assert_eq!(s.foragers[1].gear.cord, left);
        }
    }

    #[test]
    fn a_bow_is_strung_even_when_the_last_stroke_blunts_the_last_flake() {
        use crate::weapons::{Craft, make_weapon};
        let mut s = two_people();
        let (flake, bow) = (s.config.flake_cut_minutes.0, Craft::Bow.minutes(&s.config));
        let p = &mut s.foragers[0];
        p.gear = gear(0, s.config.bow_cord_cm.0);
        (p.gear.flakes, p.gear.cut_minutes) = (1, flake - 1);
        p.weapons.staves = 1;
        // Three minutes of scraping cut as much as one of cutting.
        p.weapons.worked[Craft::Bow as usize] = bow - 3;
        assert!(make_weapon(&mut s, 0, Craft::Bow, 3).is_some());
        let p = &s.foragers[0];
        assert_eq!((p.weapons.bows, p.gear.flakes, p.gear.cord), (1, 0, Cm(0)));
    }

    #[test]
    fn someone_deep_in_debt_pays_in_food_and_a_hungry_asker_keeps_theirs() {
        let ask = |hungry: bool| {
            let mut s = two_people();
            s.foragers[0].job = Some(Job::Axe);
            s.foragers[0].hungry = hungry;
            let owed = Tie {
                credit: 10_000,
                ..crate::ties::NO_TIE
            };
            s.foragers[1].ties.insert(0, owed);
            let nuts =
                crate::food::FoodLot::new(FoodKind::Nuts, crate::units::Kcal(4_000), Minute(0));
            s.foragers[0].carried = vec![nuts];
            let mut events = Vec::new();
            ask_for_gear(&mut s, 0, &[1], Minute(0), &mut events);
            (
                s.foragers[0].gear.cord.0,
                ready_kcal(&s.foragers[1].carried),
            )
        };
        assert_eq!(ask(true), (0, 0));
        let (cord, paid) = ask(false);
        assert_eq!(cord, 200);
        assert!(paid > 0);
    }

    #[test]
    fn a_tray_and_a_strap_let_people_carry_more() {
        let mut s = two_people();
        let c = s.config.clone();
        let p = &mut s.foragers[0];
        p.carried.clear();
        assert_eq!(food_load(&c, p), c.hands_food_kg);
        assert!(!hands_full(&c, p));
        let fish = i64::from(c.hands_food_kg.0 * c.fish_kcal_per_kg.0);
        assert_eq!(food_room_kcal(&c, p, FoodKind::Fish), fish);
        p.carried = vec![crate::food::FoodLot::new(
            FoodKind::Fish,
            crate::units::Kcal(fish as i32),
            Minute(0),
        )];
        assert!(hands_full(&c, p));
        assert_eq!(food_room_kcal(&c, p, FoodKind::Nuts), 0);
        p.gear.tray = Some(Minute(0));
        assert_eq!(food_load(&c, p), c.tray_kg);
        assert!(!hands_full(&c, p));

        let armful = stick_load(&c, p);
        assert_eq!(armful, wood_armful(&c, &p.nature));
        p.gear.strap = Some(Minute(0));
        assert_eq!(stick_load(&c, p), p.nature.load_capacity_kg);
        assert!(stick_load(&c, p) > armful);
    }

    #[test]
    fn gear_goes_to_an_heir_and_wears_out() {
        let mut s = two_people();
        s.foragers[1].gear.tray = Some(Minute(0));
        let old = s.foragers[1].gear.clone();
        pass_on_gear(&mut s, 1, Some(0));
        assert_eq!(s.foragers[1].gear, Gear::default());
        assert_eq!(s.foragers[0].gear.cord, old.cord);
        assert_eq!(s.foragers[0].gear.tray, old.tray);

        let days = |d: i32| Minute::from_days(i64::from(d));
        wear_gear(&mut s, days(ValleyConfig::default().strip_days - 1));
        assert_eq!(s.foragers[0].gear.strips_cm(), Cm(500));
        wear_gear(&mut s, days(ValleyConfig::default().strip_days));
        assert_eq!(s.foragers[0].gear.strips_cm(), Cm(0));
        assert!(s.foragers[0].gear.tray.is_some());
        wear_gear(&mut s, days(ValleyConfig::default().tray_days));
        assert!(s.foragers[0].gear.tray.is_none());
        assert_eq!(s.foragers[0].gear.cord, old.cord);
    }
}
