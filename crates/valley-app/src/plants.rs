//! Every tree, bush, wood pile and stone the viewer draws, taken from the simulation and nowhere else.
//!
//! [`drawn_plants`] is the only code that knows how the engine stores them. Everything after it works
//! on the plain [`DrawnPlant`] list: [`PlantScene`] sorts the list into square chunks, picks what to
//! draw for a camera, and turns a change of state into a write of one instance.

use std::collections::BTreeMap;

use glam::{Vec2, Vec3, Vec4};
use valley_core::engine::ValleyState;
use valley_core::places::capacity_of;
use valley_core::view::PlaceKind;

use crate::camera::Camera;
use crate::flora::{self, FELLED_LOGS};
use crate::geometry::ModelMeshData;
use crate::landscape::value_noise;
use crate::season::visual_hash01;

/// Floats per instance: foot and yaw, then width, height, state and look plus tint.
pub const PLANT_FLOATS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantKind {
    Tree,
    Hazel,
    Berry,
    WoodPile,
    Stone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantState {
    /// Food, wood or stone left, in percent. Anything above nothing is at least 1.
    Stock(u8),
    /// A tree that has not been felled.
    Standing,
    /// A felled tree and the logs of it still lying there.
    Felled { logs_left: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawnPlant {
    /// Foot of the plant in world metres.
    pub pos: Vec3,
    pub kind: PlantKind,
    /// Size against an average one of its kind.
    pub size: f32,
    pub state: PlantState,
}

/// The simulation's plants and stones, in an order that never changes during a run.
///
/// The engine still keeps one position for each thicket, stand and outcrop, so each gives one plant,
/// at the index of its place. The wood lying at stands and berry thickets follows as piles. A stand
/// looks felled once it holds no whole tree.
pub fn drawn_plants(state: &ValleyState, half_cm: f32) -> impl Iterator<Item = DrawnPlant> {
    let places = &state.layout.places;
    let config = &state.config;
    let at = move |id: usize, kind: PlantKind, plant: PlantState| DrawnPlant {
        pos: Camera::cm_to_world(places.x[id], state.place_heights[id], places.y[id], half_cm),
        kind,
        size: 0.82 + 0.36 * visual_hash01((id as u32).wrapping_mul(16_645) ^ config.seed),
        state: plant,
    };
    let stock = |left: i32, full: i32| {
        let percent = (left.max(0) as u64 * 100).div_ceil(full.max(1) as u64);
        PlantState::Stock(percent.min(100) as u8)
    };
    let plants = (0..places.count).map(move |id| {
        let full = capacity_of(config, places.kind[id]);
        match places.kind[id] {
            PlaceKind::BerryThicket => at(id, PlantKind::Berry, stock(state.food_stock[id], full)),
            PlaceKind::HazelThicket => at(id, PlantKind::Hazel, stock(state.food_stock[id], full)),
            PlaceKind::StoneOutcrop => at(id, PlantKind::Stone, stock(state.stone_stock[id], full)),
            PlaceKind::WoodStand if state.log_stock[id] >= config.logs_per_tree => {
                at(id, PlantKind::Tree, PlantState::Standing)
            }
            PlaceKind::WoodStand => {
                let logs_left = state.log_stock[id].clamp(0, 255) as u8;
                at(id, PlantKind::Tree, PlantState::Felled { logs_left })
            }
        }
    });
    let piles = (0..places.count).filter_map(move |id| {
        let full = match places.kind[id] {
            PlaceKind::WoodStand => config.stand_wood_kg.0,
            PlaceKind::BerryThicket => config.berry_thicket_wood_kg.0,
            _ => return None,
        };
        Some(at(
            id,
            PlantKind::WoodPile,
            stock(state.wood_stock[id], full),
        ))
    });
    plants.chain(piles)
}

/// Brings `seen` up to date and lists what changed as `(index, new state)`.
pub fn changed_states(
    seen: &mut [PlantState],
    now: impl Iterator<Item = DrawnPlant>,
) -> Vec<(u32, PlantState)> {
    let mut changes = Vec::new();
    for (i, (old, plant)) in seen.iter_mut().zip(now).enumerate() {
        if *old != plant.state {
            *old = plant.state;
            changes.push((i as u32, plant.state));
        }
    }
    changes
}

/// Side of a culling chunk.
const CHUNK_M: f32 = 125.0;
/// Chunks whose edge is nearer than this show every leaf; those past `MID_M` only a crown.
const NEAR_M: f32 = 110.0;
const MID_M: f32 = 900.0;

/// How a plant looks. The engine has no tree species, so a tree's is only for variety.
const LOOKS: usize = 7;
const TREE_LOOKS: usize = 3;
const HAZEL: usize = 3;
const BERRY: usize = 4;
const WOOD_PILE: usize = 5;
const STONE: usize = 6;

/// Meshes of each look from near to far, as indices into [`plant_meshes`].
const MODELS: [[usize; 3]; LOOKS] = [
    [0, 3, 6],
    [1, 4, 7],
    [2, 5, 8],
    [9, 10, 10],
    [11, 12, 12],
    [13, 13, 13],
    [14, 14, 14],
];
const FELLED_MODEL: usize = 15;

/// Distance at which a look is less than about a pixel wide.
const REACH_M: [f32; LOOKS] = [
    f32::INFINITY,
    f32::INFINITY,
    f32::INFINITY,
    2_500.0,
    1_200.0,
    1_200.0,
    1_200.0,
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
        flora::loose_stones(),
        flora::felled_tree(),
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
    changed: Vec<usize>,
}

fn look_of(plant: &DrawnPlant) -> usize {
    match plant.kind {
        PlantKind::Tree => {
            let p = Vec2::new(plant.pos.x, plant.pos.z);
            let mix = value_noise(p / 130.0, 13) * 0.6 + value_noise(p * 3.7, 14) * 0.4;
            match mix {
                m if m < 0.42 => 0,
                m if m < 0.60 => 1,
                _ => 2,
            }
        }
        PlantKind::Hazel => HAZEL,
        PlantKind::Berry => BERRY,
        PlantKind::WoodPile => WOOD_PILE,
        PlantKind::Stone => STONE,
    }
}

fn instance(plant: &DrawnPlant, look: usize) -> [f32; PLANT_FLOATS] {
    let cell = (plant.pos.x * 100.0) as i32 as u32 ^ ((plant.pos.z * 100.0) as i32 as u32) << 12;
    let roll = |k: u32| visual_hash01(cell ^ k.wrapping_mul(0x9e37_79b1));
    let state = match plant.state {
        PlantState::Stock(percent) => f32::from(percent) * 0.01,
        PlantState::Standing => STANDING,
        PlantState::Felled { logs_left } => (f32::from(logs_left) / FELLED_LOGS as f32).min(1.0),
    };
    [
        plant.pos.x,
        plant.pos.y,
        plant.pos.z,
        roll(1) * std::f32::consts::TAU,
        plant.size,
        plant.size * (0.88 + 0.24 * roll(2)),
        state,
        look as f32 + 0.9 * roll(3),
    ]
}

fn is_felled(state: PlantState) -> bool {
    matches!(state, PlantState::Felled { .. })
}

impl PlantScene {
    /// The scene and its instance buffer.
    pub fn new(plants: Vec<DrawnPlant>) -> (Self, Vec<f32>) {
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
        }
        let scene = Self {
            plants,
            seats,
            chunks,
            changed: Vec::new(),
        };
        (scene, instances)
    }

    pub fn get(&self, index: usize) -> Option<&DrawnPlant> {
        self.plants.get(index)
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

    /// Instances changed since the last call, as `(slot, floats)`.
    pub fn take_writes(&mut self) -> Vec<(u32, [f32; PLANT_FLOATS])> {
        self.changed
            .drain(..)
            .map(|i| {
                let seat = &self.seats[i];
                (seat.slot, instance(&self.plants[i], seat.look as usize))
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
                size: 0.8 + 0.4 * hash_cell(x, y, 3),
                state,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::RunSettings;
    use std::collections::BTreeSet;
    use valley_core::engine::create_valley_with_shore;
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
    fn every_plant_stands_where_the_simulation_has_one() {
        let state = small_valley();
        let places = &state.layout.places;
        let plants: Vec<DrawnPlant> = drawn_plants(&state, HALF_CM).collect();
        let key = |x: f32, z: f32| ((x * 100.0).round() as i32, (z * 100.0).round() as i32);
        let real: BTreeSet<(i32, i32)> = (0..places.count)
            .map(|i| (places.x[i] - 50_000, places.y[i] - 50_000))
            .collect();
        assert!(plants.iter().all(|p| real.contains(&key(p.pos.x, p.pos.z))));
        // One plant a place, in the engine's order, then the wood lying at stands and thickets.
        let wooded = places
            .kind
            .iter()
            .filter(|k| matches!(k, PlaceKind::WoodStand | PlaceKind::BerryThicket))
            .count();
        assert_eq!(plants.len(), places.count + wooded);
        for (kind, plant) in places.kind.iter().zip(&plants) {
            let expected = match kind {
                PlaceKind::BerryThicket => PlantKind::Berry,
                PlaceKind::HazelThicket => PlantKind::Hazel,
                PlaceKind::WoodStand => PlantKind::Tree,
                PlaceKind::StoneOutcrop => PlantKind::Stone,
            };
            assert_eq!(plant.kind, expected);
        }
    }

    #[test]
    fn cutting_gathering_and_picking_show_in_the_list() {
        let mut state = small_valley();
        let find = |state: &ValleyState, kind| {
            let mut kinds = state.layout.places.kind.iter();
            kinds.position(|k| *k == kind).expect("has one")
        };
        let stand = find(&state, PlaceKind::WoodStand);
        let hazel = find(&state, PlaceKind::HazelThicket);
        let mut seen: Vec<PlantState> = drawn_plants(&state, HALF_CM).map(|p| p.state).collect();
        assert_eq!(seen[stand], PlantState::Standing);

        state.log_stock[stand] = state.config.logs_per_tree - 1;
        state.food_stock[hazel] = 1;
        let changes = changed_states(&mut seen, drawn_plants(&state, HALF_CM));
        let left = (state.config.logs_per_tree - 1) as u8;
        let mut expected = vec![
            (stand as u32, PlantState::Felled { logs_left: left }),
            (hazel as u32, PlantState::Stock(1)),
        ];
        expected.sort_by_key(|c| c.0);
        assert_eq!(changes, expected);
        assert!(changed_states(&mut seen, drawn_plants(&state, HALF_CM)).is_empty());
    }

    #[test]
    fn a_camera_that_sees_everything_draws_each_standing_tree_once() {
        let mut plants = synthetic_forest(1_000.0, 100.0);
        plants.retain(|p| p.state == PlantState::Standing);
        let count = plants.len();
        let (scene, instances) = PlantScene::new(plants);
        assert_eq!(instances.len(), count * PLANT_FLOATS);
        let (seen, shaded) = scene.draws(&everything(Vec3::ZERO));
        assert_eq!(slots(&seen), (0..count as u32).collect::<Vec<_>>());
        assert!(shaded.is_empty());
    }

    #[test]
    fn plants_outside_the_view_are_not_drawn() {
        let (scene, instances) = PlantScene::new(synthetic_forest(1_000.0, 100.0));
        let mut view = everything(Vec3::ZERO);
        // Only what has x > 300 m.
        view.frustum[0] = Vec4::new(1.0, 0.0, 0.0, -300.0);
        let drawn = slots(&scene.draws(&view).0);
        let x = |slot: usize| instances[slot * PLANT_FLOATS];
        assert!(!drawn.is_empty());
        assert!(drawn.iter().all(|&s| x(s as usize) > 300.0 - 250.0));
        let standing = |s: usize| instances[s * PLANT_FLOATS + 6] == STANDING;
        for slot in (0..instances.len() / PLANT_FLOATS).filter(|&s| x(s) > 300.0 && standing(s)) {
            assert!(drawn.binary_search(&(slot as u32)).is_ok());
        }
    }

    #[test]
    fn distant_trees_use_lighter_models_and_few_draws() {
        let (scene, _) = PlantScene::new(synthetic_forest(2_000.0, 100.0));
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
        let (mut scene, instances) = PlantScene::new(plants);
        let before = scene.draws(&everything(Vec3::ZERO)).0;
        assert!(scene.take_writes().is_empty());

        scene.set_state(700, PlantState::Felled { logs_left: 2 });
        let writes = scene.take_writes();
        assert_eq!(writes.len(), 1);
        let (slot, floats) = writes[0];
        let old = &instances[slot as usize * PLANT_FLOATS..][..PLANT_FLOATS];
        let foot = scene.get(700).expect("plant").pos;
        assert_eq!(floats[..3], foot.to_array());
        assert_eq!(floats[..6], old[..6]);
        assert!(floats[6] < STANDING);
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
        let (scene, instances) = PlantScene::new(synthetic_forest(1_000.0, 100.0));
        let mut view = everything(Vec3::ZERO);
        view.shade = Some((Vec3::new(400.0, 0.0, 400.0), 50.0));
        let shaded = slots(&scene.draws(&view).1);
        assert!(!shaded.is_empty());
        for slot in shaded {
            let p = &instances[slot as usize * PLANT_FLOATS..][..3];
            assert!(p[0] > 100.0 && p[2] > 100.0);
        }
    }
}
