//! The ground, built once per run from the engine's ground mesh: smooth-shaded land and water, hills
//! past the valley edge, and the grass near the camera.

use glam::{Vec2, Vec3};
use valley_core::mesh::{GROUND_AREA, GroundMesh, LAKE_AREA, mesh_height, triangle_at};
use valley_core::routes::NavMap;
use valley_core::terrain::{DIRT, STONE};

use crate::camera::Camera;
use crate::camp_care::GROUND_M;
use crate::geometry::{SharedMesh, TERRAIN_FLOATS_PER_VERT};
use crate::ground::Ground;
use crate::season::visual_hash01;

/// Vertex kinds read by `fs_terrain`.
const LAND: f32 = 0.0;
const WATER: f32 = 2.0;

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

/// The land and water as the graphics card gets them, once per run.
pub struct Land {
    /// Triangles of ground and water, `TERRAIN_FLOATS_PER_VERT` floats a corner.
    pub mesh: SharedMesh,
    pub shore: ShoreMap,
}

/// `lakes` are those that can freeze, in the order in which the shader is told of their ice.
pub fn build_land(nav: &NavMap, half_cm: f32, mean: f32, lakes: &[i32]) -> Land {
    Land {
        mesh: SharedMesh::new(&build_terrain(nav, half_cm, mean, lakes)),
        shore: ShoreMap::new(&nav.mesh, half_cm),
    }
}

/// How far each spot is from the water's edge, so that the shader can soften and move the edge
/// without finer triangles. Square, from the north-west corner, two signed bytes a spot: metres into
/// the water (land is negative) with 127 for [`SHORE_REACH_M`], and how strongly the water laps at
/// the nearest shore, with 127 for a wide lake.
pub struct ShoreMap {
    pub side: u32,
    pub spots: Vec<[i8; 2]>,
}

/// `shore_at` in the shader knows this number too.
const SHORE_REACH_M: f32 = 6.0;
const SHORE_SPOT_M: f32 = 2.0;
/// Rounding off the corners of the mesh may move the water's edge by at most this much.
const SHORE_ROUNDING_M: f32 = 0.3;

impl ShoreMap {
    pub fn new(mesh: &GroundMesh, half_cm: f32) -> Self {
        let side = (half_cm * 0.02 / SHORE_SPOT_M).round().max(1.0) as usize;
        let spot_m = half_cm * 0.02 / side as f32;
        // Corners in spots, where whole numbers are the middles of spots.
        let at = |t: usize, k: usize| {
            let v = mesh.tv[3 * t + k % 3] as usize;
            Vec2::new(mesh.vx[v] as f32, mesh.vy[v] as f32) * 0.01 / spot_m - Vec2::splat(0.5)
        };
        let span = |lo: f32, hi: f32| {
            let last = side as f32 - 1.0;
            lo.ceil().clamp(0.0, last) as usize..=hi.floor().clamp(0.0, last) as usize
        };

        let mut lake_m2 = vec![0.0_f64; mesh.body.iter().max().map_or(0, |&b| b + 1) as usize];
        for t in (0..mesh.triangles).filter(|&t| mesh.area[t] == LAKE_AREA) {
            lake_m2[mesh.body[t] as usize] += mesh.area2[t] as f64 / 20_000.0;
        }

        let mut wet = vec![false; side * side];
        let mut near = vec![(SHORE_REACH_M, 0.0_f32); side * side];
        for t in (0..mesh.triangles).filter(|&t| mesh.area[t] != GROUND_AREA) {
            let [a, b, c] = [0, 1, 2].map(|k| at(t, k));
            for y in span(a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y)) {
                // Where this row crosses the sides of the triangle.
                let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    let f = (y as f32 - p.y) / (q.y - p.y);
                    if (0.0..=1.0).contains(&f) {
                        let x = p.x + (q.x - p.x) * f;
                        (lo, hi) = (lo.min(x), hi.max(x));
                    }
                }
                if lo <= hi && hi >= 0.0 && lo <= side as f32 - 1.0 && lo.ceil() <= hi.floor() {
                    wet[y * side..][span(lo, hi)].fill(true);
                }
            }

            let laps = if mesh.area[t] == LAKE_AREA {
                (lake_m2[mesh.body[t] as usize] / 100_000.0).powf(0.4) as f32
            } else {
                0.25
            };
            let reach = SHORE_REACH_M / spot_m;
            for (p, q) in (0..3)
                .filter(|&e| mesh.shore[3 * t + e] != 0)
                .map(|e| (at(t, e), at(t, e + 1)))
            {
                let along = q - p;
                for y in span(p.y.min(q.y) - reach, p.y.max(q.y) + reach) {
                    for x in span(p.x.min(q.x) - reach, p.x.max(q.x) + reach) {
                        let to = Vec2::new(x as f32, y as f32) - p;
                        let f = (to.dot(along) / along.length_squared()).clamp(0.0, 1.0);
                        let far = (to - along * f).length() * spot_m;
                        let best = &mut near[y * side + x];
                        if far < best.0 {
                            *best = (far, laps.min(1.0));
                        }
                    }
                }
            }
        }

        let signed = |i: usize| if wet[i] { near[i].0 } else { -near[i].0 };
        let spots = (0..side * side)
            .map(|i| {
                let exact = signed(i);
                let (x, y) = (i % side, i / side);
                let inside = x > 0 && y > 0 && x + 1 < side && y + 1 < side;
                let depth = if exact.abs() < SHORE_REACH_M && inside {
                    let row = |i: usize| signed(i - 1) + 2.0 * signed(i) + signed(i + 1);
                    let round = (row(i - side) + 2.0 * row(i) + row(i + side)) / 16.0;
                    round.clamp(exact - SHORE_ROUNDING_M, exact + SHORE_ROUNDING_M)
                } else {
                    exact
                };
                let byte = |v: f32| (v * 127.0).round() as i8;
                [byte(depth / SHORE_REACH_M), byte(near[i].1)]
            })
            .collect();
        Self {
            side: side as u32,
            spots,
        }
    }
}

/// Ground and water triangles with shared, averaged normals, plus the hills outside.
///
/// Colour carries what the shader needs to paint the surface: on land the shares of bare soil and
/// stone at that vertex; on water the depth in metres. Both carry the lake that is there or beside it.
fn build_terrain(nav: &NavMap, half_cm: f32, mean: f32, lakes: &[i32]) -> Vec<f32> {
    let mesh = &nav.mesh;
    // The lake at each vertex, counted from 1, so that the land at its edge knows it too.
    let mut lake = vec![0.0_f32; mesh.vertices];
    for t in (0..mesh.triangles).filter(|&t| mesh.area[t] != GROUND_AREA) {
        if let Some(i) = lakes.iter().position(|&id| id == mesh.body[t]) {
            for k in 0..3 {
                lake[mesh.tv[3 * t + k] as usize] = i as f32 + 1.0;
            }
        }
    }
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
        let lake = v.map(|i| lake[i]).into_iter().fold(0.0, f32::max);
        let corners = v.map(|i| {
            if water {
                let depth = mesh.vdepth[i] as f32 * 0.01;
                (at(i), Vec3::Y, Vec3::new(depth, 0.0, lake), WATER)
            } else {
                let c = cover[i] / cover[i].z.max(1e-6);
                let p = at(i);
                let paint = Vec3::new(c.x, c.y, lake);
                (p, normals[i].normalize_or(Vec3::Y), paint, LAND)
            }
        });
        push_up_facing(&mut out, corners);
    }
    push_outside(&mut out, mesh, half_cm, mean);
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
fn push_outside(out: &mut Vec<f32>, mesh: &GroundMesh, half_cm: f32, mean: f32) {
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
            let corner = |i: usize| (points[i], normal(i), Vec3::ZERO, LAND);
            let [a, b, c, d] = [i, i + 1, i + n + 1, i + n].map(corner);
            push_up_facing(out, [a, b, c]);
            push_up_facing(out, [a, c, d]);
        }
    }
}

/// Ground cover close to the camera's target. Nothing here may look like something people gather:
/// sticks and stones are drawn only where the simulation has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    Grass,
    Fern,
}

pub struct CoverPlant {
    pub kind: Cover,
    pub pos: Vec3,
    /// Rise of the ground per metre towards +X and +Z.
    pub slope: [f32; 2],
    pub yaw: f32,
    pub scale: f32,
}

pub const COVER_RADIUS_M: f32 = 75.0;
const COVER_SPACING_M: f32 = 1.5;

pub fn ground_cover(
    nav: &NavMap,
    half_cm: f32,
    around: Vec2,
    keep_clear: &[(Vec2, f32)],
    bare: &[(Vec2, f32)],
) -> Vec<CoverPlant> {
    let mesh = &nav.mesh;
    let lo = ((around - Vec2::splat(COVER_RADIUS_M)) / COVER_SPACING_M).floor();
    let n = (COVER_RADIUS_M * 2.0 / COVER_SPACING_M) as i32;
    let mut surface = Ground::new(mesh, half_cm);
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
            // Beds, stores and the fire itself, and the ground round it so far as it is cleared.
            let taken = |&(at, r): &(Vec2, f32)| at.distance(p) < r * (0.8 + 0.4 * roll(3));
            let cleared = |&(at, share): &(Vec2, f32)| {
                at.distance(p) < GROUND_M * (0.9 + 0.2 * roll(3)) && roll(7) < share
            };
            if keep_clear.iter().any(taken) || bare.iter().any(cleared) {
                continue;
            }
            let ground = nav.ground.get(t).copied().unwrap_or(mesh.ground[t]);
            let lush = value_noise(p / 17.0, 31);
            let r = roll(4);
            let kind = match ground {
                STONE if r < 0.20 => Cover::Grass,
                STONE => continue,
                _ if r < 0.03 + 0.20 * smoothstep(0.5, 0.8, lush) => Cover::Fern,
                _ if r < 0.45 + 0.4 * lush => Cover::Grass,
                _ => continue,
            };
            let fade = 1.0 - smoothstep(0.7, 1.0, far);
            out.push(CoverPlant {
                kind,
                pos: Vec3::new(p.x, surface.height(p.x, p.y), p.y),
                slope: surface.slope(p.x, p.y, 0.2),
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
    fn the_drawn_edge_of_the_water_is_where_the_simulation_has_it() {
        let settings = RunSettings {
            world_km: 2,
            founders: 4,
            ..RunSettings::default()
        };
        let cfg = settings.to_valley_config().expect("valid");
        let state = create_valley_with_shore(cfg, false).expect("valley");
        let (mesh, half_cm) = (&state.nav.mesh, 100_000.0);
        let map = ShoreMap::new(mesh, half_cm);
        let side = map.side as usize;
        // As the graphics card reads it: metres into the water, smooth between spots.
        let into = |p: Vec2| {
            let q = p / SHORE_SPOT_M - Vec2::splat(0.5);
            let (c, f) = (q.floor(), q - q.floor());
            let at = |dx: f32, dy: f32| {
                let [x, y] = [c.x + dx, c.y + dy].map(|v| v.clamp(0.0, side as f32 - 1.0) as usize);
                f32::from(map.spots[y * side + x][0]) / 127.0 * SHORE_REACH_M
            };
            let row = |dy: f32| at(0.0, dy) + (at(1.0, dy) - at(0.0, dy)) * f.x;
            row(0.0) + (row(1.0) - row(0.0)) * f.y
        };
        let at = |v: i32| Vec2::new(mesh.vx[v as usize] as f32, mesh.vy[v as usize] as f32) * 0.01;

        let mut off: Vec<f32> = mesh
            .shore_edges
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[a, b]| [0.1, 0.3, 0.5, 0.7, 0.9].map(|f| at(a).lerp(at(b), f)))
            .filter(|p| p.min_element() > 4.0 && p.max_element() < 1_996.0)
            .map(|p| into(p).abs())
            .collect();
        off.sort_by(f32::total_cmp);
        let share = |f: f32| off[(off.len() as f32 * f) as usize];
        println!(
            "edge off by {} m, {} m, {} m (half, 90%, 99%)",
            share(0.5),
            share(0.9),
            share(0.99)
        );
        assert!(off.len() > 1_000);
        assert!(share(0.5) < 0.1 && share(0.9) < 0.4 && share(0.99) < 0.8);

        // Away from the edge, wet is wet and dry is dry.
        for t in 0..mesh.triangles {
            let p = Vec2::new(mesh.cx[t] as f32, mesh.cy[t] as f32) * 0.01;
            let d = into(p);
            if d.abs() > 1.0 {
                assert_eq!(d > 0.0, mesh.area[t] != GROUND_AREA, "at {p}: {d} m");
            }
        }
    }
}
