//! Drawing what people have standing at the water's edge: basket traps on the bed, nets on poles
//! with floats of bark, and nooses for ducks, with whatever is caught in them.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3};
use valley_core::engine::ValleyState;
use valley_core::food::FoodKind;
use valley_core::nets::SetKind;

use crate::camp::{Piece, plan, right_of};
use crate::ducks::dead_on_the_water;
use crate::geometry::ModelMeshData;
use crate::goods::{Flesh, PEELED, TIE, Thing, hash, pole, shade};
use crate::ground::Ground;
use crate::people::work_spot;
use crate::snapshot::LiveSnapshot;

const DRAW_M: f32 = 160.0;
/// Threads this far off are finer than a pixel.
const THREADS_M: f32 = 60.0;
/// How deep a basket lies, and how far out people look for that.
const BASKET_DEPTH_M: f32 = 0.45;
const REACH_M: f32 = 5.0;
/// How far from it whoever works at one stands.
const WORK_M: f32 = 0.85;
/// A net hangs down so far, or to the bed.
const NET_HIGH_M: f32 = 1.0;
const NOOSES: usize = 10;
/// Shore that each noose takes.
const NOOSE_M: f32 = 0.42;
const BASKET_M: f32 = 1.10;

const ROD: [f32; 3] = [0.40, 0.30, 0.19];
const CORD: [f32; 3] = [0.66, 0.57, 0.40];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetPart {
    /// Lies along +z with its mouth there.
    Basket,
    /// A square metre of net, hanging from the x axis.
    Net,
    /// One noose under its cord, which lies along x.
    Noose,
    /// A net gathered up in a bunch, hanging from the origin.
    Bunch,
}

pub const SET_PARTS: usize = 4;
/// The drawn bunch is so much net.
pub const NET_BUNCH_M2: f32 = 6.0;

/// The meshes by [`SetPart`].
pub fn set_meshes() -> [ModelMeshData; SET_PARTS] {
    [basket_mesh(), net_mesh(), noose_mesh(), bunch_mesh()]
}

/// One of them in the water, or being made there.
#[derive(Debug, Clone, PartialEq)]
pub struct SetSnap {
    pub id: u32,
    pub owner: usize,
    pub kind: SetKind,
    /// Where its owner stands on the bank.
    pub at: Vec2,
    /// Square metres of a net.
    pub m2: i32,
    pub fish: Vec<Piece>,
    pub ducks: usize,
}

pub fn sets_of(state: &ValleyState, half_cm: f32) -> Vec<SetSnap> {
    let place = |v: i32| (v as f32 - half_cm) * 0.01;
    (state.sets.list.iter())
        .map(|s| SetSnap {
            id: s.id,
            owner: s.owner,
            kind: s.kind,
            at: Vec2::new(place(s.at.x.0), place(s.at.y.0)),
            m2: s.m2,
            fish: (s.holds.iter())
                .filter(|lot| lot.food == FoodKind::Fish)
                .flat_map(|lot| Piece::of(&state.config, lot.food, lot.kcal.0))
                .collect(),
            ducks: s.holds.iter().filter(|l| l.food == FoodKind::Duck).count(),
        })
        .collect()
}

/// The way out into the water from `at`: where it gets deep soonest.
fn way_out(at: Vec2, depth: &impl Fn(Vec2) -> Option<f32>) -> Vec2 {
    const WAYS: usize = 24;
    let water = |way: Vec2| -> f32 {
        let along = [0.6, 1.2, 2.0, 3.0, 4.5].map(|out| depth(at + way * out));
        along.iter().flatten().map(|d| 0.1 + d.min(1.0)).sum()
    };
    let ways = (0..WAYS).map(|i| Vec2::from_angle(i as f32 / WAYS as f32 * TAU));
    let best = ways.max_by(|a, b| water(*a).total_cmp(&water(*b)));
    best.unwrap_or(Vec2::Y)
}

/// The first place on the way out that is `want` metres deep, or else the deepest within reach.
fn out_to(at: Vec2, way: Vec2, want: f32, depth: &impl Fn(Vec2) -> Option<f32>) -> f32 {
    let steps = (3..=(REACH_M * 5.0) as i32).map(|i| i as f32 * 0.2);
    let deep = |out: f32| depth(at + way * out).unwrap_or(-1.0);
    let first = steps.clone().find(|&out| deep(out) >= want);
    first
        .or_else(|| steps.max_by(|a, b| deep(*a).total_cmp(&deep(*b))))
        .unwrap_or(1.0)
}

/// Where someone who works at the water at `at` stands, and the way they face.
pub fn work_place(at: Vec2, depth: impl Fn(Vec2) -> Option<f32>) -> (Vec2, Vec2) {
    let way = way_out(at, &depth);
    let out = out_to(at, way, BASKET_DEPTH_M, &depth) - WORK_M;
    (at + way * out.max(0.0), way)
}

/// Where someone sits to weave the rods they cut from the hazel at `bush`: clear of its stems, with
/// their back to it.
pub fn beside_the_hazel(bush: Vec3, id: usize) -> (Vec3, Vec3) {
    let (at, to_it) = work_spot(bush, 1.7, id, 0);
    (at, -to_it)
}

/// The middle of one, the way it lies, and half its length and width.
pub fn plot(set: &SetSnap, depth: impl Fn(Vec2) -> Option<f32>) -> (Vec2, Vec2, Vec2) {
    let way = way_out(set.at, &depth);
    let out = |want| out_to(set.at, way, want, &depth);
    match set.kind {
        SetKind::Basket => {
            let half = Vec2::new(0.30, BASKET_M * 0.5);
            (set.at + way * out(BASKET_DEPTH_M), right_of(way), half)
        }
        SetKind::Net => {
            let half = set.m2 as f32 * 0.5;
            let mid = set.at + way * (out(0.25) + half);
            (mid, way, Vec2::new(0.35, half))
        }
        SetKind::Nooses => {
            let half = Vec2::new(0.30, NOOSES as f32 * NOOSE_M * 0.5);
            (set.at + way * out(0.10), right_of(way), half)
        }
    }
}

/// The rods lie along it, and rings of thinner ones hold them. A shorter funnel leads in.
pub fn basket_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let half = BASKET_M * 0.5;
    // How wide it is along the way from the mouth to the closed end.
    let wide = [(half, 0.235), (0.15, 0.20), (-0.25, 0.15), (-half, 0.030)];
    let on = |a: f32, z: f32, r: f32| Vec3::new(a.cos() * r, a.sin() * r + 0.20, z);
    let width_at = |z: f32| {
        let i = wide.windows(2).position(|w| z >= w[1].0).unwrap_or(2);
        let ((z0, r0), (z1, r1)) = (wide[i], wide[i + 1]);
        r0 + (r1 - r0) * (z0 - z) / (z0 - z1)
    };
    const RODS: usize = 18;
    let turn = |i: usize, of: usize| i as f32 / of as f32 * TAU;
    for i in 0..RODS {
        let c = shade(ROD, 0.75 + 0.5 * hash(i, 201));
        let a = turn(i, RODS);
        for ends in wide.windows(2) {
            let (p, q) = (on(a, ends[0].0, ends[0].1), on(a, ends[1].0, ends[1].1));
            m.push_pole(p, q, 0.0065, 0.0055, 4, c, 0.0);
        }
    }
    const RINGS: usize = 9;
    for k in 0..RINGS {
        let z = half - 0.02 - k as f32 * (BASKET_M - 0.12) / (RINGS - 1) as f32;
        let r = width_at(z) + 0.004;
        let c = shade(TIE, 0.62 + 0.25 * hash(k, 202));
        for i in 0..16 {
            m.push_pole(
                on(turn(i, 16), z, r),
                on(turn(i + 1, 16), z, r),
                0.005,
                0.005,
                3,
                c,
                0.0,
            );
        }
    }
    for i in 0..12 {
        let a = turn(i, 12);
        let c = shade(ROD, 0.85 + 0.4 * hash(i, 203));
        m.push_pole(
            on(a, half, 0.228),
            on(a, 0.10, 0.055),
            0.0055,
            0.0035,
            3,
            c,
            0.0,
        );
    }
    m
}

/// Threads crossing 6 cm apart under a line, with a float of bark.
pub fn net_mesh() -> ModelMeshData {
    const MESH_M: f32 = 0.06 * std::f32::consts::SQRT_2;
    let mut m = ModelMeshData::default();
    let n = (1.0 / MESH_M).round() as i32;
    let point = |x: f32, down: f32| {
        let x = x.clamp(0.0, 1.0);
        // It does not hang quite flat.
        let bulge = 0.03 * (down * PI).sin() * (x * TAU).cos();
        Vec3::new(x, -down, bulge)
    };
    for i in -n..=n {
        for lean in [1.0, -1.0] {
            let from = i as f32 / n as f32 + if lean < 0.0 { 1.0 } else { 0.0 };
            let across = |down: f32| from + lean * down;
            const PIECES: i32 = 6;
            for k in 0..PIECES {
                let (a, b) = (k as f32 / 6.0, (k + 1) as f32 / 6.0);
                let inside = |down: f32| (-0.001..=1.001).contains(&across(down));
                if inside(a) && inside(b) {
                    let ends = (point(across(a), a), point(across(b), b));
                    m.push_pole(ends.0, ends.1, 0.0022, 0.0022, 3, CORD, 0.0);
                }
            }
        }
    }
    for down in [0.0, 1.0] {
        m.push_pole(
            point(0.0, down),
            point(1.0, down),
            0.0045,
            0.0045,
            4,
            CORD,
            0.0,
        );
    }
    for x in [0.25, 0.75] {
        m.push_blob(
            Vec3::new(x, 0.012, 0.0),
            0.055,
            0.016,
            0.032,
            7,
            4,
            ROD,
            0.0,
        );
    }
    m
}

fn noose_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let end = Vec3::X * NOOSE_M;
    m.push_pole(Vec3::ZERO, end, 0.0035, 0.0035, 4, CORD, 0.0);
    let (mid, r) = (end * 0.5 - Vec3::Y * 0.075, 0.070);
    let at = |i: usize| {
        let a = i as f32 / 12.0 * TAU;
        mid + Vec3::new(a.sin() * r, a.cos() * r, 0.012 * a.sin())
    };
    for i in 0..12 {
        m.push_pole(at(i), at(i + 1), 0.0024, 0.0024, 3, CORD, 0.0);
    }
    m
}

/// A net gathered up in a bunch, hanging from the origin.
pub fn bunch_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..26 {
        let h = |k: usize| hash(i, 210 + k);
        let a = h(0) * TAU;
        let foot = Vec3::new(a.cos() * 0.10, -0.42 - 0.16 * h(1), a.sin() * 0.07);
        let belly = foot * Vec3::new(1.25, 0.55, 1.25);
        let c = shade(CORD, 0.72 + 0.4 * h(2));
        m.push_pole(Vec3::ZERO, belly, 0.006, 0.010, 4, c, 0.0);
        m.push_pole(belly, foot, 0.010, 0.005, 4, c, 0.0);
    }
    m
}

pub fn draw_sets(
    snap: &LiveSnapshot,
    eye: Vec3,
    ground: &mut Ground<'_>,
    depth: impl Fn(Vec2) -> Option<f32>,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    for set in &snap.sets {
        let far = set.at.distance(plan(eye));
        if far > DRAW_M {
            continue;
        }
        let way = way_out(set.at, &depth);
        let seed = set.id as usize * 17;
        // Where the water stands and how deep it is.
        let mut water = |at: Vec2| {
            let top = ground.height(at.x, at.y);
            (Vec3::new(at.x, top, at.y), depth(at).unwrap_or(0.0))
        };
        match set.kind {
            SetKind::Basket => {
                let out = out_to(set.at, way, BASKET_DEPTH_M, &depth);
                let (top, deep) = water(set.at + way * out);
                // Its mouth looks along the shore, where fish swim.
                let turned = Mat4::from_rotation_y(way.x.atan2(way.y) + PI * 0.5);
                let root = Mat4::from_translation(top - Vec3::Y * deep) * turned;
                put(Thing::Set(SetPart::Basket), root, [1.0; 3]);
                for (i, fish) in set.fish.iter().enumerate() {
                    let h = |k: usize| hash(seed + i, 220 + k) - 0.5;
                    let at = Vec3::new(0.16 * h(0), 0.16 + 0.13 * h(1), 0.24 + 0.10 * h(2));
                    let lies = Mat4::from_rotation_x(PI * 0.5 + 0.3 * h(3))
                        * Mat4::from_scale(Vec3::splat(fish.size()));
                    let c = Flesh::Fish.fresh();
                    put(Thing::Fish, root * Mat4::from_translation(at) * lies, c);
                }
                // A stick in the bed shows where it is.
                let stake = right_of(way) * 0.35;
                let foot = top + Vec3::new(stake.x, -deep - 0.1, stake.y);
                let c = shade(PEELED, 0.8);
                put(
                    Thing::Pole,
                    pole(foot, foot + Vec3::Y * (deep + 0.6), 0.014),
                    c,
                );
            }
            SetKind::Net => {
                let from = out_to(set.at, way, 0.25, &depth);
                let along = Vec3::new(way.x, 0.0, way.y);
                let turned = Mat4::from_rotation_y((-way.y).atan2(way.x));
                let mut hung = Vec::new();
                for i in 0..set.m2.max(1) {
                    let at = set.at + way * (from + i as f32);
                    let (top, deep) = water(at + way * 0.5);
                    if depth(at + way * 0.5).is_none() {
                        // Land again on the far side of the water.
                        break;
                    }
                    let high = NET_HIGH_M.min(deep.max(0.15));
                    let corner = top - along * 0.5;
                    let root = Mat4::from_translation(corner) * turned;
                    hung.push((root, high));
                    if far < THREADS_M {
                        let size = Mat4::from_scale(Vec3::new(1.0, high, 1.0));
                        put(Thing::Set(SetPart::Net), root * size, [1.0; 3]);
                    }
                    if i % 4 == 0 || i + 1 == set.m2 {
                        let foot = corner - Vec3::Y * (deep.min(2.5) + 0.15)
                            + along * if i % 4 == 0 { 0.0 } else { 1.0 };
                        let head = Vec3::new(foot.x, top.y + 0.35, foot.z);
                        put(Thing::Pole, pole(foot, head, 0.018), PEELED);
                    }
                }
                for (i, fish) in set.fish.iter().enumerate() {
                    let h = |k: usize| hash(seed + i, 230 + k);
                    let Some(&(root, high)) = hung.get((h(0) * hung.len() as f32) as usize) else {
                        break;
                    };
                    // Stuck by the gills, half through on either side.
                    let side = if h(1) < 0.5 { 1.0 } else { -1.0 };
                    let at = Vec3::new(0.1 + 0.8 * h(2), -high * (0.2 + 0.6 * h(3)), 0.12 * side);
                    let lies = Mat4::from_rotation_x((PI * 0.5 + 0.3 * (h(4) - 0.5)) * side)
                        * Mat4::from_scale(Vec3::splat(fish.size()));
                    let c = Flesh::Fish.fresh();
                    put(Thing::Fish, root * Mat4::from_translation(at) * lies, c);
                }
            }
            SetKind::Nooses => {
                // A row along the shore, just above the water.
                let side = right_of(way);
                let long = NOOSES as f32 * NOOSE_M;
                let out = out_to(set.at, way, 0.10, &depth);
                let start = set.at + way * out - side * long * 0.5;
                let turned = Mat4::from_rotation_y((-side.y).atan2(side.x));
                for i in 0..=NOOSES {
                    let (top, deep) = water(start + side * (i as f32 * NOOSE_M));
                    let line = top + Vec3::Y * 0.13;
                    if i < NOOSES && far < THREADS_M {
                        let root = Mat4::from_translation(line) * turned;
                        put(Thing::Set(SetPart::Noose), root, [1.0; 3]);
                    }
                    if i % 5 == 0 {
                        let foot = top - Vec3::Y * (deep.min(1.0) + 0.1);
                        put(
                            Thing::Pole,
                            pole(foot, line + Vec3::Y * 0.04, 0.010),
                            PEELED,
                        );
                    }
                }
                for i in 0..set.ducks {
                    let k = (hash(seed + i, 240) * NOOSES as f32).floor() + 0.5;
                    let (top, _) = water(start + side * (k * NOOSE_M) + way * 0.15);
                    dead_on_the_water(top, hash(seed + i, 241) * TAU, |part, m| {
                        put(Thing::Duck(part), m, [1.0; 3]);
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shore along z with a bed that falls 30 cm a metre towards +x.
    fn shore(at: Vec2) -> Option<f32> {
        (at.x > 0.5).then_some((at.x - 0.5) * 0.3)
    }

    #[test]
    fn whoever_weaves_sits_clear_of_the_hazel() {
        for id in 0..40 {
            let bush = Vec3::new(3.0, 1.0, -2.0);
            let (at, face) = beside_the_hazel(bush, id);
            assert!((at - bush).length() > 1.4, "{at}");
            assert!(face.dot(at - bush) > 0.0, "{face}");
        }
    }

    #[test]
    fn whoever_works_at_the_water_faces_it_and_stands_by_the_basket() {
        let (at, face) = work_place(Vec2::ZERO, shore);
        assert!(face.x > 0.95, "{face}");
        let basket = out_to(Vec2::ZERO, face, BASKET_DEPTH_M, &shore);
        assert!((basket - at.length() - WORK_M).abs() < 1e-3);
        let deep = shore(face * basket).expect("in the water");
        assert!((BASKET_DEPTH_M - 0.01..0.6).contains(&deep), "{deep}");
    }

    #[test]
    fn meshes_are_of_a_size_to_draw_many_of() {
        for (mesh, name) in set_meshes().iter().zip(["basket", "net", "noose", "bunch"]) {
            let corners = mesh.floats.len() / crate::geometry::MODEL_FLOATS_PER_VERT;
            assert!((30..9_000).contains(&corners), "{name} has {corners}");
        }
    }
}
