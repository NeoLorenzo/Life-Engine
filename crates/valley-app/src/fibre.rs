//! Bark peeled off trees and the nettles that stand round berry clumps: what people make cord of.
//!
//! Each tree shows the strips that are off it, and each clump the stems that are left.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use glam::{Mat4, Vec2, Vec3};
use valley_core::calendar::{day_of_year, window_days};
use valley_core::engine::ValleyState;

use crate::camp::plan;
use crate::geometry::ModelMeshData;
use crate::goods::{Thing, push_leaf};
use crate::ground::Ground;
use crate::plants::{DrawnPlant, PlantKind, is_felled};
use crate::season::visual_hash01;
use crate::snapshot::StaticWorld;

/// Nettles thin out to nothing between these.
const NETTLES_M: [f32; 2] = [45.0, 60.0];
const SCARS_M: f32 = 120.0;
/// Length and width of one strip on the trunk, and the height it begins at.
pub const STRIP_CM: i32 = 200;
pub const STRIP_WIDE_M: f32 = 0.055;
const STRIP_FROM_M: f32 = 0.20;
/// A broad-leaved trunk at the foot and 3.7 m up, from half a metre under the ground.
const TRUNK_M: [f32; 2] = [0.36, 0.26];
/// Stems in the mesh of a bunch.
const BUNCH: usize = 5;

/// How the nettles and the bark of the valley stand.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fibre {
    /// By plant: strip in cm peeled off a tree where the wound is open, or stems of nettle cut at a clump
    /// this year.
    pub taken: BTreeMap<usize, i32>,
    /// Height of the nettles against full-grown ones.
    pub grown: f32,
    /// Last year's stalks, without leaves.
    pub dry: bool,
    pub per_bush: i32,
    /// Cord that the fibre of one nettle makes.
    pub cord_cm: i32,
}

impl Fibre {
    pub fn of(state: &ValleyState) -> Self {
        let config = &state.config;
        let day = day_of_year(config, state.minute);
        let days = config.days_per_year;
        let (leaf, fall) = window_days(days, config.leaf_season);
        let (tall, _) = window_days(days, config.nettle_season);
        let stocks = &state.stocks;
        let bark = stocks.trees.iter().filter(|(_, t)| t.bark_taken > 0);
        let bark = bark.map(|(&i, t)| (i as usize, t.bark_taken));
        let cut = stocks.nettles_cut.iter().map(|(&i, &n)| (i as usize, n));
        Self {
            taken: bark.chain(cut).collect(),
            grown: if (leaf..tall).contains(&day) {
                (day - leaf + 1) as f32 / (tall - leaf + 1) as f32
            } else {
                1.0
            },
            dry: day < leaf || day >= fall,
            per_bush: config.nettles_per_bush,
            cord_cm: config.nettle_cord_cm.0,
        }
    }
}

fn roll(plant: usize, k: u32) -> f32 {
    visual_hash01((plant as u32).wrapping_mul(7_919) ^ k.wrapping_mul(104_729))
}

fn trunk_m(up: f32) -> f32 {
    TRUNK_M[0] + (TRUNK_M[1] - TRUNK_M[0]) * (up + 0.5) / 3.7
}

/// The way strip `i` of a tree faces, side by side round the trunk.
fn strip_way(tree: usize, i: i32) -> f32 {
    roll(tree, 1) * TAU + i as f32 * STRIP_WIDE_M / trunk_m(1.2)
}

/// Where someone stands to peel the next strip off a tree that has `taken` cm off it.
pub fn peel_spot(tree: usize, plant: &DrawnPlant, taken: i32) -> (Vec2, Vec2) {
    let a = strip_way(tree, taken / STRIP_CM);
    let out = Vec2::new(a.sin(), a.cos());
    let reach = trunk_m(1.0) * plant.size + 0.42;
    (plan(plant.pos) + out * reach, -out)
}

/// The middle of bunch `k` of the nettles round a clump, and how it is turned.
fn bunch(clump: usize, plant: &DrawnPlant, k: usize, of: usize) -> (Vec2, f32) {
    let h = |n: u32| roll(clump, 10 + n + 7 * k as u32);
    let a = (k as f32 + 0.7 * h(0)) / of as f32 * TAU;
    let out = (0.86 + 0.30 * h(1)) * plant.size;
    (plan(plant.pos) + Vec2::from_angle(a) * out, h(2) * TAU)
}

fn bunches(per_bush: i32) -> usize {
    (per_bush.max(0) as usize).div_ceil(BUNCH)
}

/// Where someone stands to cut the next stem at a clump with `taken` of its nettles gone.
pub fn cut_spot(clump: usize, plant: &DrawnPlant, taken: i32, per_bush: i32) -> (Vec2, Vec2) {
    let of = bunches(per_bush).max(1);
    let (at, _) = bunch(
        clump,
        plant,
        (taken.max(0) as usize / BUNCH).min(of - 1),
        of,
    );
    let out = (at - plan(plant.pos)).normalize_or(Vec2::Y);
    (at + out * 0.50, -out)
}

/// Calls `put` with the bare strips on trees and the nettles near `eye`. `midway` has what those
/// someone is at work on have lost by now.
pub fn draw_fibre(
    world: &StaticWorld,
    fibre: &Fibre,
    midway: &BTreeMap<usize, i32>,
    ground: &mut Ground<'_>,
    eye: Vec3,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let taken = |i: usize| {
        let now = midway.get(&i).or_else(|| fibre.taken.get(&i));
        now.copied().unwrap_or(0)
    };
    let peeled = midway
        .keys()
        .chain(fibre.taken.keys().filter(|i| !midway.contains_key(i)));
    for &i in peeled {
        let Some(tree) = world.plants.get(i) else {
            continue;
        };
        if tree.kind != PlantKind::Tree || is_felled(tree.state) {
            continue;
        }
        if tree.pos.distance(eye) > SCARS_M {
            continue;
        }
        let cm = taken(i);
        for k in 0..(cm + STRIP_CM - 1) / STRIP_CM {
            // It tears off from the bottom up.
            let long = (cm - k * STRIP_CM).min(STRIP_CM) as f32 / STRIP_CM as f32;
            let m = Mat4::from_translation(tree.pos)
                * Mat4::from_rotation_y(strip_way(i, k))
                * Mat4::from_scale(Vec3::new(1.0, long, tree.size))
                * Mat4::from_translation(Vec3::Y * STRIP_FROM_M);
            let c = 0.92 + 0.12 * roll(i, 40 + k as u32);
            put(Thing::Scar, m, [c; 3]);
        }
    }
    if fibre.grown <= 0.0 {
        return;
    }
    let of = bunches(fibre.per_bush);
    for i in world.plants.near_index(plan(eye), NETTLES_M[1]) {
        let Some(clump) = world.plants.get(i) else {
            continue;
        };
        if clump.kind != PlantKind::Berry {
            continue;
        }
        let far = plan(clump.pos).distance(plan(eye));
        let near = ((NETTLES_M[1] - far) / (NETTLES_M[1] - NETTLES_M[0])).clamp(0.0, 1.0);
        // The bunches are cut one after another, and one half cut is thinner by a stem at a time.
        let gone = taken(i).max(0) as usize;
        for k in gone / BUNCH..of {
            let left = if k == gone / BUNCH {
                BUNCH - gone % BUNCH
            } else {
                BUNCH
            };
            let (at, turn) = bunch(i, clump, k, of);
            let high = fibre.grown * near * (0.85 + 0.30 * roll(i, 90 + k as u32));
            let m = Mat4::from_translation(Vec3::new(at.x, ground.height(at.x, at.y), at.y))
                * Mat4::from_rotation_y(turn)
                * Mat4::from_scale(Vec3::new(1.0, high.max(0.02), 1.0));
            let c = 0.85 + 0.25 * roll(i, 130 + k as u32);
            put(Thing::Nettles(left - 1, fibre.dry), m, [c; 3]);
        }
    }
}

/// A bare strip on a trunk of size 1, 2 m long, on its +z side.
pub fn scar_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    let half = STRIP_WIDE_M * 0.47;
    let (low, high) = (0.0, STRIP_CM as f32 * 0.01);
    let z = |up: f32| trunk_m(up + STRIP_FROM_M) + 0.006;
    let wood = [0.80, 0.66, 0.43];
    m.push_quad(
        v(-half, low, z(low)),
        v(half, low, z(low)),
        v(half * 0.7, high, z(high)),
        v(-half * 0.7, high, z(high)),
        wood,
        3.0,
    );
    m
}

/// One nettle of about a metre at the origin.
pub fn push_nettle(m: &mut ModelMeshData, foot: Vec3, tip: Vec3, dry: bool, kind: f32, seed: u32) {
    let h = |k: u32| visual_hash01(seed.wrapping_mul(7_919) ^ k.wrapping_mul(104_729));
    let stem = if dry {
        [0.50, 0.42, 0.28]
    } else {
        [0.29, 0.35, 0.15]
    };
    m.push_pole(foot, tip, 0.005, 0.0025, 3, stem, kind);
    if dry {
        return;
    }
    let along = (tip - foot).normalize_or(Vec3::Y);
    for pair in 0..6_u32 {
        let up = 0.30 + 0.70 * pair as f32 / 5.0;
        let size = 0.13 - 0.07 * pair as f32 / 5.0;
        let turn = pair as f32 * TAU * 0.25 + h(1) * TAU;
        for side in 0..2_u32 {
            let a = turn + side as f32 * TAU * 0.5;
            let flat = Vec3::new(a.cos(), 0.0, a.sin());
            let way = (flat - along * 0.25).normalize();
            let green = 0.85 + 0.3 * h(2 + pair * 2 + side);
            let c = [0.21 * green, 0.34 * green, 0.12 * green];
            push_leaf(m, foot.lerp(tip, up), way, along, size, c, kind);
        }
    }
}

/// `n` + 1 nettles standing together.
pub fn nettles_mesh(n: usize, dry: bool) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..=n {
        let h = |k: u32| visual_hash01(i as u32 * 977 + k);
        let out = Vec2::from_angle(i as f32 * 2.4) * (0.05 + 0.10 * h(1));
        let lean = Vec2::from_angle(h(2) * TAU) * 0.10;
        let foot = Vec3::new(out.x, -0.05, out.y);
        let tip = Vec3::new(out.x + lean.x, 0.90 + 0.22 * h(3), out.y + lean.y);
        push_nettle(&mut m, foot, tip, dry, 3.0, i as u32 + 1);
    }
    m
}

/// Bunches there is a mesh for, of 1 to this many stems.
pub const BUNCHES: usize = BUNCH;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plants::PlantState;
    use valley_core::places::TreeKind;

    fn plant(kind: PlantKind) -> DrawnPlant {
        DrawnPlant {
            pos: Vec3::new(3.0, 0.0, -4.0),
            kind,
            tree: TreeKind::Broadleaf,
            size: 1.0,
            state: PlantState::Standing,
        }
    }

    #[test]
    fn a_peeler_stands_within_arms_reach_of_the_strip() {
        let tree = plant(PlantKind::Tree);
        for taken in [0, 150, 900, 1_999] {
            let (at, face) = peel_spot(7, &tree, taken);
            let gap = at.distance(plan(tree.pos)) - trunk_m(1.0);
            assert!((0.3..0.6).contains(&gap), "{gap}");
            assert!((face + (at - plan(tree.pos)).normalize()).length() < 0.01);
        }
    }

    #[test]
    fn all_nettles_of_a_clump_stand_clear_of_it_and_in_reach_of_who_cuts_them() {
        let clump = plant(PlantKind::Berry);
        for taken in 0..40 {
            let (at, _) = cut_spot(9, &clump, taken, 40);
            let (stems, _) = bunch(9, &clump, taken as usize / BUNCH, bunches(40));
            assert!((at.distance(stems) - 0.5).abs() < 0.01);
            assert!(stems.distance(plan(clump.pos)) > 0.8);
        }
    }
}
