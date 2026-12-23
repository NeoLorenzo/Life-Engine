//! Plant meshes. Crowns are lumpy, smooth-shaded and darker underneath; the shader breaks up their
//! outline close to the camera.
//!
//! `near` meshes are for the couple of hundred metres round the camera, `far` ones for woods in the
//! middle distance and `distant` ones for everything beyond.

use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

use glam::{Vec2, Vec3};

use crate::geometry::{MODEL_FLOATS_PER_VERT, ModelMeshData};
use crate::season::{BIRCH_TRUNK, ROCK_GREY, TRUNK_BROWN, visual_hash01};

/// Material kinds read by the shader. Others are described in `geometry.rs`.
pub const LEAF: f32 = 3.0;
pub const NEEDLE: f32 = 5.0;
/// Parts shown only while more than a share of the plant's stock is left: the fraction is the share,
/// halved for fruit. See [`part`] and [`fruit`].
const FRUIT: f32 = 4.0;
const PART: f32 = 7.0;

/// Logs drawn beside a stump when all are left.
pub const FELLED_LOGS: usize = 3;
/// Sticks under a tree when nobody has gathered any: a kilogram each, as in the engine.
pub const STICKS: usize = 16;
/// Leafy shoots within reach round a standing tree, and the bunches of leaves on each.
pub const SHOOTS: usize = 8;
const BUNCHES: usize = 9;

fn part(i: usize, of: usize) -> f32 {
    PART + (i as f32 / of as f32).min(0.99) + 0.005
}

/// A straight piece of wood lying on the ground, each end at the height of the ground there.
pub struct Lying {
    pub ends: [Vec2; 2],
    r: f32,
}

/// Adds one piece of wood. The kind of its second end is one more than that of its first, which tells
/// the shader where on the ground each vertex belongs. See `ground_rise` in `valley.wgsl`.
fn push_lying(m: &mut ModelMeshData, wood: &Lying, taper: f32, color: [f32; 3], kind: f32) {
    let ends = [(wood.ends[0], wood.r), (wood.ends[1], wood.r * taper)];
    // A little of it is pressed into the turf.
    let [a, b] = ends.map(|(p, r)| Vec3::new(p.x, r * 0.75, p.y));
    let first = m.floats.len();
    let sides = if wood.r > 0.1 { 8 } else { 5 };
    m.push_pole(a, b, wood.r, wood.r * taper, sides, color, kind);
    for vertex in m.floats[first..].as_chunks_mut::<MODEL_FLOATS_PER_VERT>().0 {
        let p = Vec3::new(vertex[0], vertex[1], vertex[2]);
        if p.distance_squared(b) < p.distance_squared(a) {
            vertex[MODEL_FLOATS_PER_VERT - 1] += 1.0;
        }
    }
}

fn fruit(i: usize, of: usize) -> f32 {
    FRUIT + share_of(i, of)
}

/// What to add to the kind of part `i` of so many that go one after another as the stock falls: half
/// the share that has to be left for it to show.
pub fn share_of(i: usize, of: usize) -> f32 {
    0.45 * i as f32 / of as f32 + 0.0025
}

/// How many of the `of` drawn show on a plant with this percentage of its fruit left: always the
/// first ones. As in `part_shown` in `valley.wgsl`.
pub fn fruit_left(percent: u8, of: usize) -> usize {
    let left = f32::from(percent) * 0.01;
    (0..of)
        .take_while(|&i| left >= (fruit(i, of) - FRUIT) * 2.0)
        .count()
}

/// Bunches of berries on a clump and nuts on a hazel. They are picked from the last to the first, so
/// one side after another.
pub const BERRIES: usize = 16;
pub const NUTS: usize = 24;

/// Where a bunch of berries is on its clump: on the outside of the leaves.
pub fn berry(i: usize) -> Vec3 {
    static SPOTS: LazyLock<[Vec3; BERRIES]> = LazyLock::new(|| {
        let leaves = clump();
        std::array::from_fn(|i| {
            let out = Vec2::from_angle(i as f32 / BERRIES as f32 * TAU);
            let out = Vec3::new(out.x, 0.0, out.y);
            let up = 0.20 + 0.16 * visual_hash01(i as u32 * 17);
            let edge = edge_of(&leaves, out, up).expect("leaves all round");
            out * (edge + 0.015) + Vec3::Y * up
        })
    });
    SPOTS[i]
}

/// Where a nut hangs, three to each stem, on a shoot bent down to where hands reach.
pub fn nut(i: usize) -> Vec3 {
    let turn = i as f32 * 2.1;
    let around = Vec3::new(turn.cos(), 0.0, turn.sin()) * 0.05;
    drooping(i / 3) + around - Vec3::Y * 0.04 * (i % 3) as f32
}

/// Where the shoot of a hazel stem that carries its nuts ends.
fn drooping(stem: usize) -> Vec3 {
    let out = Vec2::from_angle(stem as f32 * TAU / 8.0);
    Vec3::new(out.x, 1.50, out.y) * Vec3::new(1.15, 1.0, 1.15)
}

const PINE_BARK: [f32; 3] = [0.56, 0.35, 0.22];
const PINE_BARK_LOW: [f32; 3] = [0.36, 0.27, 0.21];
const PINE_GREEN: [f32; 3] = [0.23, 0.34, 0.21];
const WHITE: [f32; 3] = [1.0; 3];

fn scaled(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| v * k)
}

struct Crown {
    center: Vec3,
    radii: Vec3,
    /// Segments round and rings from bottom to top.
    grid: (usize, usize),
    lumps: f32,
    color: [f32; 3],
    kind: f32,
    seed: u32,
}

fn push_crown(m: &mut ModelMeshData, c: Crown) {
    let (segs, rings) = c.grid;
    let at = |s: usize, r: usize| {
        let s = s % segs;
        let pole = r == 0 || r == rings;
        let cell = if pole { r * 97 } else { r * 97 + s + 1 };
        let bump = 1.0 + c.lumps * (visual_hash01(c.seed.wrapping_mul(7_919) ^ cell as u32) - 0.5);
        let lat = (r as f32 / rings as f32 - 0.5) * PI;
        let lon = (s as f32 + 0.5 * (r % 2) as f32) / segs as f32 * TAU;
        let dir = Vec3::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin());
        let normal = (dir / c.radii).normalize_or(Vec3::Y);
        let shade = 0.62 + 0.38 * (dir.y * 0.5 + 0.5) + 0.25 * (bump - 1.0);
        (
            c.center + dir * c.radii * bump,
            normal,
            scaled(c.color, shade),
        )
    };
    for r in 0..rings {
        for s in 0..segs {
            let odd = r % 2 == 1;
            let [a, b, d, e] = [at(s, r), at(s + 1, r), at(s, r + 1), at(s + 1, r + 1)];
            let tris = if odd {
                [[a, d, e], [a, e, b]]
            } else {
                [[a, d, b], [b, d, e]]
            };
            for (i, t) in tris.into_iter().enumerate() {
                // Skip the triangles that collapse at the poles.
                let flat = if odd { i == 1 } else { i == 0 };
                if (r == 0 && flat) || (r + 1 == rings && !flat) {
                    continue;
                }
                for (p, n, col) in t {
                    push_vertex(m, p, n, col, c.kind);
                }
            }
        }
    }
}

pub fn push_vertex(m: &mut ModelMeshData, p: Vec3, n: Vec3, c: [f32; 3], kind: f32) {
    m.floats
        .extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z, c[0], c[1], c[2], kind]);
}

/// Scots pine, about 13 m: a bare reddish trunk under a broken, flat-topped crown.
pub fn pine_near() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    m.push_pole(
        v(0.0, -0.5, 0.0),
        v(0.05, 4.5, 0.0),
        0.24,
        0.17,
        7,
        PINE_BARK_LOW,
        0.0,
    );
    m.push_pole(
        v(0.05, 4.5, 0.0),
        v(-0.08, 9.0, 0.1),
        0.17,
        0.11,
        6,
        PINE_BARK,
        0.0,
    );
    m.push_pole(
        v(-0.08, 9.0, 0.1),
        v(0.05, 12.0, 0.0),
        0.11,
        0.04,
        5,
        PINE_BARK,
        0.0,
    );
    for (i, (from, tip, r)) in [
        (6.6, v(1.9, 7.6, 0.6), 1.15),
        (7.3, v(-1.8, 8.3, 0.9), 1.25),
        (8.0, v(0.3, 8.9, -1.9), 1.30),
        (8.7, v(1.5, 10.0, 1.0), 1.35),
        (9.2, v(-1.2, 10.6, -0.7), 1.40),
        (10.0, v(0.2, 11.9, 0.1), 1.55),
    ]
    .into_iter()
    .enumerate()
    {
        m.push_pole(v(0.0, from, 0.0), tip, 0.07, 0.03, 4, PINE_BARK, 0.0);
        push_crown(
            &mut m,
            Crown {
                center: tip + v(0.0, 0.15, 0.0),
                radii: v(r, r * 0.58, r),
                grid: (9, 6),
                lumps: 0.5,
                color: scaled(PINE_GREEN, 0.9 + 0.04 * i as f32),
                kind: NEEDLE,
                seed: 11 + i as u32,
            },
        );
    }
    push_shoots(&mut m, 0.24, PINE_BARK_LOW, PINE_GREEN, NEEDLE);
    m
}

pub fn pine_far() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    m.push_pole(
        v(0.0, -0.5, 0.0),
        v(0.0, 9.0, 0.0),
        0.22,
        0.14,
        3,
        PINE_BARK,
        0.0,
    );
    push_crown(
        &mut m,
        Crown {
            center: v(0.0, 9.8, 0.0),
            radii: v(2.4, 2.5, 2.4),
            grid: (5, 3),
            lumps: 0.4,
            color: scaled(PINE_GREEN, 0.95),
            kind: NEEDLE,
            seed: 3,
        },
    );
    m
}

/// Silver birch, about 11 m, with drooping outer sprays.
pub fn birch_near() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    let twig = [0.36, 0.27, 0.24];
    m.push_pole(
        v(0.0, -0.5, 0.0),
        v(0.1, 4.2, 0.05),
        0.16,
        0.11,
        7,
        BIRCH_TRUNK,
        0.0,
    );
    m.push_pole(
        v(0.1, 4.2, 0.05),
        v(-0.05, 10.4, 0.0),
        0.11,
        0.02,
        5,
        BIRCH_TRUNK,
        0.0,
    );
    for y in [0.6, 1.5, 2.3, 3.4] {
        let side = if y as i32 % 2 == 0 { 0.10 } else { -0.10 };
        m.push_blob(
            v(side, y, 0.07),
            0.06,
            0.035,
            0.06,
            5,
            2,
            [0.16, 0.14, 0.13],
            0.0,
        );
    }
    for (i, (from, tip, r)) in [
        (3.6, v(1.35, 5.4, 0.5), 1.0),
        (4.2, v(-1.25, 5.9, 0.7), 1.05),
        (4.9, v(0.2, 6.4, -1.35), 1.05),
        (5.7, v(1.0, 7.6, -0.4), 1.1),
        (6.4, v(-0.8, 8.2, -0.3), 1.05),
        (7.2, v(0.15, 9.0, 0.55), 1.05),
        (8.2, v(0.0, 10.2, 0.0), 0.8),
    ]
    .into_iter()
    .enumerate()
    {
        m.push_pole(v(0.05, from, 0.0), tip, 0.05, 0.012, 4, twig, 0.0);
        for k in 0..3 {
            let a = (i * 3 + k) as f32 * 2.1;
            let end = tip + v(a.cos() * r * 0.9, 0.35 - 0.4 * k as f32, a.sin() * r * 0.9);
            m.push_pole(
                tip * 0.8 + v(0.0, from * 0.2, 0.0),
                end,
                0.018,
                0.005,
                3,
                twig,
                0.0,
            );
        }
        push_crown(
            &mut m,
            Crown {
                center: tip,
                radii: v(r * 1.25, r * 1.45, r * 1.25),
                grid: (9, 6),
                lumps: 0.45,
                color: scaled(WHITE, 0.94 + 0.03 * (i % 3) as f32),
                kind: LEAF,
                seed: 40 + i as u32,
            },
        );
    }
    push_shoots(&mut m, 0.16, twig, WHITE, LEAF);
    m
}

pub fn birch_far() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    m.push_pole(
        v(0.0, -0.5, 0.0),
        v(0.0, 5.5, 0.0),
        0.15,
        0.10,
        3,
        BIRCH_TRUNK,
        0.0,
    );
    push_crown(
        &mut m,
        Crown {
            center: v(0.0, 7.4, 0.0),
            radii: v(1.9, 3.4, 1.9),
            grid: (5, 3),
            lumps: 0.4,
            color: WHITE,
            kind: LEAF,
            seed: 5,
        },
    );
    m
}

/// A spreading broadleaf, about 12 m.
pub fn broadleaf_near() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    let bark = [0.34, 0.29, 0.24];
    m.push_pole(
        v(0.0, -0.5, 0.0),
        v(0.0, 3.2, 0.0),
        0.36,
        0.26,
        8,
        bark,
        0.0,
    );
    for (i, (tip, r)) in [
        (v(2.5, 5.8, 0.6), 1.9),
        (v(-2.3, 6.1, 1.0), 1.9),
        (v(0.2, 6.2, -2.4), 1.9),
        (v(0.5, 6.3, 2.5), 1.8),
        (v(1.2, 8.6, -0.5), 2.1),
        (v(-1.0, 9.0, 0.4), 2.1),
        (v(0.1, 10.3, 0.2), 1.6),
    ]
    .into_iter()
    .enumerate()
    {
        m.push_pole(v(0.0, 2.9, 0.0), tip, 0.16, 0.04, 5, bark, 0.0);
        for k in 0..3 {
            let a = (i * 3 + k) as f32 * 2.1;
            let end = tip + v(a.cos() * r * 0.85, 0.5, a.sin() * r * 0.85);
            m.push_pole(
                tip * 0.85 + v(0.0, 0.5, 0.0),
                end,
                0.035,
                0.008,
                3,
                bark,
                0.0,
            );
        }
        push_crown(
            &mut m,
            Crown {
                center: tip,
                radii: v(r, r * 0.8, r),
                grid: (10, 7),
                lumps: 0.42,
                color: scaled(WHITE, 0.80 + 0.03 * (i % 4) as f32),
                kind: LEAF,
                seed: 80 + i as u32,
            },
        );
    }
    push_shoots(&mut m, 0.34, bark, WHITE, LEAF);
    m
}

pub fn broadleaf_far() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    m.push_pole(
        v(0.0, -0.5, 0.0),
        v(0.0, 4.5, 0.0),
        0.34,
        0.24,
        3,
        [0.34, 0.29, 0.24],
        0.0,
    );
    push_crown(
        &mut m,
        Crown {
            center: v(0.0, 7.6, 0.0),
            radii: v(3.6, 3.7, 3.6),
            grid: (6, 3),
            lumps: 0.4,
            color: scaled(WHITE, 0.86),
            kind: LEAF,
            seed: 9,
        },
    );
    m
}

/// A tree a pixel or two wide: its crown alone, reaching lower to stand in for the trunk.
fn distant(center: Vec3, radii: Vec3, shade: [f32; 3], kind: f32) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_crown(
        &mut m,
        Crown {
            center,
            radii,
            grid: (4, 2),
            lumps: 0.2,
            color: shade,
            kind,
            seed: 7,
        },
    );
    m
}

pub fn pine_distant() -> ModelMeshData {
    let (center, radii) = (Vec3::new(0.0, 8.8, 0.0), Vec3::new(2.5, 3.8, 2.5));
    distant(center, radii, scaled(PINE_GREEN, 0.95), NEEDLE)
}

pub fn birch_distant() -> ModelMeshData {
    let (center, radii) = (Vec3::new(0.0, 6.8, 0.0), Vec3::new(2.1, 4.2, 2.1));
    distant(center, radii, WHITE, LEAF)
}

pub fn broadleaf_distant() -> ModelMeshData {
    let (center, radii) = (Vec3::new(0.0, 7.0, 0.0), Vec3::new(3.9, 4.6, 3.9));
    distant(center, radii, scaled(WHITE, 0.86), LEAF)
}

/// Narrow upright leaves fanning from a point. Normals point up so that a tuft is lit like the turf.
pub struct Tuft {
    pub blades: usize,
    pub height: f32,
    pub spread: f32,
    pub width: f32,
    pub color: [f32; 3],
    pub kind: f32,
}

pub fn push_tuft(m: &mut ModelMeshData, t: Tuft) {
    for i in 0..t.blades {
        let h = |k: u32| visual_hash01(i as u32 * 131 + k);
        let a = (i as f32 + h(1)) / t.blades as f32 * TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-a.sin(), 0.0, a.cos()) * t.width * 0.5;
        let tall = t.height * (0.6 + 0.4 * h(2));
        let base = out * t.spread * 0.35 * h(3);
        let mid = base + out * t.spread * 0.35 + Vec3::Y * tall * 0.65;
        let tip = base + out * t.spread * (0.7 + 0.3 * h(4)) + Vec3::Y * tall;
        let n = (Vec3::Y + out * 0.35).normalize();
        let (low, high) = (scaled(t.color, 0.55), scaled(t.color, 1.05));
        for (p, c) in [
            (base - side, low),
            (mid - side, high),
            (base + side, low),
            (base + side, low),
            (mid - side, high),
            (mid + side, high),
            (mid - side, high),
            (tip, high),
            (mid + side, high),
        ] {
            push_vertex(m, p, n, c, t.kind);
        }
    }
}

pub fn grass_tuft() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_tuft(
        &mut m,
        Tuft {
            blades: 9,
            height: 0.36,
            spread: 0.30,
            width: 0.035,
            color: WHITE,
            kind: LEAF,
        },
    );
    m
}

pub fn fern() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_tuft(
        &mut m,
        Tuft {
            blades: 15,
            height: 0.50,
            spread: 0.72,
            width: 0.085,
            color: WHITE,
            kind: LEAF,
        },
    );
    m
}

/// A stump and the logs of the tree that stood on it.
pub fn felled_tree() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    let cut = [0.80, 0.66, 0.45];
    m.push_pole(
        v(0.0, -0.4, 0.0),
        v(0.0, 0.42, 0.0),
        0.24,
        0.17,
        8,
        TRUNK_BROWN,
        PART,
    );
    m.push_cone(v(0.0, 0.42, 0.0), 0.165, 0.13, 8, cut, PART);
    for (i, log) in logs().iter().enumerate() {
        push_lying(&mut m, log, 0.9, TRUNK_BROWN, part(i, FELLED_LOGS));
        let a = v(log.ends[0].x, log.r * 0.75, log.ends[0].y);
        let end = v(0.01, 0.0, 0.0);
        m.push_pole(a - end, a, log.r, log.r, 8, cut, part(i, FELLED_LOGS));
    }
    m
}

/// The logs of a felled tree, in a line from its stump.
pub fn logs() -> [Lying; FELLED_LOGS] {
    std::array::from_fn(|i| {
        let from = 0.8 + 2.6 * i as f32;
        let side = 0.12 * (i as f32 - 1.0);
        Lying {
            ends: [Vec2::new(from, side), Vec2::new(from + 2.4, side * 0.4)],
            r: 0.19 - 0.03 * i as f32,
        }
    })
}

/// Fallen branches lying round a point, fewer as they are carried off.
pub fn wood_pile() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for (i, stick) in sticks().iter().enumerate() {
        let brown = scaled(TRUNK_BROWN, 0.85 + 0.4 * visual_hash01(i as u32 * 131 + 5));
        push_lying(&mut m, stick, 0.5, brown, part(i, STICKS));
    }
    m
}

/// Where the branches of [`wood_pile`] lie: one after another round the tree, so that whoever picks
/// them up goes round it once.
pub fn sticks() -> [Lying; STICKS] {
    std::array::from_fn(|i| {
        let h = |k: u32| visual_hash01(i as u32 * 131 + k);
        let turn = (i as f32 + 0.5 * h(7)) / STICKS as f32 * TAU;
        let mid = Vec2::from_angle(turn) * (0.9 + 1.7 * h(1).sqrt());
        let half = Vec2::from_angle(h(2) * TAU) * (0.33 + 0.20 * h(3));
        Lying {
            ends: [mid - half, mid + half],
            // A kilogram, whatever its length: 5 cm thick at 80 cm.
            r: 0.029 * (0.40 / half.length()).sqrt(),
        }
    })
}

/// Where shoot `i` ends, on the plan and how high.
pub fn shoot(i: usize) -> (Vec2, f32) {
    let h = |k: u32| visual_hash01(i as u32 * 517 + k);
    let turn = (i as f32 + 0.4 * h(1)) / SHOOTS as f32 * TAU;
    let out = Vec2::from_angle(turn) * (0.90 + 0.15 * h(2));
    (out, 1.10 + 0.35 * h(3))
}

/// The leaves people can reach: shoots from the lower trunk. Bunch after bunch is gone as they are
/// picked, which the shader tells from the kind. See `part_shown` in `valley.wgsl`.
fn push_shoots(m: &mut ModelMeshData, trunk: f32, bark: [f32; 3], leaf: [f32; 3], kind: f32) {
    for i in 0..SHOOTS {
        let (out, up) = shoot(i);
        let tip = Vec3::new(out.x, up, out.y);
        let root = Vec3::new(out.x, 0.0, out.y).normalize() * trunk * 0.8 + Vec3::Y * (up - 0.32);
        m.push_pole(root, tip, 0.016, 0.005, 4, bark, 0.0);
        for k in 0..BUNCHES {
            let h = |n: u32| visual_hash01((i * BUNCHES + k) as u32 * 211 + n);
            // From the tip inwards, on either side.
            let along = 1.0 - 0.72 * k as f32 / BUNCHES as f32;
            let foot = root.lerp(tip, along);
            let ahead = (tip - root).normalize();
            let side = ahead.cross(Vec3::Y).normalize() * if k % 2 == 0 { 1.0 } else { -1.0 };
            let way =
                (ahead * (0.35 + 0.5 * h(1)) + side + Vec3::Y * (0.5 * h(2) - 0.35)).normalize();
            let wide = way.cross(Vec3::Y).normalize() * (0.07 + 0.03 * h(3));
            let long = way * (0.24 + 0.10 * h(4));
            let (mid, end) = (foot + long * 0.5, foot + long - Vec3::Y * 0.05);
            let n = wide.cross(long).normalize();
            let n = if n.y < 0.0 { -n } else { n };
            let kind = kind + 0.4 * (i * BUNCHES + k) as f32 / (SHOOTS * BUNCHES) as f32 + 0.005;
            let c = scaled(leaf, 0.75 + 0.35 * h(5));
            for p in [foot, mid - wide, mid + wide, mid + wide, mid - wide, end] {
                push_vertex(m, p, n, c, kind);
            }
        }
    }
}

/// One loose stone fit for an axe, gone once it is picked up.
pub fn loose_stone() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    // Two kilograms of it.
    m.push_blob(
        Vec3::Y * 0.028,
        0.075,
        0.045,
        0.055,
        7,
        4,
        ROCK_GREY,
        part(0, 1),
    );
    m
}

/// Bilberry clump, about 0.6 m, with as many berries as are left to pick. Its skirts reach into the
/// ground, or it would seem to hover.
/// How far out from the middle the leaves of `m` reach towards `out` at height `y`.
fn edge_of(m: &ModelMeshData, out: Vec3, y: f32) -> Option<f32> {
    let from = Vec3::Y * y;
    let corner = |v: &[f32]| Vec3::new(v[0], v[1], v[2]);
    let hits = m
        .floats
        .as_chunks::<{ 3 * MODEL_FLOATS_PER_VERT }>()
        .0
        .iter()
        .filter_map(|t| {
            let [a, b, c] = [0, 1, 2].map(|i| corner(&t[i * MODEL_FLOATS_PER_VERT..]));
            let (ab, ac) = (b - a, c - a);
            let side = out.cross(ac);
            let flat = ab.dot(side);
            let to = (from - a) / flat;
            let (u, over) = (to.dot(side), to.cross(ab));
            let v = over.dot(out);
            (flat.abs() > 1e-9 && u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| over.dot(ac))
        });
    hits.reduce(f32::max).filter(|&far| far > 0.0)
}

/// The leaves of a clump of berries.
fn clump() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    for (i, (p, r)) in [
        (v(0.0, 0.29, 0.0), 0.52),
        (v(0.46, 0.18, 0.26), 0.40),
        (v(-0.42, 0.17, -0.20), 0.40),
        (v(-0.14, 0.15, 0.44), 0.36),
    ]
    .into_iter()
    .enumerate()
    {
        push_crown(
            &mut m,
            Crown {
                center: p,
                radii: v(r, r * 0.62, r),
                grid: (10, 7),
                lumps: 0.45,
                color: scaled(WHITE, 0.9 + 0.03 * i as f32),
                kind: LEAF,
                seed: 120 + i as u32,
            },
        );
    }
    m
}

pub fn berry_bush() -> ModelMeshData {
    let mut m = clump();
    for i in 0..BERRIES {
        m.push_blob(
            berry(i),
            0.035,
            0.035,
            0.035,
            5,
            3,
            [0.40, 0.12, 0.34],
            fruit(i, BERRIES),
        );
    }
    m
}

/// Bushes too far away to show leaves.
pub fn bush_far() -> ModelMeshData {
    bush(Vec3::new(0.68, 0.42, 0.68), 0.32)
}

pub fn hazel_far() -> ModelMeshData {
    bush(Vec3::new(1.02, 1.76, 1.02), 1.34)
}

fn bush(radii: Vec3, middle: f32) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_crown(
        &mut m,
        Crown {
            center: Vec3::new(0.0, middle, 0.0),
            radii,
            grid: (5, 3),
            lumps: 0.4,
            color: scaled(WHITE, 0.9),
            kind: LEAF,
            seed: 21,
        },
    );
    m
}

/// Hazel, about 3.5 m: a fan of stems from one stool, with nuts shown in season.
pub fn hazel() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    for i in 0..8u32 {
        let a = i as f32 * TAU / 8.0 + visual_hash01(i) * 0.6;
        let lean = if i == 0 {
            0.1
        } else {
            0.65 + 0.55 * visual_hash01(i + 50)
        };
        let tall = 2.5 + 0.9 * visual_hash01(i + 90);
        let dir = v(a.cos(), 0.0, a.sin());
        let mid = dir * lean * 0.4 + Vec3::Y * tall * 0.55;
        let tip = dir * lean + Vec3::Y * tall;
        m.push_pole(
            dir * 0.1 - Vec3::Y * 0.2,
            mid,
            0.05,
            0.035,
            5,
            TRUNK_BROWN,
            0.0,
        );
        m.push_pole(mid, tip + Vec3::Y * 0.3, 0.035, 0.010, 4, TRUNK_BROWN, 0.0);
        for k in 0..2u32 {
            let b = a + 1.0 - 2.0 * k as f32;
            let end = mid + v(b.cos() * 0.7, 0.6, b.sin() * 0.7);
            m.push_pole(mid, end, 0.018, 0.006, 3, TRUNK_BROWN, 0.0);
        }
        push_crown(
            &mut m,
            Crown {
                center: tip,
                radii: v(0.68, 0.60, 0.68),
                grid: (9, 6),
                lumps: 0.5,
                color: scaled(WHITE, 0.86 + 0.12 * visual_hash01(i + 7)),
                kind: LEAF,
                seed: 160 + i,
            },
        );
        let end = drooping(i as usize);
        m.push_pole(mid.lerp(tip, 0.6), end, 0.014, 0.005, 3, TRUNK_BROWN, 0.0);
        for k in 0..3 {
            let n = 3 * i as usize + k;
            m.push_blob(
                nut(n),
                0.04,
                0.04,
                0.04,
                5,
                3,
                [0.66, 0.50, 0.26],
                fruit(n, NUTS),
            );
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Leaves would hide it from people, and nobody picks what is too high for them.
    #[test]
    fn fruit_hangs_where_hands_get_at_it() {
        for i in 0..BERRIES {
            let at = berry(i);
            let out = Vec3::new(at.x, 0.0, at.z).normalize();
            let leaves = edge_of(&clump(), out, at.y).expect("leaves all round");
            let past = Vec2::new(at.x, at.z).length() - leaves;
            assert!((0.0..0.03).contains(&past), "{i}: {at} {past}");
            assert!((0.1..0.5).contains(&at.y), "{i}: {at}");
        }
        for i in 0..NUTS {
            // On the largest hazel somebody of 1.55 m reaches 1.78 m.
            let high = nut(i).y * 1.18;
            assert!((1.2..1.78).contains(&high), "{i}: {high}");
        }
    }
}
