//! Compact immutable world geometry and live simulation snapshots shared between
//! the background simulation thread and the egui/wgpu rendering thread.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::{Vec2, Vec3};
use valley_core::bracken::bracken_of_a_clump;
use valley_core::calendar::{day_of, in_window, minute_of_day, season_of, year_of};
use valley_core::camp_care::is_care;
use valley_core::clothes::{Garment, Making};
use valley_core::config::ValleyConfig;
use valley_core::cooking::{Structure, done_at};
use valley_core::cord::Gear;
use valley_core::deer::Deers;
use valley_core::ducks::Ducks;
use valley_core::engine::{DaySummary, DeathCause, Forager, ValleyState, plant_at_work};
use valley_core::food::carried_kcal;
use valley_core::growth::{age_milli, age_years};
use valley_core::hares::Hares;
use valley_core::household::{day_need_kcal, members, share_kcal};
use valley_core::huts::{Hut, Tier, hut_over, parts};
use valley_core::leaves::{bed_owner, bed_parts, leaves_of_a_tree};
use valley_core::lore::{Learned, Lore, Skill, first_found};
use valley_core::mesh::{GROUND_AREA, GroundMesh, LAKE_AREA, RIVER_AREA, mesh_height, triangle_at};
use valley_core::nature::Sex;
use valley_core::places::CropClass;
use valley_core::routes::NavMap;
use valley_core::skills::knows;
use valley_core::sleep;
use valley_core::staying_dry::{dry_roof, guest_in};
use valley_core::stores::store_kcal;
use valley_core::tasks::{ActionReason, RoutePath, TaskKind, load_kg, load_of, position_at_map};
use valley_core::terrain::{DIRT, STONE, Terrain};
use valley_core::units::{Cm, PointCm};
use valley_core::water::WaterGrid;

use crate::bucket::Held;
use crate::camera::Camera;
use crate::camp::{Goods, home_way, plan};
use crate::camp_care::{GroundSnap, grounds_of};
use crate::evening::{EveningDetail, lap_of};
use crate::fibre::Fibre;
use crate::goods::{LeftSnap, left_of};
use crate::graves::{GraveSnap, graves_of};
use crate::ground::Ground;
use crate::hunt::HuntSnap;
use crate::inspect::bed_name;
use crate::landscape::{Land, build_land};
use crate::metrics::{buffer_days, gini_coefficient, group_concentration, min_median_max};
use crate::people::{Act, Carrying};
use crate::plants::{PlantScene, PlantState, PlantsSeen, drawn_plants};
use crate::ruin::{Ruin, Wear};
use crate::season::SkyParams;
use crate::sets::{SetSnap, sets_of};
use crate::shelter::Shape;
use crate::sky_look::{SkyLook, lake_ids};
use crate::traps::{TrapSnap, traps_of};
use crate::work::{Work, carrying_of};
use crate::wound::STRIP_WIDE_M;
use valley_core::nets::SetKind;
use valley_core::weapons::Weapons;

/// Minimap texture resolution (baked once per run).
pub const MINIMAP_SIZE: usize = 256;

/// Static world data sent once when a run starts or restarts.
pub struct StaticWorld {
    pub run_id: u64,
    pub valley_size_m: f32,
    pub half_cm: f32,
    pub mean_height_m: f32,
    pub bed_leaves_max: i32,
    pub sky: SkyParams,
    pub config: ValleyConfig,
    /// Immutable navigation mesh shared zero-copy from `ValleyState` for terrain draping.
    pub nav: Arc<NavMap>,
    /// The ground under the lakes and rivers, for wading. See [`take_bed`].
    pub bed: Terrain,
    /// Ground and water, uploaded once.
    pub terrain: Arc<Land>,
    /// Every plant and stone there is.
    pub plants: PlantScene,
    /// Instances of `plants`, moved to the GPU when the run starts.
    pub plant_instances: Vec<f32>,
    pub minimap_rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct RouteMotion {
    pub origin_minute: f64,
    /// Polyline waypoints `(world_x, world_y, world_z, elapsed_minutes_from_origin)`.
    pub points: Vec<([f32; 3], f64)>,
}

impl RouteMotion {
    pub fn sample(&self, display_minute: f64) -> Option<[f32; 3]> {
        let first = self.points.first()?;
        let elapsed = (display_minute - self.origin_minute).max(0.0);
        if elapsed <= first.1 || self.points.len() == 1 {
            return Some(first.0);
        }
        for w in self.points.windows(2) {
            let (p0, t0) = w[0];
            let (p1, t1) = w[1];
            if elapsed <= t1 {
                let span = (t1 - t0).max(1e-6);
                let frac = ((elapsed - t0) / span).clamp(0.0, 1.0) as f32;
                return Some([
                    p0[0] + (p1[0] - p0[0]) * frac,
                    p0[1] + (p1[1] - p0[1]) * frac,
                    p0[2] + (p1[2] - p0[2]) * frac,
                ]);
            }
        }
        self.points.last().map(|(p, _)| *p)
    }

    /// Direction of travel, looking a little ahead so that corners are turned smoothly.
    pub fn heading(&self, display_minute: f64) -> Option<Vec3> {
        let from = Vec3::from_array(self.sample(display_minute)?);
        let ahead = Vec3::from_array(self.sample(display_minute + 0.08)?);
        let mut way = ahead - from;
        if way.length() < 0.05 {
            let [.., a, b] = self.points.as_slice() else {
                return None;
            };
            way = Vec3::from_array(b.0) - Vec3::from_array(a.0);
        }
        way.y = 0.0;
        way.try_normalize()
    }
}

#[derive(Debug, Clone)]
pub struct PersonSnap {
    pub id: usize,
    pub world_pos: [f32; 3],
    pub hearth_pos: [f32; 3],
    pub facing_xz: [f32; 2],
    pub task: Option<TaskKind>,
    /// At home, keeping out of the cold.
    pub warming: bool,
    /// Busy with the ground round the fire.
    pub cares: bool,
    pub group_id: Option<usize>,
    pub height_cm: i32,
    pub weight_kg: i32,
    pub carried_by: Option<usize>,
    /// Whose lap they sleep on.
    pub on_lap_of: Option<usize>,
    pub walking: bool,
    /// The plant or stone being worked at.
    pub plant: Option<usize>,
    pub carrying: Carrying,
    /// The task they are in the middle of.
    pub work: Option<Work>,
    pub route: Option<RouteMotion>,
    pub store_kcal: i64,
    pub goods: Goods,
    /// Who keeps the stock of their household.
    pub household: usize,
    /// Whether they dig a grave or stand at one.
    pub at_grave: bool,
    /// The shelter they have a place in, and the one they are building.
    pub roof: Option<usize>,
    pub frame: Option<usize>,
    /// The shelter they went into out of the rain, their own or that of others.
    pub indoors: Option<usize>,
    /// They carry things in out of the rain.
    pub brings_in: bool,
    pub sex: Sex,
    pub age_years: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct GroupSnap {
    pub id: usize,
    pub flag_pos: [f32; 3],
    pub fire_lit: bool,
    pub fire_wood_kg: i32,
    pub spits: i32,
    pub living_members: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct HutSnap {
    pub builder_id: usize,
    pub world_pos: [f32; 3],
    pub normal: [f32; 3],
    pub door_dir: [f32; 3],
    /// Sleepers it covers, and those it will cover once the frame going up is done.
    pub sleeps: usize,
    pub planned: usize,
    /// What it is, and what it will be.
    pub tier: Tier,
    pub becomes: Tier,
    /// Poles in it or lying by it, and those of its frame as it is and as it will be.
    pub wood_kg: i32,
    pub frame_kg: [i32; 2],
    /// Ties in the frame as it is and as it will be.
    pub frame_ties_m: [f32; 2],
    /// Bark and logs in it or lying by it, and what the whole of it takes of each.
    pub bark_m2: f32,
    pub logs: usize,
    pub whole: [f32; 2],
    /// How much of the frame going up is done, 0 to 1.
    pub up: f32,
    /// How much of it is covered with leaves, 0 to 1, and what a whole cover weighs.
    pub covered: f32,
    pub cover_kg: i32,
    /// How much of what covers it is bracken, 0 to 1.
    pub bracken: f32,
    /// Nobody lives there any more.
    pub abandoned: bool,
    pub wear: Wear,
    /// It came down.
    pub ruin: Option<Ruin>,
}

impl HutSnap {
    /// Whether anything of it is there to see. A heap can be bark alone.
    pub fn seen(&self) -> bool {
        self.wood_kg > 0 || self.ruin.is_some()
    }

    /// What stands, once the first frame is up.
    pub fn now(&self) -> Option<Shape> {
        (self.sleeps > 0).then(|| Shape::new(self.tier, self.sleeps))
    }

    /// What it will be when the work on it is done.
    pub fn will(&self) -> Shape {
        let fell = self.ruin.map_or(0, |r| r.places);
        Shape::new(self.becomes, self.sleeps.max(self.planned).max(fell))
    }
}

/// How much of the frame going up is done, with what those at it have done by now.
fn frame_up(state: &ValleyState, h: &Hut) -> f32 {
    let config = &state.config;
    if !h.unfinished() {
        return 0.0;
    }
    // Nobody ties what has not been brought.
    let brought = h.worked_minutes + h.workable(config);
    let now: i64 = state
        .foragers
        .iter()
        .filter(|p| p.alive)
        .filter_map(|p| Some((p.task.as_ref()?, p.skills.build_pace)))
        .filter(|(t, _)| t.kind == TaskKind::Build && t.hut == Some(h.id))
        .map(|(t, pace)| done_at(t.start_minute.min(state.minute), state.minute, pace))
        .sum();
    let done = (h.worked_minutes + now).min(brought) as f32;
    (done / h.frame_minutes(config).max(1) as f32).clamp(0.0, 1.0)
}

#[derive(Debug, Clone)]
pub struct TieSummary {
    pub other_id: usize,
    pub other_alive: bool,
    pub other_pos: [f32; 3],
    pub familiarity: i64,
    pub credit: i64,
    pub grievance: i64,
}

#[derive(Debug, Clone)]
pub struct FollowedDetail {
    pub id: usize,
    pub alive: bool,
    pub sex: Sex,
    pub age_milli: i32,
    pub group_id: Option<usize>,
    pub death_causes: Vec<DeathCause>,
    pub task: Option<TaskKind>,
    pub reason: Option<ActionReason>,
    pub route_desc: String,
    pub energy_kcal: i32,
    pub reserve_max_kcal: i32,
    pub water_deficit_ml: i32,
    pub thirst_urgent_ml: i32,
    pub thirst_fatal_ml: i32,
    /// Sleep pressure, and melatonin as a share of its nightly height.
    pub sleep_pressure_pct: i64,
    pub melatonin_pct: i64,
    /// How comfortable their last nights were, once they have slept.
    pub comfort_pct: Option<i64>,
    /// The inside of their body in degrees, water on their skin, and food the cold costs them.
    pub core: f32,
    pub wet_ml: i32,
    pub cold_kcal_per_hour: i64,
    /// What they lie on at home.
    pub bed: &'static str,
    pub load_kg: i32,
    pub load_cap_kg: i32,
    pub carried_food_kcal: i64,
    pub carried_wood_kg: i32,
    pub store_kcal: i64,
    pub store_days: i64,
    /// How many live off that store.
    pub household_size: usize,
    pub height_cm: i32,
    pub weight_kg: i32,
    pub grip_kg: i32,
    pub traits: [i32; 5], // O, C, E, A, N in thousandths (-3000..=3000)
    pub partner_id: Option<usize>,
    pub mother_id: Option<usize>,
    pub father_id: Option<usize>,
    pub living_children: usize,
    pub pregnant: bool,
    pub nursing: bool,
    pub carried_by: Option<usize>,
    /// What each kind of work is called, how good they are at it and their talent for it.
    pub skills: [(&'static str, i32, i32); 7],
    /// What they mostly worked at in the last days.
    pub mostly: Option<String>,
    pub axe_known_mask: u32,
    pub axe_ideas_mask: u32,
    pub axe_proficiency: [i32; 3],
    /// What they know how to do, and how they came by it.
    pub lore: Lore,
    /// How worn their fishing spear is, if they have one.
    pub digging_stick_worn_pct: Option<i64>,
    pub spear_worn_pct: Option<i64>,
    pub has_axe: bool,
    pub axe_logs_left: i32,
    pub has_spare_axe: bool,
    pub gear: Gear,
    /// The bucket at their hearth.
    pub bucket: Option<Held>,
    pub weapons: Weapons,
    pub total_ties: usize,
    pub close_ties: usize,
    pub top_ties: Vec<TieSummary>,
    pub evening: EveningDetail,
    pub active_route_line: Vec<[f32; 3]>,
    pub remembered_ways: Vec<Vec<[f32; 3]>>,
}

#[derive(Debug, Clone, Copy)]
pub struct TieEdge {
    pub a: usize,
    pub b: usize,
    pub familiarity: i64,
    pub grievance: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct SkillPoint {
    pub id: usize,
    pub group_id: Option<usize>,
    pub age_years: f32,
    pub forage: f32,
    pub fish: f32,
    pub hunt: f32,
    pub trap: f32,
    pub build: f32,
    pub wood: f32,
    pub craft: f32,
}

/// How far a skill has come in the valley.
#[derive(Debug, Clone, Copy)]
pub struct SkillSpread {
    pub skill: Skill,
    /// Whoever could do it first, alive or dead.
    pub first: Option<(usize, Learned)>,
    /// How many of the living can do it.
    pub knowers: usize,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MacroDay {
    pub day: f64,
    // Macroeconomy
    pub store_gini: f64,
    pub swapped_wood: f64,
    pub buffer_days: f64,
    pub gift_kcal: f64,
    pub refusals: f64,
    /// Axes made so far with each technique.
    pub cum_axes: [f64; 3],
    // Food & Survival
    pub eaten_berries: f64,
    pub eaten_nuts: f64,
    pub eaten_store: f64,
    pub eaten_fish: f64,
    pub eaten_hare: f64,
    pub eaten_venison: f64,
    pub eaten_roots: f64,
    pub eaten_acorns: f64,
    pub eaten_mushrooms: f64,
    pub eaten_ducks: f64,
    pub eaten_eggs: f64,
    pub food_on_land: f64,
    pub food_in_stores: f64,
    pub food_in_bodies: f64,
    pub energy_min: f64,
    pub energy_median: f64,
    pub energy_max: f64,
    pub gathered_pp: f64,
    pub spent_pp: f64,
    pub hungry: f64,
    // Demographics & Settlements
    pub alive: f64,
    pub under_15: f64,
    pub adults: f64,
    pub cum_births: f64,
    pub cum_deaths: f64,
    pub cum_starved: f64,
    pub cum_thirst: f64,
    pub cum_illness: f64,
    pub cum_cold: f64,
    // Weather in the valley bottom
    pub air_low: f64,
    pub air_mean: f64,
    pub air_high: f64,
    pub rain_mm: f64,
    pub snow_mm: f64,
    pub snow_lying_cm: f64,
    pub paired: f64,
    pub pregnant: f64,
    pub groups: f64,
    pub huts_whole: f64,
    // Work & Time
    /// Hours a person: sleep, rest, walk, food, wood, logs and tools.
    pub hours: [f64; 6],
    pub wood_gathered: f64,
    pub wood_burned: f64,
    pub cold_sleep_pct: f64,
    pub wood_on_land: f64,
    /// Living people who know each axe technique.
    pub known: [f64; 3],
}

/// Live simulation frame snapshot sent from the sim thread to the UI/GPU thread.
pub struct LiveSnapshot {
    pub minute: i64,
    pub day: i64,
    pub minute_of_day: i64,
    pub sky: SkyLook,
    pub year: i64,
    pub season: u8,
    pub berry_crop: CropClass,
    pub hazel_crop: CropClass,
    pub berries_in_season: bool,
    pub hazel_in_season: bool,
    pub living: usize,
    pub under_15: usize,
    pub births_total: usize,
    pub deaths_total: usize,
    pub active_groups: usize,
    pub whole_huts: usize,
    pub total_huts: usize,
    pub actual_days_per_sec: f64,
    pub persons: Vec<PersonSnap>,
    pub groups: Vec<GroupSnap>,
    pub huts: Vec<HutSnap>,
    pub hares: Hares,
    pub ducks: Ducks,
    pub deer: Deers,
    pub traps: Vec<TrapSnap>,
    /// Everyone who died.
    pub graves: Vec<GraveSnap>,
    pub sets: Vec<SetSnap>,
    /// Food where people lived before.
    pub left_food: Vec<LeftSnap>,
    /// The ground round every fire that people live by or lived by.
    pub grounds: Vec<GroundSnap>,
    pub hunt: HuntSnap,
    pub fibre: Fibre,
    /// Plants that changed since the previous snapshot. Every snapshot must be applied, in order.
    pub plant_changes: Vec<(u32, PlantState)>,
    /// Active route polylines across all walking persons (capped for fast high-speed trails).
    pub active_trails: Vec<Vec<[f32; 3]>>,
    pub followed: Option<FollowedDetail>,
    pub tie_edges: Vec<TieEdge>,
    pub skill_points: Vec<SkillPoint>,
    /// One for each skill, in the order of `Skill::ALL`.
    pub skill_spread: Vec<SkillSpread>,
    pub history: Vec<MacroDay>,
    pub latest_gini: f64,
    pub latest_buffer_days: f64,
    pub latest_top_share: f64,
    pub total_swaps: i64,
    pub total_axe_sales: i64,
    pub total_stored_kcal: i64,
}

/// Takes the ground heights out of a new valley made with its shores, leaving it as the simulation
/// otherwise runs it, and keeps only what `height_at` reads.
pub fn take_bed(state: &mut ValleyState) -> Terrain {
    let layout = Arc::make_mut(&mut state.layout);
    let full = std::mem::replace(&mut layout.terrain, Terrain::empty());
    Terrain {
        cell_cm: full.cell_cm,
        cells: full.cells,
        height: full.height,
        water: WaterGrid {
            shore: full.water.shore,
            body: full.water.body,
            bed: full.water.bed,
            ..WaterGrid::empty()
        },
        ..Terrain::empty()
    }
}

pub fn extract_static_world(run_id: u64, state: &ValleyState, bed: Terrain) -> StaticWorld {
    let mesh = &state.nav.mesh;
    let size_cm = state.config.valley_size_cm.0.max(1);
    let half_cm = size_cm as f32 * 0.5;
    let valley_size_m = size_cm as f32 * 0.01;

    let mut h_sum = 0.0_f64;
    let mut h_count = 0_usize;
    for t in (0..mesh.triangles).filter(|&t| mesh.area[t] == GROUND_AREA) {
        for k in 0..3 {
            h_sum += f64::from(mesh.vh[mesh.tv[3 * t + k] as usize]) * 0.01;
            h_count += 1;
        }
    }
    let mean_height_m = (h_sum / h_count.max(1) as f64) as f32;

    let minimap_rgba = bake_minimap(state, size_cm);
    let terrain = Arc::new(build_land(
        &state.nav,
        half_cm,
        mean_height_m,
        &lake_ids(state),
    ));
    let ground = Ground::new(mesh, half_cm);
    let (plants, plant_instances) =
        PlantScene::new(drawn_plants(state, half_cm).collect(), Some(&ground));

    StaticWorld {
        run_id,
        valley_size_m,
        half_cm,
        mean_height_m,
        bed_leaves_max: state.config.bed_leaves.0,
        sky: SkyParams::from_config(&state.config),
        config: state.config.clone(),
        nav: Arc::clone(&state.nav),
        bed,
        terrain,
        plants,
        plant_instances,
        minimap_rgba,
    }
}

fn bake_minimap(state: &ValleyState, size_cm: i32) -> Vec<u8> {
    let mesh = &state.nav.mesh;
    let mut pixels = vec![0u8; MINIMAP_SIZE * MINIMAP_SIZE * 4];
    let mut min_h = i32::MAX;
    let mut max_h = i32::MIN;
    for &h in &mesh.vh {
        min_h = min_h.min(h);
        max_h = max_h.max(h);
    }
    let h_span = (max_h - min_h).max(100) as f32;
    let inv_size = size_cm as f32 / MINIMAP_SIZE as f32;

    for py in 0..MINIMAP_SIZE {
        let wy = ((py as f32 + 0.5) * inv_size) as i32;
        for px in 0..MINIMAP_SIZE {
            let wx = ((px as f32 + 0.5) * inv_size) as i32;
            let idx = (py * MINIMAP_SIZE + px) * 4;
            let tri = valley_core::mesh::triangle_at(mesh, wx, wy);
            let Some(t) = tri else {
                pixels[idx..idx + 4].copy_from_slice(&[56, 74, 52, 255]);
                continue;
            };
            let area = mesh.area[t];
            let h = mesh_height(mesh, wx, wy);
            let shade = 0.78 + 0.34 * ((h - min_h) as f32 / h_span).clamp(0.0, 1.0);
            let base = if area == LAKE_AREA || area == RIVER_AREA {
                [58.0, 114.0, 146.0]
            } else {
                let g = state.nav.ground.get(t).copied().unwrap_or(mesh.ground[t]);
                match g {
                    DIRT => [138.0 * shade, 110.0 * shade, 78.0 * shade],
                    STONE => [146.0 * shade, 142.0 * shade, 134.0 * shade],
                    _ => [102.0 * shade, 138.0 * shade, 84.0 * shade],
                }
            };
            debug_assert!(area == GROUND_AREA || area == LAKE_AREA || area == RIVER_AREA);
            pixels[idx] = base[0].clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = base[1].clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = base[2].clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = 255;
        }
    }
    pixels
}

/// Direction of the nearest open water within a few metres.
fn toward_water(mesh: &GroundMesh, x_cm: i32, y_cm: i32) -> Option<[f32; 2]> {
    [100.0_f32, 250.0, 500.0, 900.0].into_iter().find_map(|r| {
        let wet: Vec2 = (0..16)
            .map(|i| Vec2::from_angle(i as f32 / 16.0 * std::f32::consts::TAU))
            .filter(|d| {
                let (x, y) = (x_cm + (d.x * r) as i32, y_cm + (d.y * r) as i32);
                triangle_at(mesh, x, y).is_some_and(|t| mesh.area[t] != GROUND_AREA)
            })
            .sum();
        wet.try_normalize().map(|d| d.to_array())
    })
}

/// Pushes a line that hugs the ground `lift_cm` above it, with a point every 10 m and more where the
/// ground creases.
fn push_draped_segment_cm(
    mesh: &GroundMesh,
    half_cm: f32,
    out: &mut Vec<[f32; 3]>,
    a: PointCm,
    b: PointCm,
    lift_cm: i32,
    skip_first: bool,
) {
    let dx = (b.x.0 - a.x.0) as f32;
    let dy = (b.y.0 - a.y.0) as f32;
    let dist_cm = (dx * dx + dy * dy).sqrt();
    let steps = (dist_cm / 1_000.0).ceil().max(1.0) as usize;
    let at = |t: f32| {
        let x = (a.x.0 as f32 + dx * t).round() as i32;
        let y = (a.y.0 as f32 + dy * t).round() as i32;
        (t, x, y, mesh_height(mesh, x, y))
    };
    let mut push = |(_, x, y, h): (f32, i32, i32, i32)| {
        out.push(Camera::cm_to_world(x, h + lift_cm, y, half_cm).to_array());
    };
    let mut from = at(0.0);
    if !skip_first {
        push(from);
    }
    for i in 1..=steps {
        // Halves the stretch ahead until the ground under it is straight.
        let mut ahead = vec![at(i as f32 / steps as f32)];
        while let Some(&to) = ahead.last() {
            let strays = [0.25, 0.5, 0.75].into_iter().any(|k| {
                let ground = at(from.0 + (to.0 - from.0) * k).3;
                (from.3 as f32 + (to.3 - from.3) as f32 * k - ground as f32).abs() > 4.0
            });
            if strays && (to.0 - from.0) * dist_cm > 50.0 {
                ahead.push(at((from.0 + to.0) * 0.5));
            } else {
                push(to);
                from = to;
                ahead.pop();
            }
        }
    }
}

fn route_motion_from_path(
    state: &ValleyState,
    half_cm: f32,
    route_path: &RoutePath,
    origin_minute: i64,
) -> RouteMotion {
    let mut points = Vec::with_capacity(route_path.segments.len() + 1);
    let mut accum_tu = 0i64;
    if let Some(first) = route_path.segments.first() {
        let h = mesh_height(&state.nav.mesh, first.start.x.0, first.start.y.0);
        points.push((
            Camera::cm_to_world(first.start.x.0, h, first.start.y.0, half_cm).to_array(),
            0.0,
        ));
    }
    for seg in &route_path.segments {
        accum_tu += seg.time_units;
        let h = mesh_height(&state.nav.mesh, seg.end.x.0, seg.end.y.0);
        let mins = accum_tu as f64 / valley_core::body::TIME_UNITS_PER_MINUTE as f64;
        points.push((
            Camera::cm_to_world(seg.end.x.0, h, seg.end.y.0, half_cm).to_array(),
            mins,
        ));
    }
    RouteMotion {
        origin_minute: origin_minute as f64,
        points,
    }
}

fn way_polyline(
    state: &ValleyState,
    half_cm: f32,
    corridor: &[usize],
    a: PointCm,
    b: PointCm,
) -> Vec<[f32; 3]> {
    let mesh = &state.nav.mesh;
    let mut pts = Vec::with_capacity(corridor.len().min(32) + 8);
    let mut prev = a;
    let mut first = true;
    if !corridor.is_empty() {
        let step = (corridor.len() / 24).max(1);
        for &t in corridor.iter().step_by(step) {
            if t < mesh.triangles {
                let cur = PointCm::new(
                    valley_core::units::Cm(mesh.cx[t]),
                    valley_core::units::Cm(mesh.cy[t]),
                );
                push_draped_segment_cm(mesh, half_cm, &mut pts, prev, cur, 12, !first);
                prev = cur;
                first = false;
            }
        }
    }
    push_draped_segment_cm(mesh, half_cm, &mut pts, prev, b, 12, !first);
    pts
}

/// Finished days, each summarised once, so a long run does not redo its whole past every frame.
#[derive(Debug, Default)]
pub struct HistoryCache {
    days: Vec<MacroDay>,
}

impl HistoryCache {
    /// All finished days plus a live point for the day in progress.
    fn history(&mut self, state: &ValleyState) -> Vec<MacroDay> {
        for d in &state.days[self.days.len()..] {
            let before = self.days.last().copied().unwrap_or_default();
            self.days.push(finished_day(state, d, &before));
        }
        let before = self.days.last().copied().unwrap_or_default();
        let mut out = Vec::with_capacity(self.days.len() + 1);
        out.extend_from_slice(&self.days);
        out.push(live_day(state, &before));
        out
    }
}

/// Running totals after `d`, whether `d` is finished or still going.
fn add_totals(before: &MacroDay, d: &DaySummary) -> MacroDay {
    let mut cum_axes = before.cum_axes;
    for (n, made) in cum_axes.iter_mut().zip(&d.axes_made_by_technique) {
        *n += *made as f64;
    }
    MacroDay {
        cum_axes,
        cum_births: before.cum_births + d.births as f64,
        cum_deaths: before.cum_deaths + d.deaths as f64,
        cum_starved: before.cum_starved + d.starvation_deaths as f64,
        cum_thirst: before.cum_thirst + d.dehydration_deaths as f64,
        cum_illness: before.cum_illness + d.illness_deaths as f64,
        cum_cold: before.cum_cold + d.cold_deaths as f64,
        air_low: f64::from(d.weather.low) / 100.0,
        air_mean: d.weather.sum as f64 / f64::from(d.weather.hours.max(1)) / 100.0,
        air_high: f64::from(d.weather.high) / 100.0,
        rain_mm: d.weather.rain as f64 / 1e3,
        snow_mm: d.weather.snow as f64 / 1e3,
        snow_lying_cm: f64::from(d.weather.lying_mm) / 10.0,
        ..MacroDay::default()
    }
}

/// People whose body energy would run out within about a week without food.
fn hungry(energy_kcal: &[f64]) -> f64 {
    energy_kcal.iter().filter(|&&e| e < 15_000.0).count() as f64
}

fn skill_spread(state: &ValleyState) -> Vec<SkillSpread> {
    let people = &state.foragers;
    let spread = |skill| SkillSpread {
        skill,
        first: first_found(people, skill),
        knowers: people.iter().filter(|p| p.alive && p.knows(skill)).count(),
    };
    Skill::ALL.into_iter().map(spread).collect()
}

fn count_knowers(known: impl Iterator<Item = u32>) -> [f64; 3] {
    let mut out = [0.0; 3];
    for mask in known {
        for (technique, n) in out.iter_mut().enumerate() {
            *n += f64::from(u8::from(knows(mask, technique)));
        }
    }
    out
}

/// Levels right now. Daily totals stay at zero; charts leave this point out of those.
fn live_day(state: &ValleyState, before: &MacroDay) -> MacroDay {
    let alive: Vec<_> = state.foragers.iter().filter(|p| p.alive).collect();
    let stores: Vec<f64> = alive
        .iter()
        .map(|p| share_kcal(state, p.id) as f64)
        .collect();
    let energy: Vec<f64> = alive.iter().map(|p| p.energy_kcal.0 as f64).collect();
    let (energy_min, energy_median, energy_max) = min_median_max(&energy);
    let living = alive.len() as f64;
    let stored: f64 = stores.iter().sum();
    let under_15 = alive
        .iter()
        .filter(|p| age_years(age_milli(&state.config, p.birth_minute, state.minute)) < 15)
        .count() as f64;
    let plants: i64 = state
        .stocks
        .food_stock
        .iter()
        .map(|&v| i64::from(v.max(0)))
        .sum();
    let groups = state
        .groups
        .iter()
        .filter(|g| g.dissolved_minute.is_none())
        .filter(|g| alive.iter().any(|p| p.group_id == Some(g.id)))
        .count();
    let whole_huts = state
        .huts
        .iter()
        .filter(|h| h.abandoned_minute.is_none() && h.sleeps > 0)
        .count();
    MacroDay {
        day: state.minute.0 as f64 / valley_core::units::MINUTES_PER_DAY as f64,
        store_gini: gini_coefficient(&stores),
        buffer_days: buffer_days(
            stored,
            (living * 2_200.0).max(state.today.spent_kcal as f64),
        ),
        food_on_land: (plants + state.fish_kcal.max(0)) as f64,
        food_in_stores: stored,
        food_in_bodies: energy.iter().map(|e| e.max(0.0)).sum(),
        energy_min,
        energy_median,
        energy_max,
        hungry: hungry(&energy),
        alive: living,
        under_15,
        adults: living - under_15,
        groups: groups as f64,
        huts_whole: whole_huts as f64,
        known: count_knowers(alive.iter().map(|p| p.known())),
        ..add_totals(before, &state.today)
    }
}

fn finished_day(state: &ValleyState, d: &DaySummary, before: &MacroDay) -> MacroDay {
    let end = (d.day + 1) * valley_core::units::MINUTES_PER_DAY;
    // The per-person lists keep the dead, so ask who was alive when the day ended.
    let was_alive = |id: &usize| {
        state
            .foragers
            .get(*id)
            .is_some_and(|p| p.death_minute.is_none_or(|m| m.0 > end))
    };
    let of_living = |list: &[i64]| -> Vec<f64> {
        (0..list.len())
            .filter(was_alive)
            .map(|id| list[id].max(0) as f64)
            .collect()
    };
    let energy = of_living(&d.end_energy_kcal);
    let stores = of_living(&d.store_kcal_by_id);
    let stored: f64 = stores.iter().sum();
    let (energy_min, energy_median, energy_max) = min_median_max(&energy);
    let sum = |list: &[i64]| list.iter().sum::<i64>() as f64;
    let alive = d.alive as f64;
    let people = alive.max(1.0);
    let under_15 = (d.living_by_age[0] + d.living_by_age[1]) as f64;
    let s = &d.seconds;
    let hours = [s.sleep, s.rest, s.walk, s.forage, s.gather, s.cut + s.make]
        .map(|secs| secs as f64 / 3_600.0 / people);
    MacroDay {
        day: (d.day + 1) as f64,
        store_gini: gini_coefficient(&stores),
        swapped_wood: d.swapped_wood as f64,
        buffer_days: buffer_days(stored, d.spent_kcal.max(1) as f64),
        gift_kcal: sum(&d.gift_kcal_given_by_id),
        refusals: sum(&d.refusals_made_by_id),
        eaten_berries: d.eaten.eaten_berries_kcal as f64,
        eaten_nuts: d.eaten.eaten_nuts_kcal as f64,
        eaten_store: d.eaten.eaten_store_kcal as f64,
        eaten_fish: d.eaten.eaten_fish_kcal as f64,
        eaten_hare: d.eaten.eaten_hare_kcal as f64,
        eaten_venison: d.eaten.eaten_venison_kcal as f64,
        eaten_roots: d.eaten.eaten_roots_kcal as f64,
        eaten_acorns: d.eaten.eaten_acorns_kcal as f64,
        eaten_mushrooms: d.eaten.eaten_mushrooms_kcal as f64,
        eaten_ducks: d.eaten.eaten_ducks_kcal as f64,
        eaten_eggs: d.eaten.eaten_eggs_kcal as f64,
        food_on_land: (d.bush_stock_kcal + d.hazel_stock_kcal + d.fish_kcal).max(0) as f64,
        food_in_stores: stored,
        food_in_bodies: energy.iter().sum(),
        energy_min,
        energy_median,
        energy_max,
        gathered_pp: d.gathered_kcal as f64 / people,
        spent_pp: d.spent_kcal as f64 / people,
        hungry: hungry(&energy),
        alive,
        under_15,
        adults: alive - under_15,
        paired: d.paired as f64,
        pregnant: d.pregnant as f64,
        groups: d.groups_standing as f64,
        huts_whole: d.huts_whole as f64,
        hours,
        wood_gathered: d.gathered_wood as f64,
        wood_burned: d.burned_wood as f64,
        cold_sleep_pct: 100.0 * d.cold_sleep_minutes as f64 / d.sleep_minutes.max(1) as f64,
        wood_on_land: d.wood_stock as f64,
        known: count_knowers(
            (0..d.known_by_id.len())
                .filter(was_alive)
                .map(|id| d.known_by_id[id]),
        ),
        ..add_totals(before, d)
    }
}

/// The tree someone picks leaves from, or the clump of bracken they pull: the nearest that has any, as
/// in the engine's leaves.rs.
fn tree_picked(state: &ValleyState, p: &Forager) -> Option<usize> {
    let task = p.task.as_ref().filter(|t| t.kind == TaskKind::Leaves)?;
    let left = leaves_of_a_tree(&state.config, state.minute);
    let places = &state.layout.places;
    let place = task.place_id?;
    let trees = places.plants_from(place, p.position);
    if places.kind[place] == valley_core::view::PlaceKind::Bracken {
        let uncut = bracken_of_a_clump(&state.config, state.minute);
        let mut clumps = trees.into_iter();
        return clumps.find(|&c| state.stocks.bracken_left(c, uncut) > 0);
    }
    trees
        .into_iter()
        .find(|&t| state.stocks.tree(&state.config, t).leaves_left(left) > 0)
}

pub fn extract_live_snapshot(
    state: &ValleyState,
    half_cm: f32,
    followed_id: Option<usize>,
    actual_days_per_sec: f64,
    history: &mut HistoryCache,
    plants_seen: &mut PlantsSeen,
) -> LiveSnapshot {
    let mesh = &state.nav.mesh;
    let minute = state.minute;

    let mut persons = Vec::with_capacity(state.foragers.len());
    let mut living = 0usize;
    let mut under_15 = 0usize;
    let mut deaths_total = 0usize;
    let mut total_stored_kcal = 0i64;
    let mut active_trails = Vec::new();
    let mut skill_points = Vec::with_capacity(state.foragers.len());
    let mut tie_edges: Vec<TieEdge> = Vec::new();
    let mut seen_edges: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut group_member_counts: BTreeMap<usize, usize> = BTreeMap::new();
    let mut loners = 0usize;

    for p in &state.foragers {
        if !p.alive {
            deaths_total += 1;
            continue;
        }
        living += 1;
        let am = age_milli(&state.config, p.birth_minute, minute);
        let ay = age_years(am);
        if ay < 15 {
            under_15 += 1;
        }
        if let Some(gid) = p.group_id {
            *group_member_counts.entry(gid).or_insert(0) += 1;
        } else {
            loners += 1;
        }
        let sk = store_kcal(&p.store);
        total_stored_kcal += sk;

        let pos = position_at_map(&state.route_paths, p.position, p.task.as_ref(), minute);
        let h_cm = mesh_height(mesh, pos.x.0, pos.y.0);
        let world_pos = Camera::cm_to_world(pos.x.0, h_cm, pos.y.0, half_cm).to_array();
        let hh_cm = mesh_height(mesh, p.hearth.x.0, p.hearth.y.0);
        let hearth_pos = Camera::cm_to_world(p.hearth.x.0, hh_cm, p.hearth.y.0, half_cm).to_array();

        let (task_kind, carried_by, walking, route, facing_xz) = match &p.task {
            Some(t) => {
                let walking = t.kind == TaskKind::Walk;
                let mut facing = [0.0_f32, 1.0_f32];
                let motion = if matches!(t.kind, TaskKind::Walk | TaskKind::Carried)
                    && let Some(rid) = t.route_id
                    && let Some(rp) = state.route_paths.get(&rid)
                {
                    let origin = t.walk_start_minute.unwrap_or(t.start_minute).0;
                    let rm = route_motion_from_path(state, half_cm, rp, origin);
                    if let Some(seg) = rp.segments.first() {
                        let dx = (seg.end.x.0 - seg.start.x.0) as f32;
                        let dz = (seg.end.y.0 - seg.start.y.0) as f32;
                        let len = (dx * dx + dz * dz).sqrt();
                        if len > 1.0 {
                            facing = [dx / len, dz / len];
                        }
                    }
                    if walking && active_trails.len() < 48 {
                        let mut line = Vec::with_capacity(rp.segments.len() * 2 + 2);
                        for (si, seg) in rp.segments.iter().take(24).enumerate() {
                            push_draped_segment_cm(
                                mesh,
                                half_cm,
                                &mut line,
                                seg.start,
                                seg.end,
                                12,
                                si > 0,
                            );
                        }
                        if line.len() >= 2 {
                            active_trails.push(line);
                        }
                    }
                    Some(rm)
                } else {
                    None
                };
                (Some(t.kind), t.carrier_id, walking, motion, facing)
            }
            None => (None, None, false, None, [0.0, 1.0]),
        };

        let goods = Goods::of(state, p);
        persons.push(PersonSnap {
            id: p.id,
            world_pos,
            hearth_pos,
            facing_xz,
            task: task_kind,
            cares: !walking && p.task.as_ref().is_some_and(|t| is_care(t.reason)),
            warming: !walking
                && p.task
                    .as_ref()
                    .is_some_and(|t| t.reason == ActionReason::WarmingUp),
            group_id: p.group_id,
            height_cm: p.nature.height_cm.0,
            weight_kg: p.nature.weight_kg.0,
            carried_by,
            on_lap_of: lap_of(state, p),
            walking,
            plant: plant_at_work(state, p.id, state.minute).or_else(|| tree_picked(state, p)),
            carrying: carrying_of(state, p, &goods),
            work: Work::of(state, p),
            route,
            store_kcal: share_kcal(state, p.id),
            goods,
            household: p.household,
            at_grave: p
                .task
                .as_ref()
                .is_some_and(|t| t.reason.is_burial() && t.kind != TaskKind::Walk),
            roof: hut_over(state, p.id),
            frame: p
                .task
                .as_ref()
                .filter(|t| t.kind == TaskKind::Build)
                .and_then(|t| match t.reason {
                    // They stand at the one they take apart.
                    ActionReason::TakingApartAShelter => {
                        let here = |h: &Hut| h.stands() && h.position == p.position;
                        state.huts.iter().position(here)
                    }
                    _ => t.hut,
                }),
            indoors: guest_in(state, p.id).or_else(|| {
                let in_the_dry = p.task.as_ref().is_some_and(|t| {
                    t.reason == ActionReason::OutOfTheRain && t.kind == TaskKind::Rest
                });
                dry_roof(state, p.id).filter(|_| in_the_dry && p.position == p.hearth)
            }),
            brings_in: p
                .task
                .as_ref()
                .is_some_and(|t| t.reason == ActionReason::BringingThingsIn),
            sex: p.nature.sex,
            age_years: am as f32 / 1_000.0,
        });

        skill_points.push(SkillPoint {
            id: p.id,
            group_id: p.group_id,
            age_years: am as f32 / 1_000.0,
            forage: p.skills.forage_skill.max(0) as f32,
            fish: p.skills.fish_skill.max(0) as f32,
            hunt: p.skills.hunt_skill.max(0) as f32,
            trap: p.skills.trap_skill.max(0) as f32,
            build: p.skills.build_skill.max(0) as f32,
            wood: p.skills.wood_skill.max(0) as f32,
            craft: p.skills.craft_skill.max(0) as f32,
        });

        for (&other_id, tie) in &p.ties {
            if tie.familiarity <= 0 && tie.grievance <= 0 {
                continue;
            }
            let Some(other) = state.foragers.get(other_id) else {
                continue;
            };
            if !other.alive {
                continue;
            }
            let key = (p.id.min(other_id), p.id.max(other_id));
            if let Some(&idx) = seen_edges.get(&key) {
                tie_edges[idx].familiarity = tie_edges[idx].familiarity.max(tie.familiarity);
                tie_edges[idx].grievance = tie_edges[idx].grievance.max(tie.grievance);
            } else {
                seen_edges.insert(key, tie_edges.len());
                tie_edges.push(TieEdge {
                    a: key.0,
                    b: key.1,
                    familiarity: tie.familiarity,
                    grievance: tie.grievance,
                });
            }
        }
    }

    let mut groups = Vec::new();
    let mut group_flag_by_id: BTreeMap<usize, [f32; 3]> = BTreeMap::new();
    let mut group_sizes = Vec::new();
    for g in &state.groups {
        if g.dissolved_minute.is_some() {
            continue;
        }
        let living_members = group_member_counts.get(&g.id).copied().unwrap_or(0);
        if living_members > 0 {
            group_sizes.push(living_members);
        }
        let h_cm = mesh_height(mesh, g.flag.x.0, g.flag.y.0);
        let flag_pos = Camera::cm_to_world(g.flag.x.0, h_cm, g.flag.y.0, half_cm).to_array();
        group_flag_by_id.insert(g.id, flag_pos);
        groups.push(GroupSnap {
            id: g.id,
            flag_pos,
            fire_lit: g.fire_lit,
            fire_wood_kg: g.fire_wood.0,
            spits: g.spits,
            living_members,
        });
    }

    let mut huts = Vec::with_capacity(state.huts.len());
    let mut ground = Ground::new(mesh, half_cm);
    let mut whole_huts = 0usize;
    for h in &state.huts {
        let abandoned = h.abandoned_minute.is_some();
        if !abandoned && h.sleeps > 0 {
            whole_huts += 1;
        }
        let y_cm = mesh_height(mesh, h.position.x.0, h.position.y.0);
        let world_pos = Camera::cm_to_world(h.position.x.0, y_cm, h.position.y.0, half_cm);
        let n_vec = ground.normal(world_pos.x, world_pos.z, 1.2);
        // It is open towards the fire of those who live there.
        let flag = state
            .foragers
            .iter()
            .find(|p| p.alive && p.hearth == h.hearth)
            .or_else(|| state.foragers.get(h.builder_id))
            .and_then(|p| group_flag_by_id.get(&p.group_id?))
            .map(|&f| plan(Vec3::from_array(f)));
        let hearth = Camera::cm_to_world(h.hearth.x.0, y_cm, h.hearth.y.0, half_cm);
        let (way, _) = home_way(plan(hearth), flag);
        let raw_dir = Vec3::new(way.x, 0.0, way.y);
        let proj = raw_dir - n_vec * raw_dir.dot(n_vec);
        let door_dir = proj.normalize_or(Vec3::Z).to_array();
        let places = h.fallen.map_or(h.sleeps, |f| f.sleeps);
        let frames = [
            parts(&state.config, h.tier, places),
            parts(&state.config, h.becomes, h.planned.max(places)),
        ];
        let up = frame_up(state, h);
        let sheets = |bark: Cm| bark.0 as f32 * 0.01 * STRIP_WIDE_M;
        huts.push(HutSnap {
            builder_id: h.builder_id,
            world_pos: world_pos.to_array(),
            normal: n_vec.to_array(),
            door_dir,
            sleeps: h.sleeps.max(0) as usize,
            planned: h.planned.max(0) as usize,
            wood_kg: h.wood.0,
            tier: h.tier,
            becomes: h.becomes,
            frame_kg: frames.map(|f| f.wood.0),
            frame_ties_m: frames.map(|f| f.ties.0 as f32 * 0.01),
            bark_m2: sheets(h.bark),
            logs: h.logs.max(0) as usize,
            whole: [sheets(frames[1].bark), frames[1].logs as f32],
            up,
            covered: h.leaves.0 as f32 / h.full_cover(&state.config).0.max(1) as f32,
            cover_kg: h.full_cover(&state.config).0,
            bracken: h.bracken.0 as f32 / h.leaves.0.max(1) as f32,
            abandoned,
            wear: Wear::of(state, h, up),
            ruin: Ruin::of(state, h),
        });
    }

    // Backfill each person's facing direction.
    for p in &mut persons {
        let px_cm = (p.world_pos[0] * 100.0 + half_cm).round() as i32;
        let py_cm = (p.world_pos[2] * 100.0 + half_cm).round() as i32;

        if by_the_water(p) {
            if let Some(dir) = toward_water(mesh, px_cm, py_cm) {
                p.facing_xz = dir;
            }
        } else if let Some(gid) = p.group_id
            && let Some(fp) = group_flag_by_id.get(&gid)
            && p.route.is_none()
        {
            let dx = fp[0] - p.world_pos[0];
            let dz = fp[2] - p.world_pos[2];
            let len = (dx * dx + dz * dz).sqrt();
            if len > 0.1 {
                p.facing_xz = [dx / len, dz / len];
            }
        }
    }

    let plant_changes = plants_seen.changes(state);

    let followed = followed_id
        .and_then(|id| state.foragers.get(id))
        .map(|p| extract_followed_detail(state, half_cm, p));

    let history = history.history(state);
    let last_m = history.last().copied().unwrap_or_default();
    let conc = group_concentration(&group_sizes, loners);
    let births_total = state
        .foragers
        .len()
        .saturating_sub(state.config.founders.max(0) as usize);

    LiveSnapshot {
        minute: minute.0,
        day: day_of(minute),
        minute_of_day: minute_of_day(minute),
        sky: SkyLook::of(state),
        year: year_of(&state.config, minute),
        season: season_of(&state.config, minute),
        berry_crop: state.harvest.berries,
        hazel_crop: state.harvest.hazel,
        berries_in_season: in_window(&state.config, state.config.berry_season, minute),
        hazel_in_season: in_window(&state.config, state.config.nut_season, minute),
        living,
        under_15,
        births_total,
        deaths_total,
        active_groups: groups.len(),
        whole_huts,
        total_huts: (huts.iter().filter(|h| !h.abandoned && h.wood_kg > 0)).count(),
        actual_days_per_sec,
        persons,
        groups,
        huts,
        hares: state.hares.clone(),
        ducks: state.ducks.clone(),
        deer: state.deer.clone(),
        traps: traps_of(state, half_cm),
        graves: graves_of(state, half_cm),
        sets: sets_of(state, half_cm),
        left_food: left_of(state, half_cm),
        grounds: grounds_of(state, half_cm),
        hunt: HuntSnap::of(state, half_cm),
        fibre: Fibre::of(state, plants_seen),
        plant_changes,
        active_trails,
        followed,
        tie_edges,
        skill_points,
        skill_spread: skill_spread(state),
        history,
        latest_gini: last_m.store_gini,
        latest_buffer_days: last_m.buffer_days,
        latest_top_share: conc.top_group_share,
        total_swaps: state.totals.swapped_kcal,
        total_axe_sales: state.totals.axe_sales,
        total_stored_kcal,
    }
}

fn extract_followed_detail(
    state: &ValleyState,
    half_cm: f32,
    p: &valley_core::engine::Forager,
) -> FollowedDetail {
    let mesh = &state.nav.mesh;
    let am = age_milli(&state.config, p.birth_minute, state.minute);
    let carried_total = carried_kcal(&p.carried);
    let actor = p.task_actor();
    let ld = load_of(&actor);
    let cur_load_kg = load_kg(&state.config, &ld).0;
    let stored = store_kcal(&state.foragers[p.household].store);
    let living_children = state
        .foragers
        .iter()
        .filter(|c| c.alive && (c.mother_id == Some(p.id) || c.father_id == Some(p.id)))
        .count();

    let (task, reason, route_desc, carried_by, nursing, active_route_line) = match &p.task {
        Some(t) => {
            let mut rdesc = "None".to_string();
            let mut line = Vec::new();
            if let Some(rid) = t.route_id
                && let Some(rp) = state.route_paths.get(&rid)
            {
                rdesc = format!("{} segs", rp.segments.len());
                for (si, seg) in rp.segments.iter().enumerate() {
                    push_draped_segment_cm(
                        mesh,
                        half_cm,
                        &mut line,
                        seg.start,
                        seg.end,
                        18,
                        si > 0,
                    );
                }
            }
            (
                Some(t.kind),
                Some(t.reason),
                rdesc,
                t.carrier_id,
                !t.carried_ids.is_empty(),
                line,
            )
        }
        None => (
            None,
            None,
            "Stationary".to_string(),
            None,
            false,
            Vec::new(),
        ),
    };

    let close_threshold = state.config.pair_familiarity_minutes.0.max(120);
    let mut ties_vec: Vec<TieSummary> = p
        .ties
        .iter()
        .filter_map(|(&other_id, tie)| {
            let other = state.foragers.get(other_id)?;
            let other_pt = position_at_map(
                &state.route_paths,
                other.position,
                other.task.as_ref(),
                state.minute,
            );
            let oh = mesh_height(mesh, other_pt.x.0, other_pt.y.0);
            Some(TieSummary {
                other_id,
                other_alive: other.alive,
                other_pos: Camera::cm_to_world(other_pt.x.0, oh + 140, other_pt.y.0, half_cm)
                    .to_array(),
                familiarity: tie.familiarity,
                credit: tie.credit,
                grievance: tie.grievance,
            })
        })
        .collect();
    let total_ties = ties_vec.len();
    let close_ties = ties_vec
        .iter()
        .filter(|t| t.other_alive && t.familiarity >= close_threshold)
        .count();
    ties_vec.sort_by(|a, b| {
        b.other_alive
            .cmp(&a.other_alive)
            .then_with(|| b.familiarity.cmp(&a.familiarity))
            .then_with(|| a.other_id.cmp(&b.other_id))
    });
    ties_vec.truncate(5);

    let remembered_ways = p
        .ways
        .ways
        .iter()
        .take(14)
        .map(|w| way_polyline(state, half_cm, &w.corridor, w.a, w.b))
        .collect();

    let mut prof = [0i32; 3];
    for (dst, &val) in prof.iter_mut().zip(p.skills.proficiency.iter()) {
        *dst = val;
    }

    FollowedDetail {
        id: p.id,
        alive: p.alive,
        sex: p.nature.sex,
        age_milli: am,
        group_id: p.group_id,
        death_causes: p.death_causes.clone(),
        task,
        reason,
        route_desc,
        energy_kcal: p.energy_kcal.0,
        reserve_max_kcal: p.nature.reserve_max_kcal.0.max(1),
        water_deficit_ml: p.water_deficit_ml.0,
        thirst_urgent_ml: p.nature.thirst_thresholds.urgent.0,
        thirst_fatal_ml: p.nature.thirst_thresholds.fatal.0.max(1),
        sleep_pressure_pct: sleep::pressure_now(&state.config, p, state.minute) * 100 / sleep::FULL,
        melatonin_pct: sleep::melatonin_per_mille(&state.config, p, state.minute) / 10,
        comfort_pct: p.comfort().map(|felt| felt / 10),
        core: p.core(&state.config) as f32 / 100.0,
        wet_ml: p.wet_ml(),
        cold_kcal_per_hour: p.heat.extra,
        bed: {
            let (litter, skins) = bed_parts(state, p.id);
            let bed = &state.foragers[bed_owner(state, p.id)].bed;
            let ferns = litter.0 > 0 && bed.bracken.0 > 0;
            bed_name(litter.0 > 0 && bed.bracken < bed.leaves, ferns, skins.0 > 0)
        },
        load_kg: cur_load_kg,
        load_cap_kg: p.nature.load_capacity_kg.0.max(1),
        carried_food_kcal: carried_total,
        carried_wood_kg: p.wood.0,
        store_kcal: stored,
        store_days: stored / day_need_kcal(state, p.id).max(1),
        household_size: members(state, p.id).count(),
        height_cm: p.nature.height_cm.0,
        weight_kg: p.nature.weight_kg.0,
        grip_kg: p.nature.grip_kg.0,
        traits: p.nature.traits.as_array(),
        partner_id: p.partner_id,
        mother_id: p.mother_id,
        father_id: p.father_id,
        living_children,
        pregnant: p.pregnancy.is_some(),
        nursing,
        carried_by,
        skills: [
            (
                "Picking and digging",
                p.skills.forage_skill,
                p.talents.forage,
            ),
            ("Fishing", p.skills.fish_skill, p.talents.fish),
            ("Hunting", p.skills.hunt_skill, p.talents.hunt),
            ("Trapping", p.skills.trap_skill, p.talents.build),
            ("Building", p.skills.build_skill, p.talents.build),
            ("Firewood", p.skills.wood_skill, p.talents.wood),
            ("Making axes", p.skills.craft_skill, p.talents.craft),
        ],
        mostly: None,
        axe_known_mask: p.known(),
        axe_ideas_mask: p.ideas(),
        axe_proficiency: prof,
        lore: p.lore.clone(),
        digging_stick_worn_pct: (p.digging_stick)
            .map(|s| s.used * 100 / state.config.wild.stick_lasts_minutes.0.max(1)),
        spear_worn_pct: p
            .spear
            .map(|s| s.used * 100 / state.config.spear_lasts_minutes.0.max(1)),
        has_axe: p.axe.is_some(),
        axe_logs_left: p.axe.map_or(0, |a| a.logs_left),
        has_spare_axe: p.spare_axe.is_some(),
        gear: p.gear.clone(),
        bucket: Held::at_home(&state.foragers[p.household]),
        weapons: p.weapons.clone(),
        total_ties,
        close_ties,
        top_ties: ties_vec,
        evening: EveningDetail::of(state, p),
        active_route_line,
        remembered_ways,
    }
}

pub fn age_label(sex: Sex, age_milli: i32) -> &'static str {
    let years = age_years(age_milli);
    match (sex, years < 15) {
        (Sex::Female, true) => "Girl",
        (Sex::Male, true) => "Boy",
        (Sex::Female, false) => "Woman",
        (Sex::Male, false) => "Man",
    }
}

pub fn task_label(task: Option<TaskKind>) -> &'static str {
    match task {
        Some(TaskKind::Sleep) => "Sleeping",
        Some(TaskKind::Rest) => "Resting",
        Some(TaskKind::Walk) => "Walking",
        Some(TaskKind::Pick) => "Picking berries",
        Some(TaskKind::Nuts) => "Gathering nuts",
        Some(TaskKind::Fish) => "Fishing",
        Some(TaskKind::Swim) => "Swimming",
        Some(TaskKind::Drink) => "Drinking",
        Some(TaskKind::Gather) => "Gathering wood",
        Some(TaskKind::Cut) => "Cutting logs",
        Some(TaskKind::Make) => "Making axe",
        Some(TaskKind::Cook) => "Cooking",
        Some(TaskKind::Build) => "Building",
        Some(TaskKind::Hang) => "Hanging food to dry",
        Some(TaskKind::Trap) => "Working on a trap",
        Some(TaskKind::Skins) => "Working on a skin",
        Some(TaskKind::Leaves) => "Gathering bedding",
        Some(TaskKind::Lay) => "Laying bedding",
        Some(TaskKind::Tidy) => "Tidying the camp",
        Some(TaskKind::Store) => "Storing nuts",
        Some(TaskKind::EatStore) => "Eating from store",
        Some(TaskKind::Carried) => "Being carried",
        Some(TaskKind::Knap) => "Striking a flake",
        Some(TaskKind::Strip) => "Cutting bark or nettles",
        Some(TaskKind::Twist) => "Twisting cord",
        Some(TaskKind::Leach) => "Rinsing acorns",
        Some(TaskKind::Fill) => "Filling a bucket",
        Some(TaskKind::Tend) => "Seeing to things by the water",
        Some(TaskKind::Shape) => "Shaping wood",
        Some(TaskKind::Wait) => "Keeping still",
        Some(TaskKind::Throw) => "Throwing",
        Some(TaskKind::Butcher) => "Cutting up an animal",
        None => "Idle",
    }
}

/// Whether what they do is done at the edge of the water.
pub fn by_the_water(p: &PersonSnap) -> bool {
    match p.task {
        Some(TaskKind::Drink) => p.carrying.act != Act::AtABucket,
        task => matches!(
            task,
            Some(TaskKind::Fish | TaskKind::Leach | TaskKind::Fill | TaskKind::Swim)
        ),
    }
}

pub fn reason_label(reason: Option<ActionReason>) -> &'static str {
    match reason {
        Some(ActionReason::Drinking) => "Drinking",
        Some(ActionReason::SeekingWater) => "Seeking water",
        Some(ActionReason::DrinkingFromABucket) => "Drinking from the bucket by the fire",
        Some(ActionReason::FetchingWater) => "Going to fetch water",
        Some(ActionReason::FillingABucket) => "Filling a bucket",
        Some(ActionReason::TakingWaterHome) => "Taking water home",
        Some(ActionReason::PeelingBirch) => "Peeling a sheet of birch bark for a bucket",
        Some(ActionReason::NoKnownRoute) => "No known route",
        Some(ActionReason::GoingHome) => "Going home",
        Some(ActionReason::Sleepy) => "Tired",
        Some(ActionReason::ByTheFire) => "Sitting by the fire",
        Some(ActionReason::RestingAtHome) => "Resting at home",
        Some(ActionReason::WarmingUp) => "Warming up",
        Some(ActionReason::GoingHomeToWarmUp) => "Going home to warm up",
        Some(ActionReason::OutOfTheRain) => "Sheltering from the rain",
        Some(ActionReason::GoingToTheFire) => "Going to sit by the fire",
        Some(ActionReason::FillingALoad) => "Filling a load",
        Some(ActionReason::Satiated) => "Satiated",
        Some(ActionReason::WaitingToSwap) => "Waiting to swap",
        Some(ActionReason::TooLateToSetOut) => "Too late to set out",
        Some(ActionReason::WaitingForRegrowth) => "Waiting for regrowth",
        Some(ActionReason::Foraging) => "Foraging",
        Some(ActionReason::GatheringNuts) => "Gathering nuts",
        Some(ActionReason::DiggingRoots) => "Digging up roots",
        Some(ActionReason::PickingMushrooms) => "Picking mushrooms",
        Some(ActionReason::TakingEggs) => "Taking eggs from a nest",
        Some(ActionReason::BeingIll) => "Ill from bad mushrooms",
        Some(ActionReason::GatheringAcorns) => "Picking up acorns",
        Some(ActionReason::TakingAcornsToTheWater) => "Taking acorns to the water",
        Some(ActionReason::LeachingAcorns) => "Rinsing the bitterness out of acorns",
        Some(ActionReason::Fishing) => "Fishing",
        Some(ActionReason::Gathering) => "Gathering firewood",
        Some(ActionReason::SeekingFood) => "Seeking food",
        Some(ActionReason::SeekingWood) => "Seeking wood",
        Some(ActionReason::SeekingCompany) => "Seeking company",
        Some(ActionReason::WaitingForCompany) => "Waiting for company",
        Some(ActionReason::Exploring) => "Exploring",
        Some(ActionReason::Searching) => "Searching",
        Some(ActionReason::OutForAWalk) => "Out for a walk",
        Some(ActionReason::GoingToSwim) => "Going for a swim",
        Some(ActionReason::Swimming) => "Swimming for fun",
        Some(ActionReason::Visiting) => "Visiting another camp",
        Some(ActionReason::GoingToAskForHelp) => "Going to ask for help",
        Some(ActionReason::AskingForHelp) => "Asking for help",
        Some(ActionReason::GoingHomeToRest) => "Going home to rest",
        Some(ActionReason::WadingAshore) => "Wading ashore",
        Some(ActionReason::TakingALoadHome) => "Taking load home",
        Some(ActionReason::TakingALogHome) => "Taking log home",
        Some(ActionReason::MakingAnAxe) => "Making an axe",
        Some(ActionReason::GoingHomeToMakeAnAxe) => "Heading home to craft",
        Some(ActionReason::CuttingALog) => "Cutting a log",
        Some(ActionReason::SeekingATree) => "Seeking a tree",
        Some(ActionReason::WaitingForAnAxeBeingMade) => "Waiting for axe",
        Some(ActionReason::GoingHomeToWaitForAnAxe) => "Going home to wait",
        Some(ActionReason::PickingFoodToBuyAnAxe) => "Picking food for axe",
        Some(ActionReason::TakingFoodHomeToBuyAnAxe) => "Taking food for axe",
        Some(ActionReason::WaitingToBuyAnAxe) => "Waiting to buy axe",
        Some(ActionReason::FetchingAStone) => "Fetching stone",
        Some(ActionReason::PickingUpAStone) => "Picking up stone",
        Some(ActionReason::Practising) => "Practising",
        Some(ActionReason::GoingHomeToPractise) => "Going home to practise",
        Some(ActionReason::FetchingAStoneToPractise) => "Fetching stone to practise",
        Some(ActionReason::GatheringNutsForTheStore) => "Storing nuts",
        Some(ActionReason::TakingNutsHomeToStore) => "Carrying nuts home",
        Some(ActionReason::FetchingFoodLeftBehind) => "Fetching food from old home",
        Some(ActionReason::EatingFromTheStore) => "Eating stored nuts",
        Some(ActionReason::GoingHomeToEatFromTheStore) => "Heading home to eat",
        Some(ActionReason::GatheringFoodForTheFamily) => "Foraging for family",
        Some(ActionReason::TakingFoodHomeToTheFamily) => "Taking food home to family",
        Some(ActionReason::FetchingAChild) => "Fetching a child",
        Some(ActionReason::WaitingToBeCarried) => "Waiting to be carried",
        Some(ActionReason::Carried) => "Being carried",
        Some(ActionReason::WaitingToSetOff) => "Packed, waiting to set off",
        Some(ActionReason::MovingCamp) => "Moving to a new camp",
        Some(ActionReason::Cooking) => "Cooking",
        Some(ActionReason::TakingFishHomeToCook) => "Taking raw food home to cook",
        Some(ActionReason::FetchingWoodToCook) => "Fetching wood to cook with",
        Some(ActionReason::Building(Structure::Spit)) => "Building a cooking spit",
        Some(ActionReason::Building(Structure::Rack)) => "Building a drying rack",
        Some(ActionReason::Building(Structure::Floor)) => "Laying a floor for the store",
        Some(ActionReason::Building(Structure::Crib)) => "Putting walls round the store",
        Some(ActionReason::Building(Structure::Hut)) => "Building a shelter",
        Some(ActionReason::Building(Structure::Tray)) => "Folding a bark tray",
        Some(ActionReason::Building(Structure::Bucket)) => "Folding a bucket of birch bark",
        Some(ActionReason::Building(Structure::Strap)) => "Knotting a carrying strap",
        Some(ActionReason::Building(Structure::Spear)) => "Scraping a fishing spear to a point",
        Some(ActionReason::GoingHomeToBuild(Structure::Hut)) => "Going to build a shelter",
        Some(ActionReason::GoingHomeToBuild(Structure::Tray)) => "Going home to fold a tray",
        Some(ActionReason::GoingHomeToBuild(Structure::Bucket)) => "Going home to fold a bucket",
        Some(ActionReason::GoingHomeToBuild(Structure::Strap)) => "Going home to knot a strap",
        Some(ActionReason::GoingHomeToBuild(Structure::Spear)) => "Going home to make a spear",
        Some(ActionReason::Building(Structure::DiggingStick)) => {
            "Scraping a digging stick to a point"
        }
        Some(ActionReason::GoingHomeToBuild(Structure::DiggingStick)) => {
            "Going home to make a digging stick"
        }
        Some(ActionReason::FetchingWoodToBuild(Structure::DiggingStick)) => {
            "Fetching wood for a digging stick"
        }
        Some(ActionReason::FetchingWoodToBuild(Structure::Spear)) => "Fetching wood for a spear",
        Some(ActionReason::FetchingWoodToBuild(Structure::Hut)) => "Fetching poles for a shelter",
        Some(ActionReason::FetchingWoodToBuild(
            Structure::Tray | Structure::Strap | Structure::Bucket,
        )) => "Fetching wood to build with",
        Some(ActionReason::StrikingAFlake) => "Striking a stone flake to cut with",
        Some(ActionReason::FetchingAStoneForFlakes) => "Fetching stone for flakes",
        Some(ActionReason::PeelingSheets) => "Peeling sheets of bark for a hut",
        Some(ActionReason::TakingBarkHome) => "Taking bark home",
        Some(ActionReason::ImprovingAShelter(Tier::PostHouse)) => "Building a house on posts",
        Some(ActionReason::ImprovingAShelter(_)) => "Closing their shelter with bark",
        Some(ActionReason::GoingHomeToImprove(Tier::PostHouse)) => "Going to build a house",
        Some(ActionReason::GoingHomeToImprove(_)) => "Going to close their shelter",
        Some(ActionReason::FetchingPolesToImprove(Tier::PostHouse)) => "Fetching poles for a house",
        Some(ActionReason::FetchingPolesToImprove(_)) => "Fetching poles for a bark hut",
        Some(ActionReason::MendingAShelter(_)) => "Mending their shelter",
        Some(ActionReason::GoingHomeToMend(_)) => "Going home to mend their shelter",
        Some(ActionReason::FetchingPolesToMend(_)) => "Fetching poles to mend their shelter",
        Some(ActionReason::TakingApartAShelter) => "Taking an old shelter apart",
        Some(ActionReason::GoingToAnOldShelter) => "Going to take an old shelter apart",
        Some(ActionReason::GoingToBuryTheDead) => "Going to bury someone",
        Some(ActionReason::CarryingTheDead) => "Carrying someone to their grave",
        Some(ActionReason::DiggingAGrave) => "Digging a grave",
        Some(ActionReason::CoveringTheDead) => "Covering someone with branches and earth",
        Some(ActionReason::GoingToAGrave) => "Going to a grave",
        Some(ActionReason::StandingAtAGrave) => "Standing at a grave",
        Some(ActionReason::PeelingBark) => "Peeling bark to tie with",
        Some(ActionReason::CuttingNettles) => "Cutting nettles for cord",
        Some(ActionReason::TwistingCord) => "Twisting cord",
        Some(ActionReason::GoingHomeToTwistCord) => "Going home to twist cord",
        Some(ActionReason::GoingHomeToBuild(Structure::Spit)) => "Going home to build a spit",
        Some(ActionReason::GoingHomeToBuild(Structure::Rack)) => "Going home to build a rack",
        Some(ActionReason::GoingHomeToBuild(Structure::Floor)) => "Going home to lay a floor",
        Some(ActionReason::GoingHomeToBuild(Structure::Crib)) => "Going home to wall in the store",
        Some(ActionReason::FetchingWoodToBuild(Structure::Spit)) => "Fetching wood for a spit",
        Some(ActionReason::FetchingWoodToBuild(Structure::Rack)) => "Fetching wood for a rack",
        Some(ActionReason::FetchingWoodToBuild(Structure::Floor)) => "Fetching wood for a floor",
        Some(ActionReason::FetchingWoodToBuild(Structure::Crib)) => {
            "Fetching wood to wall in the store"
        }
        Some(ActionReason::FishingToDry) => "Fishing to dry some for the store",
        Some(ActionReason::HangingFish) => "Hanging food up to dry",
        Some(ActionReason::GoingToBuildATrap) => "Going to build a trap",
        Some(ActionReason::BuildingATrap) => "Building a trap",
        Some(ActionReason::CheckingTraps) => "Checking their traps",
        Some(ActionReason::Making(SetKind::Basket)) => "Weaving a basket trap",
        Some(ActionReason::Making(SetKind::Net)) => "Knotting a net",
        Some(ActionReason::Making(SetKind::Nooses)) => "Tying nooses for ducks",
        Some(ActionReason::GoingToSet(SetKind::Basket)) => "Going to set a basket trap",
        Some(ActionReason::GoingToSet(SetKind::Net)) => "Going to set a net",
        Some(ActionReason::GoingToSet(SetKind::Nooses)) => "Going to set nooses for ducks",
        Some(ActionReason::Setting(SetKind::Basket)) => "Setting a basket trap",
        Some(ActionReason::Setting(SetKind::Net)) => "Setting a net",
        Some(ActionReason::Setting(SetKind::Nooses)) => "Setting nooses for ducks",
        Some(ActionReason::CheckingSets) => "Going to see what they have caught",
        Some(ActionReason::Emptying(SetKind::Basket)) => "Emptying a basket trap",
        Some(ActionReason::Emptying(SetKind::Net)) => "Emptying and mending a net",
        Some(ActionReason::Emptying(SetKind::Nooses)) => "Looking over their nooses",
        Some(ActionReason::SettingATrap) => "Setting a trap again",
        Some(ActionReason::SkinningAHare) => "Skinning a hare",
        Some(ActionReason::ScrapingASkin) => "Scraping a skin clean",
        Some(ActionReason::SofteningASkin) => "Rubbing a skin soft",
        Some(ActionReason::MakingClothes(making)) => match making {
            Making::CleanHide => "Scraping a deer hide clean",
            Making::SoftHide => "Rubbing a deer hide soft",
            Making::Awl => "Grinding an awl out of bone",
            Making::Needle => "Making a needle out of bone",
            Making::Thread => "Rolling thread out of sinew",
            Making::Sew(Garment::Cape, _) => "Making a cape",
            Making::Sew(Garment::Leggings, _) => "Sewing leggings",
            Making::Sew(Garment::Shoes, _) => "Sewing shoes",
            Making::Sew(Garment::Tunic, _) => "Sewing a tunic",
        },
        Some(ActionReason::GatheringLeaves) => "Gathering leaves or bracken for a bed or a shelter",
        Some(ActionReason::TakingLeavesHome) => "Taking bedding home",
        Some(ActionReason::StackingWood) => "Stacking the wood lying about",
        Some(ActionReason::BringingThingsIn) => "Carrying things in out of the rain",
        Some(ActionReason::GoingToStackWood) => "Going to stack wood lying about",
        Some(ActionReason::ClearingTheCamp) => "Clearing the ground round the fire",
        Some(ActionReason::LayingALog) => "Laying a log to sit on by the fire",
        Some(ActionReason::GoingToCare) => "Going to look after the camp",
        Some(ActionReason::MakingABed) => "Making a bed",
        Some(ActionReason::CoveringTheHut) => "Covering the shelter",
        Some(ActionReason::CuttingAPole) => "Cutting a pole for a spear",
        Some(ActionReason::MakingASpear) => "Making a spear",
        Some(ActionReason::GoingHomeToMakeASpear) => "Going home to make a spear",
        Some(ActionReason::CuttingAStave) => "Cutting a stave for a bow",
        Some(ActionReason::MakingABow) => "Making a bow",
        Some(ActionReason::CuttingShafts) => "Cutting shoots for arrows",
        Some(ActionReason::MakingAnArrow) => "Making an arrow",
        Some(ActionReason::GoingHomeToMakeABow) => "Going home to work on a bow or arrows",
        Some(ActionReason::LookingForDeer) => "Looking for deer and their tracks",
        Some(ActionReason::StalkingDeer) => "Creeping up on deer",
        Some(ActionReason::StalkingAHare) => "Creeping up on a hare",
        Some(ActionReason::GoingToWaitForDeer) => "Going to lie in wait for deer",
        Some(ActionReason::WaitingForDeer) => "Lying in wait for deer",
        Some(ActionReason::DrivingDeer) => "Driving deer towards the others",
        Some(ActionReason::ThrowingASpear) => "Throwing a spear",
        Some(ActionReason::PractisingThrows) => "Practising with a spear",
        Some(ActionReason::FetchingASpear) => "Fetching a thrown spear",
        Some(ActionReason::ShootingAnArrow) => "Shooting an arrow",
        Some(ActionReason::PractisingShooting) => "Practising with a bow",
        Some(ActionReason::FetchingAnArrow) => "Fetching an arrow",
        Some(ActionReason::FollowingATrail) => "Following a wounded deer",
        Some(ActionReason::SearchingForATrail) => "Searching for a lost trail",
        Some(ActionReason::PickingUpAHare) => "Picking up a hare they hit",
        Some(ActionReason::GoingToACarcass) => "Going to a dead deer",
        Some(ActionReason::CuttingUpADeer) => "Cutting up a deer",
        Some(ActionReason::CarryingMeatHome) => "Carrying meat home",
        None => "—",
    }
}

pub fn death_cause_label(cause: DeathCause) -> &'static str {
    match cause {
        DeathCause::Starvation => "Starvation",
        DeathCause::Dehydration => "Dehydration",
        DeathCause::StarvationAndDehydration => "Starvation & Dehydration",
        DeathCause::Illness => "Illness",
        DeathCause::Poisoning => "Poisonous mushrooms",
        DeathCause::Cold => "Cold",
    }
}

/// Unused-config guard helper ensuring `ValleyConfig` stays referenced cleanly.
#[allow(dead_code)]
pub fn _config_check(_c: &ValleyConfig) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::RunSettings;
    use valley_core::engine::create_valley_with_shore;
    use valley_core::units::Cm;

    #[test]
    fn trails_follow_the_ground_over_its_creases() {
        const HALF_CM: f32 = 50_000.0;
        let cfg = RunSettings {
            world_km: 1,
            founders: 4,
            ..RunSettings::default()
        }
        .to_valley_config()
        .expect("valid");
        let state = create_valley_with_shore(cfg, false).expect("valley");
        let mesh = &state.nav.mesh;
        let mut ground = Ground::new(mesh, HALF_CM);
        let (mut buried, mut all, mut points) = (0, 0, 0);
        for i in 1..100 {
            let end = |x: i32, y: i32| PointCm::new(Cm(x), Cm(y));
            let (a, b) = (end(i * 1_000, 2_000), end(98_000 - i * 900, 97_000));
            let mut line = Vec::new();
            push_draped_segment_cm(mesh, HALF_CM, &mut line, a, b, 12, false);
            points += line.len();
            for ends in line.windows(2) {
                let [a, b] = [ends[0], ends[1]].map(Vec3::from_array);
                for k in 1..8 {
                    let p = a.lerp(b, k as f32 / 8.0);
                    all += 1;
                    buried += usize::from(p.y < ground.height(p.x, p.z));
                }
            }
        }
        println!("{buried} of {all} buried, {points} points for 99 lines");
        assert!(buried * 1_000 < all, "{buried} of {all} points are buried");
    }
}
