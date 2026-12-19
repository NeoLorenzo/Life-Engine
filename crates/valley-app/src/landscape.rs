//! Static scenery built once per run from the engine's ground mesh: smooth-shaded ground and water,
//! hills past the valley edge, and background woodland.
//!
//! The woodland is drawn by the observer only. People can use the engine's own thickets, stands and
//! outcrops, and those keep open glades here so that they stay easy to pick out.

use glam::{Vec2, Vec3};
use valley_core::mesh::{GROUND_AREA, GroundMesh, mesh_height, triangle_at};
use valley_core::routes::NavMap;
use valley_core::terrain::{DIRT, GRASS, STONE};

use crate::camera::Camera;
use crate::geometry::TERRAIN_FLOATS_PER_VERT;
use crate::season::visual_hash01;

/// Vertex kinds read by `fs_terrain`.
const LAND: f32 = 0.0;
const WATER: f32 = 2.0;

/// Side of a culling chunk of plants.
const CHUNK_M: f32 = 250.0;
/// How far scenery plants reach past the valley edge.
const FRINGE_M: f32 = 500.0;
/// Average spacing of the jittered grid that plants are drawn from.
const PLANT_SPACING_M: f32 = 7.0;
pub const PLANT_FLOATS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plant {
    Pine = 0,
    Birch = 1,
    Broadleaf = 2,
    Reed = 3,
}
pub const PLANT_KINDS: usize = 4;

#[derive(Debug, Clone, Copy)]
pub struct PlantChunk {
    pub center: Vec3,
    pub radius: f32,
    /// `(first instance, count)` per [`Plant`].
    pub ranges: [(u32, u32); PLANT_KINDS],
}

#[derive(Debug, Clone, Default)]
pub struct Woodland {
    /// `x, y, z, yaw, width scale, height scale, kind, tint` per plant.
    pub instances: Vec<f32>,
    pub chunks: Vec<PlantChunk>,
}

/// Smooth noise in `0..=1` from the visual hash.
pub fn value_noise(p: Vec2, salt: u32) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let w = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let at = |dx: i32, dy: i32| hash_cell(cell.x as i32 + dx, cell.y as i32 + dy, salt);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * w.x;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * w.x;
    top + (bottom - top) * w.y
}

pub fn hash_cell(x: i32, y: i32, salt: u32) -> f32 {
    let mixed = (x as u32)
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add((y as u32).wrapping_mul(0x85eb_ca77))
        ^ salt.wrapping_mul(0xc2b2_ae3d);
    visual_hash01(mixed)
}

fn fbm(p: Vec2, salt: u32) -> f32 {
    (value_noise(p, salt) * 4.0
        + value_noise(p * 2.1, salt + 1) * 2.0
        + value_noise(p * 4.3, salt + 2))
        / 7.0
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Ground height in metres anywhere: the mesh inside the valley, easing into low hills outside it.
fn height_anywhere(mesh: &GroundMesh, half_cm: f32, mean: f32, p: Vec2) -> f32 {
    let half = half_cm * 0.01;
    let edge = p.clamp(Vec2::splat(-half), Vec2::splat(half));
    let x = ((edge.x * 100.0 + half_cm) as i32).clamp(0, mesh.size_cm.0);
    let y = ((edge.y * 100.0 + half_cm) as i32).clamp(0, mesh.size_cm.0);
    let inside = mesh_height(mesh, x, y) as f32 * 0.01;
    let out = (p - edge).length();
    if out <= 0.0 {
        return inside;
    }
    let hills = mean - 8.0 + 34.0 * fbm(p / 900.0, 71) + 6.0 * fbm(p / 160.0, 72);
    inside + (hills - inside) * smoothstep(0.0, 700.0, out)
}

/// Ground and water triangles with shared, averaged normals, plus the hills outside.
///
/// Colour carries what the shader needs to paint the surface: on land the shares of bare soil, stone
/// and tree cover at that vertex; on water the depth in metres.
pub fn build_terrain(nav: &NavMap, half_cm: f32, mean: f32, seed: u32) -> Vec<f32> {
    let mesh = &nav.mesh;
    let at = |v: usize| Camera::cm_to_world(mesh.vx[v], mesh.vh[v], mesh.vy[v], half_cm);
    let mut normals = vec![Vec3::ZERO; mesh.vertices];
    // Area-weighted soil, stone and total round each vertex.
    let mut cover = vec![Vec3::ZERO; mesh.vertices];
    for t in 0..mesh.triangles {
        if mesh.area[t] != GROUND_AREA {
            continue;
        }
        let v = [0, 1, 2].map(|k| mesh.tv[3 * t + k] as usize);
        let mut n = (at(v[1]) - at(v[0])).cross(at(v[2]) - at(v[0]));
        if n.y < 0.0 {
            n = -n;
        }
        let area = n.length();
        let kind = nav.ground.get(t).copied().unwrap_or(mesh.ground[t]);
        let share = Vec3::new(
            if kind == DIRT { area } else { 0.0 },
            if kind == STONE { area } else { 0.0 },
            area,
        );
        for i in v {
            normals[i] += n;
            cover[i] += share;
        }
    }

    let mut out = Vec::with_capacity(mesh.triangles * 3 * TERRAIN_FLOATS_PER_VERT);
    for t in 0..mesh.triangles {
        let v = [0, 1, 2].map(|k| mesh.tv[3 * t + k] as usize);
        let water = mesh.area[t] != GROUND_AREA;
        let corners = v.map(|i| {
            if water {
                let depth = mesh.vdepth[i] as f32 * 0.01;
                (at(i), Vec3::Y, Vec3::new(depth, 0.0, 0.0), WATER)
            } else {
                let c = cover[i] / cover[i].z.max(1e-6);
                let p = at(i);
                let open = 1.0
                    - tree_cover(GRASS) * (1.0 - c.x - c.y)
                    - tree_cover(DIRT) * c.x
                    - tree_cover(STONE) * c.y;
                let paint = Vec3::new(c.x, c.y, wood_density(Vec2::new(p.x, p.z), open, seed));
                (p, normals[i].normalize_or(Vec3::Y), paint, LAND)
            }
        });
        push_up_facing(&mut out, corners);
    }
    push_outside(&mut out, mesh, half_cm, mean, seed);
    out
}

type Corner = (Vec3, Vec3, Vec3, f32);

/// Pushes one triangle wound so that it faces up.
fn push_up_facing(out: &mut Vec<f32>, [a, b, c]: [Corner; 3]) {
    let up = (b.0 - a.0).cross(c.0 - a.0).y >= 0.0;
    for (p, n, paint, kind) in if up { [a, b, c] } else { [a, c, b] } {
        out.extend_from_slice(&[
            p.x, p.y, p.z, n.x, n.y, n.z, paint.x, paint.y, paint.z, kind,
        ]);
    }
}

/// Land round the valley, fine near its edge and coarser with distance. It tucks a little way under
/// the edge so no gap shows there.
fn push_outside(out: &mut Vec<f32>, mesh: &GroundMesh, half_cm: f32, mean: f32, seed: u32) {
    const TUCK_M: f32 = 12.0;
    let half = half_cm * 0.01;
    let mut lines = vec![];
    let inner = half - TUCK_M;
    let steps = (inner * 2.0 / 40.0).ceil() as i32;
    for i in 0..=steps {
        lines.push(-inner + inner * 2.0 * i as f32 / steps as f32);
    }
    let mut reach = TUCK_M * 2.0;
    while reach < half * 5.0 {
        lines.push(inner + reach);
        lines.push(-inner - reach);
        reach *= 1.28;
    }
    lines.sort_by(f32::total_cmp);

    let n = lines.len();
    let points: Vec<Vec3> = (0..n * n)
        .map(|i| {
            let p = Vec2::new(lines[i % n], lines[i / n]);
            let tucked = p.abs().max_element() < half;
            let drop = if tucked { 1.5 } else { 0.0 };
            Vec3::new(p.x, height_anywhere(mesh, half_cm, mean, p) - drop, p.y)
        })
        .collect();
    let normal = |i: usize| {
        let (col, row) = (i % n, i / n);
        let dx = points[row * n + (col + 1).min(n - 1)] - points[row * n + col.saturating_sub(1)];
        let dz = points[(row + 1).min(n - 1) * n + col] - points[row.saturating_sub(1) * n + col];
        dz.cross(dx).normalize_or(Vec3::Y)
    };
    for row in 0..n - 1 {
        for col in 0..n - 1 {
            let inside = |a: f32, b: f32| a >= -inner - 0.1 && b <= inner + 0.1;
            if inside(lines[col], lines[col + 1]) && inside(lines[row], lines[row + 1]) {
                continue;
            }
            let i = row * n + col;
            let corner = |i: usize| {
                let p = Vec2::new(points[i].x, points[i].z);
                let woods = wood_density(p, 1.0 - tree_cover(GRASS), seed);
                (points[i], normal(i), Vec3::new(0.0, 0.0, woods), LAND)
            };
            let [a, b, c, d] = [i, i + 1, i + n + 1, i + n].map(corner);
            push_up_facing(out, [a, b, c]);
            push_up_facing(out, [a, c, d]);
        }
    }
}

/// A glade to leave open: centre in world metres and radius.
pub struct Glade {
    pub center: Vec2,
    pub radius: f32,
}

/// Share of the land under trees before glades are cut, by ground. Early Holocene lowland was mostly
/// wooded; thin, dry soil on the ridges carried open pine.
fn tree_cover(ground: u8) -> f32 {
    match ground {
        DIRT => 0.62,
        STONE => 0.22,
        _ => 0.80,
    }
}

/// Woods and clearings a few hundred metres across, ragged at the edges. `open` is the share of land
/// without trees.
fn wood_density(p: Vec2, open: f32, seed: u32) -> f32 {
    let patch = fbm(p / 240.0, seed ^ 11) * 0.75 + value_noise(p / 34.0, seed ^ 12) * 0.25;
    smoothstep(open * 0.75, open * 0.75 + 0.22, patch)
}

pub fn grow_woodland(
    nav: &NavMap,
    half_cm: f32,
    mean: f32,
    glades: &[Glade],
    seed: u32,
) -> Woodland {
    let mesh = &nav.mesh;
    let half = half_cm * 0.01;
    let reach = half + FRINGE_M;
    let cols = (reach * 2.0 / CHUNK_M).ceil() as usize;
    let chunk_of = |p: Vec2| {
        let c = ((p + Vec2::splat(reach)) / CHUNK_M).max(Vec2::ZERO);
        (c.y as usize).min(cols - 1) * cols + (c.x as usize).min(cols - 1)
    };
    let mut glades_by_chunk: Vec<Vec<&Glade>> = vec![vec![]; cols * cols];
    for g in glades {
        let mut touched: Vec<usize> = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .map(|(x, y)| chunk_of(g.center + Vec2::new(x, y) * g.radius))
            .to_vec();
        touched.sort_unstable();
        touched.dedup();
        for c in touched {
            glades_by_chunk[c].push(g);
        }
    }

    // Keep big worlds within the same budget by spacing plants wider.
    let spacing = PLANT_SPACING_M * (reach / 2_500.0).max(1.0);
    let cells = (reach / spacing) as i32;
    let mut plants: Vec<[Vec<f32>; PLANT_KINDS]> = vec![Default::default(); cols * cols];
    for gy in -cells..cells {
        for gx in -cells..cells {
            let roll = |k: u32| hash_cell(gx, gy, seed ^ (k * 7_919));
            let p = Vec2::new(
                (gx as f32 + roll(1)) * spacing,
                (gy as f32 + roll(2)) * spacing,
            );
            let x = (p.x * 100.0 + half_cm) as i32;
            let y = (p.y * 100.0 + half_cm) as i32;
            let outside = p.abs().max_element() >= half;
            let tri = if outside {
                None
            } else {
                triangle_at(mesh, x, y)
            };
            if tri.is_none() && !outside {
                continue;
            }
            let chunk = chunk_of(p);
            let height = height_anywhere(mesh, half_cm, mean, p);
            let mut plant = |kind: Plant, width: f32, tall: f32| {
                plants[chunk][kind as usize].extend_from_slice(&[
                    p.x,
                    height,
                    p.y,
                    roll(3) * std::f32::consts::TAU,
                    width,
                    tall,
                    kind as u32 as f32,
                    roll(4),
                ]);
            };
            if let Some(t) = tri
                && mesh.area[t] != GROUND_AREA
            {
                let depth: i32 = (0..3)
                    .map(|k| mesh.vdepth[mesh.tv[3 * t + k] as usize])
                    .sum();
                if depth < 150 && roll(5) < 0.55 {
                    plant(Plant::Reed, 0.8 + roll(6) * 0.8, 0.7 + roll(7) * 0.6);
                }
                continue;
            }
            if glades_by_chunk[chunk]
                .iter()
                .any(|g| g.center.distance_squared(p) < g.radius * g.radius)
            {
                continue;
            }
            let ground = tri.map_or(0, |t| nav.ground.get(t).copied().unwrap_or(mesh.ground[t]));
            let density = wood_density(p, 1.0 - tree_cover(ground), seed);
            // Thin out past the edge, where the far woods are painted on the ground.
            let beyond = (p.abs().max_element() - half).max(0.0) / FRINGE_M;
            if roll(5) > density * (1.0 - beyond) {
                continue;
            }
            // Pine holds the dry ridges, birch and broadleaves the richer low ground.
            let dry = match ground {
                STONE => 0.9,
                DIRT => 0.62,
                _ => 0.20,
            } + (value_noise(p / 130.0, seed ^ 13) - 0.5) * 0.6;
            let size = 0.62 + 0.62 * roll(6) * (0.5 + 0.5 * density);
            let tall = size * (0.88 + 0.24 * roll(7));
            let kind = if roll(8) < dry {
                Plant::Pine
            } else if roll(9) < 0.58 {
                Plant::Birch
            } else {
                Plant::Broadleaf
            };
            plant(kind, size, tall);
        }
    }

    let mut wood = Woodland::default();
    for (i, kinds) in plants.iter().enumerate() {
        if kinds.iter().all(Vec::is_empty) {
            continue;
        }
        let corner = Vec2::new((i % cols) as f32, (i / cols) as f32) * CHUNK_M - Vec2::splat(reach);
        let mid = corner + Vec2::splat(CHUNK_M * 0.5);
        let mut ranges = [(0, 0); PLANT_KINDS];
        for (range, list) in ranges.iter_mut().zip(kinds) {
            let first = wood.instances.len() / PLANT_FLOATS;
            *range = (first as u32, (list.len() / PLANT_FLOATS) as u32);
            wood.instances.extend_from_slice(list);
        }
        wood.chunks.push(PlantChunk {
            center: Vec3::new(
                mid.x,
                height_anywhere(mesh, half_cm, mean, mid) + 5.0,
                mid.y,
            ),
            radius: CHUNK_M * 0.75 + 25.0,
            ranges,
        });
    }
    wood
}

/// Small plants close to the camera's target: grass, ferns, heather and fallen wood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    Grass,
    Fern,
    Stone,
    DeadWood,
}

pub struct CoverPlant {
    pub kind: Cover,
    pub pos: Vec3,
    pub yaw: f32,
    pub scale: f32,
}

pub const COVER_RADIUS_M: f32 = 75.0;
const COVER_SPACING_M: f32 = 1.5;

pub fn ground_cover(
    nav: &NavMap,
    half_cm: f32,
    around: Vec2,
    keep_clear: &[Vec2],
) -> Vec<CoverPlant> {
    let mesh = &nav.mesh;
    let lo = ((around - Vec2::splat(COVER_RADIUS_M)) / COVER_SPACING_M).floor();
    let n = (COVER_RADIUS_M * 2.0 / COVER_SPACING_M) as i32;
    let mut out = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let (gx, gy) = (lo.x as i32 + i, lo.y as i32 + j);
            let roll = |k: u32| hash_cell(gx, gy, k * 104_729);
            let p = Vec2::new(gx as f32 + roll(1), gy as f32 + roll(2)) * COVER_SPACING_M;
            let far = p.distance(around) / COVER_RADIUS_M;
            if far >= 1.0 {
                continue;
            }
            let (x, y) = (p.x * 100.0 + half_cm, p.y * 100.0 + half_cm);
            let Some(t) = triangle_at(mesh, x as i32, y as i32) else {
                continue;
            };
            if mesh.area[t] != GROUND_AREA {
                continue;
            }
            // Worn ground round fires and doorways.
            let worn = keep_clear
                .iter()
                .map(|c| c.distance_squared(p))
                .fold(f32::INFINITY, f32::min)
                .sqrt();
            if worn < 3.0 + 5.0 * roll(3) {
                continue;
            }
            let ground = nav.ground.get(t).copied().unwrap_or(mesh.ground[t]);
            let lush = value_noise(p / 17.0, 31);
            let r = roll(4);
            let kind = match ground {
                STONE if r < 0.10 => Cover::Stone,
                STONE if r < 0.30 => Cover::Grass,
                STONE => continue,
                _ if r < 0.010 => Cover::DeadWood,
                _ if r < 0.022 => Cover::Stone,
                _ if r < 0.03 + 0.20 * smoothstep(0.5, 0.8, lush) => Cover::Fern,
                _ if r < 0.45 + 0.4 * lush => Cover::Grass,
                _ => continue,
            };
            let fade = 1.0 - smoothstep(0.7, 1.0, far);
            let height = mesh_height(mesh, x as i32, y as i32) as f32 * 0.01;
            out.push(CoverPlant {
                kind,
                pos: Vec3::new(p.x, height, p.y),
                yaw: roll(5) * std::f32::consts::TAU,
                scale: (0.65 + 0.7 * roll(6)) * fade.max(0.05),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::RunSettings;
    use valley_core::engine::create_valley_with_shore;

    #[test]
    fn woodland_stays_out_of_water_and_glades() {
        let cfg = RunSettings {
            world_km: 1,
            founders: 4,
            ..RunSettings::default()
        }
        .to_valley_config()
        .expect("valid");
        let state = create_valley_with_shore(cfg, false).expect("valley");
        let half_cm = 50_000.0;
        let glade = Glade {
            center: Vec2::new(100.0, -50.0),
            radius: 60.0,
        };
        let wood = grow_woodland(&state.nav, half_cm, 10.0, std::slice::from_ref(&glade), 7);
        let mut trees = 0;
        for p in wood.instances.as_chunks::<PLANT_FLOATS>().0 {
            let at = Vec2::new(p[0], p[2]);
            if p[6] == Plant::Reed as u32 as f32 {
                continue;
            }
            trees += 1;
            assert!(at.distance(glade.center) >= glade.radius);
            let (x, y) = (at.x * 100.0 + half_cm, at.y * 100.0 + half_cm);
            if let Some(t) = triangle_at(&state.nav.mesh, x as i32, y as i32) {
                assert_eq!(state.nav.mesh.area[t], GROUND_AREA);
            }
        }
        assert!(trees > 3_000, "{trees} trees");
        let drawn: u32 = wood.chunks.iter().flat_map(|c| c.ranges).map(|r| r.1).sum();
        assert_eq!(drawn as usize * PLANT_FLOATS, wood.instances.len());
    }
}
