//! Every tree, bush, wood pile and stone the viewer draws, taken from the simulation and nowhere else.
//!
//! [`drawn_plants`] is the only code that knows how the engine stores them. Everything after it works
//! on the plain [`DrawnPlant`] list: [`PlantScene`] sorts the list into square chunks, picks what to
//! draw for a camera, and turns a change of state into a write of one instance.

use std::collections::BTreeMap;
use std::ops::Range;

use glam::{Vec2, Vec3, Vec4};
use valley_core::bracken::bracken_of_a_clump;
use valley_core::config::ValleyConfig;
use valley_core::engine::ValleyState;
use valley_core::mesh::mesh_height;
use valley_core::places::{KINDS, TreeKind, TreeState, laden_bush, whole_tree};
use valley_core::view::PlaceKind;

use crate::camera::Camera;
use crate::flora::{self, FELLED_LOGS};
use crate::geometry::ModelMeshData;
use crate::ground::Ground;
use crate::season::visual_hash01;
use crate::wild;

/// Floats per instance: foot and yaw, then width, height, state and look plus tint, then the ground
/// round it as in [`ground_words`].
pub const PLANT_FLOATS: usize = 17;
/// The [`shape_of`] the plant among them, which its state is part of.
pub const SHAPE: Range<usize> = 4..8;
/// Unchanged plants between two changed ones that are quicker to send along than to leave out.
const WRITE_GAP: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantKind {
    Tree,
    Hazel,
    Berry,
    WoodPile,
    Stone,
    Burdock,
    Reedmace,
    /// The ground under an oak, where its acorns lie.
    Acorns,
    Mushrooms,
    /// The ferns of a square of 5 m.
    Bracken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantState {
    /// Food, wood, bracken or stone left, in percent. Anything above nothing is at least 1.
    Stock(u8),
    /// A tree that has not been felled.
    Standing,
    /// One with this percentage of the leaves within reach picked.
    Picked(u8),
    /// A felled tree and the logs of it still lying there.
    Felled { logs_left: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawnPlant {
    /// Foot of the plant in world metres.
    pub pos: Vec3,
    pub kind: PlantKind,
    /// The sort of tree it is, or that a pile lies under.
    pub tree: TreeKind,
    /// Size against an average one of its kind.
    pub size: f32,
    pub state: PlantState,
}

/// The simulation's plants and stones in the engine's own order, so that a plant has the same index
/// here and there. The fallen wood under each tree follows as piles, in the order of the trees.
pub fn drawn_plants(state: &ValleyState, half_cm: f32) -> impl Iterator<Item = DrawnPlant> {
    let places = &state.layout.places;
    let mesh = &state.nav.mesh;
    let seed = state.config.seed;
    let at = move |plant: usize, kind: PlantKind| {
        let (x, y) = (places.plant_x[plant], places.plant_y[plant]);
        DrawnPlant {
            pos: Camera::cm_to_world(x, mesh_height(mesh, x, y), y, half_cm),
            kind,
            tree: match kind {
                PlantKind::Tree | PlantKind::WoodPile => places.tree_kind(plant),
                _ => TreeKind::Broadleaf,
            },
            size: 0.82 + 0.36 * visual_hash01((plant as u32).wrapping_mul(16_645) ^ seed),
            state: PlantState::Standing,
        }
    };
    let plants = (0..places.count).flat_map(move |id| {
        let kind = match places.kind[id] {
            PlaceKind::BerryThicket => PlantKind::Berry,
            PlaceKind::HazelThicket => PlantKind::Hazel,
            PlaceKind::WoodStand => PlantKind::Tree,
            PlaceKind::StoneOutcrop => PlantKind::Stone,
            PlaceKind::Burdock => PlantKind::Burdock,
            PlaceKind::Reedmace => PlantKind::Reedmace,
            PlaceKind::Oak => PlantKind::Acorns,
            PlaceKind::Mushrooms => PlantKind::Mushrooms,
            PlaceKind::Bracken => PlantKind::Bracken,
        };
        places.plants(id).map(move |plant| at(plant, kind))
    });
    let piles = trees(state).map(move |tree| at(tree, PlantKind::WoodPile));
    plants
        .chain(piles)
        .zip(plant_states(state))
        .map(|(plant, state)| DrawnPlant { state, ..plant })
}

/// Every tree of the valley.
fn trees(state: &ValleyState) -> impl Iterator<Item = usize> {
    let places = &state.layout.places;
    (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::WoodStand)
        .flat_map(|id| places.plants(id))
}

/// The state of every tree. The engine lists only the used ones, in order, so this walks that list
/// once rather than looking up a million trees.
fn tree_states(state: &ValleyState) -> impl Iterator<Item = TreeState> {
    let whole = whole_tree(&state.config);
    let mut used = state.stocks.trees.iter().peekable();
    trees(state).map(move |tree| {
        used.next_if(|(at, _)| **at as usize == tree)
            .map_or(whole, |(_, t)| *t)
    })
}

/// The most food that is ever on one plant of `kind` at once, in kcal: what looks full.
pub fn most_on(config: &ValleyConfig, kind: PlaceKind) -> i32 {
    (laden_bush(config, kind) / 1_000).max(1) as i32
}

/// A plant, pile or stone with `left` of the `full` it can have.
pub fn stock(left: i32, full: i32) -> PlantState {
    let percent = left.max(0) as u64 * 100 / full.max(1) as u64;
    PlantState::Stock(percent.clamp(u64::from(left > 0), 100) as u8)
}

/// A standing tree with `taken` of the `full` leaves within reach picked.
pub fn picked(taken: i32, full: i32) -> PlantState {
    if taken <= 0 {
        return PlantState::Standing;
    }
    PlantState::Picked((i64::from(taken) * 100 / i64::from(full.max(1))).clamp(1, 99) as u8)
}

fn standing_state(config: &ValleyConfig, tree: &TreeState) -> PlantState {
    match tree.felled {
        None => picked(tree.leaves_taken, config.leaf_kg_per_year.0),
        Some(_) => PlantState::Felled {
            logs_left: tree.logs.clamp(0, 255) as u8,
        },
    }
}

fn pile_state(config: &ValleyConfig, tree: &TreeState) -> PlantState {
    stock(tree.wood, config.tree_wood_kg.0)
}

/// What a clump of bracken has left of what an uncut one holds at this time of the year.
fn clump_state(state: &ValleyState, clump: usize) -> PlantState {
    let uncut = bracken_of_a_clump(&state.config, state.minute);
    if uncut.0 <= 0 {
        return PlantState::Stock(100);
    }
    stock(state.stocks.bracken_left(clump, uncut), uncut.0)
}

/// The indices of all plants of one kind, which follow each other.
fn all_of(state: &ValleyState, kind: PlaceKind) -> Range<usize> {
    let places = &state.layout.places;
    let rank = |kind: PlaceKind| KINDS.iter().position(|&k| k == kind);
    let first = places.kind.partition_point(|&k| rank(k) < rank(kind));
    let end = places.kind.partition_point(|&k| rank(k) <= rank(kind));
    if first == end {
        return 0..0;
    }
    places.plants(first).start..places.plants(end - 1).end
}

/// What every entry of [`drawn_plants`] holds now, in the same order.
pub fn plant_states(state: &ValleyState) -> impl Iterator<Item = PlantState> {
    let (stocks, config) = (&state.stocks, &state.config);
    let food = move |kind: PlaceKind| {
        let full = most_on(config, kind);
        all_of(state, kind).map(move |plant| stock(stocks.food[plant], full))
    };
    let standing = tree_states(state).map(move |tree| standing_state(config, &tree));
    let stones = all_of(state, PlaceKind::StoneOutcrop)
        .map(move |s| stock(i32::from(!stocks.taken_stones.contains(&(s as u32))), 1));
    let bracken = all_of(state, PlaceKind::Bracken).map(move |clump| clump_state(state, clump));
    let piles = tree_states(state).map(move |tree| pile_state(config, &tree));
    food(PlaceKind::BerryThicket)
        .chain(food(PlaceKind::HazelThicket))
        .chain(food(PlaceKind::Burdock))
        .chain(food(PlaceKind::Reedmace))
        .chain(food(PlaceKind::Oak))
        .chain(food(PlaceKind::Mushrooms))
        .chain(standing)
        .chain(stones)
        .chain(bracken)
        .chain(piles)
}

/// The plants as the viewer last heard of them.
pub struct PlantsSeen {
    states: Vec<PlantState>,
    /// Food on each bush.
    food: Vec<i32>,
    /// Trees that were used, stones that were taken and bracken that was cut.
    used: Vec<u32>,
    /// By tree: cm of strip that were off it, and in which minute the last of them came off.
    peeled: BTreeMap<usize, Vec<(i32, i64)>>,
}

impl PlantsSeen {
    pub fn new(state: &ValleyState) -> Self {
        Self {
            states: plant_states(state).collect(),
            food: state.stocks.food.clone(),
            used: used_plants(state),
            peeled: BTreeMap::new(),
        }
    }

    /// Remembers when which part of a wound was made. The simulation only knows the last time.
    pub fn peeled(&mut self, state: &ValleyState) -> &BTreeMap<usize, Vec<(i32, i64)>> {
        let trees = &state.stocks.trees;
        let bare = |i: usize| trees.get(&(i as u32)).is_some_and(|t| t.bark_taken > 0);
        self.peeled.retain(|i, _| bare(*i));
        for (&i, tree) in trees.iter().filter(|(_, t)| t.bark_taken > 0) {
            let steps = self.peeled.entry(i as usize).or_default();
            let off = steps.last().map_or(0, |s| s.0);
            if tree.bark_taken != off {
                steps.retain(|s| s.0 < tree.bark_taken);
                steps.push((tree.bark_taken, tree.peeled.unwrap_or(state.minute).0));
            }
        }
        &self.peeled
    }

    /// Lists what has changed since the last call as `(index, new state)`. Only bushes whose food
    /// changed and what was or is used can have: every other tree is whole and every other stone
    /// still there.
    pub fn changes(&mut self, state: &ValleyState) -> Vec<(u32, PlantState)> {
        let (stocks, config) = (&state.stocks, &state.config);
        let mut changes = Vec::new();
        let states = &mut self.states;
        let mut now = |index: usize, state: PlantState| {
            if states[index] != state {
                states[index] = state;
                changes.push((index as u32, state));
            }
        };
        for kind in [
            PlaceKind::BerryThicket,
            PlaceKind::HazelThicket,
            PlaceKind::Burdock,
            PlaceKind::Reedmace,
            PlaceKind::Oak,
            PlaceKind::Mushrooms,
        ] {
            let full = most_on(config, kind);
            let bushes = all_of(state, kind);
            // Most stretches are as they were, and comparing them whole is quick.
            for first in bushes.clone().step_by(256) {
                let part = first..bushes.end.min(first + 256);
                if self.food[part.clone()] != stocks.food[part.clone()] {
                    self.food[part.clone()].copy_from_slice(&stocks.food[part.clone()]);
                    part.for_each(|plant| now(plant, stock(stocks.food[plant], full)));
                }
            }
        }
        let trees = all_of(state, PlaceKind::WoodStand);
        let bracken = all_of(state, PlaceKind::Bracken);
        let plants = state.layout.places.plant_x.len();
        let used = used_plants(state);
        for &plant in self.used.iter().chain(&used) {
            let at = plant as usize;
            if trees.contains(&at) {
                let tree = stocks.tree(config, at);
                now(at, standing_state(config, &tree));
                now(plants + at - trees.start, pile_state(config, &tree));
            } else if bracken.contains(&at) {
                now(at, clump_state(state, at));
            } else {
                now(
                    at,
                    stock(i32::from(!stocks.taken_stones.contains(&plant)), 1),
                );
            }
        }
        self.used = used;
        changes
    }
}

fn used_plants(state: &ValleyState) -> Vec<u32> {
    let stocks = &state.stocks;
    let trees = stocks.trees.keys();
    let others = stocks.taken_stones.iter().chain(stocks.bracken_cut.keys());
    trees.chain(others).copied().collect()
}

/// Side of a culling chunk.
const CHUNK_M: f32 = 125.0;
/// Chunks whose edge is nearer than this show every leaf; those past `MID_M` only a crown.
const NEAR_M: f32 = 110.0;
const MID_M: f32 = 900.0;

/// How a plant looks. The engine has no tree species, so a tree's is only for variety.
const LOOKS: usize = 12;
const TREE_LOOKS: usize = 3;
const HAZEL: usize = 3;
const BERRY: usize = 4;
const WOOD_PILE: usize = 5;
const STONE: usize = 6;
const BURDOCK: usize = 7;
const REEDMACE: usize = 8;
const ACORNS: usize = 9;
const MUSHROOMS: usize = 10;
const BRACKEN: usize = 11;

/// Meshes of each look from near to far, as indices into [`plant_meshes`].
const MODELS: [[usize; 3]; LOOKS] = [
    [0, 3, 6],
    [1, 4, 7],
    [2, 5, 8],
    [9, 10, 10],
    [11, 12, 12],
    [13, 13, 13],
    [14, 14, 14],
    [16, 17, 17],
    [18, 19, 19],
    [20, 20, 20],
    [21, 21, 21],
    [22, 23, 23],
];
const FELLED_MODEL: usize = 15;

/// Distance past which a look is too thin to see: there is fallen wood under every tree, so it must
/// not be drawn where its sticks are far less than a pixel wide.
const REACH_M: [f32; LOOKS] = [
    f32::INFINITY,
    f32::INFINITY,
    f32::INFINITY,
    2_500.0,
    1_200.0,
    250.0,
    120.0,
    400.0,
    1_200.0,
    60.0,
    90.0,
    600.0,
];

/// What a camera can see and what its sun shades.
pub struct PlantView {
    pub eye: Vec3,
    /// Planes of the view volume, pointing inward.
    pub frustum: [Vec4; 5],
    /// Centre and radius of the ground under the shadow map, when the sun casts shadows.
    pub shade: Option<(Vec3, f32)>,
}

/// Instance state of a tree that has not been felled. Below it: logs or stock left, 0 to 1.
pub const STANDING: f32 = 2.0;

/// One mesh per [`PlantDraw::mesh`].
pub fn plant_meshes() -> Vec<ModelMeshData> {
    vec![
        flora::pine_near(),
        flora::birch_near(),
        flora::broadleaf_near(),
        flora::pine_far(),
        flora::birch_far(),
        flora::broadleaf_far(),
        flora::pine_distant(),
        flora::birch_distant(),
        flora::broadleaf_distant(),
        flora::hazel(),
        flora::hazel_far(),
        flora::berry_bush(),
        flora::bush_far(),
        flora::wood_pile(),
        flora::loose_stone(),
        flora::felled_tree(),
        wild::burdock_clump(),
        wild::burdock_far(),
        wild::reedmace(),
        wild::reedmace_far(),
        wild::acorns_on_the_ground(),
        wild::mushrooms(),
        wild::bracken_clump(),
        wild::bracken_far(),
    ]
}

/// One instanced draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlantDraw {
    pub mesh: usize,
    pub first: u32,
    pub count: u32,
}

struct Chunk {
    center: Vec3,
    radius: f32,
    /// `(first slot, count)` per look.
    ranges: [(u32, u32); LOOKS],
    /// Felled trees per tree look.
    felled: [u32; TREE_LOOKS],
}

/// Where a plant sits in the instance buffer.
struct Seat {
    slot: u32,
    chunk: u32,
    look: u8,
}

pub struct PlantScene {
    plants: Vec<DrawnPlant>,
    seats: Vec<Seat>,
    /// In the order of the instance buffer, so that neighbours can share a draw.
    chunks: Vec<Chunk>,
    /// Which plant sits at each slot of the instance buffer.
    order: Vec<u32>,
    changed: Vec<usize>,
    /// The first tree and the first pile, both in the order of the trees.
    first: [usize; 2],
    /// Plants shown as they are in the middle of a task that the simulation settles at its end.
    midway: BTreeMap<usize, PlantState>,
}

fn look_of(plant: &DrawnPlant) -> usize {
    match plant.kind {
        PlantKind::Tree => match plant.tree {
            TreeKind::Pine => 0,
            TreeKind::Birch => 1,
            TreeKind::Broadleaf => 2,
        },
        PlantKind::Hazel => HAZEL,
        PlantKind::Berry => BERRY,
        PlantKind::WoodPile => WOOD_PILE,
        PlantKind::Stone => STONE,
        PlantKind::Burdock => BURDOCK,
        PlantKind::Reedmace => REEDMACE,
        PlantKind::Acorns => ACORNS,
        PlantKind::Mushrooms => MUSHROOMS,
        PlantKind::Bracken => BRACKEN,
    }
}

/// Mesh metres from the foot of a stone or berry bush to the points that give its slope.
const SIDE_M: f32 = 0.4;

/// Points of each look's mesh that rest on the ground: both ends of every log and stick, and the
/// four sides of what hugs the ground, then every heap of acorns, every
/// mushroom and every stool of bracken. Hazel and standing trees are upright, with their feet sunk.
fn ground_points() -> [Vec<Vec2>; LOOKS] {
    let ends = |wood: &[flora::Lying]| wood.iter().flat_map(|w| w.ends).collect::<Vec<_>>();
    let sides = || [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y].map(|d| d * SIDE_M);
    let spread = |each: &[Vec3]| {
        let each = each.iter().map(|p| Vec2::new(p.x, p.z));
        sides().into_iter().chain(each).collect()
    };
    std::array::from_fn(|look| match look {
        HAZEL | REEDMACE => Vec::new(),
        BERRY | STONE | BURDOCK => sides().to_vec(),
        ACORNS => spread(&(0..wild::ACORNS).map(wild::acorns).collect::<Vec<_>>()),
        MUSHROOMS => spread(&(0..wild::CAPS).map(wild::cap).collect::<Vec<_>>()),
        BRACKEN => spread(&(0..wild::STOOLS).map(wild::stool).collect::<Vec<_>>()),
        WOOD_PILE => ends(&flora::sticks()),
        _ => ends(&flora::logs()),
    })
}

/// Points along a piece of wood where the ground under it is read. An odd number, so that one is the
/// middle.
const ALONG: usize = 17;

/// Heights of the two ends of straight wood lying over uneven ground. It rests on the high points on
/// either side of its middle, as real wood would.
fn rest_on(ground: [f32; ALONG]) -> [f32; 2] {
    let (mut a, mut b) = (0, ALONG - 1);
    loop {
        let steepness = (ground[b] - ground[a]) / (b - a) as f32;
        let line = |i: usize| ground[a] + steepness * (i as f32 - a as f32);
        let highest = (a + 1..b)
            .map(|i| (i, ground[i] - line(i)))
            .fold(
                (a, 0.0001),
                |top, next| if next.1 > top.1 { next } else { top },
            )
            .0;
        if highest == a {
            return [line(0), line(ALONG - 1)];
        }
        if highest <= ALONG / 2 {
            a = highest;
        } else {
            b = highest;
        }
    }
}

/// How far each point of a plant has to rise from its foot to lie on the ground: the largest rise,
/// then a signed byte for each point as a share of it.
fn ground_words(
    [x, y, z, yaw, size]: [f32; 5],
    look: usize,
    points: &[Vec2],
    ground: &mut Ground<'_>,
) -> [f32; 9] {
    let (s, c) = yaw.sin_cos();
    let spot = |p: Vec2| {
        let p = p * size;
        (x + c * p.x + s * p.y, z + c * p.y - s * p.x)
    };
    let mut rises = [0.0_f32; 2 * flora::STICKS];
    for (rise, p) in rises.iter_mut().zip(points) {
        let (px, pz) = spot(*p);
        *rise = ground.height(px, pz) - y;
    }
    if ![BERRY, STONE, BURDOCK, ACORNS, MUSHROOMS, BRACKEN].contains(&look) {
        for (ends, p) in rises
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(points.as_chunks::<2>().0)
        {
            let [a, b] = p.map(spot);
            ground.height(a.0, a.1);
            let one_triangle = [a, b].iter().all(|p| ground.in_last_triangle(p.0, p.1));
            if !one_triangle {
                *ends = rest_on(std::array::from_fn(|i| {
                    let (px, pz) = spot(p[0].lerp(p[1], i as f32 / (ALONG - 1) as f32));
                    ground.height(px, pz) - y
                }));
            }
        }
    }
    if [ACORNS, MUSHROOMS, BRACKEN].contains(&look) {
        // They lie further out than the slope is read: for each, how far off that slope it lies.
        for i in 4..points.len() {
            let p = points[i];
            let side = |v: f32, k: usize| rises[k + usize::from(v <= 0.0)] * v.abs() / SIDE_M;
            rises[i] -= side(p.x, 0) + side(p.y, 2);
        }
    }
    let most = rises.iter().fold(0.0_f32, |m, r| m.max(r.abs()));
    let mut words = [most; 9];
    if most > 0.0 {
        for (word, four) in words[1..].iter_mut().zip(rises.as_chunks::<4>().0) {
            let bytes = [0, 1, 2, 3].map(|i| (four[i] / most * 127.0).round() as i8 as u8);
            *word = f32::from_bits(u32::from_le_bytes(bytes));
        }
    }
    words
}

/// Fills in the ground round every plant. There are tens of millions of points, so all cores help.
fn fit_to_ground(instances: &mut [f32], ground: &Ground<'_>) {
    let points = &ground_points();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let share = instances.len() / PLANT_FLOATS / threads + 1;
    std::thread::scope(|scope| {
        for part in instances.chunks_mut(share * PLANT_FLOATS) {
            let mut ground = ground.clone();
            scope.spawn(move || {
                for floats in part.as_chunks_mut::<PLANT_FLOATS>().0 {
                    let [x, y, z, yaw, size, ..] = *floats;
                    let look = floats[7] as usize;
                    let place = [x, y, z, yaw, size];
                    let words = ground_words(place, look, &points[look], &mut ground);
                    floats[8..].copy_from_slice(&words);
                }
            });
        }
    });
}

fn state_value(state: PlantState) -> f32 {
    match state {
        PlantState::Stock(percent) => f32::from(percent) * 0.01,
        PlantState::Standing => STANDING,
        PlantState::Picked(percent) => STANDING + f32::from(percent) * 0.01,
        PlantState::Felled { logs_left } => (f32::from(logs_left) / FELLED_LOGS as f32).min(1.0),
    }
}

/// A number from 0 to 1 that is always the same for one plant and `k`.
fn roll_of(plant: &DrawnPlant, k: u32) -> f32 {
    let cell = (plant.pos.x * 100.0) as i32 as u32 ^ ((plant.pos.z * 100.0) as i32 as u32) << 12;
    visual_hash01(cell ^ k.wrapping_mul(0x9e37_79b1))
}

/// The way the plant is turned about its foot.
pub fn yaw_of(plant: &DrawnPlant) -> f32 {
    roll_of(plant, 1) * std::f32::consts::TAU
}

/// Where a point of the plant's mesh, on the plan, is in the world.
pub fn on_plan(plant: &DrawnPlant, p: Vec2) -> Vec2 {
    let foot = Vec2::new(plant.pos.x, plant.pos.z);
    foot + Vec2::from_angle(-yaw_of(plant)).rotate(p) * plant.size
}

/// Points of the plan along the logs still lying by a felled tree.
pub fn log_points(plant: &DrawnPlant) -> Vec<Vec2> {
    let PlantState::Felled { logs_left } = plant.state else {
        return Vec::new();
    };
    let along = Vec2::from_angle(-yaw_of(plant)) * plant.size;
    let foot = Vec2::new(plant.pos.x, plant.pos.z);
    flora::logs()
        .iter()
        .take(usize::from(logs_left))
        .flat_map(|log| (0..5).map(move |k| log.ends[0].lerp(log.ends[1], k as f32 / 4.0)))
        .map(|p| foot + along * p.x)
        .collect()
}

fn instance(plant: &DrawnPlant, look: usize) -> [f32; 8] {
    let [x, y, z] = plant.pos.to_array();
    let [width, height, state, look] = shape_of(plant, look);
    [x, y, z, yaw_of(plant), width, height, state, look]
}

/// How much taller than its mesh the plant is.
pub fn tall_of(plant: &DrawnPlant) -> f32 {
    plant.size * (0.88 + 0.24 * roll_of(plant, 2))
}

fn shape_of(plant: &DrawnPlant, look: usize) -> [f32; 4] {
    let roll = |k: u32| roll_of(plant, k);
    [
        plant.size,
        tall_of(plant),
        state_value(plant.state),
        look as f32 + 0.9 * roll(3),
    ]
}

pub fn is_felled(state: PlantState) -> bool {
    matches!(state, PlantState::Felled { .. })
}

impl PlantScene {
    /// The standing trees within `reach` of `at` on the plan.
    pub fn trees_near(&self, at: Vec3, reach: f32) -> impl Iterator<Item = &DrawnPlant> {
        let away = move |p: Vec3| Vec2::new(p.x - at.x, p.z - at.z).length();
        self.chunks
            .iter()
            .filter(move |c| away(c.center) < c.radius + reach)
            .flat_map(|c| &c.ranges[..TREE_LOOKS])
            .flat_map(|&(first, count)| &self.order[first as usize..(first + count) as usize])
            .map(|&i| &self.plants[i as usize])
            .filter(move |p| !is_felled(p.state) && away(p.pos) < reach)
    }

    /// The scene and its instance buffer. Without a `ground` everything is taken to be level.
    pub fn new(plants: Vec<DrawnPlant>, ground: Option<&Ground<'_>>) -> (Self, Vec<f32>) {
        let cell = |p: &DrawnPlant| {
            let c = (Vec2::new(p.pos.x, p.pos.z) / CHUNK_M).floor();
            (c.y as i32, c.x as i32)
        };
        let mut bounds: BTreeMap<(i32, i32), (Vec3, Vec3)> = BTreeMap::new();
        for p in &plants {
            let b = bounds.entry(cell(p)).or_insert((p.pos, p.pos));
            *b = (b.0.min(p.pos), b.1.max(p.pos));
        }
        let mut chunks: Vec<Chunk> = bounds
            .values()
            .map(|&(lo, hi)| {
                // Room for the tallest tree and the widest crown.
                let (lo, hi) = (lo - Vec3::splat(5.0), hi + Vec3::new(5.0, 17.0, 5.0));
                Chunk {
                    center: (lo + hi) * 0.5,
                    radius: lo.distance(hi) * 0.5,
                    ranges: [(0, 0); LOOKS],
                    felled: [0; TREE_LOOKS],
                }
            })
            .collect();
        let index: BTreeMap<(i32, i32), u32> = bounds.into_keys().zip(0..).collect();

        let mut seats: Vec<Seat> = plants
            .iter()
            .map(|p| Seat {
                slot: 0,
                chunk: index[&cell(p)],
                look: look_of(p) as u8,
            })
            .collect();
        let mut order: Vec<u32> = (0..plants.len() as u32).collect();
        order.sort_by_key(|&i| (seats[i as usize].look, seats[i as usize].chunk));
        let mut instances = Vec::with_capacity(plants.len() * PLANT_FLOATS);
        for (slot, &i) in order.iter().enumerate() {
            let (plant, seat) = (&plants[i as usize], &mut seats[i as usize]);
            seat.slot = slot as u32;
            let look = seat.look as usize;
            let chunk = &mut chunks[seat.chunk as usize];
            if chunk.ranges[look].1 == 0 {
                chunk.ranges[look].0 = slot as u32;
            }
            chunk.ranges[look].1 += 1;
            if is_felled(plant.state) {
                chunk.felled[look] += 1;
            }
            instances.extend_from_slice(&instance(plant, look));
            instances.extend_from_slice(&[0.0; PLANT_FLOATS - 8]);
        }
        if let Some(ground) = ground {
            fit_to_ground(&mut instances, ground);
        }
        let first = [PlantKind::Tree, PlantKind::WoodPile]
            .map(|kind| plants.iter().position(|p| p.kind == kind).unwrap_or(0));
        let scene = Self {
            plants,
            seats,
            chunks,
            order,
            changed: Vec::new(),
            first,
            midway: BTreeMap::new(),
        };
        (scene, instances)
    }

    pub fn get(&self, index: usize) -> Option<&DrawnPlant> {
        self.plants.get(index)
    }

    /// The fallen wood under a tree.
    pub fn pile_of(&self, tree: usize) -> usize {
        self.first[1] + tree - self.first[0]
    }

    /// Shows these plants as given until the next call, whatever the simulation last said of them.
    pub fn show_midway(&mut self, now: &BTreeMap<usize, PlantState>) {
        if self.midway == *now {
            return;
        }
        let was = std::mem::replace(&mut self.midway, now.clone());
        let differs = |i: &&usize| was.get(i) != now.get(i);
        self.changed.extend(was.keys().filter(differs));
        self.changed.extend(now.keys().filter(differs));
    }

    /// Every plant within `reach` metres of a point.
    pub fn near(&self, at: Vec2, reach: f32) -> impl Iterator<Item = &DrawnPlant> {
        self.near_index(at, reach).map(|i| &self.plants[i])
    }

    /// The same by index.
    pub fn near_index(&self, at: Vec2, reach: f32) -> impl Iterator<Item = usize> {
        let flat = |p: Vec3| Vec2::new(p.x, p.z);
        self.chunks
            .iter()
            .filter(move |c| flat(c.center).distance(at) < c.radius + reach)
            .flat_map(|c| c.ranges)
            .flat_map(|(first, count)| first as usize..(first + count) as usize)
            .map(|slot| self.order[slot] as usize)
            .filter(move |&i| flat(self.plants[i].pos).distance_squared(at) < reach * reach)
    }

    pub fn set_state(&mut self, index: usize, state: PlantState) {
        let plant = &mut self.plants[index];
        let seat = &self.seats[index];
        if plant.kind == PlantKind::Tree {
            let felled = &mut self.chunks[seat.chunk as usize].felled[seat.look as usize];
            *felled = *felled + u32::from(is_felled(state)) - u32::from(is_felled(plant.state));
        }
        plant.state = state;
        self.changed.push(index);
    }

    /// The shapes of the instances changed since the last call, as runs that start at a slot.
    pub fn take_writes(&mut self) -> Vec<(u32, Vec<[f32; 4]>)> {
        let mut slots: Vec<u32> = self.changed.iter().map(|&i| self.seats[i].slot).collect();
        self.changed.clear();
        slots.sort_unstable();
        slots
            .chunk_by(|a, b| b - a <= WRITE_GAP)
            .map(|run| {
                let shapes = (run[0]..=run[run.len() - 1]).map(|slot| {
                    let i = self.order[slot as usize] as usize;
                    let plant = &self.plants[i];
                    let state = self.midway.get(&i).copied().unwrap_or(plant.state);
                    let shown = DrawnPlant { state, ..*plant };
                    shape_of(&shown, self.seats[i].look as usize)
                });
                (run[0], shapes.collect())
            })
            .collect()
    }

    /// Draws for the picture and for the shadow map.
    pub fn draws(&self, view: &PlantView) -> (Vec<PlantDraw>, Vec<PlantDraw>) {
        // Per chunk: level of detail, whether it is seen and whether it shades.
        let picked: Vec<(&Chunk, f32, usize, bool, bool)> = self
            .chunks
            .iter()
            .filter_map(|c| {
                let inside = |p: &Vec4| p.truncate().dot(c.center) + p.w > -c.radius;
                let seen = view.frustum.iter().all(inside);
                let shades = view
                    .shade
                    .is_some_and(|(at, r)| c.center.distance(at) < r * 1.3 + c.radius);
                let edge = c.center.distance(view.eye) - c.radius;
                let lod = usize::from(edge > NEAR_M) + usize::from(edge > MID_M);
                (seen || shades).then_some((c, edge, lod, seen, shades))
            })
            .collect();
        // A wide shadow map is too coarse for leaves.
        let shade_lod = match view.shade {
            Some((_, r)) if r > 600.0 => 2,
            Some((_, r)) if r > 220.0 => 1,
            _ => 0,
        };
        let (mut seen_draws, mut shade_draws) = (Vec::new(), Vec::new());
        // Felled trees after standing ones, so that neighbouring chunks still share their draws.
        let passes = (0..LOOKS).map(|look| (look, false));
        for (look, stumps) in passes.chain((0..TREE_LOOKS).map(|look| (look, true))) {
            for &(chunk, edge, lod, seen, shades) in &picked {
                let range = chunk.ranges[look];
                if range.1 == 0 || edge > REACH_M[look] {
                    continue;
                }
                if stumps && (chunk.felled[look] == 0 || lod == 2) {
                    continue;
                }
                let model = |lod: usize| {
                    if stumps {
                        FELLED_MODEL
                    } else {
                        MODELS[look][lod]
                    }
                };
                if seen {
                    push_draw(&mut seen_draws, model(lod), range);
                }
                if shades {
                    push_draw(&mut shade_draws, model(lod.max(shade_lod)), range);
                }
            }
        }
        // Nearest first, so that hidden crowns are rejected early.
        seen_draws.sort_by_key(|d| d.mesh);
        (seen_draws, shade_draws)
    }
}

/// Adds a draw, or lengthens the last one when the instances follow on.
fn push_draw(draws: &mut Vec<PlantDraw>, mesh: usize, (first, count): (u32, u32)) {
    match draws.last_mut() {
        Some(d) if d.mesh == mesh && d.first + d.count == first => d.count += count,
        _ => draws.push(PlantDraw { mesh, first, count }),
    }
}

/// Evenly scattered plants for tests and measurements. Never shown in the app.
#[cfg(test)]
pub fn synthetic_forest(valley_m: f32, per_ha: f32) -> Vec<DrawnPlant> {
    use crate::landscape::hash_cell;
    let cells = (valley_m * (per_ha / 10_000.0).sqrt()).round() as i32;
    let spacing = valley_m / cells as f32;
    (0..cells * cells)
        .map(|i| {
            let (x, y) = (i % cells, i / cells);
            let p = Vec2::new(x as f32 + hash_cell(x, y, 1), y as f32 + hash_cell(x, y, 2))
                * spacing
                - Vec2::splat(valley_m * 0.5);
            let (kind, state) = match i % 20 {
                0 => (PlantKind::Hazel, PlantState::Stock(60)),
                1 => (PlantKind::Berry, PlantState::Stock(60)),
                2 => (PlantKind::WoodPile, PlantState::Stock(60)),
                3 => (PlantKind::Stone, PlantState::Stock(60)),
                4 => (PlantKind::Tree, PlantState::Felled { logs_left: 2 }),
                _ => (PlantKind::Tree, PlantState::Standing),
            };
            DrawnPlant {
                pos: Vec3::new(p.x, 0.0, p.y),
                kind,
                tree: match i % 5 {
                    0 | 1 => TreeKind::Pine,
                    2 => TreeKind::Birch,
                    _ => TreeKind::Broadleaf,
                },
                size: 0.8 + 0.4 * hash_cell(x, y, 3),
                state,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flora::STICKS;
    use crate::settings::RunSettings;
    use crate::snapshot::{HistoryCache, extract_live_snapshot};
    use std::sync::Arc;
    use valley_core::engine::{
        ValleyWorkspace, advance_valley_with_cache, create_valley_with_shore,
    };
    use valley_core::units::Minute;
    use valley_core::view::PlaceKind;

    const HALF_CM: f32 = 50_000.0;

    fn small_valley() -> ValleyState {
        let cfg = RunSettings {
            world_km: 1,
            founders: 4,
            ..RunSettings::default()
        }
        .to_valley_config()
        .expect("valid");
        create_valley_with_shore(cfg, false).expect("valley")
    }

    /// Sees everything and shades nothing.
    fn everything(eye: Vec3) -> PlantView {
        PlantView {
            eye,
            frustum: [Vec4::W; 5],
            shade: None,
        }
    }

    fn slots(draws: &[PlantDraw]) -> Vec<u32> {
        let mut out: Vec<u32> = draws
            .iter()
            .flat_map(|d| d.first..d.first + d.count)
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn every_plant_of_the_simulation_is_drawn_where_it_stands() {
        let state = small_valley();
        let places = &state.layout.places;
        let plants: Vec<DrawnPlant> = drawn_plants(&state, HALF_CM).collect();
        let cm = |v: f32| (v * 100.0).round() as i32 + 50_000;
        let mut piles = plants[places.plant_x.len()..].iter();
        for id in 0..places.count {
            let expected = match places.kind[id] {
                PlaceKind::BerryThicket => PlantKind::Berry,
                PlaceKind::HazelThicket => PlantKind::Hazel,
                PlaceKind::WoodStand => PlantKind::Tree,
                PlaceKind::StoneOutcrop => PlantKind::Stone,
                PlaceKind::Burdock => PlantKind::Burdock,
                PlaceKind::Reedmace => PlantKind::Reedmace,
                PlaceKind::Oak => PlantKind::Acorns,
                PlaceKind::Mushrooms => PlantKind::Mushrooms,
                PlaceKind::Bracken => PlantKind::Bracken,
            };
            for i in places.plants(id) {
                let foot = (places.plant_x[i], places.plant_y[i]);
                assert_eq!(plants[i].kind, expected);
                if expected == PlantKind::Tree {
                    assert_eq!(plants[i].tree, places.tree_kind(i));
                }
                assert_eq!((cm(plants[i].pos.x), cm(plants[i].pos.z)), foot);
                if expected == PlantKind::Tree {
                    let pile = piles.next().expect("wood under each tree");
                    assert_eq!(pile.kind, PlantKind::WoodPile);
                    assert_eq!(pile.pos, plants[i].pos);
                }
            }
        }
        assert!(piles.next().is_none());
    }

    #[test]
    fn cutting_gathering_and_picking_show_on_the_plant_that_was_used() {
        let mut state = small_valley();
        let places = Arc::clone(&state.layout);
        let places = &places.places;
        let of = |kind| {
            let id = places
                .kind
                .iter()
                .position(|k| *k == kind)
                .expect("has one");
            (id, places.plant_point(places.plants(id).end - 1))
        };
        let config = state.config.clone();
        let (thicket, _) = of(PlaceKind::HazelThicket);
        state
            .stocks
            .set_food(places, thicket, places.capacity(&config, thicket));
        let mut seen = PlantsSeen::new(&state);

        let (stand, at_tree) = of(PlaceKind::WoodStand);
        let cut = state
            .stocks
            .cut_log(&config, places, stand, at_tree, state.minute);
        let tree = cut.expect("a tree").tree;
        let (outcrop, at_stone) = of(PlaceKind::StoneOutcrop);
        let stone = state
            .stocks
            .take_stone(places, outcrop, at_stone)
            .last
            .expect("a stone");
        let hung = state.stocks.food_stock[thicket];
        state.stocks.set_food(places, thicket, 0);
        let hazels = places.plants(thicket);
        assert!(hung > 0);

        let changes: BTreeMap<u32, PlantState> = seen.changes(&state).into_iter().collect();
        let logs_left = (config.logs_per_tree - 1) as u8;
        assert_eq!(changes[&(tree as u32)], PlantState::Felled { logs_left });
        assert_eq!(changes[&(stone as u32)], PlantState::Stock(0));
        for hazel in hazels.clone() {
            assert_eq!(changes[&(hazel as u32)], PlantState::Stock(0));
        }
        // The branches of the felled tree lie on the pile under it.
        let pile = places.plant_x.len() + tree - all_of(&state, PlaceKind::WoodStand).start;
        let lies = state.stocks.tree(&config, tree).wood;
        assert!(lies > whole_tree(&config).wood);
        let shown = stock(lies, STICKS as i32);
        assert_eq!(changes[&(pile as u32)], shown);
        assert_eq!(changes.len(), hazels.len() + 3, "nothing else changed");

        // Wood gathered under another tree thins the pile under that tree.
        let first = trees(&state).next().expect("tree");
        let at = places.plant_point(first);
        let wood = state
            .stocks
            .take_wood(&config, places, places.place_of(first), 1, at);
        assert_eq!(wood.last, Some(first));
        let changes = seen.changes(&state);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].0 as usize, places.plant_x.len());
        assert!(seen.changes(&state).is_empty());

        // A few days of the simulation leave the same picture as looking at every plant.
        let mut workspace = ValleyWorkspace::for_valley(&state);
        for _ in 0..12 {
            let later = Minute(state.minute.0 + 6 * 60);
            advance_valley_with_cache(&mut state, later, &mut workspace);
            seen.changes(&state);
            assert!(plant_states(&state).eq(seen.states.iter().copied()));
        }
    }

    #[test]
    fn bracken_shows_what_the_simulation_has_left_of_it() {
        let mut state = small_valley();
        let clumps = all_of(&state, PlaceKind::Bracken);
        assert!(clumps.len() > 100, "{} clumps", clumps.len());
        let mut seen = PlantsSeen::new(&state);
        let uncut = bracken_of_a_clump(&state.config, state.minute).0;
        for (clump, cut) in [(clumps.start, uncut), (clumps.end - 1, uncut / 2)] {
            state.stocks.bracken_cut.insert(clump as u32, cut);
        }
        let changes = seen.changes(&state);
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert_eq!(changes[0], (clumps.start as u32, PlantState::Stock(0)));
        assert_eq!(changes[1].0 as usize, clumps.end - 1);
        let PlantState::Stock(half) = changes[1].1 else {
            panic!("{changes:?}");
        };
        assert!((45..=60).contains(&half), "{half}%");
        assert!(plant_states(&state).eq(seen.states.iter().copied()));
        // Half as many stools stand in it.
        let stools = flora::fruit_left(half, wild::STOOLS);
        assert!(stools.abs_diff(wild::STOOLS / 2) <= 3, "{stools}");
        // New fronds come up in the whole of both.
        state.stocks.bracken_cut.clear();
        let changes = seen.changes(&state);
        assert!(changes.len() == 2 && changes.iter().all(|c| c.1 == PlantState::Stock(100)));
    }

    #[test]
    fn workers_are_shown_at_a_plant_of_the_place_they_work() {
        let mut state = small_valley();
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut at_work = 0;
        for quarter in 1..=3 * 24 * 4 {
            advance_valley_with_cache(&mut state, Minute(quarter * 15), &mut workspace);
            let snap = extract_live_snapshot(&state, HALF_CM, None, 0.0, history, &mut seen);
            for (id, plant) in snap.persons.iter().filter_map(|p| Some((p.id, p.plant?))) {
                let task = state.foragers[id].task.as_ref().expect("a task");
                assert_eq!(Some(state.layout.places.place_of(plant)), task.place_id);
                at_work += 1;
            }
        }
        assert!(at_work > 0);
    }

    #[test]
    fn a_camera_that_sees_everything_draws_each_standing_tree_once() {
        let mut plants = synthetic_forest(1_000.0, 100.0);
        plants.retain(|p| p.state == PlantState::Standing);
        let count = plants.len();
        let (scene, instances) = PlantScene::new(plants, None);
        assert_eq!(instances.len(), count * PLANT_FLOATS);
        let (seen, shaded) = scene.draws(&everything(Vec3::ZERO));
        assert_eq!(slots(&seen), (0..count as u32).collect::<Vec<_>>());
        assert!(shaded.is_empty());
    }

    #[test]
    fn plants_outside_the_view_are_not_drawn() {
        let (scene, instances) = PlantScene::new(synthetic_forest(1_000.0, 100.0), None);
        let mut view = everything(Vec3::ZERO);
        // Only what has x > 300 m.
        view.frustum[0] = Vec4::new(1.0, 0.0, 0.0, -300.0);
        let drawn = slots(&scene.draws(&view).0);
        let x = |slot: usize| instances[slot * PLANT_FLOATS];
        assert!(!drawn.is_empty());
        assert!(drawn.iter().all(|&s| x(s as usize) > 300.0 - 250.0));
        let standing = |s: usize| instances[s * PLANT_FLOATS..][SHAPE][2] == STANDING;
        for slot in (0..instances.len() / PLANT_FLOATS).filter(|&s| x(s) > 300.0 && standing(s)) {
            assert!(drawn.binary_search(&(slot as u32)).is_ok());
        }
    }

    #[test]
    fn distant_trees_use_lighter_models_and_few_draws() {
        let (scene, _) = PlantScene::new(synthetic_forest(2_000.0, 100.0), None);
        let meshes = plant_meshes();
        let heaviest = |eye| {
            let draws = scene.draws(&everything(eye)).0;
            assert!(draws.len() < 400, "{} draws", draws.len());
            let weight = |d: &PlantDraw| meshes[d.mesh].vertex_count();
            draws.iter().map(weight).max().expect("draws")
        };
        let near = heaviest(Vec3::ZERO);
        let far = heaviest(Vec3::new(0.0, 4_000.0, 0.0));
        assert!(far <= 36, "{far} vertices for a tree on the horizon");
        assert!(near > far * 20);
    }

    #[test]
    fn a_change_of_state_rewrites_that_plant_alone() {
        let mut plants = synthetic_forest(500.0, 100.0);
        plants.retain(|p| p.state == PlantState::Standing);
        let (mut scene, instances) = PlantScene::new(plants, None);
        let before = scene.draws(&everything(Vec3::ZERO)).0;
        assert!(scene.take_writes().is_empty());

        scene.set_state(700, PlantState::Felled { logs_left: 2 });
        let writes = scene.take_writes();
        assert_eq!(writes.len(), 1);
        let (slot, shapes) = &writes[0];
        let [shape] = shapes[..] else {
            panic!("one plant");
        };
        let old = &instances[*slot as usize * PLANT_FLOATS..][..PLANT_FLOATS];
        let foot = scene.get(700).expect("plant").pos;
        assert_eq!(old[..3], foot.to_array());
        assert_eq!(old[SHAPE][2], STANDING);
        assert!(shape[2] < STANDING);
        assert_eq!((old[4], old[5], old[7]), (shape[0], shape[1], shape[3]));
        assert!(scene.take_writes().is_empty());

        // Its chunk now also draws stumps and logs, until it has grown back.
        let felled = scene.draws(&everything(Vec3::ZERO)).0;
        assert_eq!(felled.iter().filter(|d| d.mesh == FELLED_MODEL).count(), 1);
        scene.set_state(700, PlantState::Standing);
        assert_eq!(scene.draws(&everything(Vec3::ZERO)).0, before);
        assert_eq!(scene.take_writes().len(), 1);
    }

    #[test]
    fn only_chunks_under_the_shadow_map_cast_shadows() {
        let (scene, instances) = PlantScene::new(synthetic_forest(1_000.0, 100.0), None);
        let mut view = everything(Vec3::ZERO);
        view.shade = Some((Vec3::new(400.0, 0.0, 400.0), 50.0));
        let shaded = slots(&scene.draws(&view).1);
        assert!(!shaded.is_empty());
        for slot in shaded {
            let p = &instances[slot as usize * PLANT_FLOATS..][..3];
            assert!(p[0] > 100.0 && p[2] > 100.0);
        }
    }

    /// Where `plant_world` in `valley.wgsl` puts a mesh vertex. `follow` off leaves out the lift, as
    /// before things lay on the ground.
    fn placed(floats: &[f32], v: &[f32], follow: bool) -> Vec3 {
        let [x, y, z, yaw, wide, tall, _, look, ..] = *floats else {
            panic!("an instance");
        };
        let point = |i: usize| {
            let bytes = floats[9 + i / 4].to_bits().to_le_bytes();
            floats[8] * f32::from(bytes[i % 4] as i8) / 127.0
        };
        let (kind, look) = (v[9], look as usize);
        let rise = if kind > 6.5 && look != STONE {
            let pieces = if look == WOOD_PILE {
                STICKS
            } else {
                FELLED_LOGS
            };
            match kind.fract() {
                stump if stump < 0.002 => 0.0,
                nth => {
                    let piece = (nth * pieces as f32) as usize;
                    point(2 * piece + usize::from(kind >= 8.0))
                }
            }
        } else if [BERRY, STONE, ACORNS, MUSHROOMS, BRACKEN].contains(&look) {
            let side = |v: f32, i: usize| point(i + usize::from(v <= 0.0)) * v.abs() / SIDE_M;
            let own = match look {
                ACORNS => point(4 + (kind.fract() / 0.45 * wild::ACORNS as f32) as usize),
                MUSHROOMS => point(4 + (kind.fract() / 0.45 * wild::CAPS as f32) as usize),
                BRACKEN => point(4 + (kind.fract() / 0.45 * wild::STOOLS as f32) as usize),
                _ => 0.0,
            };
            side(v[0], 0) + side(v[2], 2) + own
        } else {
            0.0
        };
        let (s, c) = yaw.sin_cos();
        let (lx, lz) = (v[0] * wide, v[2] * wide);
        let lift = v[1] * tall + if follow { rise } else { 0.0 };
        Vec3::new(x + c * lx + s * lz, y + lift, z + c * lz - s * lx)
    }

    /// Gap between each stick, log and stone and the ground under its lowest part, sorted. Above
    /// nothing it hovers; well below it is buried.
    fn gaps(
        state: &ValleyState,
        half_cm: f32,
        every: usize,
        follow: bool,
    ) -> BTreeMap<&'static str, Vec<f32>> {
        let mut ground = Ground::new(&state.nav.mesh, half_cm);
        let plants = drawn_plants(state, half_cm).collect();
        let (_, instances) = PlantScene::new(plants, Some(&ground));
        let mut out: BTreeMap<_, Vec<f32>> = BTreeMap::new();
        let meshes = [
            ("log", flora::felled_tree()),
            ("stick", flora::wood_pile()),
            ("stone", flora::loose_stone()),
            ("acorns", wild::acorns_on_the_ground()),
            ("mushrooms", wild::mushrooms()),
            ("bracken", wild::bracken_clump()),
        ];
        for floats in instances
            .as_chunks::<PLANT_FLOATS>()
            .0
            .iter()
            .step_by(every)
        {
            let (name, mesh) = match floats[7] as usize {
                HAZEL | BERRY | BURDOCK | REEDMACE => continue,
                WOOD_PILE => &meshes[1],
                STONE => &meshes[2],
                ACORNS => &meshes[3],
                MUSHROOMS => &meshes[4],
                BRACKEN => &meshes[5],
                _ => &meshes[0],
            };
            // The lowest vertex of each end, in the order of the pieces.
            let mut lowest: BTreeMap<(u32, bool), (f32, Vec3)> = BTreeMap::new();
            for v in mesh
                .floats
                .as_chunks::<10>()
                .0
                .iter()
                .filter(|v| v[9] != 7.0)
            {
                let p = placed(floats, v, follow);
                let gap = p.y - ground.height(p.x, p.z);
                let end = ((v[9].fract() * 1_000.0).round() as u32, v[9] >= 8.0);
                let low = lowest.entry(end).or_insert((gap, p));
                if gap < low.0 {
                    *low = (gap, p);
                }
            }
            let ends: Vec<Vec3> = lowest.values().map(|low| low.1).collect();
            // Wood lies between its two ends. Every heap of acorns and every cap lies by itself.
            let apart = matches!(*name, "acorns" | "mushrooms" | "bracken");
            for piece in ends.chunks(if apart { 1 } else { 2 }) {
                let gap = (0..=16)
                    .map(|k| piece[0].lerp(piece[piece.len() - 1], k as f32 / 16.0))
                    .map(|p| p.y - ground.height(p.x, p.z))
                    .fold(f32::INFINITY, f32::min);
                out.entry(*name).or_default().push(gap);
            }
        }
        for gaps in out.values_mut() {
            gaps.sort_by(f32::total_cmp);
        }
        out
    }

    #[test]
    fn sticks_logs_and_stones_touch_the_ground_on_any_slope() {
        let state = small_valley();
        for (name, gaps) in gaps(&state, HALF_CM, 1, true) {
            let thick = match name {
                "log" => 0.19 * 1.4,
                "stick" => 0.045 * 1.4,
                // Loose acorns lie as far as a quarter of a metre from the middle of their heap, and
                // the ground may turn as steep as 45 degrees on the way.
                "acorns" => 0.25,
                _ => 0.10,
            };
            let (deepest, highest) = (gaps[0], gaps[gaps.len() - 1]);
            assert!(
                highest < 0.01,
                "a {name} hovers {highest} m above the ground"
            );
            assert!(deepest > -thick, "a {name} is {deepest} m deep");
            let hardly_any = gaps[gaps.len() / 100];
            assert!(
                hardly_any > -0.10 || name == "log",
                "{name}: {hardly_any} m"
            );
        }
        // The same check finds what was wrong before.
        let before = gaps(&state, HALF_CM, 1, false);
        for name in ["log", "stick"] {
            assert!(before[name].last().is_some_and(|gap| *gap > 0.05));
        }
    }

    #[test]
    fn wood_rests_on_the_high_points_either_side_of_its_middle() {
        let close = |ends: [f32; 2], want: [f32; 2]| {
            assert!(
                ends.iter().zip(want).all(|(e, w)| (e - w).abs() < 0.01),
                "{ends:?} is not {want:?}"
            );
        };
        close(rest_on(std::array::from_fn(|i| i as f32 * 0.1)), [0.0, 1.6]);
        // It bridges a hollow.
        close(
            rest_on(std::array::from_fn(|i| (i as f32 - 8.0).abs())),
            [8.0, 8.0],
        );
        // It tips on a hump until its longer side meets the ground.
        let hump = |at: usize| std::array::from_fn(|i| if i == at { 1.0 } else { 0.0 });
        close(rest_on(hump(4)), [1.333, 0.0]);
        close(rest_on(hump(12)), [0.0, 1.333]);
        // Two humps carry it level.
        let two = std::array::from_fn(|i| if i == 2 || i == 14 { 1.0 } else { 0.0 });
        close(rest_on(two), [1.0, 1.0]);
    }

    /// What stands upright has to reach the ground on its downhill side.
    #[test]
    fn the_feet_of_trees_and_hazels_go_deep_enough_for_the_steepest_ground() {
        // Of any plant but stones in the default 7 km valley, see `how_things_lie`.
        const STEEPEST: f32 = 1.04;
        let meshes = plant_meshes();
        let near_and_far = MODELS[..=HAZEL].iter().flat_map(|m| &m[..2]);
        for &mesh in near_and_far.chain([&FELLED_MODEL]) {
            let feet = meshes[mesh]
                .floats
                .as_chunks::<10>()
                .0
                .iter()
                .filter(|v| v[9] < 7.001);
            let deepest = feet.clone().map(|v| v[1]).fold(0.0, f32::min);
            assert!(deepest < 0.0, "mesh {mesh} has no foot");
            // The least a plant is stretched upward against its width.
            let holds = feet
                .filter(|v| v[1] < deepest + 0.01)
                .map(|v| -v[1] * 0.88 / v[0].hypot(v[2]).max(0.001))
                .fold(f32::INFINITY, f32::min);
            assert!(holds > STEEPEST, "mesh {mesh} shows its foot at {holds}");
        }
    }

    /// Gaps between things and the ground in the default valley, before and now.
    /// `cargo test --release -p valley-app how_things_lie -- --ignored --nocapture`
    #[test]
    #[ignore = "measurement"]
    fn how_things_lie() {
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let state = create_valley_with_shore(cfg, false).expect("valley");
        let mut ground = Ground::new(&state.nav.mesh, half_cm);
        let mut steepest: BTreeMap<String, f32> = BTreeMap::new();
        for p in drawn_plants(&state, half_cm) {
            let [sx, sz] = ground.slope(p.pos.x, p.pos.z, 0.4);
            let most = steepest.entry(format!("{:?}", p.kind)).or_default();
            *most = most.max(sx.hypot(sz));
        }
        println!("steepest ground: {steepest:.2?}");
        for follow in [false, true] {
            for (name, gaps) in gaps(&state, half_cm, 7, follow) {
                let at = |share: f32| gaps[((gaps.len() - 1) as f32 * share) as usize];
                println!(
                    "{} {name}: lowest {:+.2} m, 1 in 100 below {:+.3}, middle {:+.3}, \
                     1 in 100 above {:+.3}, highest {:+.2}",
                    if follow { "now" } else { "before" },
                    at(0.0),
                    at(0.01),
                    at(0.5),
                    at(0.99),
                    at(1.0),
                );
            }
        }
    }
}
