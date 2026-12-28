//! Meshes of the wild food plants besides berries and hazels, and of what is dug and taken from them.
//!
//! What a plant has left is shown by how much of it still stands: every part that is not of leaves or
//! fruit alone carries the share of the stock it stands for, as fruit does (see `flora.rs`).

use std::f32::consts::TAU;

use glam::{Mat4, Vec2, Vec3};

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
/// Where fronds come up in a clump of bracken.
pub const STOOLS: usize = 28;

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

/// Where one stool of a clump of bracken comes up. They are pulled from the last to the first, here
/// and there in the clump, so that it gets thinner. `bracken_stool` in `valley.wgsl` has the same.
pub fn stool(i: usize) -> Vec3 {
    let k = (i * 11) % STOOLS;
    let a = k as f32 * 2.399_963;
    let out = 2.3 * ((k as f32 + 0.5) / STOOLS as f32).sqrt();
    Vec3::new(a.cos(), 0.0, a.sin()) * out
}

/// One frond of bracken: its stalk runs along `way` from 0 to 1, and from `bare` on it carries
/// leaflets on both sides, the longest first. `up` is the side it turns to the light.
pub fn push_frond(
    m: &mut ModelMeshData,
    way: impl Fn(f32) -> Vec3,
    up: Vec3,
    bare: f32,
    half: f32,
    color: [f32; 3],
    kind: f32,
) {
    const PAIRS: usize = 9;
    let stalk = [color[0] * 0.95, color[1] * 0.85, color[2] * 0.70];
    let across = (way(1.0) - way(0.0)).cross(up).normalize_or(Vec3::X);
    // Two sides of a thin stalk, and the rib between the leaflets.
    for (a, b) in [(0.0, bare), (bare, 0.97)] {
        let (from, to) = (way(a), way(b));
        for (p, c) in [
            (from - across * 0.007, stalk),
            (to, stalk),
            (from + across * 0.007, stalk),
        ] {
            push_vertex(m, p, up, c, kind);
        }
    }
    for i in 0..PAIRS {
        let t = i as f32 / PAIRS as f32;
        let at = bare + (1.0 - bare) * t;
        let step = (1.0 - bare) / PAIRS as f32;
        let (a, b) = (way(at), way((at + step * 1.05).min(1.0)));
        let along = b - a;
        let long = half * (1.0 - t).powf(0.85);
        let shade = color.map(|c| c * (0.86 + 0.20 * t));
        for side in [-1.0, 1.0] {
            let out = across * side;
            let tip = a.lerp(b, 0.5) + out * long + along * 0.9 - up * long * 0.22;
            let n = (up + out * 0.25).normalize();
            for p in [a, tip, b] {
                push_vertex(m, p, n, shade, kind);
            }
        }
    }
}

/// How the fronds of a stool stand: which way, how tall and how far each arches over.
fn standing_fronds(i: usize, of: usize) -> impl Iterator<Item = (Vec3, f32, f32)> {
    (0..of).map(move |k| {
        let h = |n: u32| visual_hash01((i * 13 + k) as u32 * 211 + n);
        let a = (k as f32 + 0.8 * h(1)) / of as f32 * TAU + i as f32;
        let tall = 1.02 + 0.32 * h(2);
        (Vec3::new(a.cos(), 0.0, a.sin()), tall, 0.52 + 0.26 * h(3))
    })
}

/// A clump of bracken at the end of summer: fronds arching out from every stool, their leaflets
/// spread to the light. Its height and colour through the year are given by the shader.
pub fn bracken_clump() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..STOOLS {
        let (foot, kind) = (stool(i), LEAF + share_of(i, STOOLS));
        for (k, (out, tall, reach)) in standing_fronds(i, 4).enumerate() {
            let way = |t: f32| {
                let up = tall * (1.75 * t - 0.80 * t * t) / 0.957 - 0.05 * (1.0 - t);
                foot + out * reach * tall * t.powf(1.7) + Vec3::Y * up
            };
            let up = (Vec3::Y + out * 0.7).normalize();
            let light = 0.82 + 0.30 * visual_hash01((i * 7 + k) as u32 * 61);
            push_frond(&mut m, way, up, 0.42, 0.36, [light; 3], kind);
        }
    }
    m
}

/// The same too far off to show leaflets: three broad fronds to a stool.
pub fn bracken_far() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..STOOLS {
        let (foot, kind) = (stool(i), LEAF + share_of(i, STOOLS));
        for (out, tall, reach) in standing_fronds(i, 3) {
            let across = out.cross(Vec3::Y) * 0.38;
            let low = foot + out * 0.10 + Vec3::Y * tall * 0.30;
            let wide = foot + out * reach * 0.45 + Vec3::Y * tall * 0.86;
            let tip = foot + out * reach * 1.25 + Vec3::Y * tall * 0.93;
            let n = (Vec3::Y + out * 0.5).normalize();
            for (p, c) in [
                (low, 0.60),
                (wide - across, 0.90),
                (wide + across, 0.90),
                (wide - across, 0.90),
                (tip, 1.0),
                (wide + across, 0.90),
            ] {
                push_vertex(&mut m, p, n, [c; 3], kind);
            }
        }
    }
    m
}

/// The colours of pulled bracken, green and brown.
const PULLED: [f32; 3] = [0.34, 0.47, 0.17];
const DEAD: [f32; 3] = [0.52, 0.33, 0.15];

/// An armful of pulled bracken lying along x, as heavy as a bundle of leaves. It is pressed flat on
/// the side of whoever holds it.
pub fn bracken_sheaf(brown: bool) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let color = if brown { DEAD } else { PULLED };
    for i in 0..46_usize {
        let h = |k: u32| visual_hash01(i as u32 * 307 + k);
        let a = i as f32 * 2.399_963;
        let r = ((i as f32 + 0.5) / 46.0).sqrt();
        let round = Vec3::new(0.0, a.sin() * 0.17 * r, a.cos() * 0.17 * r);
        // Most lie with their stalks to one side.
        let turn = if h(1) < 0.75 { 1.0 } else { -1.0 };
        let long = 0.95 + 0.30 * h(2);
        let foot = Vec3::new(-turn * (0.44 + 0.12 * h(3)), 0.12, 0.02) + round * 0.75;
        let spray = round * 0.8 + Vec3::new(0.0, h(4) - 0.5, h(5) - 0.5) * 0.12;
        let way = |t: f32| {
            let sag = Vec3::Y * 0.10 * (2.0 * t - 1.0).powi(2);
            let at = foot + Vec3::X * turn * long * t + spray * t - sag;
            Vec3::new(at.x, at.y, at.z.max(at.z * 0.35))
        };
        let up = (round + Vec3::Y * 0.04).normalize_or(Vec3::Y);
        let shade = color.map(|c| c * (0.75 + 0.45 * h(6)));
        push_frond(&mut m, way, up, 0.35, 0.20, shade, 0.0);
    }
    m
}

/// Fronds to a bunch on a roof, and those of a quarter of a bed.
const ON_A_ROOF: usize = 9;
const ON_A_BED: usize = 26;

/// Bracken hanging down a roof as a bunch of leafy twigs does, in the colour of the instance.
pub fn bracken_thatch(size: Vec2, tinted: f32) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..ON_A_ROOF {
        let h = |k: u32| visual_hash01(i as u32 * 401 + k);
        let x = ((i as f32 + 0.5) / ON_A_ROOF as f32 - 0.5) * size.x * 1.1;
        let top = Vec3::new(x, size.y * (0.95 + 0.20 * h(1)), 0.030 + 0.030 * h(2));
        let side = (h(3) - 0.5) * 0.16;
        let long = size.y * (1.05 + 0.25 * h(4));
        let way = |t: f32| top + Vec3::new(side * t, -long * t, 0.05 * t);
        push_frond(
            &mut m,
            way,
            Vec3::Z,
            0.12,
            0.17,
            [0.75 + 0.45 * h(5); 3],
            tinted,
        );
    }
    m
}

/// A quarter of the fronds of a full bed of bracken, lying on a heap that is `high` at a point of
/// the plan from -1 to 1. `half` is half its length, height and width.
pub fn bracken_on_a_bed(quarter: usize, half: Vec3, high: impl Fn(Vec2) -> f32) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..ON_A_BED {
        let n = i * 4 + quarter;
        let h = |k: u32| visual_hash01(n as u32 * 503 + k);
        let r = ((n as f32 + 0.5) / (4 * ON_A_BED) as f32).sqrt() * 0.95;
        let middle = Vec2::from_angle(n as f32 * 2.399_963) * r * Vec2::new(half.x, half.z);
        let turn = if h(1) < 0.5 {
            0.0
        } else {
            std::f32::consts::PI
        };
        let dir = Vec2::from_angle(turn + 0.5 * std::f32::consts::PI + 1.1 * (h(2) - 0.5));
        let long = 0.62 + 0.24 * h(3);
        let way = |t: f32| {
            let p = middle * 0.8 + dir * long * (t - 0.55);
            let up = high(p / Vec2::new(half.x, half.z)).max(0.0);
            Vec3::new(p.x, up + 0.012 + 0.020 * h(4), p.y)
        };
        let green = h(5);
        let c = [0.56 - 0.12 * green, 0.38 + 0.05 * green, 0.17];
        push_frond(
            &mut m,
            way,
            Vec3::Y,
            0.22,
            0.17,
            c.map(|c| c * (0.78 + 0.40 * h(6))),
            0.0,
        );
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
