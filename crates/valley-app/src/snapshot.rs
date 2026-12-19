//! Compact immutable world geometry and live simulation snapshots shared between
//! the background simulation thread and the egui/wgpu rendering thread.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::Vec3;
use valley_core::calendar::{day_of, in_window, minute_of_day, season_of, year_of};
use valley_core::config::ValleyConfig;
use valley_core::engine::{DaySummary, DeathCause, ValleyState};
use valley_core::food::carried_by_food;
use valley_core::growth::{age_milli, age_years};
use valley_core::mesh::{GROUND_AREA, GroundMesh, LAKE_AREA, RIVER_AREA, mesh_height, triangle_at};
use valley_core::nature::Sex;
use valley_core::places::{CropClass, capacity_of};
use valley_core::routes::NavMap;
use valley_core::skills::knows;
use valley_core::stores::{store_days, store_kcal};
use valley_core::tasks::{ActionReason, RoutePath, TaskKind, load_kg, load_of, position_at_map};
use valley_core::terrain::{DIRT, STONE};
use valley_core::units::PointCm;
use valley_core::view::PlaceKind;

use crate::camera::Camera;
use crate::metrics::{buffer_days, gini_coefficient, group_concentration, min_median_max};
use crate::season::{SkyParams, visual_hash01};

/// Minimap texture resolution (baked once per run).
pub const MINIMAP_SIZE: usize = 256;

/// One static terrain or water triangle vertex in centered world metres.
#[derive(Debug, Clone, Copy)]
pub struct RawTri {
    pub p0: [f32; 3],
    pub p1: [f32; 3],
    pub p2: [f32; 3],
    pub color: [f32; 3],
    /// `0.0` = grass (tinted by season), `1.0` = dirt/stone/outside, `2.0` = water.
    pub kind: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct PlaceSubInstance {
    pub world_pos: [f32; 3],
    pub yaw_rad: f32,
    pub scale_xz: f32,
    pub scale_y: f32,
    /// Used for wood stands so groves can mix pine and birch cleanly.
    pub is_birch: bool,
}

#[derive(Debug, Clone)]
pub struct PlaceStatic {
    pub kind: PlaceKind,
    pub world_pos: [f32; 3],
    /// Precomputed natural sub-plant offsets sampled onto the exact terrain surface.
    pub sub_instances: Vec<PlaceSubInstance>,
}

/// Static world data sent once when a run starts or restarts.
pub struct StaticWorld {
    pub run_id: u64,
    pub valley_size_m: f32,
    pub half_cm: f32,
    pub mean_height_m: f32,
    pub hut_logs_max: i32,
    pub sky: SkyParams,
    /// Immutable navigation mesh shared zero-copy from `ValleyState` for terrain draping.
    pub nav: Arc<NavMap>,
    pub triangles: Vec<RawTri>,
    pub places: Vec<PlaceStatic>,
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
}

#[derive(Debug, Clone)]
pub struct PersonSnap {
    pub id: usize,
    pub world_pos: [f32; 3],
    pub hearth_pos: [f32; 3],
    pub ground_normal: [f32; 3],
    pub facing_xz: [f32; 2],
    /// When resting/sleeping inside or beside a hut, aligns head `-door_dir` / feet `+door_dir`.
    pub shelter_door_dir: Option<[f32; 3]>,
    pub task: Option<TaskKind>,
    pub group_id: Option<usize>,
    pub height_cm: i32,
    pub weight_kg: i32,
    pub carried_by: Option<usize>,
    pub walking: bool,
    pub route: Option<RouteMotion>,
    pub store_kcal: i64,
    pub sex: Sex,
    pub age_years: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct GroupSnap {
    pub id: usize,
    pub flag_pos: [f32; 3],
    pub fire_lit: bool,
    pub fire_wood_kg: i32,
    pub living_members: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct HutSnap {
    pub builder_id: usize,
    pub world_pos: [f32; 3],
    pub normal: [f32; 3],
    pub door_dir: [f32; 3],
    pub logs: i32,
    pub abandoned: bool,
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
    pub load_kg: i32,
    pub load_cap_kg: i32,
    pub carried_food_kcal: i64,
    pub carried_wood_kg: i32,
    pub store_kcal: i64,
    pub store_days: i64,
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
    pub forage_skill: i32,
    pub wood_skill: i32,
    pub craft_skill: i32,
    pub forage_talent: i32,
    pub wood_talent: i32,
    pub craft_talent: i32,
    pub axe_known_mask: u32,
    pub axe_ideas_mask: u32,
    pub axe_proficiency: [i32; 3],
    pub has_axe: bool,
    pub axe_logs_left: i32,
    pub has_spare_axe: bool,
    pub total_ties: usize,
    pub close_ties: usize,
    pub top_ties: Vec<TieSummary>,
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
    pub wood: f32,
    pub craft: f32,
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
    /// Place food/wood/log/stone fill fractions aligned with `StaticWorld::places`.
    pub place_fill: Vec<f32>,
    /// Active route polylines across all walking persons (capped for fast high-speed trails).
    pub active_trails: Vec<Vec<[f32; 3]>>,
    pub followed: Option<FollowedDetail>,
    pub tie_edges: Vec<TieEdge>,
    pub skill_points: Vec<SkillPoint>,
    pub history: Vec<MacroDay>,
    pub latest_gini: f64,
    pub latest_buffer_days: f64,
    pub latest_top_share: f64,
    pub total_swaps: i64,
    pub total_axe_sales: i64,
    pub total_stored_kcal: i64,
}

pub fn extract_static_world(run_id: u64, state: &ValleyState) -> StaticWorld {
    let mesh = &state.nav.mesh;
    let size_cm = state.config.valley_size_cm.0.max(1);
    let half_cm = size_cm as f32 * 0.5;
    let valley_size_m = size_cm as f32 * 0.01;

    let mut h_sum = 0.0_f64;
    let mut h_count = 0_usize;
    let mut triangles = Vec::with_capacity(mesh.triangles);
    let tri_ground = &state.nav.ground;

    for t in 0..mesh.triangles {
        let i0 = mesh.tv[3 * t] as usize;
        let i1 = mesh.tv[3 * t + 1] as usize;
        let i2 = mesh.tv[3 * t + 2] as usize;

        let area = mesh.area[t];
        let is_water = area == LAKE_AREA || area == RIVER_AREA;

        let p0 = Camera::cm_to_world(mesh.vx[i0], mesh.vh[i0], mesh.vy[i0], half_cm);
        let p1 = Camera::cm_to_world(mesh.vx[i1], mesh.vh[i1], mesh.vy[i1], half_cm);
        let p2 = Camera::cm_to_world(mesh.vx[i2], mesh.vh[i2], mesh.vy[i2], half_cm);

        if !is_water {
            h_sum += (p0.y + p1.y + p2.y) as f64;
            h_count += 3;
        }

        let (color, kind) = if is_water {
            let avg_depth_m =
                ((mesh.vdepth[i0] + mesh.vdepth[i1] + mesh.vdepth[i2]) as f32 / 3.0) * 0.01;
            let dt = (avg_depth_m / 4.2).clamp(0.0, 1.0);
            let col = [
                lerp(
                    crate::season::WATER_SHALLOW[0],
                    crate::season::WATER_DEEP[0],
                    dt,
                ),
                lerp(
                    crate::season::WATER_SHALLOW[1],
                    crate::season::WATER_DEEP[1],
                    dt,
                ),
                lerp(
                    crate::season::WATER_SHALLOW[2],
                    crate::season::WATER_DEEP[2],
                    dt,
                ),
            ];
            (col, 2.0)
        } else {
            let g = tri_ground.get(t).copied().unwrap_or(mesh.ground[t]);
            let jitter = (visual_hash01(t as u32) - 0.5) * 0.06;
            match g {
                DIRT => (tint_jitter(crate::season::DIRT_BASE, jitter), 1.0),
                STONE => (tint_jitter(crate::season::STONE_BASE, jitter), 1.0),
                _ => (tint_jitter(crate::season::GRASS_BASE, jitter), 0.0),
            }
        };

        triangles.push(RawTri {
            p0: p0.to_array(),
            p1: p1.to_array(),
            p2: p2.to_array(),
            color,
            kind,
        });
    }

    let mean_height_m = if h_count > 0 {
        (h_sum / h_count as f64) as f32
    } else {
        0.0
    };

    // Add outer landscape skirt apron so horizon looks grounded from low camera pitches.
    let half_m = valley_size_m * 0.5;
    let outer_m = valley_size_m * 3.5;
    let skirt_y = mean_height_m - 2.0;
    let skirt_col = crate::season::OUTSIDE_BASE;
    let skirt_quads = [
        (
            [-outer_m, skirt_y, -outer_m],
            [outer_m, skirt_y, -outer_m],
            [outer_m, skirt_y, -half_m],
            [-outer_m, skirt_y, -half_m],
        ),
        (
            [-outer_m, skirt_y, half_m],
            [outer_m, skirt_y, half_m],
            [outer_m, skirt_y, outer_m],
            [-outer_m, skirt_y, outer_m],
        ),
        (
            [-outer_m, skirt_y, -half_m],
            [-half_m, skirt_y, -half_m],
            [-half_m, skirt_y, half_m],
            [-outer_m, skirt_y, half_m],
        ),
        (
            [half_m, skirt_y, -half_m],
            [outer_m, skirt_y, -half_m],
            [outer_m, skirt_y, half_m],
            [half_m, skirt_y, half_m],
        ),
    ];
    for (a, b, c, d) in skirt_quads {
        triangles.push(RawTri {
            p0: a,
            p1: c,
            p2: b,
            color: skirt_col,
            kind: 1.0,
        });
        triangles.push(RawTri {
            p0: a,
            p1: d,
            p2: c,
            color: skirt_col,
            kind: 1.0,
        });
    }

    let pt = &state.layout.places;
    let mut places = Vec::with_capacity(pt.count);
    for id in 0..pt.count {
        let kind = pt.kind[id];
        let h_cm = state.place_heights.get(id).copied().unwrap_or(0);
        let wp = Camera::cm_to_world(pt.x[id], h_cm, pt.y[id], half_cm);
        let radius_m = (pt.radius_cm[id] as f32 * 0.01).max(1.5);
        let is_birch = visual_hash01((id as u32).wrapping_mul(37_199) ^ state.config.seed) > 0.48;
        let sub_count = match kind {
            PlaceKind::BerryThicket => 4usize,
            PlaceKind::HazelThicket => 4usize,
            PlaceKind::WoodStand => 5usize,
            PlaceKind::StoneOutcrop => 3usize,
        };
        let max_spread_m = match kind {
            PlaceKind::WoodStand => radius_m * 0.48,
            PlaceKind::HazelThicket => radius_m * 0.42,
            PlaceKind::BerryThicket => radius_m * 0.42,
            PlaceKind::StoneOutcrop => radius_m * 0.38,
        };
        let mut sub_instances = Vec::with_capacity(sub_count);
        for si in 0..sub_count {
            let hash_base = (id as u32)
                .wrapping_mul(16_645)
                .wrapping_add((si as u32).wrapping_mul(1_013_904))
                ^ state.config.seed;
            let (ox_m, oz_m) = if si == 0 {
                (0.0, 0.0)
            } else {
                let ang = (si as f32 / (sub_count - 1) as f32) * std::f32::consts::TAU
                    + visual_hash01(hash_base ^ 0x2c1b) * 1.1;
                let r_frac = 0.48 + 0.50 * visual_hash01(hash_base ^ 0x9e37);
                (
                    ang.cos() * max_spread_m * r_frac,
                    ang.sin() * max_spread_m * r_frac,
                )
            };
            let sx_cm = (pt.x[id] as f32 + ox_m * 100.0).round() as i32;
            let sy_cm = (pt.y[id] as f32 + oz_m * 100.0).round() as i32;
            let sh_cm = mesh_height(mesh, sx_cm, sy_cm);
            let swp = Camera::cm_to_world(sx_cm, sh_cm, sy_cm, half_cm);
            let syaw = visual_hash01(hash_base ^ 0x71ad) * std::f32::consts::TAU;
            let sv = visual_hash01(hash_base ^ 0x43f1);
            let (scale_xz, scale_y) = match kind {
                PlaceKind::BerryThicket => (0.90 + sv * 0.38, 0.85 + sv * 0.32),
                PlaceKind::HazelThicket => (0.86 + sv * 0.32, 0.84 + sv * 0.30),
                PlaceKind::WoodStand => (0.82 + sv * 0.36, 0.80 + sv * 0.44),
                PlaceKind::StoneOutcrop => (0.78 + sv * 0.46, 0.72 + sv * 0.42),
            };
            let sub_birch = if kind == PlaceKind::WoodStand {
                if si == 0 {
                    is_birch
                } else {
                    let mix = visual_hash01(hash_base ^ 0x11c7);
                    if is_birch { mix > 0.25 } else { mix > 0.78 }
                }
            } else {
                is_birch
            };
            sub_instances.push(PlaceSubInstance {
                world_pos: swp.to_array(),
                yaw_rad: syaw,
                scale_xz,
                scale_y,
                is_birch: sub_birch,
            });
        }
        places.push(PlaceStatic {
            kind,
            world_pos: wp.to_array(),
            sub_instances,
        });
    }

    let minimap_rgba = bake_minimap(state, size_cm);

    StaticWorld {
        run_id,
        valley_size_m,
        half_cm,
        mean_height_m,
        hut_logs_max: state.config.hut_logs.max(1),
        sky: SkyParams::from_config(&state.config),
        nav: Arc::clone(&state.nav),
        triangles,
        places,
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

/// Exact `+Y`-upward triangle normal in world space at `(x_cm, y_cm)`.
pub fn triangle_normal_world(mesh: &GroundMesh, half_cm: f32, x_cm: i32, y_cm: i32) -> [f32; 3] {
    let Some(t) = triangle_at(
        mesh,
        x_cm.clamp(0, mesh.size_cm.0),
        y_cm.clamp(0, mesh.size_cm.0),
    ) else {
        return [0.0, 1.0, 0.0];
    };
    let i0 = mesh.tv[3 * t] as usize;
    let i1 = mesh.tv[3 * t + 1] as usize;
    let i2 = mesh.tv[3 * t + 2] as usize;
    let p0 = Camera::cm_to_world(mesh.vx[i0], mesh.vh[i0], mesh.vy[i0], half_cm);
    let p1 = Camera::cm_to_world(mesh.vx[i1], mesh.vh[i1], mesh.vy[i1], half_cm);
    let p2 = Camera::cm_to_world(mesh.vx[i2], mesh.vh[i2], mesh.vy[i2], half_cm);
    let mut n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y);
    if n.y < 0.0 {
        n = -n;
    }
    n.to_array()
}

/// Push a ground-hugging polyline segment subdivided every ~10 m with exact `mesh_height + lift_cm`.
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
    let steps = (dist_cm / 1_000.0).ceil().clamp(1.0, 16.0) as usize;
    let start_i = usize::from(skip_first);
    for i in start_i..=steps {
        let t = i as f32 / steps as f32;
        let x = (a.x.0 as f32 + dx * t).round() as i32;
        let y = (a.y.0 as f32 + dy * t).round() as i32;
        let h = mesh_height(mesh, x, y);
        out.push(Camera::cm_to_world(x, h + lift_cm, y, half_cm).to_array());
    }
}

fn route_motion_from_path(
    state: &ValleyState,
    half_cm: f32,
    route_path: &RoutePath,
    origin_minute: i64,
    max_points: usize,
) -> RouteMotion {
    let total_segs = route_path.segments.len();
    let step = (total_segs / max_points.max(1)).max(1);
    let mut points = Vec::with_capacity((total_segs / step) + 2);
    let mut accum_tu = 0i64;
    if let Some(first) = route_path.segments.first() {
        let h = mesh_height(&state.nav.mesh, first.start.x.0, first.start.y.0);
        points.push((
            Camera::cm_to_world(first.start.x.0, h, first.start.y.0, half_cm).to_array(),
            0.0,
        ));
    }
    for (idx, seg) in route_path.segments.iter().enumerate() {
        accum_tu += seg.time_units;
        if idx % step == step - 1 || idx + 1 == total_segs {
            let h = mesh_height(&state.nav.mesh, seg.end.x.0, seg.end.y.0);
            let mins = accum_tu as f64 / valley_core::body::TIME_UNITS_PER_MINUTE as f64;
            points.push((
                Camera::cm_to_world(seg.end.x.0, h, seg.end.y.0, half_cm).to_array(),
                mins,
            ));
        }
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
        ..MacroDay::default()
    }
}

/// People whose body energy would run out within about a week without food.
fn hungry(energy_kcal: &[f64]) -> f64 {
    energy_kcal.iter().filter(|&&e| e < 15_000.0).count() as f64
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
    let stores: Vec<f64> = alive.iter().map(|p| store_kcal(&p.store) as f64).collect();
    let energy: Vec<f64> = alive.iter().map(|p| p.energy_kcal.0 as f64).collect();
    let (energy_min, energy_median, energy_max) = min_median_max(&energy);
    let living = alive.len() as f64;
    let stored: f64 = stores.iter().sum();
    let under_15 = alive
        .iter()
        .filter(|p| age_years(age_milli(&state.config, p.birth_minute, state.minute)) < 15)
        .count() as f64;
    let plants: i64 = state.food_stock.iter().map(|&v| i64::from(v.max(0))).sum();
    let groups = state
        .groups
        .iter()
        .filter(|g| g.dissolved_minute.is_none())
        .filter(|g| alive.iter().any(|p| p.group_id == Some(g.id)))
        .count();
    let whole_huts = state
        .huts
        .iter()
        .filter(|h| h.abandoned_minute.is_none() && h.logs >= state.config.hut_logs)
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
        known: count_knowers(alive.iter().map(|p| p.known)),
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

pub fn extract_live_snapshot(
    state: &ValleyState,
    half_cm: f32,
    followed_id: Option<usize>,
    actual_days_per_sec: f64,
    history: &mut HistoryCache,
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
                    let rm = route_motion_from_path(state, half_cm, rp, origin, 28);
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

        persons.push(PersonSnap {
            id: p.id,
            world_pos,
            hearth_pos,
            ground_normal: [0.0, 1.0, 0.0],
            facing_xz,
            shelter_door_dir: None,
            task: task_kind,
            group_id: p.group_id,
            height_cm: p.nature.height_cm.0,
            weight_kg: p.nature.weight_kg.0,
            carried_by,
            walking,
            route,
            store_kcal: sk,
            sex: p.nature.sex,
            age_years: am as f32 / 1_000.0,
        });

        skill_points.push(SkillPoint {
            id: p.id,
            group_id: p.group_id,
            age_years: am as f32 / 1_000.0,
            forage: p.skills.forage_skill.max(0) as f32,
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
            living_members,
        });
    }

    let mut huts = Vec::with_capacity(state.huts.len());
    let mut whole_huts = 0usize;
    let mut hut_door_by_builder: BTreeMap<usize, ([f32; 3], [f32; 3])> = BTreeMap::new();
    for h in &state.huts {
        let abandoned = h.abandoned_minute.is_some();
        if !abandoned && h.logs >= state.config.hut_logs {
            whole_huts += 1;
        }
        let y_cm = mesh_height(mesh, h.position.x.0, h.position.y.0);
        let world_pos = Camera::cm_to_world(h.position.x.0, y_cm, h.position.y.0, half_cm);
        let normal = triangle_normal_world(mesh, half_cm, h.position.x.0, h.position.y.0);
        let n_vec = Vec3::from_array(normal);
        // Point the open shelter doorway directly toward the builder's campfire (or nearest active fire).
        let fire_pos = state
            .foragers
            .get(h.builder_id)
            .and_then(|b| b.group_id)
            .and_then(|gid| group_flag_by_id.get(&gid).copied())
            .or_else(|| {
                groups
                    .iter()
                    .min_by(|a, b| {
                        let da = Vec3::from_array(a.flag_pos).distance_squared(world_pos);
                        let db = Vec3::from_array(b.flag_pos).distance_squared(world_pos);
                        da.total_cmp(&db)
                    })
                    .map(|g| g.flag_pos)
            });
        let raw_dir = match fire_pos {
            Some(fp) => Vec3::new(fp[0] - world_pos.x, 0.0, fp[2] - world_pos.z),
            None => Vec3::Z,
        };
        let proj = raw_dir - n_vec * raw_dir.dot(n_vec);
        let door_dir = proj.normalize_or(Vec3::Z).to_array();
        if !abandoned && h.logs > 0 {
            hut_door_by_builder.insert(h.builder_id, (world_pos.to_array(), door_dir));
        }
        huts.push(HutSnap {
            builder_id: h.builder_id,
            world_pos: world_pos.to_array(),
            normal,
            door_dir,
            logs: h.logs,
            abandoned,
        });
    }

    // Backfill each person's exact ground normal, facing direction, and shelter orientation.
    for p in &mut persons {
        let px_cm = (p.world_pos[0] * 100.0 + half_cm).round() as i32;
        let py_cm = (p.world_pos[2] * 100.0 + half_cm).round() as i32;
        p.ground_normal = triangle_normal_world(mesh, half_cm, px_cm, py_cm);

        if let Some((hpos, door_dir)) = hut_door_by_builder.get(&p.id)
            && Vec3::from_array(p.world_pos).distance_squared(Vec3::from_array(*hpos)) < 2.25
        {
            p.shelter_door_dir = Some(*door_dir);
            p.facing_xz = [door_dir[0], door_dir[2]];
        } else if let Some(parent_door) = state.foragers.get(p.id).and_then(|f| {
            [f.mother_id, f.father_id]
                .into_iter()
                .flatten()
                .find_map(|pid| {
                    hut_door_by_builder.get(&pid).and_then(|(hp, dd)| {
                        (Vec3::from_array(p.world_pos).distance_squared(Vec3::from_array(*hp))
                            < 2.25)
                            .then_some(*dd)
                    })
                })
        }) {
            p.shelter_door_dir = Some(parent_door);
            p.facing_xz = [parent_door[0], parent_door[2]];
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

    let pt = &state.layout.places;
    let mut place_fill = Vec::with_capacity(pt.count);
    for id in 0..pt.count {
        let fill = match pt.kind[id] {
            PlaceKind::BerryThicket | PlaceKind::HazelThicket => {
                let cap = capacity_of(&state.config, pt.kind[id]).max(1) as f32;
                (state.food_stock[id] as f32 / cap).clamp(0.0, 1.0)
            }
            PlaceKind::WoodStand => {
                let w_cap = state.config.stand_wood_kg.0.max(1) as f32;
                let l_cap = state.config.stand_logs.max(1) as f32;
                let wf = state.wood_stock[id] as f32 / w_cap;
                let lf = state.log_stock[id] as f32 / l_cap;
                (0.45 * wf + 0.55 * lf).clamp(0.0, 1.0)
            }
            PlaceKind::StoneOutcrop => {
                let cap = state.config.outcrop_stones.max(1) as f32;
                (state.stone_stock[id] as f32 / cap).clamp(0.0, 1.0)
            }
        };
        place_fill.push(fill);
    }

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
        total_huts: huts.iter().filter(|h| !h.abandoned).count(),
        actual_days_per_sec,
        persons,
        groups,
        huts,
        place_fill,
        active_trails,
        followed,
        tie_edges,
        skill_points,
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
    let food = carried_by_food(&p.carried);
    let carried_total = food.berries + food.nuts + food.fish;
    let actor = p.task_actor();
    let ld = load_of(&actor);
    let cur_load_kg = load_kg(&state.config, &ld).0;
    let sk = store_kcal(&p.store);
    let s_days = store_days(&state.config, p.nature.weight_kg, &p.store);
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
        load_kg: cur_load_kg,
        load_cap_kg: p.nature.load_capacity_kg.0.max(1),
        carried_food_kcal: carried_total,
        carried_wood_kg: p.wood.0,
        store_kcal: sk,
        store_days: s_days,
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
        forage_skill: p.skills.forage_skill,
        wood_skill: p.skills.wood_skill,
        craft_skill: p.skills.craft_skill,
        forage_talent: p.talents.forage,
        wood_talent: p.talents.wood,
        craft_talent: p.talents.craft,
        axe_known_mask: p.known,
        axe_ideas_mask: p.ideas,
        axe_proficiency: prof,
        has_axe: p.axe.is_some(),
        axe_logs_left: p.axe.map_or(0, |a| a.logs_left),
        has_spare_axe: p.spare_axe.is_some(),
        total_ties,
        close_ties,
        top_ties: ties_vec,
        active_route_line,
        remembered_ways,
    }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn tint_jitter(base: [f32; 3], delta: f32) -> [f32; 3] {
    [
        (base[0] + delta).clamp(0.0, 1.0),
        (base[1] + delta * 0.9).clamp(0.0, 1.0),
        (base[2] + delta * 0.7).clamp(0.0, 1.0),
    ]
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
        Some(TaskKind::Drink) => "Drinking",
        Some(TaskKind::Gather) => "Gathering wood",
        Some(TaskKind::Cut) => "Cutting logs",
        Some(TaskKind::Make) => "Making axe",
        Some(TaskKind::Store) => "Storing nuts",
        Some(TaskKind::EatStore) => "Eating from store",
        Some(TaskKind::Carried) => "Being carried",
        None => "Idle",
    }
}

pub fn reason_label(reason: Option<ActionReason>) -> &'static str {
    match reason {
        Some(ActionReason::Drinking) => "Drinking",
        Some(ActionReason::SeekingWater) => "Seeking water",
        Some(ActionReason::NoKnownRoute) => "No known route",
        Some(ActionReason::GoingHome) => "Going home",
        Some(ActionReason::Night) => "Night",
        Some(ActionReason::FillingALoad) => "Filling a load",
        Some(ActionReason::Satiated) => "Satiated",
        Some(ActionReason::WaitingToSwap) => "Waiting to swap",
        Some(ActionReason::TooLateToSetOut) => "Too late to set out",
        Some(ActionReason::WaitingForRegrowth) => "Waiting for regrowth",
        Some(ActionReason::Foraging) => "Foraging",
        Some(ActionReason::GatheringNuts) => "Gathering nuts",
        Some(ActionReason::Fishing) => "Fishing",
        Some(ActionReason::Gathering) => "Gathering firewood",
        Some(ActionReason::SeekingFood) => "Seeking food",
        Some(ActionReason::SeekingWood) => "Seeking wood",
        Some(ActionReason::SeekingCompany) => "Seeking company",
        Some(ActionReason::WaitingForCompany) => "Waiting for company",
        Some(ActionReason::Exploring) => "Exploring",
        Some(ActionReason::Searching) => "Searching",
        Some(ActionReason::OutForAWalk) => "Out for a walk",
        Some(ActionReason::GoingHomeToRest) => "Going home to rest",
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
        Some(ActionReason::EatingFromTheStore) => "Eating stored nuts",
        Some(ActionReason::GoingHomeToEatFromTheStore) => "Heading home to eat",
        Some(ActionReason::GatheringFoodForTheFamily) => "Foraging for family",
        Some(ActionReason::WaitingToBeCarried) => "Waiting to be carried",
        Some(ActionReason::Carried) => "Being carried",
        None => "—",
    }
}

pub fn death_cause_label(cause: DeathCause) -> &'static str {
    match cause {
        DeathCause::Starvation => "Starvation",
        DeathCause::Dehydration => "Dehydration",
        DeathCause::StarvationAndDehydration => "Starvation & Dehydration",
        DeathCause::Illness => "Illness",
    }
}

/// Unused-config guard helper ensuring `ValleyConfig` stays referenced cleanly.
#[allow(dead_code)]
pub fn _config_check(_c: &ValleyConfig) {}
