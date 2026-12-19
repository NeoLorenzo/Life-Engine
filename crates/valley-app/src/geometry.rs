//! Procedural low-poly 3D geometry builders (unit meshes + terrain mesh conversion).
//!
//! Pure deterministic flat-shaded geometry; zero simulation RNG used.

use std::f32::consts::TAU;

use glam::{Mat3, Mat4, Vec3};
use valley_core::mesh::{GroundMesh, mesh_height};

use crate::season::{
    BERRY_RED, BIRCH_TRUNK, EMBER_DARK, EMBER_GLOW, FIREWOOD_BROWN, FLAME_ORANGE, HAIR_DARK,
    HUT_LOG, LEATHER_DARK, NUT_BROWN, PINE_CROWN, ROCK_GREY, SHELTER_MAT, SHELTER_RIDGE,
    SHELTER_THATCH, SHELTER_THATCH_ALT, SKIN_TONE, TRUNK_BROWN,
};
use crate::snapshot::RawTri;

/// Stride: 10 floats (`pos[3], normal[3], color[3], kind[1]`) = 40 bytes.
pub const TERRAIN_FLOATS_PER_VERT: usize = 10;
/// Stride: 10 floats (`pos[3], normal[3], color[3], mat_kind[1]`) = 40 bytes.
/// `mat_kind`:
/// - `0.0` = matte static color (trunks, bark, rock, skin, nuts, ash)
/// - `1.0` = birch/hazel deciduous foliage (multiplied by `foliage_color` passed per mesh uniform or instance color)
/// - `2.0` = emissive campfire flame (flickers, ignores shadows)
/// - `3.0` = tinted by `instance.color` (people tunics, camp rings, markers, seasonal canopies)
/// - `4.0` = fruiting berries (visible only when `flags > 0.5`)
pub const MODEL_FLOATS_PER_VERT: usize = 10;
/// Stride: 20 floats (`model[16], color[3], flags[1]`) = 80 bytes per instance.
pub const INSTANCE_FLOATS: usize = 20;
/// Stride: 7 floats (`pos[3], color[4]`) = 28 bytes per line vertex.
pub const LINE_FLOATS_PER_VERT: usize = 7;

#[derive(Debug, Clone, Default)]
pub struct ModelMeshData {
    pub floats: Vec<f32>,
}

impl ModelMeshData {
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
        self.push_quad(p[4], p[7], p[6], p[5], color, mat_kind);
        // Back (-Z)
        self.push_quad(p[1], p[2], p[3], p[0], color, mat_kind);
        // Right (+X)
        self.push_quad(p[5], p[6], p[2], p[1], color, mat_kind);
        // Left (-X)
        self.push_quad(p[0], p[3], p[7], p[4], color, mat_kind);
        // Top (+Y)
        self.push_quad(p[7], p[3], p[2], p[6], color, mat_kind);
        // Bottom (-Y)
        self.push_quad(p[0], p[4], p[5], p[1], color, mat_kind);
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
            self.push_quad(p00, p01, p11, p10, color, mat_kind);
            if r1 > 0.001 {
                self.push_tri(b, p11, p01, color, mat_kind);
            }
            if r0 > 0.001 {
                self.push_tri(a, p00, p10, color, mat_kind);
            }
        }
    }

    /// Thick slab/panel defined by four outer corners `(a, b, c, d)` extruded by `thickness` along normal.
    #[allow(clippy::too_many_arguments)]
    pub fn push_thick_quad(
        &mut self,
        a: Vec3,
        b: Vec3,
        c: Vec3,
        d: Vec3,
        thickness: f32,
        color: [f32; 3],
        mat_kind: f32,
    ) {
        let n = (b - a).cross(c - a).normalize_or(Vec3::Y) * (thickness * 0.5);
        let a0 = a - n;
        let b0 = b - n;
        let c0 = c - n;
        let d0 = d - n;
        let a1 = a + n;
        let b1 = b + n;
        let c1 = c + n;
        let d1 = d + n;
        self.push_quad(a1, b1, c1, d1, color, mat_kind);
        self.push_quad(d0, c0, b0, a0, color, mat_kind);
        self.push_quad(a0, b0, b1, a1, color, mat_kind);
        self.push_quad(b0, c0, c1, b1, color, mat_kind);
        self.push_quad(c0, d0, d1, c1, color, mat_kind);
        self.push_quad(d0, a0, a1, d1, color, mat_kind);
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

/// Convert `RawTri` heightfield/water triangles into flat-shaded GPU vertices (`+Y` normals enforced).
pub fn build_terrain_vertices(triangles: &[RawTri]) -> Vec<f32> {
    let mut floats = Vec::with_capacity(triangles.len() * 3 * TERRAIN_FLOATS_PER_VERT);
    for tri in triangles {
        let p0 = Vec3::from_array(tri.p0);
        let mut p1 = Vec3::from_array(tri.p1);
        let mut p2 = Vec3::from_array(tri.p2);
        let mut n = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y);
        if n.y < 0.0 {
            std::mem::swap(&mut p1, &mut p2);
            n = -n;
        }
        for p in [p0, p1, p2] {
            floats.extend_from_slice(&[
                p.x,
                p.y,
                p.z,
                n.x,
                n.y,
                n.z,
                tri.color[0],
                tri.color[1],
                tri.color[2],
                tri.kind,
            ]);
        }
    }
    floats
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
    segs: usize,
    color: [f32; 4],
) {
    let half_w = width_m * 0.5;
    let r_in = (radius_m - half_w).max(0.05);
    let r_out = radius_m + half_w;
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

/// Bilberry bush cluster (~0.9–1.25 m tall real scale, woody basal twigs + red berries when fruiting).
pub fn mesh_berry_thicket() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    // Subtle dark woody stems sunk slightly so bushes never float on slopes.
    for (ox, oz) in [(0.0, 0.0), (0.55, 0.35), (-0.52, -0.28)] {
        m.push_cylinder(
            Vec3::new(ox, -0.18, oz),
            0.05,
            0.03,
            0.42,
            5,
            TRUNK_BROWN,
            0.0,
        );
    }
    m.push_blob(
        Vec3::new(0.0, 0.48, 0.0),
        0.78,
        0.52,
        0.72,
        7,
        4,
        [1.0, 1.0, 1.0],
        3.0,
    );
    m.push_blob(
        Vec3::new(0.62, 0.36, 0.36),
        0.56,
        0.38,
        0.52,
        6,
        3,
        [0.92, 0.96, 0.90],
        3.0,
    );
    m.push_blob(
        Vec3::new(-0.56, 0.34, -0.28),
        0.54,
        0.36,
        0.50,
        6,
        3,
        [0.95, 0.95, 0.92],
        3.0,
    );
    m.push_blob(
        Vec3::new(-0.18, 0.32, 0.56),
        0.48,
        0.32,
        0.45,
        6,
        3,
        [0.90, 0.94, 0.88],
        3.0,
    );
    // Visible berries only when `flags > 0.5`.
    for (x, y, z) in [
        (0.38, 0.72, 0.48),
        (-0.32, 0.78, 0.34),
        (0.14, 0.86, -0.32),
        (-0.62, 0.54, -0.10),
        (0.72, 0.56, 0.22),
        (0.02, 0.70, 0.64),
        (-0.16, 0.52, 0.82),
    ] {
        m.push_blob(Vec3::new(x, y, z), 0.08, 0.08, 0.08, 5, 2, BERRY_RED, 4.0);
    }
    m
}

/// Hazel shrub clump (~2.2–3.0 m tall real scale): multi-stem woody fan + airy seasonal leaf crowns.
pub fn mesh_hazel_thicket() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let stems = [
        (Vec3::new(-0.14, -0.20, 0.02), Vec3::new(-0.58, 1.95, 0.14)),
        (Vec3::new(0.16, -0.20, 0.12), Vec3::new(0.62, 2.05, 0.42)),
        (
            Vec3::new(-0.04, -0.20, -0.16),
            Vec3::new(-0.18, 2.15, -0.62),
        ),
        (Vec3::new(0.08, -0.20, -0.10), Vec3::new(0.45, 1.85, -0.44)),
        (Vec3::new(0.0, -0.20, 0.0), Vec3::new(0.04, 2.35, 0.06)),
    ];
    for (base, tip) in stems {
        m.push_pole(base, tip, 0.065, 0.032, 5, TRUNK_BROWN, 0.0);
        m.push_blob(
            tip + Vec3::new(0.0, 0.12, 0.0),
            0.68,
            0.62,
            0.64,
            6,
            3,
            [0.96, 0.99, 0.93],
            3.0,
        );
    }
    m.push_blob(
        Vec3::new(0.0, 2.52, 0.0),
        0.78,
        0.58,
        0.74,
        6,
        3,
        [1.0, 1.0, 1.0],
        3.0,
    );
    m
}

/// Slender Scots pine (~10.2 m tall real scale): tapered bark trunk + 4 tiered conifer whorls.
pub fn mesh_pine_tree() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_cylinder(
        Vec3::new(0.0, -0.45, 0.0),
        0.21,
        0.07,
        6.2,
        6,
        TRUNK_BROWN,
        0.0,
    );
    // Subtle root flare grounded into slopes.
    m.push_cylinder(
        Vec3::new(0.0, -0.45, 0.0),
        0.30,
        0.20,
        0.9,
        6,
        TRUNK_BROWN,
        0.0,
    );
    m.push_cone(Vec3::new(0.0, 3.3, 0.0), 1.95, 2.7, 7, PINE_CROWN, 0.0);
    m.push_cone(
        Vec3::new(0.0, 4.9, 0.0),
        1.62,
        2.5,
        7,
        [
            PINE_CROWN[0] * 1.10,
            PINE_CROWN[1] * 1.08,
            PINE_CROWN[2] * 1.04,
        ],
        0.0,
    );
    m.push_cone(
        Vec3::new(0.0, 6.4, 0.0),
        1.24,
        2.3,
        6,
        [
            PINE_CROWN[0] * 1.20,
            PINE_CROWN[1] * 1.18,
            PINE_CROWN[2] * 1.09,
        ],
        0.0,
    );
    m.push_cone(
        Vec3::new(0.0, 7.8, 0.0),
        0.82,
        2.35,
        6,
        [
            PINE_CROWN[0] * 1.30,
            PINE_CROWN[1] * 1.26,
            PINE_CROWN[2] * 1.14,
        ],
        0.0,
    );
    m
}

/// Slender silver birch (~9.6 m tall real scale): pale bark trunk, fork limbs, airy ovoid foliage.
pub fn mesh_birch_tree() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_cylinder(
        Vec3::new(0.0, -0.45, 0.0),
        0.16,
        0.06,
        6.6,
        6,
        BIRCH_TRUNK,
        0.0,
    );
    m.push_pole(
        Vec3::new(0.0, 4.1, 0.0),
        Vec3::new(0.75, 6.1, 0.42),
        0.06,
        0.025,
        5,
        BIRCH_TRUNK,
        0.0,
    );
    m.push_pole(
        Vec3::new(0.0, 4.4, 0.0),
        Vec3::new(-0.68, 6.3, -0.38),
        0.055,
        0.025,
        5,
        BIRCH_TRUNK,
        0.0,
    );
    m.push_blob(
        Vec3::new(0.0, 7.15, 0.0),
        1.45,
        2.05,
        1.35,
        7,
        4,
        [1.0, 1.0, 1.0],
        3.0,
    );
    m.push_blob(
        Vec3::new(0.85, 6.15, 0.48),
        1.05,
        1.25,
        0.95,
        6,
        3,
        [0.95, 0.96, 0.92],
        3.0,
    );
    m.push_blob(
        Vec3::new(-0.78, 6.25, -0.40),
        0.98,
        1.15,
        0.92,
        6,
        3,
        [0.92, 0.95, 0.90],
        3.0,
    );
    m
}

/// Low angular stone outcrop boulders (~0.6–1.45 m tall, deeply anchored into ground).
pub fn mesh_stone_outcrop() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_blob(
        Vec3::new(0.0, 0.35, 0.0),
        1.22,
        0.72,
        0.95,
        5,
        2,
        ROCK_GREY,
        0.0,
    );
    m.push_blob(
        Vec3::new(0.88, 0.22, 0.48),
        0.76,
        0.50,
        0.68,
        5,
        2,
        [
            ROCK_GREY[0] * 0.85,
            ROCK_GREY[1] * 0.85,
            ROCK_GREY[2] * 0.88,
        ],
        0.0,
    );
    m.push_blob(
        Vec3::new(-0.78, 0.18, -0.42),
        0.66,
        0.44,
        0.58,
        5,
        2,
        [
            ROCK_GREY[0] * 1.07,
            ROCK_GREY[1] * 1.05,
            ROCK_GREY[2] * 1.01,
        ],
        0.0,
    );
    // Low embedded flat slab.
    m.push_box(
        Vec3::new(0.24, -0.02, -0.68),
        Vec3::new(0.58, 0.26, 0.42),
        [
            ROCK_GREY[0] * 0.78,
            ROCK_GREY[1] * 0.79,
            ROCK_GREY[2] * 0.82,
        ],
        0.0,
    );
    m
}

fn push_shelter_frame_stage1(m: &mut ModelMeshData) {
    // Ground-sunk A-frame crossed fork poles at front (+Z = +1.30) and back (-Z = -1.30).
    // Doorway opens toward +Z (toward campfire). Base width ~2.20 m, ridge height 1.70 m.
    let ridge_y = 1.70;
    let half_w = 1.12;
    let half_l = 1.28;
    let sink = -0.55;
    for z in [-half_l, half_l] {
        // Left pole extending slightly above ridge into a crossed V-fork.
        m.push_pole(
            Vec3::new(-half_w, sink, z),
            Vec3::new(0.18, ridge_y + 0.24, z),
            0.068,
            0.048,
            5,
            HUT_LOG,
            0.0,
        );
        // Right pole crossing past the ridge.
        m.push_pole(
            Vec3::new(half_w, sink, z),
            Vec3::new(-0.18, ridge_y + 0.24, z),
            0.068,
            0.048,
            5,
            HUT_LOG,
            0.0,
        );
    }
    // Horizontal ridge pole resting cleanly in the front & rear crossed forks.
    m.push_pole(
        Vec3::new(0.0, ridge_y - 0.02, -half_l - 0.22),
        Vec3::new(0.0, ridge_y - 0.02, half_l + 0.26),
        0.064,
        0.060,
        6,
        HUT_LOG,
        0.0,
    );
    // Subtle dark lashing collars at both fork apexes.
    for z in [-half_l, half_l] {
        m.push_blob(
            Vec3::new(0.0, ridge_y, z),
            0.095,
            0.095,
            0.095,
            5,
            2,
            LEATHER_DARK,
            0.0,
        );
    }
}

fn push_shelter_rafters_stage2(m: &mut ModelMeshData) {
    let ridge_y = 1.69;
    let half_w = 1.16;
    let sink = -0.55;
    for &z in &[-0.86, -0.43, 0.0, 0.43, 0.86] {
        m.push_pole(
            Vec3::new(-half_w, sink, z),
            Vec3::new(-0.04, ridge_y, z),
            0.052,
            0.036,
            5,
            HUT_LOG,
            0.0,
        );
        m.push_pole(
            Vec3::new(half_w, sink, z),
            Vec3::new(0.04, ridge_y, z),
            0.052,
            0.036,
            5,
            HUT_LOG,
            0.0,
        );
    }
    // Horizontal side purlins tying rafters together.
    for side in [-1.0_f32, 1.0_f32] {
        m.push_pole(
            Vec3::new(side * 0.68, 0.72, -1.30),
            Vec3::new(side * 0.68, 0.72, 1.30),
            0.036,
            0.034,
            5,
            TRUNK_BROWN,
            0.0,
        );
    }
    // Two vertical rear gable poles closing the back end structure.
    for x in [-0.46_f32, 0.46_f32] {
        m.push_pole(
            Vec3::new(x, sink, -1.28),
            Vec3::new(x, 0.96, -1.28),
            0.044,
            0.036,
            5,
            HUT_LOG,
            0.0,
        );
    }
}

fn push_shelter_floor_mat(m: &mut ModelMeshData) {
    // Low bracken/hide sleeping floor inside the shelter, readable through the open +Z doorway.
    m.push_box(
        Vec3::new(0.0, 0.02, -0.10),
        Vec3::new(0.68, 0.04, 1.02),
        SHELTER_MAT,
        0.0,
    );
}

fn push_shelter_rear_gable(m: &mut ModelMeshData) {
    // Solid sloped triangular rear gable wall (-Z end) extending below y = 0.
    let a = Vec3::new(-1.18, -0.45, -1.31);
    let b = Vec3::new(1.18, -0.45, -1.31);
    let apex = Vec3::new(0.0, 1.74, -1.28);
    let thickness = Vec3::new(0.0, 0.0, -0.10);
    m.push_tri(
        a + thickness,
        apex + thickness,
        b + thickness,
        SHELTER_THATCH,
        0.0,
    );
    m.push_tri(a, b, apex, SHELTER_RIDGE, 0.0);
    m.push_quad(
        a,
        a + thickness,
        apex + thickness,
        apex,
        SHELTER_THATCH_ALT,
        0.0,
    );
    m.push_quad(
        apex,
        apex + thickness,
        b + thickness,
        b,
        SHELTER_THATCH_ALT,
        0.0,
    );
}

fn push_shelter_roof_span(m: &mut ModelMeshData, z0: f32, z1: f32, full: bool) {
    // Sloped layered bough/thatch roof panels on both sides, skirted to y = -0.48 so slopes stay grounded.
    let eave_y = -0.48;
    let eave_x = 1.24;
    let ridge_y = 1.74;
    let ridge_x = 0.05;
    let col_main = if full {
        SHELTER_THATCH
    } else {
        SHELTER_THATCH_ALT
    };
    // Left roof slope (-X)
    m.push_thick_quad(
        Vec3::new(-eave_x, eave_y, z0),
        Vec3::new(-ridge_x, ridge_y, z0),
        Vec3::new(-ridge_x, ridge_y, z1),
        Vec3::new(-eave_x, eave_y, z1),
        0.11,
        col_main,
        0.0,
    );
    // Right roof slope (+X)
    m.push_thick_quad(
        Vec3::new(eave_x, eave_y, z1),
        Vec3::new(ridge_x, ridge_y, z1),
        Vec3::new(ridge_x, ridge_y, z0),
        Vec3::new(eave_x, eave_y, z0),
        0.11,
        col_main,
        0.0,
    );
    if full {
        // Layered horizontal bough/bark shingle bands for crisp low-poly silhouette.
        for (x_f, y_f, col) in [
            (0.92, 0.25, SHELTER_THATCH_ALT),
            (0.62, 0.80, SHELTER_RIDGE),
            (0.32, 1.32, SHELTER_THATCH_ALT),
        ] {
            m.push_thick_quad(
                Vec3::new(-x_f - 0.14, y_f - 0.20, z0 + 0.04),
                Vec3::new(-x_f + 0.08, y_f + 0.20, z0 + 0.04),
                Vec3::new(-x_f + 0.08, y_f + 0.20, z1 - 0.04),
                Vec3::new(-x_f - 0.14, y_f - 0.20, z1 - 0.04),
                0.08,
                col,
                0.0,
            );
            m.push_thick_quad(
                Vec3::new(x_f + 0.14, y_f - 0.20, z1 - 0.04),
                Vec3::new(x_f - 0.08, y_f + 0.20, z1 - 0.04),
                Vec3::new(x_f - 0.08, y_f + 0.20, z0 + 0.04),
                Vec3::new(x_f + 0.14, y_f - 0.20, z0 + 0.04),
                0.08,
                col,
                0.0,
            );
        }
        // Mossy ridge cap along top peak.
        m.push_box(
            Vec3::new(0.0, ridge_y + 0.05, (z0 + z1) * 0.5),
            Vec3::new(0.16, 0.08, (z1 - z0) * 0.5 + 0.06),
            SHELTER_RIDGE,
            0.0,
        );
    }
}

/// Hut stage 1 (`1..=5` logs): bare crossed A-frame fork poles + ridge pole.
pub fn mesh_hut_stage1() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_shelter_frame_stage1(&mut m);
    m
}

/// Hut stage 2 (`6..=11` logs): bare A-frame + diagonal leaning side rafters + rear frame.
pub fn mesh_hut_stage2() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_shelter_frame_stage1(&mut m);
    push_shelter_rafters_stage2(&mut m);
    m
}

/// Hut stage 3 (`12..=17` logs): partial rear bough covering + closed rear gable + sleeping mat.
pub fn mesh_hut_stage3() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_shelter_frame_stage1(&mut m);
    push_shelter_rafters_stage2(&mut m);
    push_shelter_rear_gable(&mut m);
    push_shelter_roof_span(&mut m, -1.36, 0.15, false);
    push_shelter_floor_mat(&mut m);
    m
}

/// Hut stage 4 (`>= 18` logs / complete): full Mesolithic A-frame bough shelter with open +Z doorway.
pub fn mesh_hut_stage4() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_shelter_frame_stage1(&mut m);
    push_shelter_rafters_stage2(&mut m);
    push_shelter_rear_gable(&mut m);
    push_shelter_roof_span(&mut m, -1.38, 1.46, true);
    push_shelter_floor_mat(&mut m);
    m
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
    m.push_cone(Vec3::new(0.0, 0.08, 0.0), 0.18, 0.50, 6, FLAME_ORANGE, 2.0);
    m.push_cone(
        Vec3::new(0.0, 0.09, 0.0),
        0.10,
        0.34,
        5,
        [1.0, 0.88, 0.45],
        2.0,
    );
    m
}

/// Compact woven/heaped nut store pile (~0.84 m diameter × ~0.34 m tall base mesh, sunk into ground).
pub fn mesh_nut_store() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_cone(Vec3::new(0.0, -0.06, 0.0), 0.42, 0.38, 7, NUT_BROWN, 0.0);
    m.push_blob(
        Vec3::new(0.14, 0.07, 0.10),
        0.22,
        0.14,
        0.19,
        5,
        2,
        [0.54, 0.36, 0.18],
        0.0,
    );
    m.push_cylinder(
        Vec3::new(-0.08, -0.06, -0.08),
        0.26,
        0.28,
        0.18,
        6,
        SHELTER_MAT,
        0.0,
    );
    m
}

/// Refined low-poly human figure (~1.70 m tall unit mesh facing `+Z`; scaled by `height_cm` & `weight_kg`).
pub fn mesh_person() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    // Boots/feet grounded at y = 0.
    m.push_box(
        Vec3::new(-0.10, 0.045, 0.04),
        Vec3::new(0.065, 0.045, 0.11),
        LEATHER_DARK,
        0.0,
    );
    m.push_box(
        Vec3::new(0.10, 0.045, 0.04),
        Vec3::new(0.065, 0.045, 0.11),
        LEATHER_DARK,
        0.0,
    );
    // Tapered legs.
    m.push_pole(
        Vec3::new(-0.10, 0.07, 0.0),
        Vec3::new(-0.095, 0.78, 0.0),
        0.065,
        0.088,
        5,
        [0.34, 0.27, 0.21],
        0.0,
    );
    m.push_pole(
        Vec3::new(0.10, 0.07, 0.0),
        Vec3::new(0.095, 0.78, 0.0),
        0.065,
        0.088,
        5,
        [0.34, 0.27, 0.21],
        0.0,
    );
    // Tapered tunic torso tinted by `instance.color` (`mat_kind = 3.0`).
    m.push_cylinder(
        Vec3::new(0.0, 0.68, 0.0),
        0.22,
        0.18,
        0.64,
        7,
        [1.0, 1.0, 1.0],
        3.0,
    );
    // Shoulder cap for strong silhouette.
    m.push_blob(
        Vec3::new(0.0, 1.26, 0.0),
        0.23,
        0.09,
        0.14,
        6,
        2,
        [1.0, 1.0, 1.0],
        3.0,
    );
    // Leather waist belt.
    m.push_cylinder(
        Vec3::new(0.0, 0.87, 0.0),
        0.215,
        0.205,
        0.07,
        7,
        LEATHER_DARK,
        0.0,
    );
    // Naturally angled arms + hands.
    m.push_pole(
        Vec3::new(-0.21, 1.26, 0.0),
        Vec3::new(-0.28, 0.77, 0.04),
        0.060,
        0.046,
        5,
        SKIN_TONE,
        0.0,
    );
    m.push_pole(
        Vec3::new(0.21, 1.26, 0.0),
        Vec3::new(0.28, 0.77, 0.04),
        0.060,
        0.046,
        5,
        SKIN_TONE,
        0.0,
    );
    // Neck.
    m.push_cylinder(
        Vec3::new(0.0, 1.31, 0.0),
        0.062,
        0.056,
        0.11,
        5,
        SKIN_TONE,
        0.0,
    );
    // Head + dark back hair cap so facing direction (`+Z`) reads standing or lying down.
    m.push_blob(
        Vec3::new(0.0, 1.54, 0.0),
        0.135,
        0.16,
        0.14,
        6,
        3,
        SKIN_TONE,
        0.0,
    );
    m.push_blob(
        Vec3::new(0.0, 1.57, -0.04),
        0.142,
        0.145,
        0.125,
        6,
        3,
        HAIR_DARK,
        0.0,
    );
    m
}
