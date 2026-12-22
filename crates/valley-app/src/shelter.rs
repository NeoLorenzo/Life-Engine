//! How the starter shelters are put together: a ridge pole on legs, open to the fire, with a roof of
//! poles and leaves down to the ground behind it.
//!
//! Its people lie side by side with their feet to the fire, so a place more makes it longer by a
//! place, and what stood before stays where it is. The poles weigh what the poles in it weigh, and
//! the ties are as long as the ties in it.

use std::f32::consts::PI;

use glam::{Mat4, Quat, Vec2, Vec3};

use crate::camp::{Plot, plan, right_of};
use crate::geometry::terrain_basis;
use crate::goods::{
    FIREWOOD_KG_M3, LEAVES, LOG_BARK, Pole, TIE, TUFT_M, Thing, hash, mix, part_of, pole, shade,
};
use crate::ground::Ground;
use crate::snapshot::HutSnap;

/// Room for a sleeper along the ridge. The first place has as much again to get in and turn round.
pub const PLACE_M: f32 = 0.60;
/// From the ridge pole's middle to the ends of the floor, back and front.
const DEEP_M: f32 = 1.02;
/// Height of the ridge pole, and how far in front of the middle it is.
const RIDGE: (f32, f32) = (1.36, 0.50);
/// How deep poles stand in the ground.
const SUNK_M: f32 = 0.15;
/// Half the thickness of a pole, near enough to lay them on each other.
const POLE_R: f32 = 0.018;
const CORD_R: f32 = 0.007;
/// How far up the roof the poles across it are.
const BATTENS: [f32; 3] = [0.25, 0.50, 0.75];

/// From where to where along its ridge a shelter with this many places reaches. Places are added to
/// the right and the left in turn.
pub fn span(places: usize) -> [f32; 2] {
    let n = places.max(1);
    let side = |more: usize| PLACE_M * (1 + more) as f32;
    [-side((n - 1) / 2), side(n / 2)]
}

/// The middle of place `seat`, along the ridge.
pub fn place_x(seat: usize) -> f32 {
    let out = seat.div_ceil(2) as f32 * PLACE_M;
    if seat % 2 == 1 { out } else { -out }
}

/// The ground a shelter stands on.
pub fn floor(mid: Vec2, way: Vec2, places: usize) -> Plot {
    let [lo, hi] = span(places);
    let whole = Plot {
        mid,
        way,
        half: Vec2::new((hi - lo) * 0.5, DEEP_M),
    };
    Plot {
        mid: whole.at((lo + hi) * 0.5, 0.0),
        ..whole
    }
}

/// Along the roof from its foot behind to the ridge, out of it, and how long that is.
fn roof() -> (Vec3, Vec3, f32) {
    let up = Vec3::new(0.0, RIDGE.0, RIDGE.1 + DEEP_M);
    let long = up.length();
    let up = up / long;
    (up, Vec3::new(0.0, up.z, -up.y), long)
}

/// `t` of the way up the roof at `x`, and `off` out of it.
fn on_roof(x: f32, t: f32, off: f32) -> Vec3 {
    let (up, out, long) = roof();
    Vec3::new(x, 0.0, -DEEP_M) + up * (t * long) + out * off
}

/// How far along `way` from `eye`, with the ground at 0, the roof over `floor` is met.
pub fn roof_hit(eye: Vec3, way: Vec3, floor: &Plot) -> Option<f32> {
    let own = |v: Vec2| Vec2::new(v.dot(right_of(floor.way)), v.dot(floor.way));
    let (from, go) = (own(plan(eye) - floor.mid), own(plan(way)));
    let (_, out, long) = roof();
    let (from, go) = (
        Vec3::new(from.x, eye.y, from.y),
        Vec3::new(go.x, way.y, go.y),
    );
    let foot = Vec3::new(0.0, 0.0, -DEEP_M);
    let far = (foot - from).dot(out) / go.dot(out);
    let at = from + go * far;
    let up = (at - foot).length_squared() - at.x * at.x;
    let on = far > 0.0 && at.x.abs() <= floor.half.x && at.y >= 0.0 && up <= long * long;
    on.then_some(far)
}

fn rafter(x: f32) -> (Vec3, Vec3) {
    let (up, _, long) = roof();
    let foot = on_roof(x, 0.0, 2.0 * POLE_R);
    (foot - up * SUNK_M, foot + up * (long + 0.12))
}

/// A leg in front of the ridge.
fn leg(x: f32) -> (Vec3, Vec3) {
    let foot = Vec3::new(x, 0.0, DEEP_M);
    let ridge = Vec3::new(x, RIDGE.0, RIDGE.1);
    let up = (ridge - foot).normalize();
    let out = Vec3::new(0.0, -up.z, up.y) * (2.0 * POLE_R);
    (foot + out - up * SUNK_M, ridge + out + up * 0.12)
}

fn ridge(from: f32, to: f32) -> (Vec3, Vec3) {
    let at = |x: f32| Vec3::new(x, RIDGE.0, RIDGE.1);
    (at(from), at(to))
}

fn batten(t: f32, from: f32, to: f32) -> (Vec3, Vec3) {
    let at = |x: f32| on_roof(x, t, 4.0 * POLE_R);
    (at(from), at(to))
}

/// Which end place `n` is added to, and where that end was before.
fn added(n: usize) -> (f32, f32) {
    let [lo, hi] = span(n - 1);
    if n.is_multiple_of(2) {
        (1.0, hi)
    } else {
        (-1.0, lo)
    }
}

/// The poles of a frame, end to end, in the order they go up: those of one place first, and then
/// those of each place more.
fn lines(places: usize) -> Vec<(Vec3, Vec3)> {
    let [lo, hi] = span(1);
    let mut out = vec![leg(lo), rafter(lo), leg(hi), rafter(hi)];
    out.push(ridge(lo - 0.10, hi + 0.10));
    out.extend([-0.30, 0.0, 0.30].map(rafter));
    out.extend(BATTENS.map(|t| batten(t, lo - 0.05, hi + 0.05)));
    // Uprights in the end walls, wherever those are.
    let [lo, hi] = span(places);
    for x in [lo - 2.0 * POLE_R, hi + 2.0 * POLE_R] {
        for t in [0.44, 0.77] {
            let top = on_roof(x, t, 2.0 * POLE_R);
            out.push((Vec3::new(x, -SUNK_M, top.z), top));
        }
    }
    for n in 2..=places {
        let (side, end) = added(n);
        let new = end + side * PLACE_M;
        out.extend([leg(new), rafter(new)]);
        out.push(ridge(end + side * 0.10, new + side * 0.10));
        out.push(rafter(end + side * 0.30));
        out.extend(BATTENS.map(|t| batten(t, end + side * 0.05, new + side * 0.05)));
    }
    out
}

/// The poles of a whole frame that weigh `kg` together.
pub fn frame(places: usize, kg: f32) -> Vec<Pole> {
    let lines = lines(places);
    let long: f32 = lines.iter().map(|(a, b)| a.distance(*b)).sum();
    let r = (kg.max(0.1) / (FIREWOOD_KG_M3 * PI * long)).sqrt();
    lines.into_iter().map(|(a, b)| (a, b, r)).collect()
}

/// Once round two poles that lie on each other at `at`, the `k`th time.
fn turn(at: Vec3, u: Vec3, v: Vec3, k: usize) -> [Vec3; 4] {
    let v = if u.dot(v) < 0.0 { -v } else { v };
    let (a, b, along) = match u.cross(v).try_normalize().filter(|_| u.dot(v) < 0.95) {
        Some(n) => {
            let along = (u + v).normalize();
            let wide = POLE_R / u.dot(along) + CORD_R;
            (
                (u - v).normalize() * wide,
                n * (2.0 * POLE_R + CORD_R),
                along,
            )
        }
        // End to end.
        None => {
            let a = u.any_orthonormal_vector() * (1.4 * POLE_R + CORD_R);
            (a, u.cross(a), u)
        }
    };
    let at = at + along * (2.0 * CORD_R * k as f32);
    [at - a - b, at + a - b, at + a + b, at - a + b]
}

/// The ties of a frame in the order they are made, `metres` of them in all.
pub fn ties(places: usize, metres: f32) -> Vec<Vec<Pole>> {
    let way = |(a, b): (Vec3, Vec3)| (b - a).normalize();
    let (up, down) = (way(rafter(0.0)), way(leg(0.0)));
    let on_ridge = |x: f32| (on_roof(x, 1.0, POLE_R), up, Vec3::X);
    let leg_top = |x: f32| {
        let (_, top) = leg(x);
        let ridge = Vec3::new(x, RIDGE.0, RIDGE.1);
        ((top - down * 0.12 + ridge) * 0.5, down, Vec3::X)
    };
    let on_rafter = |x: f32, t: f32| (on_roof(x, t, 3.0 * POLE_R), up, Vec3::X);
    let mut joints = Vec::new();
    let [lo, hi] = span(1);
    for x in [lo, hi] {
        joints.extend([leg_top(x), on_ridge(x)]);
    }
    joints.extend([-0.30, 0.0, 0.30].map(on_ridge));
    joints.extend(
        BATTENS
            .iter()
            .flat_map(|&t| [lo, hi].map(|x| on_rafter(x, t))),
    );
    for (x, side) in span(places).into_iter().zip([-1.0, 1.0]) {
        for t in [0.44, 0.77] {
            let at = on_roof(x + side * POLE_R, t, 2.0 * POLE_R) - Vec3::Y * 0.03;
            joints.push((at, Vec3::Y, up));
        }
    }
    for n in 2..=places {
        let (side, end) = added(n);
        let new = end + side * PLACE_M;
        joints.extend([leg_top(new), on_ridge(new), on_ridge(end + side * 0.30)]);
        joints.push((ridge(end + side * 0.10, new).0, Vec3::X, Vec3::X));
        joints.extend(
            BATTENS
                .iter()
                .flat_map(|&t| [end, new].map(|x| on_rafter(x, t))),
        );
    }
    let round = |c: &[Vec3; 4]| (0..4).map(|i| c[i].distance(c[(i + 1) % 4])).sum::<f32>();
    let once: f32 = joints
        .iter()
        .map(|&(p, u, v)| round(&turn(p, u, v, 0)))
        .sum();
    let times = metres / once;
    let mut out = Vec::new();
    for (j, &(p, u, v)) in joints.iter().enumerate() {
        let n = (times * (j + 1) as f32).floor() - (times * j as f32).floor();
        out.push(
            (0..n as usize)
                .flat_map(|k| {
                    let c = turn(p, u, v, k);
                    (0..4).map(move |i| (c[i], c[(i + 1) % 4], CORD_R))
                })
                .collect(),
        );
    }
    out
}

/// Where each bunch of leaves of a whole cover goes, from the ground up: over the roof, and up both
/// end walls.
pub fn leaves(places: usize) -> Vec<Mat4> {
    let mut out = Vec::new();
    let (up, away, long) = roof();
    let [lo, hi] = span(places);
    // The roof hangs over the end walls a little.
    let (from, to) = (lo + 0.07, hi - 0.07);
    let columns = ((to - from) / 0.27).ceil() as usize;
    for row in 0..7 {
        let t = 0.30 * row as f32 / long;
        for i in 0..=columns {
            let shift = 0.04 * (hash(row * 16 + i, 21) - 0.5);
            let x = from + (to - from) * i as f32 / columns as f32 + shift;
            let at = on_roof(x, t, 5.0 * POLE_R);
            out.push(Mat4::from_cols(
                Vec3::NEG_X.extend(0.0),
                up.extend(0.0),
                away.extend(0.0),
                at.extend(1.0),
            ));
        }
    }
    // As high as the roof is over a point of the floor.
    let height = |z: f32| {
        let (from, over) = if z < RIDGE.1 {
            (z + DEEP_M, RIDGE.1 + DEEP_M)
        } else {
            (DEEP_M - z, DEEP_M - RIDGE.1)
        };
        RIDGE.0 * from / over
    };
    const WIDE: f32 = 0.55;
    for (x, side) in [(lo, -1.0), (hi, 1.0)] {
        for row in 0..5 {
            let y = 0.28 * row as f32;
            for i in 0..11 {
                let z = -DEEP_M + 2.0 * DEEP_M * (i as f32 + 0.5) / 11.0;
                let tall = ((height(z) + 0.02 - y) / TUFT_M.y).min(1.0);
                if tall < 0.15 {
                    continue;
                }
                let shift = 0.02 * (hash(row * 16 + i, 22) - 0.5);
                out.push(
                    Mat4::from_translation(Vec3::new(x + side * (4.0 * POLE_R + shift), y, z))
                        * Mat4::from_rotation_y(side * PI * 0.5)
                        * Mat4::from_scale(Vec3::new(WIDE, tall, 1.0)),
                );
            }
        }
    }
    out.sort_by(|a, b| a.w_axis.y.total_cmp(&b.w_axis.y));
    out
}

/// Where somebody stands who works on the frame that takes a shelter from `from` places to `to`,
/// with `up` of it done: from its middle, the way they face, and whether their hands are above
/// their shoulders. `hand` counts those at it.
pub fn work_spot(from: usize, to: usize, up: f32, hand: usize) -> (Vec2, Vec2, bool) {
    let [lo, hi] = span(to);
    match hand % 3 {
        0 => {
            let all = lines(to);
            let old = if from > 0 { lines(from).len() } else { 0 };
            let i = (old + part_of(all.len() - old, up)).min(all.len() - 1);
            let x = (all[i].0.x + all[i].1.x) * 0.5;
            // In the open front, between the legs.
            let x = x.clamp(lo + 0.30, hi - 0.30);
            (Vec2::new(x, RIDGE.1 + 0.42), Vec2::NEG_Y, true)
        }
        1 => (Vec2::new(hi + 0.42, 0.10), Vec2::NEG_X, false),
        _ => (Vec2::new(lo - 0.42, 0.10), Vec2::X, false),
    }
}

/// Where somebody stands who lays leaves on it, and the way they face.
pub fn cover_spot(places: usize, left: bool) -> (Vec2, Vec2) {
    let [lo, hi] = span(places);
    if left {
        (Vec2::new(lo - 0.48, -0.35), Vec2::X)
    } else {
        (Vec2::new(hi + 0.48, -0.35), Vec2::NEG_X)
    }
}

/// A shelter as it is: the places it has, what is up of those being added, the poles brought for
/// them that still lie behind it, and the leaves on it.
pub fn draw_hut(
    ground: &mut Ground<'_>,
    hut: &HutSnap,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let at = Vec3::from_array(hut.world_pos);
    let basis = terrain_basis(Vec3::from_array(hut.normal), Vec3::from_array(hut.door_dir));
    let foot = Vec3::new(at.x, ground.height(at.x, at.z), at.z);
    let seat = Mat4::from_rotation_translation(Quat::from_mat3(&basis), foot);
    let id = hut.builder_id * 43;
    let bark = |i: usize| shade(LOG_BARK, 0.82 + 0.34 * hash(id + i, 75));

    let places = hut.places();
    let [old_kg, new_kg] = hut.frame_kg.map(|kg| kg as f32);
    let poles = frame(places, new_kg);
    let standing = if hut.sleeps > 0 {
        frame(hut.sleeps, old_kg)
    } else {
        Vec::new()
    };
    let old = standing.len();
    let up = part_of(poles.len() - old, hut.up);
    for (i, &(a, b, r)) in standing.iter().chain(&poles[old..old + up]).enumerate() {
        put(Thing::Pole, seat * pole(a, b, r), bark(i));
    }

    let done = if hut.sleeps > 0 {
        ties(hut.sleeps, 1.0).len()
    } else {
        0
    };
    let joints = ties(places, hut.ties_m);
    let tied = done + part_of(joints.len() - done, hut.up);
    for (i, tie) in joints[..tied].iter().enumerate() {
        let c = shade(TIE, 0.85 + 0.25 * hash(id + i, 78));
        for &(a, b, r) in tie {
            put(Thing::Pole, seat * pole(a, b, r), c);
        }
    }

    // The rest of the poles lie behind it.
    let each = new_kg / poles.len() as f32;
    let lying = (hut.wood_kg as f32 / each).round() as usize;
    let mid = plan(at);
    let [lo, hi] = span(places);
    for i in 0..lying.saturating_sub(old + up) {
        let r = poles[0].2;
        let (layer, k) = (i / 8, i % 8);
        let z = -DEEP_M - 0.14 - 2.1 * r * k as f32;
        let x = (lo + hi) * 0.5 + 0.10 * (hash(id + i, 79) - 0.5);
        let y = r * (1.0 + 1.8 * layer as f32);
        let ends = [-0.7, 0.7].map(|d| {
            let p = floor(
                mid,
                plan(Vec3::from_array(hut.door_dir)).normalize_or(Vec2::Y),
                1,
            );
            let p = p.at(x + d, z);
            Vec3::new(p.x, ground.height(p.x, p.y) + y, p.y)
        });
        put(Thing::Pole, pole(ends[0], ends[1], r), bark(i + 90));
    }

    let bunches = leaves(hut.sleeps.max(1));
    let n = part_of(bunches.len(), hut.covered);
    for (i, m) in bunches[..n].iter().enumerate() {
        let h = |k: usize| hash(hut.builder_id * 47 + i, k);
        let c = mix(LEAVES, [0.50, 0.38, 0.19], h(76));
        let c = shade(c, 0.80 + 0.36 * h(77));
        put(Thing::Tuft, seat * *m, c);
        // The same leaves from inside.
        let inside = Mat4::from_rotation_y(PI) * Mat4::from_scale(Vec3::new(1.0, 1.0, 0.5));
        put(Thing::Tuft, seat * *m * inside, shade(c, 0.85));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valley_core::config::ValleyConfig;
    use valley_core::huts::{hut_floor_dm2, hut_ties, hut_wood};

    /// Each size, with the poles and ties the engine puts in it.
    fn sizes() -> impl Iterator<Item = (usize, f32, f32, f32)> {
        let config = ValleyConfig::default();
        (1..=4).map(move |n| {
            let of = n as i32;
            (
                n,
                hut_floor_dm2(&config, of) as f32 * 0.01,
                hut_wood(&config, of).0 as f32,
                hut_ties(&config, of).0 as f32 * 0.01,
            )
        })
    }

    #[test]
    fn a_shelter_stands_on_its_real_floor_with_a_place_for_each_sleeper() {
        for (n, floor_m2, _, _) in sizes() {
            let plot = floor(Vec2::ZERO, Vec2::Y, n);
            let drawn = 4.0 * plot.half.x * plot.half.y;
            assert!((drawn / floor_m2 - 1.0).abs() < 0.04, "{n}: {drawn} m²");
            let [lo, hi] = span(n);
            let mut places: Vec<f32> = (0..n).map(place_x).collect();
            places.sort_by(f32::total_cmp);
            assert!(places.windows(2).all(|w| w[1] - w[0] > PLACE_M - 0.01));
            assert!(places[0] - PLACE_M * 0.5 >= lo && places[n - 1] + PLACE_M * 0.5 <= hi);
        }
    }

    #[test]
    fn the_poles_weigh_and_the_ties_measure_what_the_engine_says() {
        for (n, _, kg, tied_m) in sizes() {
            let poles = frame(n, kg);
            let weight: f32 = poles
                .iter()
                .map(|(a, b, r)| PI * r * r * a.distance(*b) * FIREWOOD_KG_M3)
                .sum();
            assert!((weight / kg - 1.0).abs() < 0.01, "{n}: {weight} kg");
            // As thick as something people break off or pick up: 3 to 5 cm.
            assert!((0.015..0.025).contains(&poles[0].2), "{n}: {}", poles[0].2);
            let cord: f32 = ties(n, tied_m)
                .iter()
                .flatten()
                .map(|(a, b, _)| a.distance(*b))
                .sum();
            assert!((cord / tied_m - 1.0).abs() < 0.12, "{n}: {cord} m");
        }
    }

    #[test]
    fn a_place_more_leaves_what_stood_where_it_was() {
        for n in 2..=4 {
            let (old, new) = (lines(n - 1), lines(n));
            // All but the uprights of the end walls, which go to the new end.
            let moved = old.iter().zip(&new).filter(|(a, b)| a != b).count();
            assert_eq!((new.len() - old.len(), moved), (7, 2), "{n}");
        }
    }

    #[test]
    fn a_cover_grows_from_the_ground_up_and_no_leaf_lies_far_from_the_frame() {
        let mut before = 0;
        for n in 1..=4 {
            let bunches = leaves(n);
            assert!(bunches.len() > before, "{n}");
            before = bunches.len();
            let height: Vec<f32> = bunches.iter().map(|m| m.w_axis.y).collect();
            assert!(height.is_sorted());
            assert!(height[0] < 0.1 && height[height.len() - 1] > 1.0);
            let [lo, hi] = span(n);
            for m in &bunches {
                let top = m.transform_point3(Vec3::Y * TUFT_M.y);
                assert!((lo - 0.1..hi + 0.1).contains(&top.x), "{n}: {top}");
                assert!(top.y < RIDGE.0 + 0.25 && top.z < DEEP_M, "{n}: {top}");
            }
        }
    }

    #[test]
    fn a_roof_is_met_from_behind_and_above_and_not_through_the_open_front() {
        let floor = floor(Vec2::new(5.0, 2.0), Vec2::X, 2);
        let bed = floor.at(0.0, -0.1);
        let look = |x: f32, z: f32, up: f32| {
            let at = floor.at(x, z);
            let eye = Vec3::new(at.x, up, at.y);
            let to = Vec3::new(bed.x, 0.1, bed.y);
            let far = roof_hit(eye, (to - eye).normalize(), &floor)?;
            (far < eye.distance(to)).then_some(far)
        };
        assert!(look(0.0, -4.0, 2.0).is_some(), "from behind");
        assert!(look(0.0, -0.1, 6.0).is_some(), "from above");
        assert!(look(0.0, 4.0, 2.0).is_none(), "from the fire");
    }

    #[test]
    fn sleepers_lie_under_the_roof_in_a_place_of_their_own() {
        use crate::people::{Carrying, Motion, Part, asleep_at, lie_down, place_parts, pose_for};
        let task = Some(valley_core::tasks::TaskKind::Sleep);
        let with = Carrying::default();
        let (_, out, _) = roof();
        for tall in [0.6, 0.94, 1.06] {
            for cycle in 0..4 {
                let motion = Motion {
                    cycle: cycle as f32 * 0.25,
                    ..Motion::default()
                };
                let bed = crate::camp::bed_under(Vec2::ZERO, Vec2::Y, 0);
                let lying = lie_down(Quat::IDENTITY);
                let at = Vec3::new(bed.mid.x, 0.0, bed.mid.y);
                let feet = asleep_at(at, Vec3::Y, lying, [tall; 2], 0.08);
                let root = Mat4::from_rotation_translation(lying, feet)
                    * Mat4::from_scale(Vec3::splat(tall));
                let pose = pose_for(task, motion, 1, with);
                place_parts(&pose, root, task, motion, with, 1.0, |part, m| {
                    let end = match part {
                        Part::Shin | Part::Thigh => -0.42,
                        Part::Forearm | Part::UpperArm => -0.27,
                        Part::Head => 0.18,
                        _ => return,
                    };
                    let p = m.transform_point3(Vec3::Y * end);
                    let half = PLACE_M * 0.5 + 0.04;
                    assert!(p.x.abs() < half, "{part:?} of {tall} at {p}");
                    let over = (p - Vec3::new(0.0, 0.0, -DEEP_M)).dot(out);
                    let room = if part == Part::Head { 0.07 } else { 0.03 };
                    assert!(
                        over < -room && p.z < DEEP_M,
                        "{part:?} of {tall} at {p}: {over}"
                    );
                });
            }
        }
    }

    #[test]
    fn those_who_work_on_it_stand_clear_of_its_poles_and_of_each_other() {
        for n in 1..=4 {
            let spots: Vec<Vec2> = (0..3).map(|k| work_spot(0, n, 0.5, k).0).collect();
            for (i, at) in spots.iter().enumerate() {
                assert!(spots[..i].iter().all(|o| o.distance(*at) > 0.6), "{n}");
                for (a, b) in lines(n) {
                    // Where the pole is at the height of their hips.
                    if (a.y.min(b.y)..a.y.max(b.y)).contains(&0.9) {
                        let p = a.lerp(b, (0.9 - a.y) / (b.y - a.y));
                        assert!(plan(p).distance(*at) > 0.2, "{n} {i}: {p}");
                    }
                }
            }
        }
    }
}
