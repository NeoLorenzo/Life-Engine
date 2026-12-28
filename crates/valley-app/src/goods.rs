//! What the things of a camp look like: huts, beds, stores, racks, spits and firewood.
//!
//! Everything made of sticks is a list of poles, so that a thing half built, or a hut with half its
//! logs, shows exactly the sticks that are in it. Food is drawn by weight.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use glam::{Mat4, Quat, Vec2, Vec3};
use valley_core::cooking::Structure;
use valley_core::engine::ValleyState;
use valley_core::food::{FoodKind, kcal_per_kg_of};
use valley_core::store_tiers::StoreTier;
use valley_core::units::PointCm;

use crate::bucket::{ICE, WATER, bucket_mesh, water_mesh};
use crate::camp::{
    Camps, Fire, Goods, Hung, Item, Piece, Plot, SkinPiles, household_goods, right_of, spit_line,
};
use crate::deer::{DEER_PARTS, DeerPart, deer_meshes};
use crate::ducks::{DUCK_PARTS, DuckPart, duck_body, duck_meshes};
use crate::fibre::{BUNCHES, nettles_mesh};
use crate::geometry::ModelMeshData;
use crate::grip::{Grip, grips, with_the_next};
use crate::ground::Ground;
use crate::hares::hare_meshes;
use crate::hunt::{HUNT_PARTS, HuntPart, draw_kept, hunt_meshes, strip_mesh};
use crate::indoors::{draw_hoop, draw_inside};
use crate::people::{Part, part_mesh};
use crate::season::{ROCK_GREY, visual_hash01};
use crate::sets::{NET_BUNCH_M2, SET_PARTS, SetPart, set_meshes};
use crate::snapshot::LiveSnapshot;
use crate::wild::{digging_stick, root_bunch};

/// So many dried fish of a kilogram lie on the front half of a crib before the back is used as well.
const HALF_A_CRIB: f32 = 100.0;
/// Length of the drawn fish, one of a kilogram: a perch of that weight is 40 cm long. Others are as
/// much longer and thicker as [`Piece::size`] says.
const FISH_M: f32 = 0.40;
/// A stick of firewood weighs a kilogram: 80 cm long and 5 cm thick.
const FIREWOOD_M: f32 = 0.80;
pub const FIREWOOD_R: f32 = 0.025;
/// What makes such a stick weigh a kilogram.
pub const FIREWOOD_KG_M3: f32 = 1.0 / (PI * FIREWOOD_R * FIREWOOD_R * FIREWOOD_M);
/// Sticks this far off are too thin to see.
pub const DRAW_M: f32 = 260.0;
/// Single nuts can be told apart up to here.
pub const NUTS_M: f32 = 45.0;

/// Weights of the heaps of nuts there is a mesh for. One in between is one of these made a little
/// larger or smaller, so the nuts themselves stay nut-sized.
const NUT_HEAP_KG: [f32; 13] = [
    0.4, 0.6, 0.9, 1.4, 2.1, 3.2, 4.8, 7.2, 11.0, 16.0, 24.0, 34.0, 46.0,
];
/// Weights of nuts poured level between the walls of a crib there is a mesh for.
const NUT_FILL_KG: [f32; 7] = [14.0, 20.0, 28.0, 40.0, 57.0, 80.0, 110.0];
/// As `nut_kg_per_m3` in the engine.
const NUTS_KG_M3: f32 = 450.0;

/// What a piece of food that is hung up, roasted or carried on a string is of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Flesh {
    #[default]
    Fish,
    Hare,
    Venison,
    Root,
    Duck,
}

impl Flesh {
    pub const fn of(food: FoodKind) -> Self {
        match food {
            FoodKind::Hare | FoodKind::CookedHare | FoodKind::DriedHare => Self::Hare,
            FoodKind::Venison | FoodKind::CookedVenison | FoodKind::DriedVenison => Self::Venison,
            FoodKind::Roots | FoodKind::CookedRoots | FoodKind::DriedRoots => Self::Root,
            FoodKind::Duck | FoodKind::CookedDuck | FoodKind::DriedDuck => Self::Duck,
            _ => Self::Fish,
        }
    }

    pub const fn thing(self) -> Thing {
        match self {
            Self::Fish => Thing::Fish,
            Self::Hare => Thing::Meat,
            Self::Venison => Thing::Hunt(HuntPart::Strip),
            Self::Root => Thing::Roots,
            Self::Duck => Thing::Duck(DuckPart::Killed),
        }
    }

    /// A piece of a kilogram, hanging from the origin.
    pub fn mesh(self) -> ModelMeshData {
        match self {
            Self::Fish => fish_mesh(),
            Self::Hare => meat_mesh(),
            Self::Venison => strip_mesh(),
            Self::Root => root_bunch(TINTED),
            Self::Duck => duck_body(),
        }
    }

    pub const fn fresh(self) -> [f32; 3] {
        FRESH[self as usize]
    }

    pub const fn roast(self) -> [f32; 3] {
        ROAST[self as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thing {
    /// A unit pole, from the origin to +y.
    Pole,
    Firewood,
    /// Hangs down from its tail.
    Fish,
    Bed,
    /// A bunch of leaves on a hut.
    Tuft,
    /// A sheet of bark a metre each way, standing on its foot with its outside to +z.
    Sheet,
    /// A kilogram of roots tied by their tops.
    Roots,
    DiggingStick,
    Axe,
    Stone,
    /// A heap of nuts from afar, or of earth.
    Dome,
    HareBody,
    HareHead,
    HareEars,
    HareHind,
    HareFore,
    /// A whole hare from afar.
    HareFar,
    /// Half a skinned hare, hanging from its hind leg.
    Meat,
    /// A hare's skin lying flat along x, with the inside up.
    Skin,
    /// The same with the fur up.
    Pelt,
    /// Bark or cord wound up, a metre a turn.
    Coil,
    Flake,
    Tray,
    /// A bucket of birch bark, and the top of what is in it.
    Bucket,
    Water,
    /// Where a strip of bark came off a trunk.
    Scar,
    /// One nettle more than this, with leaves or dry.
    Nettles(usize, bool),
    Nuts(usize),
    /// Nuts between the walls of a crib.
    NutFill(usize),
    Deer(DeerPart),
    Hunt(HuntPart),
    Duck(DuckPart),
    Set(SetPart),
    /// A quarter of the fronds on a bed of bracken, and a bunch of them on a hut.
    Fronds(usize),
    Thatch,
    /// Snow on a piece of a roof.
    Snow,
}

pub const THINGS: usize = SNOW + 1;
const SNOW: usize = SET + SET_PARTS;
const SET: usize = DUCK + DUCK_PARTS;
const DUCK: usize = HUNT + HUNT_PARTS;
const HUNT: usize = DEER + DEER_PARTS;
const DEER: usize = NETTLES + 2 * BUNCHES + NUT_HEAP_KG.len() + NUT_FILL_KG.len();
const NETTLES: usize = 31;

impl Thing {
    pub fn slot(self) -> usize {
        match self {
            Self::Pole => 0,
            Self::Firewood => 1,
            Self::Fish => 2,
            Self::Bed => 3,
            Self::Tuft => 4,
            Self::Axe => 5,
            Self::Stone => 6,
            Self::Dome => 7,
            Self::Coil => 8,
            Self::Flake => 9,
            Self::Tray => 10,
            Self::Scar => 11,
            Self::HareBody => 12,
            Self::HareHead => 13,
            Self::HareEars => 14,
            Self::HareHind => 15,
            Self::HareFore => 16,
            Self::HareFar => 17,
            Self::Meat => 18,
            Self::Skin => 19,
            Self::Pelt => 20,
            Self::Sheet => 21,
            Self::Roots => 22,
            Self::DiggingStick => 23,
            Self::Bucket => 24,
            Self::Water => 25,
            Self::Thatch => 26,
            Self::Fronds(quarter) => 27 + quarter,
            Self::Nettles(more, dry) => NETTLES + more + if dry { BUNCHES } else { 0 },
            Self::Nuts(size) => NETTLES + 2 * BUNCHES + size,
            Self::NutFill(size) => NETTLES + 2 * BUNCHES + NUT_HEAP_KG.len() + size,
            Self::Deer(part) => DEER + part as usize,
            Self::Hunt(part) => HUNT + part as usize,
            Self::Duck(part) => DUCK + part as usize,
            Self::Set(part) => SET + part as usize,
            Self::Snow => SNOW,
        }
    }
}

/// The mesh of every thing, by [`Thing::slot`].
pub fn thing_meshes() -> Vec<ModelMeshData> {
    let mut out = vec![
        pole_mesh(),
        firewood_mesh(),
        fish_mesh(),
        bed_mesh(),
        tuft_mesh(),
        part_mesh(Part::Axe),
        stone_mesh(),
        dome_mesh(),
        part_mesh(Part::Coil),
        part_mesh(Part::Flake),
        part_mesh(Part::Tray),
        crate::wound::strip_mesh(),
    ];
    out.extend(hare_meshes());
    out.extend([meat_mesh(), skin_mesh(false), skin_mesh(true), sheet_mesh()]);
    out.extend([root_bunch(TINTED), digging_stick()]);
    out.extend([bucket_mesh(false), water_mesh(true)]);
    out.push(crate::wild::bracken_thatch(TUFT_M, TINTED));
    out.extend((0..4).map(|q| crate::wild::bracken_on_a_bed(q, BED_M, bed_height)));
    for dry in [false, true] {
        out.extend((0..BUNCHES).map(|more| nettles_mesh(more, dry)));
    }
    out.extend(NUT_HEAP_KG.map(nut_heap_mesh));
    out.extend(NUT_FILL_KG.map(nut_fill_mesh));
    out.extend(deer_meshes());
    out.extend(hunt_meshes());
    out.extend(duck_meshes());
    out.extend(set_meshes());
    out.push(crate::snow::mesh());
    out
}

const TINTED: f32 = 3.0;
const WHITE: [f32; 3] = [1.0; 3];
const CUT_WOOD: [f32; 3] = [0.74, 0.60, 0.40];
pub const BARK: [f32; 3] = [0.44, 0.33, 0.23];
/// Peeled sticks for building with.
pub const PEELED: [f32; 3] = [0.58, 0.45, 0.29];
/// The end of a spear, hardened in the fire.
const CHAR: [f32; 3] = [0.12, 0.10, 0.09];
pub const LOG_BARK: [f32; 3] = [0.42, 0.33, 0.25];
/// Weathered bark, and width and length of a sheet: half of what comes off a tree in a year.
pub const SHEET_BARK: [f32; 3] = [0.37, 0.32, 0.26];
pub const SHEET_M: Vec2 = Vec2::new(0.55, 1.0);
/// The side that was on the wood.
pub const INNER_BARK: [f32; 3] = crate::wound::INNER;
const NUT: [f32; 3] = [0.62, 0.41, 0.20];
const FRESH_FISH: [f32; 3] = [0.62, 0.68, 0.68];
const DRY_FISH: [f32; 3] = [0.70, 0.46, 0.22];
const ROAST_FISH: [f32; 3] = [0.66, 0.44, 0.24];
/// The colours of each [`Flesh`].
const FRESH: [[f32; 3]; 5] = [
    FRESH_FISH,
    [0.60, 0.25, 0.20],
    [0.50, 0.13, 0.11],
    [0.56, 0.44, 0.30],
    [0.42, 0.34, 0.25],
];
pub const DRY: [[f32; 3]; 5] = [
    DRY_FISH,
    [0.36, 0.15, 0.09],
    [0.25, 0.09, 0.07],
    [0.44, 0.33, 0.21],
    [0.36, 0.22, 0.12],
];
const ROAST: [[f32; 3]; 5] = [
    ROAST_FISH,
    [0.48, 0.25, 0.13],
    [0.40, 0.20, 0.11],
    [0.34, 0.23, 0.14],
    [0.52, 0.30, 0.13],
];
/// The inside of a skin, raw and dry, and its fur once it has been smoked.
pub const RAW_SKIN: [f32; 3] = [0.76, 0.52, 0.46];
pub const DRY_SKIN: [f32; 3] = [0.78, 0.69, 0.54];
pub const FUR: [f32; 3] = [0.44, 0.35, 0.25];
pub const LEAVES: [f32; 3] = [0.43, 0.41, 0.20];
/// Ties of bark.
pub const TIE: [f32; 3] = [0.74, 0.58, 0.36];

pub fn shade(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| v * k)
}

/// What it looks like when `wet` of it, from 0 to 1, has soaked up water.
pub fn damp(c: [f32; 3], wet: f32) -> [f32; 3] {
    shade(c, 1.0 - 0.45 * wet)
}

pub fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

pub fn hash(seed: usize, k: usize) -> f32 {
    visual_hash01((seed as u32).wrapping_mul(7_919) ^ (k as u32).wrapping_mul(104_729))
}

fn pole_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_pole(Vec3::ZERO, Vec3::Y, 1.0, 0.86, 7, WHITE, TINTED);
    // Pale where it was cut.
    for (y, r) in [(-0.004, 0.93), (1.004, 0.80)] {
        m.push_pole(
            Vec3::Y * y,
            Vec3::Y * (y * 0.99 + 0.005),
            r,
            r,
            7,
            CUT_WOOD,
            0.0,
        );
    }
    m
}

/// A stick along x, not quite straight, with the stub of a twig.
fn firewood_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let (h, r) = (FIREWOOD_M * 0.5, FIREWOOD_R);
    let v = Vec3::new;
    let bend = v(-0.05, 0.004, 0.012);
    m.push_pole(v(-h, 0.0, 0.0), bend, r, r * 0.97, 6, WHITE, TINTED);
    m.push_pole(bend, v(h, 0.0, 0.0), r * 0.97, r * 0.84, 6, WHITE, TINTED);
    m.push_pole(
        v(0.13, 0.0, 0.006),
        v(0.17, 0.016, 0.036),
        r * 0.4,
        r * 0.3,
        5,
        WHITE,
        TINTED,
    );
    for (x, r) in [(-h, r * 0.9), (h, r * 0.75)] {
        let out = v(x.signum() * 0.003, 0.0, 0.0);
        m.push_pole(
            v(x, 0.0, 0.0) - out,
            v(x, 0.0, 0.0) + out,
            r,
            r,
            6,
            CUT_WOOD,
            0.0,
        );
    }
    m
}

/// Hung by the tail: the head is at the bottom, the deep side of the body lies along x.
pub fn fish_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_rings(
        &mut m,
        &[
            (0.055, 0.010, 0.007),
            (0.12, 0.028, 0.014),
            (0.21, 0.052, 0.024),
            (0.30, 0.053, 0.026),
            (0.36, 0.034, 0.020),
            (FISH_M, 0.008, 0.008),
        ],
    );
    let v = Vec3::new;
    // Tail and back fin, seen from both sides.
    let dark = shade(WHITE, 0.62);
    for z in [0.004, -0.004] {
        let mut fin = |a: Vec3, b: Vec3, c: Vec3| {
            if z > 0.0 {
                m.push_tri(a, b, c, dark, TINTED);
            } else {
                m.push_tri(a, c, b, dark, TINTED);
            }
        };
        fin(v(0.0, -0.075, z), v(0.048, 0.008, z), v(0.0, -0.03, z));
        fin(v(0.0, -0.075, z), v(0.0, -0.03, z), v(-0.048, 0.008, z));
        fin(v(0.047, -0.17, z), v(0.052, -0.29, z), v(0.074, -0.19, z));
    }
    for z in [0.017, -0.017] {
        m.push_blob(
            v(0.012, -0.365, z),
            0.006,
            0.006,
            0.005,
            5,
            3,
            [0.08; 3],
            0.0,
        );
    }
    m
}

/// A body round the y axis. Each ring is its distance down, half depth along x and half thickness.
fn push_rings(m: &mut ModelMeshData, rings: &[(f32, f32, f32)]) {
    const SIDES: usize = 8;
    let at = |(y, x, z): (f32, f32, f32), k: usize| {
        let a = k as f32 / SIDES as f32 * TAU;
        Vec3::new(a.cos() * x, -y, a.sin() * z)
    };
    for pair in rings.windows(2) {
        for k in 0..SIDES {
            // Dark along the back, pale along the belly.
            let belly = ((k as f32 + 0.5) / SIDES as f32 * TAU).cos();
            let c = shade(WHITE, 0.86 - 0.26 * belly);
            let (a, b) = (at(pair[0], k), at(pair[0], k + 1));
            let (c2, d) = (at(pair[1], k + 1), at(pair[1], k));
            m.push_quad(a, b, c2, d, c, TINTED);
        }
    }
}

/// Half a hare without its skin, as long as a fish: the shank it hangs from, the thigh, the loin
/// and the ribs, and the fore leg beside them.
pub fn meat_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    push_rings(
        &mut m,
        &[
            (0.02, 0.009, 0.009),
            (0.08, 0.015, 0.013),
            (0.13, 0.044, 0.026),
            (0.18, 0.052, 0.032),
            (0.24, 0.032, 0.022),
            (0.31, 0.043, 0.018),
            (0.37, 0.034, 0.016),
            (FISH_M, 0.010, 0.008),
        ],
    );
    let v = Vec3::new;
    let leg = (v(0.024, -0.335, 0.012), v(0.060, -0.385, 0.014));
    m.push_pole(leg.0, leg.1, 0.013, 0.008, 6, shade(WHITE, 0.9), TINTED);
    m.push_pole(
        leg.1,
        v(0.040, -0.435, 0.014),
        0.008,
        0.005,
        5,
        WHITE,
        TINTED,
    );
    // The bare end of the bone.
    let bone = [0.80, 0.74, 0.64];
    m.push_pole(
        v(0.0, 0.015, 0.0),
        v(0.0, -0.03, 0.0),
        0.008,
        0.007,
        5,
        bone,
        0.0,
    );
    m
}

/// Half the outline of a hare's skin from the neck to the tail, legs spread.
pub const SKIN_EDGE: [(f32, f32); 10] = [
    (0.230, 0.030),
    (0.170, 0.055),
    (0.155, 0.130),
    (0.105, 0.128),
    (0.075, 0.105),
    (-0.060, 0.115),
    (-0.120, 0.150),
    (-0.190, 0.160),
    (-0.185, 0.070),
    (-0.235, 0.020),
];

/// A hare's skin on the ground, its neck towards +x. The side that is up takes the tint.
pub fn skin_mesh(fur_up: bool) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let near = SKIN_EDGE.iter().map(|&(x, z)| Vec2::new(x, -z));
    let far = SKIN_EDGE.iter().rev().map(|&(x, z)| Vec2::new(x, z));
    let edge: Vec<Vec2> = near.chain(far).collect();
    let (thick, below) = if fur_up {
        (0.022, DRY_SKIN)
    } else {
        (0.008, FUR)
    };
    let top = |p: Vec2, r: f32| {
        let q = p * r;
        Vec3::new(q.x, thick * (1.0 - 0.7 * r * r) + 0.004, q.y)
    };
    for (i, &a) in edge.iter().enumerate() {
        let b = edge[(i + 1) % edge.len()];
        let c = |k: usize| shade(WHITE, 0.88 + 0.20 * hash(i, k));
        m.push_tri(top(a, 0.0), top(a, 0.55), top(b, 0.55), c(91), TINTED);
        m.push_quad(
            top(a, 0.55),
            top(a, 1.0),
            top(b, 1.0),
            top(b, 0.55),
            c(92),
            TINTED,
        );
        // The other side shows past the edge.
        let low = |p: Vec2| Vec3::new(p.x * 1.05, 0.002, p.y * 1.05);
        m.push_tri(Vec3::ZERO, low(b), low(a), below, 0.0);
        m.push_tri(Vec3::ZERO, low(a), low(b), below, 0.0);
    }
    if fur_up {
        // Thin locks of hair, all lying towards the tail.
        const TUFTS: usize = 240;
        for i in 0..TUFTS {
            let along = 0.21 - 0.42 * hash(i, 93);
            let across = (hash(i, 94) - 0.5) * 0.20;
            let r = (along / 0.24).hypot(across / 0.13).min(1.0);
            let foot = Vec3::new(along, thick * (1.0 - 0.7 * r * r) + 0.003, across);
            let way = Vec3::new(-1.0, 0.16, (hash(i, 95) - 0.5) * 0.4).normalize();
            let c = shade(WHITE, 0.86 + 0.26 * hash(i, 96));
            let half = Vec3::Z * 0.005;
            m.push_tri(foot + half, foot - half, foot + way * 0.045, c, TINTED);
        }
    }
    m
}

/// One leaf from its stalk along `way`, seen from the side `up` points to.
pub fn push_leaf(
    m: &mut ModelMeshData,
    stalk: Vec3,
    way: Vec3,
    up: Vec3,
    size: f32,
    color: [f32; 3],
    kind: f32,
) {
    let side = up.cross(way).normalize_or(Vec3::X) * size * 0.34;
    let middle = stalk + way * size * 0.45;
    let tip = stalk + way * size;
    let rise = up * size * 0.10;
    m.push_tri(stalk, middle + side + rise, tip, color, kind);
    m.push_tri(stalk, tip, middle - side + rise, shade(color, 0.88), kind);
}

/// Half length, half width and height of a full bed.
const BED_M: Vec3 = Vec3::new(0.42, 0.17, 0.86);

/// How high a full bed is at a point of it, where its edge is 1 from the middle.
fn bed_height(p: Vec2) -> f32 {
    let r = p.length().min(1.0);
    let lumps = 0.10 * (p.x * 7.0 + 1.0).sin() * (p.y * 9.0).cos();
    BED_M.y * (1.0 - r.powf(3.5)) * (0.86 + 0.14 * p.x.abs() + lumps)
}

/// A flattened oval heap of leaves, hollowed a little where people lie.
fn bed_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let point = |p: Vec2| Vec3::new(p.x * BED_M.x, bed_height(p) - 0.01, p.y * BED_M.z);
    const RINGS: usize = 6;
    const SIDES: usize = 18;
    let at = |r: usize, k: usize| {
        let edge = 1.0 + 0.07 * (hash(k % SIDES, 41) - 0.5);
        point(
            Vec2::from_angle(k as f32 / SIDES as f32 * TAU)
                * (r as f32 / RINGS as f32).sqrt()
                * edge.min(1.0),
        )
    };
    let under = [0.27, 0.22, 0.12];
    for r in 0..RINGS {
        for k in 0..SIDES {
            m.push_quad(
                at(r, k),
                at(r, k + 1),
                at(r + 1, k + 1),
                at(r + 1, k),
                under,
                0.0,
            );
        }
    }
    let colors = [
        [0.47, 0.41, 0.18],
        [0.55, 0.41, 0.19],
        [0.40, 0.40, 0.19],
        [0.50, 0.34, 0.16],
        [0.60, 0.49, 0.25],
    ];
    const COUNT: usize = 620;
    for i in 0..COUNT {
        // A few have strayed over the edge.
        let r = ((i as f32 + 0.5) / COUNT as f32).sqrt() * 1.06;
        let p = Vec2::from_angle(i as f32 * 2.399_963) * r;
        let foot = if r < 0.98 {
            point(p)
        } else {
            Vec3::new(p.x * BED_M.x, 0.004, p.y * BED_M.z)
        };
        let up = Vec3::new(hash(i, 1) - 0.5, 1.4, hash(i, 2) - 0.5).normalize();
        let a = hash(i, 3) * TAU;
        let way = up.cross(Vec3::new(a.cos(), 0.0, a.sin())).normalize();
        let color = shade(colors[i % colors.len()], 0.78 + 0.42 * hash(i, 4));
        push_leaf(
            &mut m,
            foot + Vec3::Y * 0.012 - way * 0.04,
            way,
            up,
            0.075 + 0.045 * hash(i, 5),
            color,
            0.0,
        );
    }
    m
}

/// Width of one bunch of leaves on a hut, and how far up the roof it reaches.
pub const TUFT_M: Vec2 = Vec2::new(0.40, 0.44);

/// Leafy twigs hanging down a roof: x along it, y up the slope from the lower edge, z out of it.
fn tuft_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_box(
        Vec3::new(0.0, TUFT_M.y * 0.55, 0.012),
        Vec3::new(TUFT_M.x * 0.52, TUFT_M.y * 0.45, 0.018),
        shade(WHITE, 0.52),
        TINTED,
    );
    const COUNT: usize = 44;
    for i in 0..COUNT {
        let row = i as f32 / COUNT as f32;
        let x = (hash(i, 6) - 0.5) * TUFT_M.x * 1.05;
        let stalk = Vec3::new(
            x,
            TUFT_M.y * (0.18 + 0.86 * row),
            0.034 + 0.030 * hash(i, 7),
        );
        let way = Vec3::new((hash(i, 8) - 0.5) * 0.9, -1.0, 0.10 + 0.22 * hash(i, 9)).normalize();
        let color = shade(WHITE, 0.72 + 0.48 * hash(i, 10));
        push_leaf(
            &mut m,
            stalk,
            way,
            Vec3::Z,
            0.11 + 0.06 * hash(i, 11),
            color,
            TINTED,
        );
    }
    m
}

/// Bark flattened under stones, still a little hollow, with short cracks along it.
fn sheet_mesh() -> ModelMeshData {
    const ACROSS: usize = 9;
    const UP: usize = 5;
    let mut m = ModelMeshData::default();
    let at = |i: usize, k: usize| {
        // Uneven steps, and torn ends.
        let edge = i == 0 || i == ACROSS;
        let shift = if edge {
            0.0
        } else {
            0.05 * (hash(i, 86) - 0.5)
        };
        let x = i as f32 / ACROSS as f32 - 0.5 + shift;
        let torn = 0.05 * (hash(i + 20 * k, 87) - 0.5);
        let rough = 0.006 * hash(i * 13 + k, 88);
        let side = if edge {
            0.03 * (hash(i + 7 * k, 85) - 0.5)
        } else {
            0.0
        };
        let y = k as f32 / UP as f32 + torn;
        Vec3::new(x + side, y, 0.016 * (1.0 - 4.0 * x * x) + rough)
    };
    let back = |i: usize, k: usize| at(i, k) - Vec3::Z * 0.004;
    for i in 0..ACROSS {
        for k in 0..UP {
            let c = shade(WHITE, 0.93 + 0.13 * hash(i * 11 + k, 89));
            m.push_quad(
                at(i, k),
                at(i + 1, k),
                at(i + 1, k + 1),
                at(i, k + 1),
                c,
                TINTED,
            );
            let c = shade(INNER_BARK, 0.92 + 0.12 * hash(i * 11 + k, 91));
            m.push_quad(
                back(i + 1, k),
                back(i, k),
                back(i, k + 1),
                back(i + 1, k + 1),
                c,
                0.0,
            );
        }
    }
    for i in 0..26 {
        let (x, y) = (0.94 * (hash(i, 92) - 0.5), 0.05 + 0.78 * hash(i, 93));
        let (wide, long) = (0.006 + 0.012 * hash(i, 94), 0.05 + 0.14 * hash(i, 95));
        let p = |dx: f32, dy: f32| {
            let x = x + dx;
            Vec3::new(x, y + dy, 0.016 * (1.0 - 4.0 * x * x) + 0.0075)
        };
        let c = shade(WHITE, 0.58 + 0.16 * hash(i, 96));
        m.push_quad(
            p(-wide, 0.0),
            p(wide, 0.02),
            p(wide * 0.4, long),
            p(-wide * 0.4, long),
            c,
            TINTED,
        );
    }
    m
}

/// A stone fit for an axe.
fn stone_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_blob(Vec3::Y * 0.045, 0.085, 0.055, 0.065, 7, 5, ROCK_GREY, 0.0);
    m
}

/// Half widths and height of a heap of nuts, and how full its sides are. It spreads as it grows until
/// it reaches the edge of its part of the floor, and then gets higher.
pub fn nut_heap_shape(kg: f32) -> (Vec3, f32) {
    let full = 1.7 + 1.5 * ((kg - 8.0) / 25.0).clamp(0.0, 1.0);
    let filled = PI * (1.0 - 2.0 / (full + 2.0));
    let volume = kg / NUTS_KG_M3;
    let r = (volume / (filled * 0.52)).cbrt();
    let (x, z) = (r.min(0.36), r.min(0.33));
    (Vec3::new(x, volume / (filled * x * z), z), full)
}

fn nut_heap_mesh(kg: f32) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let (half, full) = nut_heap_shape(kg);
    let point = |p: Vec2| {
        let y = half.y * (1.0 - p.length().min(1.0).powf(full));
        Vec3::new(p.x * half.x, y, p.y * half.z)
    };
    const SIDES: usize = 14;
    const RINGS: usize = 5;
    let at = |r: usize, k: usize| {
        let a = k as f32 / SIDES as f32 * TAU;
        point(Vec2::from_angle(a) * (r as f32 / RINGS as f32).sqrt()) - Vec3::Y * 0.004
    };
    for r in 0..RINGS {
        for k in 0..SIDES {
            m.push_quad(
                at(r, k),
                at(r, k + 1),
                at(r + 1, k + 1),
                at(r + 1, k),
                shade(NUT, 0.55),
                0.0,
            );
        }
    }
    const NUT_R: f32 = 0.0135;
    // Surface of the heap from its top out to each step, so that steep sides are covered as well.
    const STEPS: usize = 40;
    let mut covered = [0.0; STEPS + 1];
    for k in 0..STEPS {
        let (a, b) = (k as f32 / STEPS as f32, (k + 1) as f32 / STEPS as f32);
        let down = half.y * (b.powf(full) - a.powf(full));
        let slope = (half.x * half.z / (STEPS * STEPS) as f32 + down * down).sqrt();
        covered[k + 1] = covered[k] + PI * (a + b) * (half.x * half.z).sqrt() * slope;
    }
    let count = (covered[STEPS] / (NUT_R * NUT_R * 2.4)) as usize;
    let mut ring = 0;
    for i in 0..count {
        let area = (i as f32 + 0.5) / count as f32 * covered[STEPS];
        while covered[ring + 1] < area {
            ring += 1;
        }
        let part = (area - covered[ring]) / (covered[ring + 1] - covered[ring]);
        let r = (ring as f32 + part) / STEPS as f32 * 1.02;
        let p = Vec2::from_angle(i as f32 * 2.399_963 + hash(i, 12) * 0.2) * r;
        let foot = point(p);
        let step = Vec2::new(p.x, p.y) * 0.96;
        let fall = (foot - point(step)).normalize_or(Vec3::X);
        let around = Vec3::new(-p.y * half.x, 0.0, p.x * half.z).normalize_or(Vec3::Z);
        let mut up = fall.cross(around);
        if up.y < 0.0 {
            up = -up;
        }
        push_nut(&mut m, foot, up, NUT_R * (0.86 + 0.28 * hash(i, 13)), i);
    }
    m
}

/// How deep nuts lie between the walls of a crib.
fn fill_depth(kg: f32) -> f32 {
    kg / NUTS_KG_M3 / (4.0 * FILL_HALF.x * FILL_HALF.y)
}

/// Nuts lying level between the walls, with their top at a little more or less than their depth.
fn nut_fill_mesh(kg: f32) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let (half, deep) = (FILL_HALF, fill_depth(kg));
    let corners = [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)];
    let at = |k: usize, y: f32| {
        let (x, z) = corners[k % 4];
        Vec3::new(x * half.x, y, z * half.y)
    };
    let under = shade(NUT, 0.55);
    m.push_quad(
        at(0, deep),
        at(1, deep),
        at(2, deep),
        at(3, deep),
        under,
        0.0,
    );
    for k in 0..4 {
        m.push_quad(
            at(k, 0.0),
            at(k + 1, 0.0),
            at(k + 1, deep),
            at(k, deep),
            under,
            0.0,
        );
    }
    const NUT_R: f32 = 0.0135;
    let (across, along) = ((half.x / NUT_R) as usize, (half.y / NUT_R) as usize);
    for i in 0..across * along {
        let spot = |n: usize, of: usize, k: usize| {
            (n as f32 + 0.5 + 0.7 * (hash(i, k) - 0.5)) / of as f32 * 2.0 - 1.0
        };
        let (x, z) = (spot(i % across, across, 71), spot(i / across, along, 72));
        let up = Vec3::new(hash(i, 73) - 0.5, 1.6, hash(i, 74) - 0.5).normalize();
        let p = Vec3::new(x * half.x, deep - 0.008 + 0.009 * hash(i, 75), z * half.y);
        push_nut(&mut m, p, up, NUT_R * (0.86 + 0.28 * hash(i, 76)), i);
    }
    m
}

fn push_nut(m: &mut ModelMeshData, at: Vec3, up: Vec3, r: f32, i: usize) {
    const SIDES: usize = 6;
    let color = shade(
        mix(NUT, [0.74, 0.55, 0.32], hash(i, 14) * 0.6),
        0.70 + 0.45 * hash(i, 15),
    );
    let u = up.any_orthonormal_vector();
    let v = up.cross(u);
    let ring = |k: usize, r: f32, y: f32| {
        let a = (k as f32 + hash(i, 16)) / SIDES as f32 * TAU;
        at + (u * a.cos() - v * a.sin()) * r + up * y
    };
    for k in 0..SIDES {
        let (a, b) = (ring(k, r, 0.0), ring(k + 1, r, 0.0));
        let (c, d) = (ring(k + 1, r * 0.62, r * 0.8), ring(k, r * 0.62, r * 0.8));
        m.push_quad(a, d, c, b, color, 0.0);
        m.push_tri(d, at + up * r * 1.02, c, shade(color, 1.12), 0.0);
    }
}

fn dome_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_blob(Vec3::ZERO, 1.0, 0.92, 1.0, 9, 6, WHITE, TINTED);
    m
}

/// A pole from `a` to `b`, `r` thick from its middle.
pub fn pole(a: Vec3, b: Vec3, r: f32) -> Mat4 {
    let along = b - a;
    let turn = Quat::from_rotation_arc(Vec3::Y, along.normalize_or(Vec3::Y));
    Mat4::from_scale_rotation_translation(Vec3::new(r, along.length(), r), turn, a)
}

pub type Pole = (Vec3, Vec3, f32);

/// Turns something with its own +z along a plot to lie on the ground there.
pub fn lie(ground: &mut Ground<'_>, at: Vec2, way: Vec2, reach: f32) -> Mat4 {
    ground.lay(at.x, at.y, reach) * Mat4::from_rotation_y(way.x.atan2(way.y))
}

/// Turn `i` of something wound up in a flat coil.
pub fn coil_turn(i: usize) -> Mat4 {
    let (layer, k) = (i / 6, i % 6);
    let wide = 1.0 - 0.09 * k as f32;
    let at = Vec3::Y * (0.008 + 0.012 * layer as f32);
    Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(wide, 1.0, wide))
}

/// How many of `all` pieces are there at a share of the whole.
pub fn part_of(all: usize, share: f32) -> usize {
    let n = (all as f32 * share.clamp(0.0, 1.0)).round() as usize;
    if share > 0.0 { n.max(1) } else { 0 }
}

/// Sticks of a floor in the order they are laid: two along the ground, the deck across them, and thin
/// ones round the edge and between the piles.
fn floor_sticks() -> Vec<Pole> {
    let v = Vec3::new;
    let (back, front) = (FLOOR_Z[0], FLOOR_Z[1]);
    let mut out = Vec::new();
    for x in [-0.27, 0.27] {
        out.push((v(x, 0.032, back - 0.02), v(x, 0.032, front + 0.02), 0.034));
    }
    const DECK: usize = 18;
    for i in 0..DECK {
        let z = back + 0.022 + (front - back - 0.044) * i as f32 / (DECK - 1) as f32;
        let (a, b) = (0.43 + 0.012 * hash(i, 31), 0.43 + 0.012 * hash(i, 32));
        let flip = if i % 2 == 0 { 1.0 } else { -1.0 };
        out.push((v(-a * flip, 0.086, z), v(b * flip, 0.086, z), 0.022));
    }
    for z in [back + 0.02, PARTING_Z, front - 0.02] {
        out.push((v(-0.42, 0.122, z), v(0.42, 0.122, z), 0.015));
    }
    for x in [-0.405, 0.405] {
        out.push((v(x, 0.145, back), v(x, 0.145, front), 0.015));
    }
    out
}

/// The ties of a floor: every stick of the deck that is laid, to both of those under it.
fn floor_ties(laid: &[Pole]) -> Vec<Pole> {
    let deck = laid.iter().skip(2).take(18);
    let ties = deck.flat_map(|&(a, _, r)| {
        [-0.27_f32, 0.27].map(|x| {
            let at = Vec3::new(x, a.y, a.z);
            (at - Vec3::X * 0.02, at + Vec3::X * 0.02, r + 0.005)
        })
    });
    ties.collect()
}

/// What the walls of a crib are made of, in the order it goes up: stakes in the ground round the
/// floor, and course on course of sticks laid inside them on its edge.
fn crib_sticks() -> Vec<Pole> {
    let v = Vec3::new;
    let (back, front) = (FLOOR_Z[0], FLOOR_Z[1]);
    let r = CRIB_STICK_R;
    let top = FLOOR_TOP + 0.05 + 2.0 * r * COURSES as f32;
    let mut out = Vec::new();
    for x in [-0.447, 0.447] {
        for z in [back + 0.16, front - 0.16] {
            out.push((v(x, -0.15, z), v(x, top + 0.05, z), 0.019));
        }
    }
    for z in [back - 0.042, front + 0.042] {
        for x in [-0.27, 0.27] {
            out.push((v(x, -0.15, z), v(x, top + 0.05, z), 0.019));
        }
    }
    for i in 0..COURSES {
        let up = 2.0 * r * i as f32 + r;
        // Thick and thin ends lie by turns.
        let turn = if i % 2 == 0 { 1.0 } else { -1.0 };
        for (k, x) in [-0.406_f32, 0.406].into_iter().enumerate() {
            let past = 0.012 * hash(i * 4 + k, 77) * turn;
            let y = FLOOR_TOP + 0.052 + up;
            out.push((v(x, y, back - 0.01 + past), v(x, y, front + 0.01 + past), r));
        }
        for z in [back, front] {
            let y = FLOOR_TOP + 0.032 + up;
            out.push((v(-0.384 * turn, y, z), v(0.384 * turn, y, z), r));
        }
    }
    out
}

/// The ties that hold the courses to the stakes: one for every second course that lies.
fn crib_ties(up: &[Pole]) -> Vec<Pole> {
    let walls = up.get(STAKES..).unwrap_or_default();
    let mut out = Vec::new();
    for (i, &(a, b, r)) in walls.iter().enumerate().filter(|(i, _)| i / 4 % 2 == 1) {
        let long = i % 4 < 2;
        for &(foot, ..) in &up[..STAKES] {
            let beside = if long {
                (foot.x - a.x).abs() < 0.1
            } else {
                (foot.z - a.z).abs() < 0.1
            };
            if beside {
                let on = if long {
                    Vec3::new(a.x, a.y, foot.z)
                } else {
                    Vec3::new(foot.x, a.y, a.z)
                };
                let half = (b - a).normalize() * 0.018;
                out.push((on - half, on + half, r + 0.005));
            }
        }
    }
    out
}

/// How thick the sticks of a wall are, how many lie on each other, and the stakes that hold them.
const CRIB_STICK_R: f32 = 0.02;
const COURSES: usize = 5;
const STAKES: usize = 8;
/// The room between the walls, from its middle.
const FILL_HALF: Vec2 = Vec2::new(0.386, 0.63);
const FILL_Z: f32 = 0.40;

/// The floor lies in the front part of a store, from here to here.
const FLOOR_Z: [f32; 2] = [-0.25, 1.05];
/// The stick between the nuts and the fish.
const PARTING_Z: f32 = 0.50;
const FLOOR_TOP: f32 = 0.108;
const FLOOR_STICKS: usize = 25;
const NUTS_Z: f32 = 0.125;
const FISH_Z: f32 = 0.775;
const WOOD_Z: f32 = -0.70;

/// The sticks of a rack from its middle, in the order they go up: two crossed pairs of legs, the pole
/// over them, a rail along each side, and a tie at each end. `ground` is the height at a point.
fn rack_sticks(plot: &Plot, mut ground: impl FnMut(Vec2) -> f32) -> Vec<Pole> {
    let top = ground(plot.mid) + RACK_TOP;
    let mut at = |x: f32, z: f32, y: Option<f32>| {
        let p = plot.at(x, z);
        Vec3::new(p.x, y.unwrap_or_else(|| ground(p) - 0.12), p.y)
    };
    let mut out = Vec::new();
    for x in [-0.70, 0.70] {
        for z in [-0.42, 0.42] {
            out.push((at(x, z, None), at(x, z * -0.10, Some(top + 0.13)), 0.027));
        }
    }
    out.push((at(-0.84, 0.0, Some(top)), at(0.84, 0.0, Some(top)), 0.023));
    let rail = top - RACK_TOP + RAIL_Y;
    for z in [-RAIL_Z, RAIL_Z] {
        out.push((at(-0.80, z, Some(rail)), at(0.80, z, Some(rail)), 0.019));
    }
    for x in [-0.725, 0.725] {
        let y = Some(rail - 0.035);
        out.push((at(x, -0.24, y), at(x, 0.24, y), 0.017));
    }
    out
}

/// How many of the sticks of a rack are up. Its legs go up in crossed pairs, which stand.
fn rack_up(all: usize, share: f32) -> usize {
    let n = with_the_next(all, share);
    if n < 4 { n.next_multiple_of(2) } else { n }
}

/// Where somebody stands who builds a rack, with `share` of it done, and does not go where they
/// `may` not.
pub fn at_a_rack(plot: &Plot, share: f32, may: impl Fn(Vec2) -> bool) -> Option<Grip> {
    let sticks: Vec<(Vec3, Vec3)> = (rack_sticks(plot, |_| 0.0).into_iter())
        .map(|(a, b, _)| (a, b))
        .collect();
    let up = &sticks[..rack_up(sticks.len(), share)];
    grips(up, &sticks, 1, may).pop()
}

/// A tie round every place where two of the sticks of a rack that are up lie against each other.
fn rack_ties(up: &[Pole]) -> Vec<Pole> {
    let mut out = Vec::new();
    for (i, &(a, b, r)) in up.iter().enumerate().skip(4) {
        let way = (b - a).normalize();
        for &(c, d, s) in &up[..i] {
            let (at, gap) = nearest(a, b, c, d);
            if gap < r + s + 0.03 {
                out.push((at - way * 0.022, at + way * 0.022, r + 0.010));
            }
        }
    }
    out
}

/// The point of `a` to `b` nearest to the line from `c` to `d`, and how far off that is.
pub fn nearest(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> (Vec3, f32) {
    let (u, v, w) = (b - a, d - c, a - c);
    let (uu, uv, vv) = (u.dot(u), u.dot(v), v.dot(v));
    let flat = (uu * vv - uv * uv).max(1e-9);
    let s = ((uv * v.dot(w) - vv * u.dot(w)) / flat).clamp(0.0, 1.0);
    let at = a + u * s;
    let t = ((at - c).dot(v) / vv.max(1e-9)).clamp(0.0, 1.0);
    (at, at.distance(c + v * t))
}

const RACK_TOP: f32 = 1.48;
const RAIL_Y: f32 = 0.92;
const RAIL_Z: f32 = 0.195;
/// Where the top pole and the rails are.
const POLES: [(f32, f32); 3] = [(0.0, RACK_TOP), (RAIL_Z, RAIL_Y), (-RAIL_Z, RAIL_Y)];
/// How much of each is hung with fish.
const POLE_M: f32 = 1.24;
/// Room on it for a fish of a kilogram.
const APART_M: f32 = 0.125;
/// Fish hung on a rack before the next one, by weight.
const RACK_KG: f32 = 20.0;
/// Something this long would lie on the ground if it hung from a rail.
const RAIL_FISH_M: f32 = 0.85;

/// Where a fish or a piece of meat hangs: on which rack, and where there, along it, up and across.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub rack: usize,
    pub at: Vec3,
}

/// Where each of `pieces` hangs, in the order they were hung up. Racks fill one after another. On
/// each, the next goes to the pole with the most room, and when there is no more, between those that
/// hang there.
pub fn hung_at(pieces: impl IntoIterator<Item = Piece>, racks: i32) -> Vec<Spot> {
    let racks = racks.max(1) as usize;
    let mut used = vec![[0.0f32; POLES.len()]; racks];
    let mut kg = 0.0;
    let mut out = Vec::new();
    for piece in pieces {
        let rack = (kg / RACK_KG) as usize % racks;
        kg += piece.kg;
        let long = FISH_M * piece.size() > RAIL_FISH_M;
        let poles = if long { 1 } else { POLES.len() };
        let row = &mut used[rack][..poles];
        let k = (0..poles).fold(0, |best, k| if row[k] < row[best] { k } else { best });
        let wide = (APART_M * piece.size()).min(POLE_M);
        let layer = (row[k] / POLE_M).floor();
        if row[k] + wide > (layer + 1.0) * POLE_M + 0.001 {
            row[k] = (layer + 1.0) * POLE_M;
        }
        let layer = ((row[k] + 0.001) / POLE_M).floor();
        let x = row[k] - layer * POLE_M + 0.5 * (wide - POLE_M);
        row[k] += wide;
        // In front of and behind the first by turns.
        let side = if layer as i32 % 2 == 1 { 1.0 } else { -1.0 };
        let off = side * 0.03 * (layer / 2.0).ceil();
        let (z, y) = POLES[k];
        out.push(Spot {
            rack,
            at: Vec3::new(x, y - 0.012, z + off),
        });
    }
    out
}

/// Everything on the racks, and where it hangs.
pub fn food_hanging(goods: &Goods) -> Vec<(Hung, Spot)> {
    let pieces = goods.hanging.iter().map(|h| h.piece);
    let spots = hung_at(pieces, goods.racks);
    goods.hanging.iter().copied().zip(spots).collect()
}

/// Where the sticks of a stack lie: how far to the side and how high, row on row. Rows get shorter
/// upwards until the stack is `widest` wide, and then it goes straight up.
pub fn stack(kg: i32, widest: usize) -> Vec<Vec2> {
    let n = kg.max(0) as usize;
    let base = ((1.5 * (n as f32).sqrt()).ceil() as usize).clamp(3, widest);
    let mut out = Vec::with_capacity(n);
    let (mut row, mut width) = (0, base);
    while out.len() < n {
        for i in 0..width.min(n - out.len()) {
            out.push(Vec2::new(
                (i as f32 - (width - 1) as f32 * 0.5) * (FIREWOOD_R * 2.08),
                FIREWOOD_R + row as f32 * FIREWOOD_R * 1.78,
            ));
        }
        row += 1;
        // Each row lies in the hollows of the one below.
        width = if width > (base * 3).div_ceil(5) {
            width - 1
        } else {
            width + 1
        };
    }
    out
}

/// A fish of `size` lying flat with its tail at `at`, its head along `way`.
fn lying_fish(at: Vec3, way: Vec3, size: f32) -> Mat4 {
    let side = (-way).cross(Vec3::Y);
    Mat4::from_cols(
        (side * 0.86 * size).extend(0.0),
        (-way * size).extend(0.0),
        (Vec3::Y * 0.52 * size).extend(0.0),
        at.extend(1.0),
    )
}

/// Dried fish of these sizes on the floor: laid side by side over the width of it, row on row, heads
/// to the front and to the back by turns.
pub fn fish_stack(sizes: &[f32]) -> Vec<Mat4> {
    const WIDE: f32 = 0.080;
    // A few make a row of their own; many fill the floor.
    let all: f32 = sizes.iter().map(|s| s * WIDE).sum();
    let row = (all / 4.0).clamp(4.0 * WIDE, 9.5 * WIDE);
    let mut out = Vec::with_capacity(sizes.len());
    let (mut layer, mut up) = (0, 0.0);
    while out.len() < sizes.len() {
        let rest = &sizes[out.len()..];
        let mut wide = 0.0;
        let fits = |s: &&f32| {
            wide += **s * WIDE;
            wide <= row + 0.001
        };
        let n = rest.iter().take_while(fits).count().max(1);
        let here = &rest[..n];
        let thick = here.iter().copied().fold(0.0, f32::max);
        let odd = layer % 2 == 1;
        let mut x = -0.5 * here.iter().map(|s| s * WIDE).sum::<f32>();
        for &size in here {
            let i = out.len();
            let way = Quat::from_rotation_y(0.07 * (hash(i, 33) - 0.5)) * Vec3::Z;
            let way = if odd { -way } else { way };
            // One too long for its part of the floor sticks out in front.
            let out_front = (0.5 * FISH_M * size - 0.25).max(0.0);
            let mid = Vec3::new(
                x + 0.5 * size * WIDE,
                up + 0.014 * size,
                0.02 * (hash(i, 34) - 0.5) + out_front,
            );
            out.push(lying_fish(mid - way * FISH_M * 0.5 * size, way, size));
            x += size * WIDE;
        }
        up += 0.024 * thick;
        layer += 1;
    }
    out
}

/// Calls `put` with everything at the hearths near `eye`. `midway` has the things of those someone
/// is just at work on.
pub fn draw_camps(
    camps: &Camps,
    snap: &LiveSnapshot,
    midway: &BTreeMap<usize, Goods>,
    ground: &mut Ground<'_>,
    eye: Vec3,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let near = |p: Vec2| Vec2::new(eye.x, eye.z).distance(p);
    for (i, fire) in camps.fires.iter().enumerate() {
        if near(fire.at) < DRAW_M {
            draw_spits(ground, fire, i, &mut put);
        }
        if let Some(plot) = fire.camp.and_then(|id| camps.place(Item::CampWood(id)))
            && near(fire.at) < DRAW_M
        {
            let seat = lie(ground, plot.mid, plot.way, 0.5) * Mat4::from_rotation_y(PI * 0.5);
            draw_stack(seat, fire.wood_kg, 27, i, 0.0, &mut put);
        }
    }
    for left in &snap.left_food {
        let away = near(left.at);
        if away > DRAW_M {
            continue;
        }
        let plot = left.plot();
        for (at, kg) in heaps_beside(left.kg) {
            let seat = lie(ground, plot.at(at.x, at.y), plot.way, 0.4);
            draw_nut_heap(seat, kg, true, away < NUTS_M, 0.0, &mut put);
        }
        if left.stones > 0 {
            let seat = lie(ground, plot.at(0.0, 0.0), plot.way, 0.4);
            draw_stones(seat, left.stones, 0, &mut put);
        }
    }
    draw_inside(camps, snap, midway, ground, eye, &mut put);
    for p in &snap.persons {
        let Some(home) = camps.home(p.id) else {
            continue;
        };
        let away = near(home.at);
        if away > DRAW_M {
            continue;
        }
        let goods = &household_goods(snap, midway, p).outside();
        if goods.bed_kg > 0
            && let Some(bed) = camps.bed(p)
        {
            let at = bed_at(ground, &bed, goods.bed_share);
            let color = damp(WHITE, goods.wet_bed);
            // What is laid on top hides what is under it. Only a bed without leaves shows none.
            if goods.bed_bracken < 0.99 {
                put(Thing::Bed, at, color);
            }
            for quarter in 0..quarters(goods.bed_bracken) {
                put(Thing::Fronds(quarter), at, color);
            }
        }
        if goods.skins.soft > 0
            && let Some(bed) = camps.bed(p)
        {
            draw_bed_skins(ground, &bed, goods, p.id, &mut put);
        }
        if let Some(plot) = camps.place(Item::Skins(p.id)) {
            draw_skins(ground, plot, &goods.skins, p.id, goods.skins_wet, &mut put);
        }
        if let Some(plot) = camps.place(Item::Store(p.id)) {
            draw_store(ground, plot, goods, p.id, away < NUTS_M, &mut put);
        }
        if let Some(plot) = camps.place(Item::Heaps(p.id)) {
            for (at, kg) in heaps_beside(goods.beside_kg) {
                let seat = lie(ground, plot.at(at.x, at.y), plot.way, 0.4);
                draw_nut_heap(seat, kg, true, away < NUTS_M, goods.wet_food, &mut put);
            }
        }
        if let Some(plot) = camps.place(Item::Loose(p.id)) {
            draw_loose(ground, plot, goods.loose_kg, p.id, goods.wet_wood, &mut put);
        }
        draw_racks(camps, ground, goods, p.id, &mut put);
        if let Some((Structure::Spit, share)) = goods.building
            && let Some((fire, k)) = camps.next_spit(home)
        {
            let foot = ground.height(fire.x, fire.y);
            // The forked sticks, the far one first, and then the one across.
            let mut sticks = spit_sticks(fire, k, foot);
            sticks.rotate_left(1);
            let n = [3, 6, 7][spit_stage(share)];
            for (i, &(a, b, r)) in sticks[..n].iter().enumerate() {
                let c = shade(BARK, 0.80 + 0.35 * hash(p.id * 7 + i, 72));
                put(Thing::Pole, pole(a, b, r), c);
            }
        }
    }
}

/// How many of the four parts of the fronds on a bed are there when `share` of it is bracken.
fn quarters(share: f32) -> usize {
    if share <= 0.0 {
        return 0;
    }
    ((share * 4.0).round() as usize).clamp(1, 4)
}

/// How wide and thick a bed is against a full one. Together they give its share of the leaves.
fn bed_scale(share: f32) -> Vec2 {
    let wide = 0.72 + 0.28 * share.clamp(0.0, 1.0);
    Vec2::new(wide, share / (wide * wide))
}

fn bed_at(ground: &mut Ground<'_>, bed: &Plot, share: f32) -> Mat4 {
    let s = bed_scale(share);
    lie(ground, bed.mid, bed.way, 0.6)
        * Mat4::from_scale(Vec3::new(
            s.x * bed.half.x / BED_M.x,
            s.y,
            s.x * bed.half.y / BED_M.z,
        ))
}

/// Soft skins spread over a bed with the fur up, from the middle of it outwards, each lying partly
/// over the next.
fn draw_bed_skins(
    ground: &mut Ground<'_>,
    bed: &Plot,
    goods: &Goods,
    id: usize,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let seat = lie(ground, bed.mid, bed.way, 0.6);
    let scale = bed_scale(goods.bed_share);
    let half = bed.half * if goods.bed_kg > 0 { scale.x } else { 0.9 };
    for (i, p) in skins_on_a_bed(bed.half.x > 0.35).into_iter().enumerate() {
        if i >= goods.skins.soft {
            break;
        }
        let h = |k: usize| hash(id * 67 + i, k);
        let height = |p: Vec2| {
            if goods.bed_kg > 0 {
                bed_height(p) * scale.y
            } else {
                0.0
            }
        };
        // Lies as the leaves under it do.
        let slope = |d: Vec2| (height(p + d) - height(p - d)) / (2.0 * (d * half).length());
        let lean = Vec3::new(-slope(Vec2::X * 0.2), 1.0, -slope(Vec2::Y * 0.12)).normalize();
        let up = height(p) + 0.004 + 0.003 * (i % 4) as f32;
        let m = seat
            * Mat4::from_translation(Vec3::new(p.x * half.x, up, p.y * half.y))
            * Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, lean))
            * Mat4::from_rotation_y(0.25 * (h(101) - 0.5) + if i % 2 == 0 { 0.0 } else { PI });
        let fur = shade(FUR, 0.82 + 0.40 * h(102));
        put(Thing::Pelt, m, damp(fur, goods.wet_bed_skins));
    }
}

/// Where the ten skins of a bed go: in two rows of five, or one after another on a narrow one.
fn skins_on_a_bed(wide: bool) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = (0..10)
        .map(|i| {
            if wide {
                let x = if i % 2 == 0 { -0.46 } else { 0.46 };
                Vec2::new(x, ((i / 2) as f32 - 2.0) * 0.36)
            } else {
                Vec2::new(0.0, (i as f32 - 4.5) * 0.17)
            }
        })
        .collect();
    out.sort_by(|a, b| a.y.abs().total_cmp(&b.y.abs()));
    out
}

/// Where the raw skins and the stiff ones lie on their plot. Raw ones are scraped there.
pub const RAW_AT: Vec2 = Vec2::new(0.72, 0.20);
const STIFF_AT: Vec2 = Vec2::new(0.72, -0.20);

/// Skins laced into hoops of withy to dry, two leaning on each other, and beside them those still raw and those that wait
/// to be rubbed soft.
fn draw_skins(
    ground: &mut Ground<'_>,
    plot: &Plot,
    skins: &SkinPiles,
    id: usize,
    wet: bool,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let wet = f32::from(u8::from(wet));
    let mut spread = |at: Vec2, up: f32, turn: f32| {
        lie(ground, plot.at(at.x, at.y), plot.way, 0.25)
            * Mat4::from_translation(Vec3::Y * up)
            * Mat4::from_rotation_y(turn)
    };
    for i in 0..skins.drying {
        let h = |k: usize| hash(id * 71 + i, k);
        let pair = i / 2;
        let (layer, k) = (pair / 6, pair % 6);
        let at = Vec2::new(-0.74 + 0.42 * (k % 3) as f32, 0.22 - 0.44 * (k / 3) as f32);
        let m = spread(at, 0.0, 0.0);
        let color = damp(shade(DRY_SKIN, 0.90 + 0.18 * h(104)), wet);
        draw_hoop(m, i % 2 == 1, layer, 0.32, color, put);
    }
    for (at, n, color) in [
        (RAW_AT, skins.fresh, RAW_SKIN),
        (STIFF_AT, skins.stiff, DRY_SKIN),
    ] {
        for i in 0..n {
            let h = |k: usize| hash(id * 73 + i, k);
            let m = spread(at, 0.012 * i as f32, 0.5 * (h(105) - 0.5));
            put(
                Thing::Skin,
                m,
                damp(shade(color, 0.88 + 0.20 * h(106)), wet),
            );
        }
    }
}

/// How far someone lying on a bed is off the ground: the leaves give under them.
pub fn bed_lift(share: f32) -> f32 {
    BED_M.y * bed_scale(share).y * 0.62
}

pub fn draw_stack(
    seat: Mat4,
    kg: i32,
    widest: usize,
    seed: usize,
    wet: f32,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    for (i, p) in stack(kg, widest).into_iter().enumerate() {
        let h = |k: usize| hash(seed * 977 + i, k);
        // Ends not quite in line, some turned end for end.
        let at = Vec3::new((h(51) - 0.5) * 0.05, p.y, p.x);
        let turn = if h(52) < 0.5 { 0.0 } else { PI };
        let m = seat
            * Mat4::from_translation(at)
            * Mat4::from_rotation_y(turn + (h(53) - 0.5) * 0.03)
            * Mat4::from_rotation_x(h(54) * TAU);
        put(
            Thing::Firewood,
            m,
            damp(shade(BARK, 0.75 + 0.55 * h(55)), wet),
        );
    }
}

/// Where loose stick `i` of someone lies: thrown down more or less in one spot, and rolled. The
/// more there are, the further out the last ones.
pub fn loose_at(plot: &Plot, i: usize, whose: usize) -> Vec2 {
    let h = |k: usize| hash(whose * 1_031 + i, k);
    let spread = (0.35 + 0.65 * (i as f32 / 30.0).sqrt()).min(1.0);
    let out = Vec2::from_angle(h(56) * TAU) * h(57).sqrt() * spread;
    plot.at(out.x * (plot.half.x - 0.35), out.y * (plot.half.y - 0.2))
}

/// Dropped sticks, at any angle, over and under one another.
fn draw_loose(
    ground: &mut Ground<'_>,
    plot: &Plot,
    kg: i32,
    seed: usize,
    wet: f32,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    for i in 0..kg.max(0) as usize {
        let h = |k: usize| hash(seed * 1_031 + i, k);
        let mid = loose_at(plot, i, seed);
        let along =
            Vec2::from_angle((h(58) - 0.5) * 2.6).rotate(right_of(plot.way)) * FIREWOOD_M * 0.5;
        let up = FIREWOOD_R * (0.9 + 1.5 * (i / 7) as f32);
        let mut end = |p: Vec2, up: f32| Vec3::new(p.x, ground.height(p.x, p.y) + up, p.y);
        let a = end(
            mid - along,
            up + FIREWOOD_R * 1.6 * h(59) * (i % 7 > 2) as u8 as f32,
        );
        let b = end(mid + along, up);
        let turn = Quat::from_rotation_arc(Vec3::X, (b - a).normalize_or(Vec3::X));
        let m = Mat4::from_rotation_translation(turn, (a + b) * 0.5)
            * Mat4::from_rotation_x(h(60) * TAU);
        put(
            Thing::Firewood,
            m,
            damp(shade(BARK, 0.75 + 0.55 * h(61)), wet),
        );
    }
}

/// Sticks not yet built in lie side by side at the edge of the plot.
fn draw_waiting(
    seat: Mat4,
    sticks: &[Pole],
    edge: Vec3,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    for (i, &(a, b, r)) in sticks.iter().enumerate() {
        let half = Vec3::X * a.distance(b) * 0.5;
        let mid = edge + Vec3::new(0.0, r + (i / 6) as f32 * 0.05, (i % 6) as f32 * 0.06);
        put(
            Thing::Pole,
            seat * pole(mid - half, mid + half, r),
            shade(PEELED, 0.8 + 0.4 * hash(i, 62)),
        );
    }
}

/// The one of `sizes` closest to `kg`.
fn nearest_size(sizes: &[f32], kg: f32) -> usize {
    let off = |&i: &usize| (kg / sizes[i]).ln().abs();
    (0..sizes.len())
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .unwrap_or(0)
}

/// Food and stones lying where people lived before.
#[derive(Debug, Clone, PartialEq)]
pub struct LeftSnap {
    pub at: Vec2,
    /// How much food.
    pub kg: f32,
    pub stones: i32,
    /// Whose the food is, by who keeps the stock of each household.
    pub owners: Vec<usize>,
}

impl LeftSnap {
    pub fn plot(&self) -> Plot {
        Plot {
            mid: self.at,
            way: Vec2::Y,
            half: Vec2::splat(0.85),
        }
    }
}

/// What people left at their old homes. Those who lived together have theirs in one place.
pub fn left_of(state: &ValleyState, half_cm: f32) -> Vec<LeftSnap> {
    let mut all: BTreeMap<(i32, i32), LeftSnap> = BTreeMap::new();
    let nothing = |at: PointCm| LeftSnap {
        at: Vec2::new(at.x.0 as f32 - half_cm, at.y.0 as f32 - half_cm) * 0.01,
        kg: 0.0,
        stones: 0,
        owners: Vec::new(),
    };
    for left in &state.left_stones {
        let key = (left.at.x.0, left.at.y.0);
        all.entry(key).or_insert_with(|| nothing(left.at)).stones += left.stones;
    }
    for p in &state.foragers {
        for heap in &p.left_food {
            let kg = heap.lots.iter().map(|lot| {
                lot.kcal.0 as f32 / kcal_per_kg_of(&state.config, lot.food).0.max(1) as f32
            });
            let key = (heap.at.x.0, heap.at.y.0);
            let there = all.entry(key).or_insert_with(|| nothing(heap.at));
            there.kg += kg.sum::<f32>();
            there.owners.push(p.id);
        }
    }
    all.into_values().collect()
}

/// Where the heaps beside a store lie on their plot, and what each weighs. One is made as big as it
/// gets before the next is begun.
fn heaps_beside(kg: f32) -> Vec<(Vec2, f32)> {
    let biggest = NUT_HEAP_KG[NUT_HEAP_KG.len() - 1].max(kg / 4.0);
    [(-0.42, 0.39), (0.42, 0.39), (-0.42, -0.39), (0.42, -0.39)]
        .into_iter()
        .enumerate()
        .map(|(i, (x, z))| (Vec2::new(x, z), (kg - i as f32 * biggest).min(biggest)))
        .filter(|&(_, kg)| kg > 0.0)
        .collect()
}

pub fn draw_nut_heap(
    at: Mat4,
    kg: f32,
    on_the_ground: bool,
    close: bool,
    wet: f32,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let size = nearest_size(&NUT_HEAP_KG, kg);
    let mut s = Vec3::splat((kg / NUT_HEAP_KG[size]).cbrt());
    if on_the_ground {
        // Nothing holds them together.
        s *= Vec3::new(1.12, 0.80, 1.12);
    }
    if close {
        put(
            Thing::Nuts(size),
            at * Mat4::from_scale(s),
            damp(WHITE, wet),
        );
    } else {
        let half = nut_heap_shape(NUT_HEAP_KG[size]).0;
        put(Thing::Dome, at * Mat4::from_scale(half * s), damp(NUT, wet));
    }
}

fn draw_store(
    ground: &mut Ground<'_>,
    plot: &Plot,
    goods: &Goods,
    id: usize,
    close: bool,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    if let Some(held) = goods.bucket {
        let at = lie(ground, crate::bucket::place(plot), plot.way, 0.12);
        put(Thing::Bucket, at, WHITE);
        if held.litres > 0.0 {
            let top = Mat4::from_translation(Vec3::Y * held.level());
            let colour = if held.ice { ICE } else { WATER };
            put(Thing::Water, at * top, colour);
        }
    }
    // Each lies on the ground under it.
    let mut seat = |z: f32, reach: f32| {
        let p = plot.at(0.0, z);
        lie(ground, p, plot.way, reach)
    };
    let (middle, wood) = (0.5 * (FLOOR_Z[0] + FLOOR_Z[1]), seat(WOOD_Z, 0.35));
    let floor = seat(middle, 0.6) * Mat4::from_translation(Vec3::Z * -middle);
    let share = |tier: StoreTier| match goods.store_begun {
        _ if goods.tier >= tier => 1.0,
        Some((begun, share)) if begun == tier => share,
        _ => 0.0,
    };
    let (built, walled) = (share(StoreTier::Floor), share(StoreTier::Crib));
    let (raised, crib) = (
        goods.tier >= StoreTier::Floor,
        goods.tier == StoreTier::Crib,
    );
    if built > 0.0 {
        let sticks = floor_sticks();
        let n = part_of(sticks.len(), built);
        for (i, &(a, b, r)) in sticks[..n].iter().enumerate() {
            let c = shade(PEELED, 0.78 + 0.40 * hash(id * 37 + i, 63));
            put(Thing::Pole, floor * pole(a, b, r), c);
        }
        for (a, b, r) in floor_ties(&sticks[..n]) {
            put(Thing::Pole, floor * pole(a, b, r), TIE);
        }
        // The rest wait along its side.
        let side = Mat4::from_translation(Vec3::new(0.58, 0.0, middle));
        let side = floor * side * Mat4::from_rotation_y(PI * 0.5);
        draw_waiting(side, &sticks[n..], Vec3::ZERO, put);
    }
    if walled > 0.0 {
        let sticks = crib_sticks();
        let n = part_of(sticks.len(), walled);
        for (i, &(a, b, r)) in sticks[..n].iter().enumerate() {
            let c = shade(PEELED, 0.74 + 0.40 * hash(id * 41 + i, 78));
            put(Thing::Pole, floor * pole(a, b, r), c);
        }
        for (a, b, r) in crib_ties(&sticks[..n]) {
            put(Thing::Pole, floor * pole(a, b, r), TIE);
        }
        let side = Mat4::from_translation(Vec3::new(0.64, 0.0, middle));
        let side = floor * side * Mat4::from_rotation_y(PI * 0.5);
        draw_waiting(side, &sticks[n..], Vec3::ZERO, put);
    }
    // What lies beside the floor makes way for the stakes.
    let out = if walled > 0.0 { 0.07 } else { 0.0 };
    // The deck grows from the back, and what lies in its way is put up on it.
    let laid = built * FLOOR_STICKS as f32;
    let top = |from: f32| if laid > from { FLOOR_TOP } else { 0.0 };

    // Only nuts, sweet acorns and what has been dried keep, so nothing else is ever put by. Acorns
    // out of their shells lie among the nuts.
    let nuts = goods.food_kg[FoodKind::Nuts.index()] + goods.food_kg[FoodKind::SweetAcorns.index()]
        - goods.beside_kg;
    // So many that they lie from wall to wall.
    let level = crib && nuts > NUT_FILL_KG[0] * 0.8;
    if level {
        let size = nearest_size(&NUT_FILL_KG, nuts);
        let at = floor * Mat4::from_translation(Vec3::new(0.0, FLOOR_TOP, FILL_Z));
        let deep = Vec3::new(1.0, nuts / NUT_FILL_KG[size], 1.0);
        put(
            Thing::NutFill(size),
            at * Mat4::from_scale(deep),
            damp(WHITE, goods.wet_food),
        );
    } else if nuts > 0.0 {
        let at = floor * Mat4::from_translation(Vec3::new(0.0, top(12.0), NUTS_Z));
        draw_nut_heap(at, nuts, !raised, close, goods.wet_food, put);
    }
    if !goods.dried.is_empty() {
        // Dried food lies on top of nuts that cover the whole crib, and over all of it once there is
        // more than half would hold.
        let on = top(20.0) + if level { fill_depth(nuts) } else { 0.0 };
        let sizes: Vec<f32> = goods.dried.iter().map(Piece::size).collect();
        let room: f32 = sizes.iter().map(|s| s * s).sum();
        let piles = 1 + usize::from(crib && room > HALF_A_CRIB && (level || nuts == 0.0));
        let piled = sizes.chunks(sizes.len().div_ceil(piles));
        let spots = piled.enumerate().flat_map(|(pile, part)| {
            let z = [FISH_Z, FILL_Z * 2.0 - FISH_Z][pile];
            let at = Mat4::from_translation(Vec3::new(0.0, on, z));
            fish_stack(part).into_iter().map(move |m| (at, m))
        });
        let mut up = 0.0;
        for (i, (at, m)) in spots.enumerate() {
            let at = floor * at;
            let h = |k: usize| hash(id * 53 + i, k);
            let size = sizes[i];
            let m = if raised {
                m
            } else {
                // Thrown down in a heap.
                let way = Quat::from_rotation_y(h(64) * TAU) * Vec3::Z;
                let out = Vec2::from_angle(h(65) * TAU) * h(66).sqrt() * 0.17;
                let mid = Vec3::new(out.x, 0.016 * size + up, out.y);
                // Four lie side by side.
                up += 0.022 * size / 4.0;
                lying_fish(mid - way * FISH_M * 0.5 * size, way, size)
            };
            let flesh = goods.dried[i].flesh;
            let c = shade(DRY[flesh as usize], 0.80 + 0.38 * h(67));
            put(flesh.thing(), at * m, damp(c, goods.wet_food));
        }
    }

    draw_stack(wood, goods.stacked_kg, 14, id, goods.wet_wood, put);
    let height = stack(goods.stacked_kg, 14)
        .last()
        .map_or(0.0, |p| p.y + FIREWOOD_R);
    for i in 0..goods.axes.max(0) {
        let at = Vec3::new(0.22, height + 0.035, 0.09 * i as f32 - 0.03);
        let m = wood * Mat4::from_translation(at) * Mat4::from_rotation_y(-PI * 0.5 + 0.12);
        put(Thing::Axe, m, WHITE);
    }
    // Fishing spears lie along the stack, their charred points to the front.
    for i in 0..goods.fish_spears.max(0) {
        let from = Vec3::new(-0.20 - 0.05 * i as f32, 0.02, -0.95);
        let neck = from + Vec3::Z * 1.90;
        put(Thing::Pole, wood * pole(from, neck, 0.014), PEELED);
        let tip = neck + Vec3::Z * 0.23;
        put(Thing::Pole, wood * pole(neck, tip, 0.008), CHAR);
    }
    // Digging sticks lean on its other end.
    for i in 0..goods.digging_sticks.max(0) {
        let foot = Vec3::new(0.18 + 0.07 * i as f32, 0.46, 1.02);
        let m = wood * Mat4::from_translation(foot) * Mat4::from_rotation_x(-0.32);
        put(Thing::DiggingStick, m, WHITE);
    }
    // Bark and cord wound up, a tray, and flakes, on the far side of the floor.
    if goods.tied_m > 0.0 {
        let at = floor * Mat4::from_translation(Vec3::new(-0.62 - out, 0.0, 0.10));
        for i in 0..goods.tied_m.ceil() as usize {
            put(
                Thing::Coil,
                at * coil_turn(i),
                shade(TIE, 0.8 + 0.3 * hash(i, 80)),
            );
        }
    }
    for i in 0..goods.trays.max(0) {
        // One in another.
        let at = Mat4::from_translation(Vec3::new(-0.66 - out, 0.03 * i as f32, 0.55));
        put(
            Thing::Tray,
            floor * at * Mat4::from_rotation_y(PI * 0.5),
            WHITE,
        );
    }
    for i in 0..goods.flakes.max(0) as usize {
        let at = Vec3::new(
            0.56 + out + 0.07 * (i % 2) as f32,
            0.012,
            0.10 + 0.08 * (i / 2) as f32,
        );
        let turn = Mat4::from_rotation_y(hash(id * 61 + i, 81) * TAU);
        put(
            Thing::Flake,
            floor * Mat4::from_translation(at) * turn,
            WHITE,
        );
    }
    // What they will set in the water next: baskets, nets gathered up, and nooses in a coil.
    let [baskets, net, nooses] = goods.sets;
    for i in 0..baskets.max(0) {
        let at = Vec3::new(-0.95 - out - 0.5 * i as f32, 0.0, 0.05);
        put(
            Thing::Set(SetPart::Basket),
            floor * Mat4::from_translation(at),
            WHITE,
        );
    }
    if net > 0 {
        let size = Mat4::from_scale(Vec3::splat((net as f32 / NET_BUNCH_M2).cbrt()));
        let at = Mat4::from_translation(Vec3::new(-0.98 - out, 0.08, 0.80));
        put(
            Thing::Set(SetPart::Bunch),
            floor * at * Mat4::from_rotation_x(PI * 0.5) * size,
            WHITE,
        );
    }
    for i in 0..nooses.max(0) {
        let at = Mat4::from_translation(Vec3::new(-0.62 - out, 0.0, 0.42));
        for turn in 0..3 {
            put(
                Thing::Coil,
                floor * at * coil_turn(3 * i as usize + turn),
                TIE,
            );
        }
    }
    draw_kept(floor, goods, id, put);
    let at = Mat4::from_translation(Vec3::new(0.52 + out, 0.0, 0.80));
    draw_stones(floor * at, goods.stones, id, put);
    for i in 0..goods.logs.max(0) {
        let at = Vec3::new(-0.56 - out, 0.07 + 0.13 * i as f32, 0.0);
        let half = Vec3::Z * 1.1;
        put(
            Thing::Pole,
            floor * pole(at - half, at + half, 0.075),
            LOG_BARK,
        );
    }
}

/// Stones thrown on a heap at `seat`: nine on the ground, four on those and one on top, and then the
/// next heap behind it.
fn draw_stones(seat: Mat4, stones: i32, seed: usize, put: &mut impl FnMut(Thing, Mat4, [f32; 3])) {
    for i in 0..stones.max(0) as usize {
        let (heap, n) = (i / 14, i % 14);
        let (row, first, up) = match n {
            0..9 => (3, 0, 0.0),
            9..13 => (2, 9, 0.075),
            _ => (1, 13, 0.15),
        };
        let h = |k: usize| hash(seed * 37 + i, k);
        let off = |k: usize| (k as f32 - (row - 1) as f32 * 0.5) * 0.155;
        let at = Vec3::new(
            off((n - first) % row) + 0.03 * (h(70) - 0.5),
            up,
            off((n - first) / row) + 0.03 * (h(71) - 0.5) - 0.5 * heap as f32,
        );
        let lies = Mat4::from_translation(at) * Mat4::from_rotation_y(h(72) * TAU);
        put(Thing::Stone, seat * lies, WHITE);
    }
}

fn draw_racks(
    camps: &Camps,
    ground: &mut Ground<'_>,
    goods: &Goods,
    id: usize,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let food = food_hanging(goods);
    let racks = goods.racks.max(0) as usize;
    for rack in 0.. {
        let Some(plot) = camps.place(Item::Rack(id, rack)) else {
            break;
        };
        let share = match goods.rack_begun {
            _ if rack < racks => 1.0,
            Some(share) => share,
            None => break,
        };
        let sticks = rack_sticks(plot, |p| ground.height(p.x, p.y));
        let n = rack_up(sticks.len(), share);
        for (i, &(a, b, r)) in sticks[..n].iter().enumerate() {
            let c = shade(PEELED, 0.72 + 0.36 * hash(id * 41 + i, 68));
            put(Thing::Pole, pole(a, b, r), c);
        }
        for (i, (a, b, r)) in rack_ties(&sticks[..n]).into_iter().enumerate() {
            let c = shade(TIE, 0.85 + 0.25 * hash(id * 73 + i, 79));
            put(Thing::Pole, pole(a, b, r), c);
        }
        let seat = lie(ground, plot.mid, plot.way, 0.5);
        draw_waiting(seat, &sticks[n..], Vec3::new(0.0, 0.0, -0.1), put);

        let foot = ground.height(plot.mid.x, plot.mid.y);
        let turn = Mat4::from_rotation_y(plot.way.x.atan2(plot.way.y));
        for (i, &(Hung { piece, dry }, Spot { rack: whose, at })) in food.iter().enumerate() {
            if whose != rack {
                continue;
            }
            let flesh = piece.flesh;
            let h = |k: usize| hash(id * 59 + i, k);
            let p = plot.at(at.x, at.z);
            // Three quarters of fish and meat is water: it dries thin and brown.
            let thin = Vec3::new(1.0 - 0.18 * dry, 1.0 - 0.06 * dry, 1.0 - 0.50 * dry);
            let size = piece.size();
            let m = Mat4::from_translation(Vec3::new(p.x, foot + at.y, p.y))
                * turn
                * Mat4::from_rotation_y((h(70) - 0.5) * 0.7)
                * Mat4::from_scale(thin * size);
            let c = mix(flesh.fresh(), DRY[flesh as usize], dry);
            put(flesh.thing(), m, shade(c, 0.88 + 0.22 * h(71)));
        }
    }
}

/// Two forked sticks and one across for each spit.
fn draw_spits(
    ground: &mut Ground<'_>,
    fire: &Fire,
    seed: usize,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let foot = ground.height(fire.at.x, fire.at.y);
    for k in 0..fire.spits {
        for (i, (a, b, r)) in spit_sticks(fire.at, k, foot).into_iter().enumerate() {
            let c = shade(BARK, 0.80 + 0.35 * hash(seed * 7 + k * 11 + i, 72));
            put(Thing::Pole, pole(a, b, r), c);
        }
    }
}

/// Whether the far fork of a spit is being set, the near one, or the stick laid across.
pub fn spit_stage(share: f32) -> usize {
    ((share * 3.0) as usize).min(2)
}

fn spit_sticks(fire: Vec2, k: usize, foot: f32) -> Vec<Pole> {
    let ([far, near], up) = spit_line(fire, k);
    let at = |p: Vec2, y: f32| Vec3::new(p.x, foot + y, p.y);
    let along = (near - far).normalize();
    let mid = far + along * 0.86;
    let mut out = vec![(at(far, up), at(near, up), 0.014)];
    for x in [-0.70, 0.70] {
        let p = mid + along * x;
        let fork = up - 0.075;
        out.push((at(p, -0.25), at(p, fork + 0.01), 0.022));
        for side in [-1.0, 1.0] {
            let tip = p + right_of(along) * side * 0.055;
            out.push((at(p, fork - 0.01), at(tip, up + 0.07), 0.014));
        }
    }
    out
}

/// The fish or meat of someone at a spit, turned by `turn`, side by side on the stick.
pub fn draw_roast(
    ground: &mut Ground<'_>,
    (fire, k): (Vec2, usize),
    food: &[Piece],
    turn: f32,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let ([far, near], up) = spit_line(fire, k);
    let foot = ground.height(fire.x, fire.y);
    let along = (near - far).normalize();
    let mid = far + along * 0.86;
    let axis = Vec3::new(along.x, 0.0, along.y);
    let all: f32 = food.iter().map(Piece::size).sum();
    // Pushed up against each other when there are many small ones.
    let wide = (1.24 / all).min(0.165);
    let mut x = -0.5 * all * wide;
    for (i, piece) in food.iter().enumerate() {
        let (size, flesh) = (piece.size(), piece.flesh);
        x += 0.5 * size * wide;
        let p = mid + along * x;
        let spin = Quat::from_axis_angle(axis, turn + 0.25 * (hash(i, 73) - 0.5));
        // Broad side along the stick, which goes through the thick of the back.
        let lay = Quat::from_mat3(&glam::Mat3::from_cols(axis, Vec3::Y, axis.cross(Vec3::Y)));
        let m = Mat4::from_rotation_translation(spin * lay, Vec3::new(p.x, foot + up, p.y))
            * Mat4::from_scale(Vec3::splat(size))
            * Mat4::from_translation(Vec3::Y * FISH_M * 0.60);
        x += 0.5 * size * wide;
        put(
            flesh.thing(),
            m,
            shade(flesh.roast(), 0.85 + 0.3 * hash(i, 74)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRIB_STICKS: usize = STAKES + 4 * COURSES;

    #[test]
    fn a_stack_has_a_stick_for_every_kilogram_and_none_goes_through_another() {
        for kg in [0, 1, 7, 13, 56, 375] {
            for widest in [14, 27] {
                let sticks = stack(kg, widest);
                assert_eq!(sticks.len(), kg as usize);
                for (i, a) in sticks.iter().enumerate() {
                    assert!(a.x.abs() < widest as f32 * FIREWOOD_R * 1.05);
                    for b in &sticks[..i] {
                        assert!(a.distance(*b) > 2.0 * FIREWOOD_R * 0.98, "{a} {b}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_heap_of_nuts_holds_its_weight_and_stays_in_its_part_of_the_floor() {
        for kg in NUT_HEAP_KG {
            let (half, full) = nut_heap_shape(kg);
            let volume = PI * half.x * half.z * half.y * (1.0 - 2.0 / (full + 2.0));
            assert!((volume * NUTS_KG_M3 / kg - 1.0).abs() < 0.01, "{kg}");
            // Not above the hips of whoever fills it.
            assert!(half.y < 0.70, "{kg} kg are {} m high", half.y);
            assert!(NUTS_Z - half.z > FLOOR_Z[0], "{kg}");
            assert!(NUTS_Z + half.z < PARTING_Z, "{kg}");
            assert!(half.x < 0.40, "{kg}");
        }
    }

    #[test]
    fn nuts_beside_a_store_lie_in_heaps_on_their_own_ground() {
        use crate::camp::HEAPS_HALF;
        for kg in [0.5, 30.0, 46.0, 60.0, 150.0, 183.0, 260.0] {
            let heaps = heaps_beside(kg);
            let all: f32 = heaps.iter().map(|h| h.1).sum();
            assert!((all - kg).abs() < 0.01, "{kg}: {all}");
            assert_eq!(heaps.len(), ((kg / 46.0).ceil() as usize).min(4), "{kg}");
            for (at, _) in heaps {
                let out = at.abs() + Vec2::new(0.36, 0.33) * 1.12;
                assert!(
                    out.x < HEAPS_HALF.x + 0.01 && out.y < HEAPS_HALF.y + 0.01,
                    "{at}"
                );
            }
        }
        assert!(heaps_beside(0.0).is_empty());
    }

    #[test]
    fn a_crib_holds_all_its_nuts_between_its_walls() {
        let config = valley_core::config::ValleyConfig::default();
        assert_eq!(config.nut_kg_per_m3 as f32, NUTS_KG_M3);
        let sticks = crib_sticks();
        assert_eq!(sticks.len(), CRIB_STICKS);
        let walls = &sticks[STAKES..];
        let wall_top = walls.iter().map(|&(a, _, r)| a.y + r).fold(0.0, f32::max);
        let holds = config.crib_litres as f32 * 0.001 * NUTS_KG_M3;
        for kg in NUT_FILL_KG {
            let deep = fill_depth(kg);
            let volume = 4.0 * FILL_HALF.x * FILL_HALF.y * deep;
            assert!((volume * NUTS_KG_M3 / kg - 1.0).abs() < 0.01, "{kg}");
            assert!(deep < fill_depth(holds) * 1.01, "{kg}");
        }
        // A full one is filled to the brim and no higher.
        assert!((FLOOR_TOP + fill_depth(holds) - wall_top).abs() < 0.03);
        for &(a, b, r) in walls {
            for p in [a, b] {
                let inside = p.x.abs() + 0.001 < FILL_HALF.x + r
                    && (p.z - FILL_Z).abs() + 0.001 < FILL_HALF.y + r;
                assert!(!inside, "{p}");
            }
        }
    }

    #[test]
    fn walls_go_up_from_the_floor_one_course_after_the_other() {
        let sticks = crib_sticks();
        let heights: Vec<f32> = sticks[STAKES..].iter().map(|&(a, ..)| a.y).collect();
        assert!(heights.chunks(4).all(|c| c.iter().all(|&y| y > FLOOR_TOP)));
        assert!(heights.windows(5).all(|w| w[4] > w[0]));
    }

    #[test]
    fn dried_fish_lie_on_their_own_part_of_the_floor() {
        for n in [1, 5, 40, 120] {
            let sizes: Vec<f32> = (0..n).map(|i| 0.4 + 0.15 * (i % 6) as f32).collect();
            let fish = fish_stack(&sizes);
            assert_eq!(fish.len(), n);
            for (m, size) in fish.into_iter().zip(sizes) {
                let [tail, head] = [0.0, -FISH_M].map(|y| m.transform_point3(Vec3::Y * y));
                assert!((tail.distance(head) - FISH_M * size).abs() < 0.001);
                for p in [tail, head] {
                    assert!(p.x.abs() < 0.42, "{n}: {p}");
                    assert!(p.y > 0.0, "{n}: {p}");
                    assert!(FISH_Z + p.z > PARTING_Z, "{n}: {p}");
                    assert!(FISH_Z + p.z < FLOOR_Z[1], "{n}: {p}");
                }
            }
        }
    }

    fn a_fish(kg: f32) -> Piece {
        Piece {
            kg,
            flesh: Flesh::Fish,
        }
    }

    #[test]
    fn a_fish_eight_times_as_heavy_is_twice_as_long() {
        assert_eq!(a_fish(1.0).size(), 1.0);
        assert!((a_fish(0.125).size() - 0.5).abs() < 0.001);
        assert!((a_fish(8.0).size() - 2.0).abs() < 0.001);
    }

    #[test]
    fn every_fish_hangs_in_its_own_place_clear_of_the_ground() {
        // Small ones for the most part, a few big ones, and more than one rack is meant for.
        let kg = |i: usize| [0.07, 0.1, 0.06, 0.3, 0.15, 0.08, 0.7, 0.12, 9.0, 0.2][i % 10];
        let pieces: Vec<Piece> = (0..60).map(|i| a_fish(kg(i))).collect();
        let spots = hung_at(pieces.clone(), 2);
        assert_eq!(spots.len(), pieces.len());
        assert!((0..2).all(|rack| spots.iter().any(|s| s.rack == rack)));
        for (i, (a, p)) in spots.iter().zip(&pieces).enumerate() {
            assert!(a.at.y - FISH_M * p.size() > 0.0, "{i} lies on the ground");
            assert!(a.at.x.abs() <= 0.5 * POLE_M, "{i} hangs beside the pole");
            for b in &spots[..i] {
                let same = a.rack == b.rack && a.at.distance(b.at) < 0.02;
                assert!(!same, "{i}: {a:?} {b:?}");
            }
        }
        // Those already there stay where they are when more are hung.
        assert_eq!(hung_at(pieces[..25].to_vec(), 2), spots[..25]);
    }

    #[test]
    fn ten_soft_skins_cover_a_bed_and_stay_on_it() {
        for wide in [true, false] {
            let spots = skins_on_a_bed(wide);
            assert_eq!(spots.len(), 10);
            assert!(spots.iter().all(|p| p.length() < 0.95), "{spots:?}");
            // Whoever has only a few has them under the middle of their body.
            assert!(spots[0].y.abs() < 0.1 && spots[9].y.abs() > 0.5);
        }
    }

    #[test]
    fn half_built_things_show_the_share_that_is_done() {
        assert_eq!(floor_sticks().len(), FLOOR_STICKS);
        for all in [9, 23, FLOOR_STICKS, CRIB_STICKS] {
            assert_eq!(part_of(all, 0.0), 0);
            assert_eq!(part_of(all, 0.01), 1);
            assert_eq!(part_of(all, 1.0), all);
            assert!(part_of(all, 0.5).abs_diff(all / 2) <= 1);
        }
    }

    #[test]
    fn a_bed_has_all_its_leaves_and_keeps_its_place() {
        for share in [0.1, 0.5, 1.0] {
            let s = bed_scale(share);
            assert!((s.x * s.x * s.y - share).abs() < 1e-4);
            assert!(s.x <= 1.0);
            assert!(bed_lift(share) < BED_M.y * s.y);
        }
    }

    #[test]
    fn a_bed_shows_as_much_bracken_as_it_has() {
        assert_eq!([0.0, 0.05, 0.5, 0.8, 1.0].map(quarters), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn every_thing_has_a_mesh() {
        let meshes = thing_meshes();
        assert_eq!(meshes.len(), THINGS);
        assert!(meshes.iter().all(|m| m.vertex_count() > 0));
        for part in crate::people::PARTS {
            assert!(part_mesh(part).vertex_count() > 0);
        }
    }
}
