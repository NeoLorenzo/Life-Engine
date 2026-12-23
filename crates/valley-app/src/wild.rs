//! Meshes of the wild food plants besides berries and hazels, and of what is dug and taken from them.
//!
//! What a plant has left is shown by how much of it still stands: every part that is not of leaves or
//! fruit alone carries the share of the stock it stands for, as fruit does (see `flora.rs`).

use std::f32::consts::TAU;

use glam::{Mat4, Vec3};

use crate::flora::{LEAF, Tuft, push_tuft, push_vertex, share_of};
use crate::geometry::{MODEL_FLOATS_PER_VERT, ModelMeshData};
use crate::season::visual_hash01;

/// Rosettes in a clump of burdock, and bunches of stems in a stand of reedmace. They are dug from the
/// last to the first.
pub const BURDOCKS: usize = 4;
pub const REEDS: usize = 10;
/// Little heaps of acorns that are drawn under an oak.
pub const ACORNS: usize = 24;
/// Mushrooms of one patch.
pub const CAPS: usize = 18;

const WITHERED: [f32; 3] = [0.43, 0.32, 0.20];
const STRAW: [f32; 3] = [0.66, 0.56, 0.35];
const SPIKE: [f32; 3] = [0.30, 0.18, 0.10];

/// Where the crown of one burdock of a clump is.
pub fn burdock(i: usize) -> Vec3 {
    let a = i as f32 / BURDOCKS as f32 * TAU + 0.5;
    let out = 0.42 + 0.16 * visual_hash01(i as u32 * 57 + 3);
    Vec3::new(a.cos(), 0.0, a.sin()) * out
}

/// Where one bunch of reedmace of a stand grows.
pub fn reeds(i: usize) -> Vec3 {
    let a = i as f32 * 2.399_963;
    let out = 1.7 * ((i as f32 + 0.6) / REEDS as f32).sqrt();
    Vec3::new(a.cos(), 0.0, a.sin()) * out
}

/// Where one little heap of acorns lies under its oak.
pub fn acorns(i: usize) -> Vec3 {
    let a = i as f32 * 2.399_963;
    let out = 0.6 + 1.3 * ((i as f32 + 0.5) / ACORNS as f32).sqrt();
    Vec3::new(a.cos(), 0.0, a.sin()) * out
}

/// What has fallen from an oak: acorns, some still in their cups, among a few of its brown leaves.
/// They are picked up from the last heap to the first.
pub fn acorns_on_the_ground() -> ModelMeshData {
    const GREEN: [f32; 3] = [0.52, 0.47, 0.20];
    const BROWN: [f32; 3] = [0.50, 0.30, 0.13];
    const CUP: [f32; 3] = [0.42, 0.35, 0.24];
    const FALLEN: [f32; 3] = [0.50, 0.36, 0.19];
    let mut m = ModelMeshData::default();
    for i in 0..ACORNS {
        let (heap, share) = (acorns(i), share_of(i, ACORNS));
        for k in 0..7 {
            let h = |n: u32| visual_hash01((i * 31 + k) as u32 * 131 + n);
            let at = heap + Vec3::new(h(1) - 0.5, 0.0, h(2) - 0.5) * 0.42 + Vec3::Y * 0.010;
            let a = h(3) * TAU;
            let half = Vec3::new(a.cos(), 0.0, a.sin()) * 0.016;
            let color = if h(4) < 0.3 { GREEN } else { BROWN };
            m.push_pole(at - half, at + half * 0.2, 0.009, 0.010, 6, color, share);
            m.push_pole(at + half * 0.2, at + half, 0.010, 0.003, 6, color, share);
            if h(5) < 0.4 {
                m.push_pole(
                    at - half * 1.4,
                    at - half * 0.5,
                    0.007,
                    0.012,
                    6,
                    CUP,
                    share,
                );
            }
        }
        for k in 0..2 {
            let h = |n: u32| visual_hash01((i * 17 + k) as u32 * 173 + n);
            let a = h(1) * TAU;
            let along = Vec3::new(a.cos(), 0.0, a.sin()) * 0.06;
            let at = heap + Vec3::new(h(2) - 0.5, 0.012, h(3) - 0.5) * 0.5;
            let side = Vec3::Y.cross(along) * 0.45;
            let shade = FALLEN.map(|c| c * (0.8 + 0.4 * h(4)));
            for p in [-along, side, along, -along, along, -side] {
                push_vertex(&mut m, at + p, Vec3::Y, shade, share);
            }
        }
    }
    m
}

/// Where one mushroom of a patch stands, in a loose ring.
pub fn cap(i: usize) -> Vec3 {
    let h = |k: u32| visual_hash01(i as u32 * 89 + k);
    let a = i as f32 * 2.399_963;
    Vec3::new(a.cos(), 0.0, a.sin()) * (0.55 + 0.75 * h(1))
}

/// A patch of mushrooms, young ones with round caps and old ones with flat ones. The sorts that make
/// people ill look just the same.
pub fn mushrooms() -> ModelMeshData {
    const STEM: [f32; 3] = [0.80, 0.74, 0.62];
    const GILLS: [f32; 3] = [0.72, 0.62, 0.46];
    let mut m = ModelMeshData::default();
    for i in 0..CAPS {
        let h = |k: u32| visual_hash01(i as u32 * 149 + k);
        let (at, share) = (cap(i), share_of(i, CAPS));
        let tall = 0.055 + 0.055 * h(1);
        let wide = 0.030 + 0.035 * h(2);
        let lean = Vec3::new(h(3) - 0.5, 0.0, h(4) - 0.5) * 0.03;
        let top = at + lean + Vec3::Y * tall;
        let brown = [0.52, 0.31, 0.16].map(|c| c * (0.75 + 0.45 * h(5)));
        m.push_pole(at, top, wide * 0.34, wide * 0.24, 7, STEM, share);
        m.push_pole(
            top - Vec3::Y * 0.004,
            top,
            wide * 0.8,
            wide * 0.97,
            10,
            GILLS,
            share,
        );
        let high = wide * (0.38 + 0.35 * h(6));
        m.push_blob(top, wide, high, wide, 10, 6, brown, share);
    }
    m
}

/// A broad leaf rising from `base` towards `out` and drooping at its end, its edges a little wavy.
fn push_broad_leaf(m: &mut ModelMeshData, base: Vec3, out: Vec3, long: f32, rise: f32, kind: f32) {
    const ACROSS: [f32; 6] = [0.03, 0.17, 0.24, 0.22, 0.13, 0.0];
    let side = Vec3::Y.cross(out);
    let at = |k: usize| {
        let t = k as f32 / (ACROSS.len() - 1) as f32;
        base + out * long * t + Vec3::Y * long * rise * (t * 2.1 - 1.7 * t * t)
    };
    let shade = |k: usize| [0.80 + 0.06 * k as f32; 3];
    for k in 0..ACROSS.len() - 1 {
        let (a, b) = (at(k), at(k + 1));
        let n = side.cross(a - b).normalize_or(Vec3::Y);
        let n = if n.y < 0.0 { -n } else { n };
        for hand in [-1.0, 1.0] {
            // Each half slopes down to the rib.
            let edge = |p: Vec3, k: usize| {
                p + side * hand * ACROSS[k] * long * 1.5 + Vec3::Y * ACROSS[k] * long * 0.25
            };
            let (c, d) = (edge(a, k), edge(b, k + 1));
            for (p, k) in [(a, k), (b, k + 1), (d, k + 1), (a, k), (d, k + 1), (c, k)] {
                push_vertex(m, p, n, shade(k), kind);
            }
        }
    }
}

/// A clump of burdock: rosettes of great leaves, some with the tall dry stalk of last year and its
/// burs, which is all there is to see of it in winter.
pub fn burdock_clump() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..BURDOCKS {
        let h = |k: u32| visual_hash01(i as u32 * 211 + k);
        let (at, share) = (burdock(i), share_of(i, BURDOCKS));
        for leaf in 0..7 {
            let a = (leaf as f32 + 0.5 * h(leaf)) / 7.0 * TAU;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let (long, rise) = (0.36 + 0.16 * h(20 + leaf), 0.45 + 0.7 * h(40 + leaf));
            push_broad_leaf(&mut m, at + out * 0.03, out, long, rise, LEAF + share);
        }
        if i % 2 == 1 {
            continue;
        }
        let tall = 0.95 + 0.35 * h(9);
        let lean = Vec3::new(h(10) - 0.5, 0.0, h(11) - 0.5) * 0.25;
        let top = at + lean + Vec3::Y * tall;
        m.push_pole(at, top, 0.014, 0.006, 5, WITHERED, share);
        for k in 0..6 {
            let up = 0.45 + 0.09 * k as f32;
            let a = k as f32 * 2.4;
            let from = at.lerp(top, up);
            let end = from + Vec3::new(a.cos(), 0.75, a.sin()) * (0.30 - 0.03 * k as f32);
            m.push_pole(from, end, 0.006, 0.003, 3, WITHERED, share);
            m.push_blob(end, 0.022, 0.022, 0.022, 6, 4, WITHERED, share);
        }
    }
    m
}

/// The same too far off to show single leaves.
pub fn burdock_far() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..BURDOCKS {
        let share = share_of(i, BURDOCKS);
        for leaf in 0..4 {
            let a = leaf as f32 / 4.0 * TAU + i as f32;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            push_broad_leaf(&mut m, burdock(i), out, 0.48, 0.7, LEAF + share);
        }
    }
    m
}

/// A stand of reedmace: tall narrow leaves, green in summer, and stems with their brown spikes that
/// stay up as straw all winter.
fn reed_stand(blades: usize, stems: usize) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..REEDS {
        let (at, share) = (reeds(i), share_of(i, REEDS));
        let mut tuft = ModelMeshData::default();
        push_tuft(
            &mut tuft,
            Tuft {
                blades,
                height: 1.75,
                spread: 0.62,
                width: 0.28 / blades as f32,
                color: [1.0; 3],
                kind: LEAF + share,
            },
        );
        // Dead leaves among them, folded over.
        push_tuft(
            &mut tuft,
            Tuft {
                blades: blades / 2,
                height: 1.05,
                spread: 1.05,
                width: 0.22 / blades as f32,
                color: STRAW,
                kind: share,
            },
        );
        let turn = Mat4::from_translation(at) * Mat4::from_rotation_y(i as f32 * 1.7);
        for v in tuft.floats.as_chunks::<MODEL_FLOATS_PER_VERT>().0 {
            let p = turn.transform_point3(Vec3::new(v[0], v[1], v[2]));
            let n = turn.transform_vector3(Vec3::new(v[3], v[4], v[5]));
            push_vertex(&mut m, p, n, [v[6], v[7], v[8]], v[9]);
        }
        for k in 0..stems {
            let h = |n: u32| visual_hash01((i * 17 + k) as u32 * 311 + n);
            let foot = at + Vec3::new(h(1) - 0.5, 0.0, h(2) - 0.5) * 0.5;
            let tall = 1.55 + 0.45 * h(3);
            let top = foot + Vec3::new(h(4) - 0.5, 0.0, h(5) - 0.5) * 0.22 + Vec3::Y * tall;
            let below = foot.lerp(top, 0.86);
            m.push_pole(foot, top, 0.007, 0.003, 3, STRAW, share);
            m.push_pole(below, below.lerp(top, 0.80), 0.015, 0.014, 5, SPIKE, share);
        }
    }
    m
}

pub fn reedmace() -> ModelMeshData {
    reed_stand(10, 2)
}

pub fn reedmace_far() -> ModelMeshData {
    reed_stand(4, 1)
}

/// A long root with its earth on, hanging from the origin with the stubs of its leaves.
fn push_root(m: &mut ModelMeshData, at: Mat4, long: f32, r: f32, color: [f32; 3], kind: f32) {
    let v = |x: f32, y: f32, z: f32| at.transform_point3(Vec3::new(x, y, z));
    let bend = v(0.012, -long * 0.55, 0.006);
    m.push_pole(v(0.0, 0.0, 0.0), bend, r, r * 0.72, 6, color, kind);
    m.push_pole(
        bend,
        v(-0.004, -long, 0.0),
        r * 0.72,
        r * 0.18,
        6,
        color,
        kind,
    );
    let stub = color.map(|c| c * 0.75);
    m.push_pole(
        v(0.0, -0.004, 0.0),
        v(0.006, 0.05, 0.0),
        r * 0.7,
        r * 0.35,
        5,
        stub,
        kind,
    );
}

/// Roots of a kilogram tied together by their tops, hanging from the origin. In the colour of the
/// instance.
pub fn root_bunch(kind: f32) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..4 {
        let h = |k: u32| visual_hash01(i as u32 * 97 + k);
        let a = i as f32 / 4.0 * TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin()) * 0.020;
        let splay = Mat4::from_rotation_z(-0.13 * a.cos()) * Mat4::from_rotation_x(0.13 * a.sin());
        let c = [0.86 + 0.14 * h(2); 3];
        push_root(
            &mut m,
            Mat4::from_translation(out) * splay,
            0.30 + 0.08 * h(1),
            0.017,
            c,
            kind,
        );
    }
    m
}

/// A digging stick upright, held at the origin, its charred point down.
pub fn digging_stick() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    let wood = crate::goods::PEELED;
    m.push_pole(
        v(0.0, 0.34, 0.0),
        v(0.0, -0.38, 0.0),
        0.017,
        0.018,
        7,
        wood,
        0.0,
    );
    let char = [0.12, 0.10, 0.09];
    m.push_pole(
        v(0.0, -0.38, 0.0),
        v(0.0, -0.56, 0.0),
        0.018,
        0.003,
        7,
        char,
        0.0,
    );
    m
}
