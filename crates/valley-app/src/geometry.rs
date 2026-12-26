//! Procedural low-poly 3D geometry builders (unit meshes + terrain mesh conversion).
//!
//! Pure deterministic flat-shaded geometry; zero simulation RNG used.

use std::collections::HashMap;
use std::f32::consts::TAU;

use glam::{Mat3, Mat4, Vec3};
use valley_core::mesh::{GroundMesh, mesh_height};

use crate::season::{EMBER_DARK, EMBER_GLOW, FIREWOOD_BROWN, FLAME_ORANGE, ROCK_GREY};

/// Stride: 10 floats (`pos[3], normal[3], color[3], kind[1]`) = 40 bytes.
pub const TERRAIN_FLOATS_PER_VERT: usize = 10;
/// Stride: 10 floats (`pos[3], normal[3], color[3], mat_kind[1]`) = 40 bytes.
/// `mat_kind`:
/// - `0.0` = matte static color (trunks, bark, rock, skin, nuts, ash)
/// - `1.0` = birch/hazel deciduous foliage (multiplied by `foliage_color` passed per mesh uniform or instance color)
/// - `2.0` = emissive campfire flame (flickers, ignores shadows)
/// - `3.0` = tinted by `instance.color` (people tunics, camp rings, markers, seasonal canopies)
/// - `4.0..4.5` = berries and nuts, shown in fruit while enough of them are left
/// - `5.0` = evergreen needles
/// - `7.0..8.0` = part of a wood pile, stone heap or felled tree, shown while enough of it is left
pub const MODEL_FLOATS_PER_VERT: usize = 10;
/// Stride: 20 floats (`model[16], color[3], flags[1]`) = 80 bytes per instance.
pub const INSTANCE_FLOATS: usize = 20;
/// Stride: 7 floats (`pos[3], color[4]`) = 28 bytes per line vertex.
pub const LINE_FLOATS_PER_VERT: usize = 7;

/// Triangles that share their corners, so that the graphics card works out each corner once.
pub struct SharedMesh {
    pub floats: Vec<f32>,
    /// Three corners of each triangle.
    pub corners: Vec<u32>,
}

impl SharedMesh {
    /// The same triangles in the same order as `floats`, which lists every corner of each.
    pub fn new(floats: &[f32]) -> Self {
        let mut shared = Vec::new();
        let mut seen: HashMap<[u32; MODEL_FLOATS_PER_VERT], u32> = HashMap::new();
        let vertices = floats.as_chunks::<MODEL_FLOATS_PER_VERT>().0;
        let corners = vertices
            .iter()
            .map(|v| {
                let next = seen.len() as u32;
                *seen.entry(v.map(f32::to_bits)).or_insert_with(|| {
                    shared.extend_from_slice(v);
                    next
                })
            })
            .collect();
        Self {
            floats: shared,
            corners,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModelMeshData {
    pub floats: Vec<f32>,
}

impl ModelMeshData {
    #[cfg(test)]
    pub fn vertex_count(&self) -> u32 {
        (self.floats.len() / MODEL_FLOATS_PER_VERT) as u32
    }

    pub fn push_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, color: [f32; 3], mat_kind: f32) {
        let ab = b - a;
        let ac = c - a;
        let n = ab.cross(ac).normalize_or(Vec3::Y);
        for p in [a, b, c] {
            self.floats.extend_from_slice(&[
                p.x, p.y, p.z, n.x, n.y, n.z, color[0], color[1], color[2], mat_kind,
            ]);
        }
    }

    /// Adds another mesh, moved by `at`, with its tinted parts in `color` for good.
    pub fn push_mesh(&mut self, other: &ModelMeshData, at: Mat4, color: [f32; 3]) {
        for v in other.floats.as_chunks::<MODEL_FLOATS_PER_VERT>().0 {
            let p = at.transform_point3(Vec3::new(v[0], v[1], v[2]));
            let n = at.transform_vector3(Vec3::new(v[3], v[4], v[5]));
            let tint = if v[9] == 3.0 { color } else { [1.0; 3] };
            self.floats.extend_from_slice(&[
                p.x,
                p.y,
                p.z,
                n.x,
                n.y,
                n.z,
                v[6] * tint[0],
                v[7] * tint[1],
                v[8] * tint[2],
                0.0,
            ]);
        }
    }

    pub fn push_quad(
        &mut self,
        a: Vec3,
        b: Vec3,
        c: Vec3,
        d: Vec3,
        color: [f32; 3],
        mat_kind: f32,
    ) {
        self.push_tri(a, b, c, color, mat_kind);
        self.push_tri(a, c, d, color, mat_kind);
    }

    /// Right-handed closed tapered cylinder (`r0` at `y0`, `r1` at `y1`) centered at `origin_xz`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_cylinder(
        &mut self,
        offset: Vec3,
        r0: f32,
        r1: f32,
        height: f32,
        sides: usize,
        color: [f32; 3],
        mat_kind: f32,
    ) {
        let y0 = offset.y;
        let y1 = offset.y + height;
        for i in 0..sides {
            let a0 = (i as f32 / sides as f32) * TAU;
            let a1 = ((i + 1) as f32 / sides as f32) * TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let p00 = Vec3::new(offset.x + r0 * c0, y0, offset.z + r0 * s0);
            let p10 = Vec3::new(offset.x + r0 * c1, y0, offset.z + r0 * s1);
            let p01 = Vec3::new(offset.x + r1 * c0, y1, offset.z + r1 * s0);
            let p11 = Vec3::new(offset.x + r1 * c1, y1, offset.z + r1 * s1);
            self.push_quad(p00, p01, p11, p10, color, mat_kind);
            if r1 > 0.001 {
                self.push_tri(Vec3::new(offset.x, y1, offset.z), p11, p01, color, mat_kind);
            }
            if r0 > 0.001 {
                self.push_tri(Vec3::new(offset.x, y0, offset.z), p00, p10, color, mat_kind);
            }
        }
    }

    /// Faceted cone (`r` at `y0`, tip at `y0 + height`).
    pub fn push_cone(
        &mut self,
        offset: Vec3,
        radius: f32,
        height: f32,
        sides: usize,
        color: [f32; 3],
        mat_kind: f32,
    ) {
        let tip = Vec3::new(offset.x, offset.y + height, offset.z);
        let base_c = Vec3::new(offset.x, offset.y, offset.z);
        for i in 0..sides {
            let a0 = (i as f32 / sides as f32) * TAU;
            let a1 = ((i + 1) as f32 / sides as f32) * TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let p0 = Vec3::new(offset.x + radius * c0, offset.y, offset.z + radius * s0);
            let p1 = Vec3::new(offset.x + radius * c1, offset.y, offset.z + radius * s1);
            self.push_tri(p0, tip, p1, color, mat_kind);
            self.push_tri(base_c, p0, p1, color, mat_kind);
        }
    }

    /// Low-poly faceted ellipsoid/diamond-sphere made from stacked latitude bands.
    #[allow(clippy::too_many_arguments)]
    pub fn push_blob(
        &mut self,
        center: Vec3,
        rx: f32,
        ry: f32,
        rz: f32,
        segs: usize,
        rings: usize,
        color: [f32; 3],
        mat_kind: f32,
    ) {
        for r in 0..rings {
            let v0 = -0.5 * std::f32::consts::PI + (r as f32 / rings as f32) * std::f32::consts::PI;
            let v1 = -0.5 * std::f32::consts::PI
                + ((r + 1) as f32 / rings as f32) * std::f32::consts::PI;
            let (sy0, cy0) = v0.sin_cos();
            let (sy1, cy1) = v1.sin_cos();
            for s in 0..segs {
                let u0 = (s as f32 / segs as f32) * TAU;
                let u1 = ((s + 1) as f32 / segs as f32) * TAU;
                let p00 = center + Vec3::new(rx * cy0 * u0.cos(), ry * sy0, rz * cy0 * u0.sin());
                let p10 = center + Vec3::new(rx * cy0 * u1.cos(), ry * sy0, rz * cy0 * u1.sin());
                let p01 = center + Vec3::new(rx * cy1 * u0.cos(), ry * sy1, rz * cy1 * u0.sin());
                let p11 = center + Vec3::new(rx * cy1 * u1.cos(), ry * sy1, rz * cy1 * u1.sin());
                if r > 0 {
                    self.push_tri(p00, p01, p10, color, mat_kind);
                }
                if r + 1 < rings {
                    self.push_tri(p10, p01, p11, color, mat_kind);
                }
            }
        }
    }

    pub fn push_box(&mut self, center: Vec3, half: Vec3, color: [f32; 3], mat_kind: f32) {
        let p = [
            center + Vec3::new(-half.x, -half.y, -half.z),
            center + Vec3::new(half.x, -half.y, -half.z),
            center + Vec3::new(half.x, half.y, -half.z),
            center + Vec3::new(-half.x, half.y, -half.z),
            center + Vec3::new(-half.x, -half.y, half.z),
            center + Vec3::new(half.x, -half.y, half.z),
            center + Vec3::new(half.x, half.y, half.z),
            center + Vec3::new(-half.x, half.y, half.z),
        ];
        // Front (+Z)
        self.push_quad(p[5], p[6], p[7], p[4], color, mat_kind);
        // Back (-Z)
        self.push_quad(p[0], p[3], p[2], p[1], color, mat_kind);
        // Right (+X)
        self.push_quad(p[1], p[2], p[6], p[5], color, mat_kind);
        // Left (-X)
        self.push_quad(p[4], p[7], p[3], p[0], color, mat_kind);
        // Top (+Y)
        self.push_quad(p[6], p[2], p[3], p[7], color, mat_kind);
        // Bottom (-Y)
        self.push_quad(p[1], p[5], p[4], p[0], color, mat_kind);
    }

    /// Oriented tapered cylindrical pole spanning from `a` to `b`.
    #[allow(clippy::too_many_arguments)]
    pub fn push_pole(
        &mut self,
        a: Vec3,
        b: Vec3,
        r0: f32,
        r1: f32,
        sides: usize,
        color: [f32; 3],
        mat_kind: f32,
    ) {
        let dir_raw = b - a;
        let len = dir_raw.length();
        if len < 1e-4 {
            return;
        }
        let dir = dir_raw / len;
        let ref_up = if dir.y.abs() > 0.92 { Vec3::X } else { Vec3::Y };
        let u = dir.cross(ref_up).normalize_or(Vec3::X);
        let v = dir.cross(u).normalize_or(Vec3::Z);
        for i in 0..sides {
            let a0 = (i as f32 / sides as f32) * TAU;
            let a1 = ((i + 1) as f32 / sides as f32) * TAU;
            let n0 = u * a0.cos() + v * a0.sin();
            let n1 = u * a1.cos() + v * a1.sin();
            let p00 = a + n0 * r0;
            let p10 = a + n1 * r0;
            let p01 = b + n0 * r1;
            let p11 = b + n1 * r1;
            self.push_quad(p00, p10, p11, p01, color, mat_kind);
            if r1 > 0.001 {
                self.push_tri(b, p01, p11, color, mat_kind);
            }
            if r0 > 0.001 {
                self.push_tri(a, p10, p00, color, mat_kind);
            }
        }
    }
}

impl ModelMeshData {
    /// A closed shape through rings: of each its middle, half its width and half its depth.
    pub fn push_tube(&mut self, rings: &[[Vec3; 3]], sides: usize, color: [f32; 3]) {
        let on = |[at, x, z]: [Vec3; 3], i: usize| {
            // A flat side faces along each half axis when there are eight.
            let (s, c) = (((i % sides) as f32 + 0.5) * TAU / sides as f32).sin_cos();
            at + x * c + z * s
        };
        let [first, last] = [rings[0], rings[rings.len() - 1]];
        let turned = first[1].cross(first[2]).dot(last[0] - first[0]) > 0.0;
        let mut tri = |a: Vec3, b: Vec3, c: Vec3| {
            let (b, c) = if turned { (b, c) } else { (c, b) };
            self.push_tri(a, b, c, color, 0.0);
        };
        for i in 0..sides {
            for pair in rings.windows(2) {
                let (a, b) = (on(pair[0], i), on(pair[0], i + 1));
                let (c, d) = (on(pair[1], i + 1), on(pair[1], i));
                tri(a, b, c);
                tri(a, c, d);
            }
            tri(first[0], on(first, i + 1), on(first, i));
            tri(last[0], on(last, i), on(last, i + 1));
        }
    }
}

/// Right-handed orthonormal basis whose local `+Y` aligns with `normal` and local `+Z` faces
/// `forward_hint` projected onto the terrain polygon's tangent plane.
#[inline]
pub fn terrain_basis(normal: Vec3, forward_hint: Vec3) -> Mat3 {
    let up = normal.normalize_or(Vec3::Y);
    let proj = forward_hint - up * forward_hint.dot(up);
    let fwd = proj
        .try_normalize()
        .or_else(|| (Vec3::Z - up * up.z).try_normalize())
        .unwrap_or(Vec3::X);
    let right = up.cross(fwd).normalize_or(Vec3::X);
    let fwd = right.cross(up).normalize_or(Vec3::Z);
    Mat3::from_cols(right, up, fwd)
}

/// Pack a model matrix + RGB color + float flags into `INSTANCE_FLOATS` floats.
#[inline]
pub fn push_instance(out: &mut Vec<f32>, transform: Mat4, color: [f32; 3], flags: f32) {
    out.extend_from_slice(&transform.to_cols_array());
    out.extend_from_slice(&[color[0], color[1], color[2], flags]);
}

#[inline]
pub fn push_line_segment(out: &mut Vec<f32>, a: [f32; 3], b: [f32; 3], color: [f32; 4]) {
    out.extend_from_slice(&[a[0], a[1], a[2], color[0], color[1], color[2], color[3]]);
    out.extend_from_slice(&[b[0], b[1], b[2], color[0], color[1], color[2], color[3]]);
}

#[inline]
fn sample_ground_y_m(mesh: &GroundMesh, half_cm: f32, wx: f32, wz: f32) -> f32 {
    let x_cm = (wx * 100.0 + half_cm).round() as i32;
    let y_cm = (wz * 100.0 + half_cm).round() as i32;
    mesh_height(mesh, x_cm, y_cm) as f32 * 0.01
}

/// Append a terrain-draped ribbon ring (two triangles per segment, `LINE_FLOATS_PER_VERT` layout).
/// Every inner/outer vertex samples the exact `GroundMesh` surface height + `lift_m`.
#[allow(clippy::too_many_arguments)]
pub fn append_draped_ring(
    out: &mut Vec<f32>,
    mesh: &GroundMesh,
    half_cm: f32,
    center_x_m: f32,
    center_z_m: f32,
    radius_m: f32,
    width_m: f32,
    lift_m: f32,
    color: [f32; 4],
) {
    let half_w = width_m * 0.5;
    let r_in = (radius_m - half_w).max(0.05);
    let r_out = radius_m + half_w;
    // Short enough to follow the ground over its creases.
    let segs = ((radius_m * TAU / 0.75) as usize).max(40);
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();

        let p00x = center_x_m + c0 * r_in;
        let p00z = center_z_m + s0 * r_in;
        let p01x = center_x_m + c0 * r_out;
        let p01z = center_z_m + s0 * r_out;
        let p10x = center_x_m + c1 * r_in;
        let p10z = center_z_m + s1 * r_in;
        let p11x = center_x_m + c1 * r_out;
        let p11z = center_z_m + s1 * r_out;

        let p00 = [
            p00x,
            sample_ground_y_m(mesh, half_cm, p00x, p00z) + lift_m,
            p00z,
        ];
        let p01 = [
            p01x,
            sample_ground_y_m(mesh, half_cm, p01x, p01z) + lift_m,
            p01z,
        ];
        let p10 = [
            p10x,
            sample_ground_y_m(mesh, half_cm, p10x, p10z) + lift_m,
            p10z,
        ];
        let p11 = [
            p11x,
            sample_ground_y_m(mesh, half_cm, p11x, p11z) + lift_m,
            p11z,
        ];

        for p in [p00, p01, p11, p00, p11, p10] {
            out.extend_from_slice(&[p[0], p[1], p[2], color[0], color[1], color[2], color[3]]);
        }
    }
}

/// Real-scale Mesolithic campfire (~0.84 m stone ring diameter + ash pit + ember glow + crossed wood).
pub fn mesh_hearth() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_cylinder(
        Vec3::new(0.0, -0.10, 0.0),
        0.42,
        0.36,
        0.14,
        9,
        EMBER_DARK,
        0.0,
    );
    // Warm glowing ember bed beneath crossed firewood sticks.
    m.push_cylinder(
        Vec3::new(0.0, 0.03, 0.0),
        0.24,
        0.18,
        0.04,
        8,
        EMBER_GLOW,
        2.0,
    );
    for i in 0..8 {
        let a = (i as f32 / 8.0) * TAU;
        let rx = 0.40 + ((i % 2) as f32) * 0.03;
        let pos = Vec3::new(a.cos() * rx, 0.04, a.sin() * rx);
        m.push_blob(pos, 0.12, 0.11, 0.11, 5, 2, ROCK_GREY, 0.0);
    }
    for (ang, len) in [(0.2, 0.34), (1.75, 0.32), (0.95, 0.28)] {
        let (s, c) = (ang as f32).sin_cos();
        m.push_pole(
            Vec3::new(-c * len, 0.07, -s * len),
            Vec3::new(c * len * 0.85, 0.17, s * len * 0.85),
            0.035,
            0.026,
            5,
            FIREWOOD_BROWN,
            0.0,
        );
    }
    m
}

/// Realistic campfire flame (~0.52 m tall emissive flame, flickers smoothly in shader).
pub fn mesh_flame() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    // Tongues of different heights leaning together, hottest in the middle.
    for (x, z, r, tall, color) in [
        (0.00, 0.00, 0.085, 0.46, [1.0, 0.72, 0.28]),
        (0.10, 0.03, 0.070, 0.36, FLAME_ORANGE),
        (-0.09, 0.06, 0.070, 0.40, FLAME_ORANGE),
        (0.02, -0.11, 0.065, 0.32, [0.92, 0.40, 0.12]),
        (-0.06, -0.06, 0.055, 0.27, [0.92, 0.40, 0.12]),
        (0.07, 0.11, 0.050, 0.22, [0.92, 0.40, 0.12]),
    ] {
        let foot = Vec3::new(x, 0.06, z);
        let waist = foot + Vec3::new(x * 0.1, tall * 0.35, z * 0.1);
        let tip = Vec3::new(x * 0.5, 0.06 + tall, z * 0.5);
        m.push_pole(foot, waist, r * 0.6, r, 6, color, 2.0);
        m.push_pole(waist, tip, r, 0.0, 6, color, 2.0);
    }
    m
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// How many of the closed shapes in a mesh there are, and how many the light falls on from
    /// within.
    fn inside_out(m: &ModelMeshData) -> (usize, usize) {
        let v = m.floats.as_chunks::<MODEL_FLOATS_PER_VERT>().0;
        let key = |v: &[f32; MODEL_FLOATS_PER_VERT]| {
            [v[0], v[1], v[2]].map(|x| (x * 20_000.0).round() as i32)
        };
        let mut ids = BTreeMap::new();
        let at: Vec<usize> = v
            .iter()
            .map(|v| {
                let next = ids.len();
                *ids.entry(key(v)).or_insert(next)
            })
            .collect();
        // Corners that hang together.
        let mut shape: Vec<usize> = (0..ids.len()).collect();
        fn top(shape: &[usize], mut i: usize) -> usize {
            while shape[i] != i {
                i = shape[i];
            }
            i
        }
        for t in at.chunks(3) {
            for j in [t[1], t[2]] {
                let (a, b) = (top(&shape, t[0]), top(&shape, j));
                shape[a.max(b)] = a.min(b);
            }
        }
        let mut edges: BTreeMap<usize, BTreeMap<(usize, usize), usize>> = BTreeMap::new();
        let mut volume: BTreeMap<usize, f32> = BTreeMap::new();
        for (t, v) in at.chunks(3).zip(v.chunks(3)) {
            let of = top(&shape, t[0]);
            let p = [0, 1, 2].map(|i| Vec3::from_slice(&v[i]));
            let across = (p[1] - p[0]).cross(p[2] - p[0]);
            if across.length() < 1e-9 {
                continue;
            }
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edges
                    .entry(of)
                    .or_default()
                    .entry((a.min(b), a.max(b)))
                    .or_default() += 1;
            }
            // Leaves are lit as if their crown were round.
            let n: Vec3 = v.iter().map(|v| Vec3::from_slice(&v[3..])).sum();
            let turned = across.dot(n).signum();
            *volume.entry(of).or_default() += turned * across.dot(p[0]);
        }
        let closed = |of: &usize| edges[of].values().all(|n| *n == 2);
        let closed: Vec<f32> = volume
            .iter()
            .filter(|(of, _)| closed(of))
            .map(|v| *v.1)
            .collect();
        (closed.len(), closed.iter().filter(|v| **v < 0.0).count())
    }

    /// Of two sides in the same place only one shows, and which one can change from frame to frame.
    #[test]
    fn bark_has_a_side_of_each_colour() {
        use crate::people::Part;
        for part in [Part::Ribbon, Part::BarkRoll, Part::Tray, Part::Bucket] {
            let mesh = crate::people::part_mesh(part);
            let mut faces: Vec<(Vec<[i32; 3]>, [i32; 3])> = mesh
                .floats
                .chunks(30)
                .map(|t| {
                    let at = |v: &[f32]| [0, 1, 2].map(|i| (v[i] * 10_000.0).round() as i32);
                    let mut corners: Vec<_> = t.chunks(10).map(at).collect();
                    corners.sort_unstable();
                    (corners, [6, 7, 8].map(|i| (t[i] * 255.0) as i32))
                })
                .collect();
            faces.sort_unstable();
            for two in faces.windows(2) {
                assert!(two[0].0 != two[1].0 || two[0].1 == two[1].1, "{part:?}");
            }
        }
    }

    #[test]
    fn light_falls_on_the_outside_of_everything() {
        let mut m = ModelMeshData::default();
        let c = [1.0; 3];
        m.push_pole(Vec3::ZERO, Vec3::new(0.3, -1.0, 0.2), 0.2, 0.1, 7, c, 0.0);
        m.push_pole(Vec3::X, Vec3::new(3.0, 0.4, 0.2), 0.2, 0.0, 5, c, 0.0);
        m.push_cylinder(Vec3::X * 5.0, 0.3, 0.2, 1.0, 6, c, 0.0);
        m.push_cone(Vec3::X * 7.0, 0.3, 1.0, 6, c, 0.0);
        m.push_blob(Vec3::X * 9.0, 0.3, 0.2, 0.4, 7, 4, c, 0.0);
        m.push_box(Vec3::X * 11.0, Vec3::splat(0.3), c, 0.0);
        let ring = |y: f32, r: f32| [Vec3::Y * y, Vec3::X * r, Vec3::Z * r];
        m.push_tube(&[ring(-3.0, 0.1), ring(-2.0, 0.3), ring(-1.5, 0.2)], 8, c);
        m.push_tube(&[ring(5.0, 0.1), ring(4.0, 0.3), ring(3.0, 0.2)], 8, c);
        assert_eq!(inside_out(&m), (8, 0));
        let mut wrong = Vec::new();
        let parts = crate::people::PARTS.map(crate::people::part_mesh);
        for (what, meshes) in [
            ("part", parts.to_vec()),
            ("thing", crate::goods::thing_meshes()),
            ("plant", crate::plants::plant_meshes()),
            ("fire", vec![mesh_hearth()]),
        ] {
            for (i, m) in meshes.iter().enumerate() {
                let (all, bad) = inside_out(m);
                if bad > 0 {
                    wrong.push(format!("{what} {i}: {bad} of {all}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
