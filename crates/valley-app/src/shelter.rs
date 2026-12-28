//! How the three kinds of shelter are put together.
//!
//! - A lean-to: a ridge pole on legs, open to the fire, with a roof of poles and leaves down to the
//!   ground behind it.
//! - A bark hut: the same frame with the front and the ends closed, and sheets of bark over all of it
//!   held down by more poles.
//! - A house of posts: logs set in the ground carry beams, a bark roof and walls of upright poles
//!   with leaves packed between them.
//!
//! Its people lie side by side with their feet to the fire, so a place more makes it longer by a
//! place, and what stood before stays where it is. The poles weigh what the poles in it weigh, the
//! ties are as long as the ties in it, and there is as much bark on it as people peeled for it.

use std::f32::consts::PI;

use glam::{Mat4, Quat, Vec2, Vec3};
use valley_core::huts::Tier;

use crate::camp::{Plot, plan, right_of};
use crate::geometry::terrain_basis;
use crate::goods::{
    FIREWOOD_KG_M3, LEAVES, LOG_BARK, Pole, SHEET_BARK, SHEET_M, TIE, TUFT_M, Thing, hash, mix,
    part_of, pole, shade,
};
use crate::grip::{Grip, grips, with_the_next};
use crate::ground::Ground;
use crate::ruin::{BARK, LOGS, POLES as OF_POLES, Part, TIES, aged, draw_heap, loose, slipped};
use crate::snapshot::HutSnap;

/// Room for a sleeper along the ridge. The first place has as much again to get in and turn round.
pub const PLACE_M: f32 = 0.60;
/// The same in a house, where the first has this much more.
const HOUSE_PLACE_M: f32 = 0.75;
const HOUSE_MORE_M: f32 = 0.50;
/// From the ridge pole's middle to the ends of the floor, back and front.
const DEEP_M: f32 = 1.02;
const HOUSE_DEEP_M: f32 = 1.20;
/// Height of the ridge pole, and how far in front of the middle it is.
const RIDGE: (f32, f32) = (1.36, 0.50);
/// Height of a house where the roof begins, and of its ridge over the middle.
const EAVES_M: f32 = 1.05;
const HOUSE_RIDGE_M: f32 = 2.05;
/// How far the roof of a house reaches past its walls, down the slope.
const OVERHANG_M: f32 = 0.24;
/// How deep poles and posts stand in the ground.
const SUNK_M: f32 = 0.15;
const POST_SUNK_M: f32 = 0.35;
/// Half the thickness of a pole, near enough to lay them on each other, and of a log.
const POLE_R: f32 = 0.018;
const LOG_R: f32 = 0.07;
/// From what lies in a pile to the middle of somebody beside it.
const PILE_ROOM_M: f32 = 0.25;
const CORD_R: f32 = 0.007;
/// How far up the roof the poles across it are.
const BATTENS: [f32; 3] = [0.25, 0.50, 0.75];
/// From where to where along the ridge the ways in are, and how high up the front that of a hut is.
const HUT_DOOR: [f32; 2] = [0.04, 0.56];
const HUT_DOOR_UP: f32 = 0.98;
const HOUSE_DOOR: [f32; 2] = [-0.28, 0.28];
/// From one sheet of bark to the next, less than their width so that they overlap.
const SHEETS_APART_M: f32 = 0.31;
/// How far leaves reach out of a roof, so bark lies on top of them.
const LEAVES_OUT_M: f32 = 0.13;

type Line = (Vec3, Vec3);

/// A kind of shelter and how many sleepers it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub tier: Tier,
    pub places: usize,
}

/// A flat side of a shelter: a point at its foot, the way up it, and out of it.
#[derive(Debug, Clone, Copy)]
struct Side {
    foot: Vec3,
    up: Vec3,
    out: Vec3,
    long: f32,
}

impl Side {
    fn new(foot: Vec3, top: Vec3) -> Self {
        let up = (top - foot).normalize();
        let out = Vec3::new(0.0, up.z.abs(), if top.z > foot.z { -up.y } else { up.y });
        Self {
            foot,
            up,
            out,
            long: foot.distance(top),
        }
    }

    /// `far` up it at `x`, and `off` out of it.
    fn at(&self, x: f32, far: f32, off: f32) -> Vec3 {
        Vec3::X * x + self.foot + self.up * far + self.out * off
    }
}

/// The slope behind, of a lean-to and of a hut.
fn back() -> Side {
    Side::new(
        Vec3::new(0.0, 0.0, -DEEP_M),
        Vec3::new(0.0, RIDGE.0, RIDGE.1),
    )
}

/// The slope the legs make in front.
fn front() -> Side {
    Side::new(
        Vec3::new(0.0, 0.0, DEEP_M),
        Vec3::new(0.0, RIDGE.0, RIDGE.1),
    )
}

/// The two slopes of a house, from its walls up.
fn house_roof() -> [Side; 2] {
    [-1.0, 1.0].map(|side| {
        Side::new(
            Vec3::new(0.0, EAVES_M, side * HOUSE_DEEP_M),
            Vec3::new(0.0, HOUSE_RIDGE_M, 0.0),
        )
    })
}

/// `t` of the way up the roof at `x`, and `off` out of it.
fn on_roof(x: f32, t: f32, off: f32) -> Vec3 {
    let roof = back();
    roof.at(x, t * roof.long, off)
}

fn rafter(x: f32) -> Line {
    let roof = back();
    let foot = roof.at(x, 0.0, 2.0 * POLE_R);
    (foot - roof.up * SUNK_M, foot + roof.up * (roof.long + 0.12))
}

/// A leg in front of the ridge.
fn leg(x: f32) -> Line {
    let side = front();
    let foot = side.at(x, 0.0, 2.0 * POLE_R);
    (foot - side.up * SUNK_M, foot + side.up * (side.long + 0.12))
}

fn ridge(from: f32, to: f32) -> Line {
    let at = |x: f32| Vec3::new(x, RIDGE.0, RIDGE.1);
    (at(from), at(to))
}

/// A pole across `side`, `far` up it and `off` out of it.
fn across(side: &Side, far: f32, off: f32, from: f32, to: f32) -> Line {
    (side.at(from, far, off), side.at(to, far, off))
}

fn batten(t: f32, from: f32, to: f32) -> Line {
    let roof = back();
    across(&roof, t * roof.long, 4.0 * POLE_R, from, to)
}

/// Uprights in the end walls of a lean-to or a hut.
fn end_uprights(span: [f32; 2]) -> Vec<Line> {
    let [lo, hi] = span;
    [lo - 2.0 * POLE_R, hi + 2.0 * POLE_R]
        .into_iter()
        .flat_map(|x| {
            [0.44, 0.77].map(|t| {
                let top = on_roof(x, t, 2.0 * POLE_R);
                (Vec3::new(x, -SUNK_M, top.z), top)
            })
        })
        .collect()
}

/// The poles of a lean-to, in the order they go up: those of one place first, and then those of each
/// place more.
fn lean_to_lines(places: usize) -> Vec<Line> {
    let shape = |places| Shape {
        tier: Tier::LeanTo,
        places,
    };
    let [lo, hi] = shape(1).span();
    let mut out = vec![leg(lo), rafter(lo), leg(hi), rafter(hi)];
    out.push(ridge(lo - 0.10, hi + 0.10));
    out.extend([-0.30, 0.0, 0.30].map(rafter));
    out.extend(BATTENS.map(|t| batten(t, lo - 0.05, hi + 0.05)));
    out.extend(end_uprights(shape(places).span()));
    for n in 2..=places {
        let (side, end) = shape(n).added();
        let new = end + side * PLACE_M;
        out.extend([leg(new), rafter(new)]);
        out.push(ridge(end + side * 0.10, new + side * 0.10));
        out.push(rafter(end + side * 0.30));
        out.extend(BATTENS.map(|t| batten(t, end + side * 0.05, new + side * 0.05)));
    }
    out
}

/// What a hut has besides the poles of a lean-to: the front, and the poles that hold the bark down.
fn hut_lines(places: usize) -> Vec<Line> {
    let shape = Shape {
        tier: Tier::BarkHut,
        places,
    };
    let (front, back) = (front(), back());
    let [lo, hi] = shape.span();
    let mut out: Vec<Line> = vec![leg(0.0), leg(-0.30)];
    // Beside the way in, and over it.
    let (low, high) = (0.35 * front.long, HUT_DOOR_UP + 0.10);
    let one = 4.0 * POLE_R;
    out.push(across(&front, low, one, lo - 0.05, HUT_DOOR[0]));
    out.push(across(&front, high, one, lo - 0.05, hi + 0.05));
    if hi > 0.7 {
        out.push(across(&front, low, one, HUT_DOOR[1], hi + 0.05));
    }
    let outside = LEAVES_OUT_M + 0.10;
    for t in [0.22, 0.52, 0.82] {
        out.push(across(&back, t * back.long, outside, lo - 0.18, hi + 0.18));
    }
    let bare = 5.0 * POLE_R + 0.05;
    out.push(across(&front, 0.55, bare, lo - 0.18, HUT_DOOR[0] - 0.02));
    out.push(across(&front, high + 0.12, bare, lo - 0.18, hi + 0.18));
    if hi > 0.7 {
        out.push(across(&front, 0.55, bare, HUT_DOOR[1] + 0.02, hi + 0.18));
    }
    for (x, side) in [(lo, -1.0), (hi, 1.0)] {
        for y in [0.30, 0.75] {
            let reach = |s: &Side| s.foot.z + s.up.z * y / s.up.y;
            let at = |z: f32| Vec3::new(x + side * (LEAVES_OUT_M + 0.08), y, z);
            out.push((at(reach(&back) - 0.10), at(reach(&front) + 0.10)));
        }
    }
    for n in 2..=places {
        let (side, end) = Shape { places: n, ..shape }.added();
        out.push(leg(end + side * 0.30));
    }
    out
}

/// The logs of a house: posts with a beam on each row of them.
fn house_logs(places: usize) -> Vec<Line> {
    let shape = Shape {
        tier: Tier::PostHouse,
        places,
    };
    let [lo, hi] = shape.span();
    let post =
        |x: f32, z: f32, high: f32| (Vec3::new(x, -POST_SUNK_M, z), Vec3::new(x, high - LOG_R, z));
    let ends = [lo + LOG_R, hi - LOG_R];
    let mut out = Vec::new();
    for x in ends {
        for z in [-HOUSE_DEEP_M, HOUSE_DEEP_M] {
            out.push(post(x, z, EAVES_M - LOG_R));
        }
        out.push(post(x, 0.0, HOUSE_RIDGE_M - LOG_R));
    }
    out.extend(HOUSE_DOOR.map(|x| post(x + LOG_R * x.signum(), HOUSE_DEEP_M, EAVES_M - LOG_R)));
    if places > 2 {
        // Halfway along a long ridge, between two sleepers.
        out.push(post(HOUSE_PLACE_M * 0.5, 0.0, HOUSE_RIDGE_M - LOG_R));
    }
    let beam = |z: f32, y: f32| {
        let at = |x: f32| Vec3::new(x, y - LOG_R, z);
        (at(lo), at(hi))
    };
    out.push(beam(-HOUSE_DEEP_M, EAVES_M));
    out.push(beam(HOUSE_DEEP_M, EAVES_M));
    out.push(beam(0.0, HOUSE_RIDGE_M));
    out
}

/// The poles of a house: rafters, poles across them, those that hold the bark down, and the walls.
fn house_lines(places: usize) -> Vec<Line> {
    let shape = Shape {
        tier: Tier::PostHouse,
        places,
    };
    let [lo, hi] = shape.span();
    let mut out = Vec::new();
    let roofs = house_roof();
    let steps = ((hi - lo) / 0.38).round() as usize;
    for i in 0..=steps {
        let x = lo + (hi - lo) * i as f32 / steps as f32;
        for (k, side) in roofs.iter().enumerate() {
            let x = x + POLE_R * (2.0 * k as f32 - 1.0);
            let off = POLE_R;
            out.push((
                side.at(x, -OVERHANG_M, off),
                side.at(x, side.long + 0.10, off),
            ));
        }
    }
    for (t, off) in [
        (0.10, 3.0 * POLE_R),
        (0.50, 3.0 * POLE_R),
        (0.90, 3.0 * POLE_R),
        (0.20, 0.13),
        (0.74, 0.13),
    ] {
        for side in &roofs {
            out.push(across(side, t * side.long, off, lo - 0.16, hi + 0.16));
        }
    }
    // Walls of upright poles, one a hand's breadth from the next.
    let row = |from: Vec3, to: Vec3, out: &mut Vec<Line>, top: &dyn Fn(Vec3) -> f32| {
        let n = (from.distance(to) / 0.09).round() as usize;
        for i in 0..=n {
            let p = from.lerp(to, i as f32 / n as f32);
            out.push((p - Vec3::Y * SUNK_M, p + Vec3::Y * top(p)));
        }
    };
    let z = HOUSE_DEEP_M + LOG_R;
    let v = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    let to_eaves = |_: Vec3| EAVES_M;
    let to_roof = |p: Vec3| {
        let up = (HOUSE_RIDGE_M - EAVES_M) * (1.0 - p.z.abs() / HOUSE_DEEP_M).max(0.0);
        EAVES_M + up
    };
    let gap = [HOUSE_DOOR[0] - 0.14, HOUSE_DOOR[1] + 0.14];
    row(v(lo, -z), v(hi, -z), &mut out, &to_eaves);
    row(v(lo, z), v(gap[0], z), &mut out, &to_eaves);
    row(v(gap[1], z), v(hi, z), &mut out, &to_eaves);
    for x in [lo - POLE_R, hi + POLE_R] {
        row(v(x, -z), v(x, z), &mut out, &to_roof);
    }
    // A rail along each of them.
    let rail = |a: Vec3, b: Vec3| (a + Vec3::Y * 0.55, b + Vec3::Y * 0.55);
    let past = z + 2.0 * POLE_R;
    out.push(rail(v(lo, -past), v(hi, -past)));
    out.push(rail(v(lo, past), v(gap[0], past)));
    out.push(rail(v(gap[1], past), v(hi, past)));
    for x in [lo - 3.0 * POLE_R, hi + 3.0 * POLE_R] {
        out.push(rail(v(x, -z), v(x, z)));
    }
    out
}

/// Where two poles are tied: the point, the ways they run and half their thickness.
type Joint = (Vec3, Vec3, Vec3, [f32; 2]);

/// Once round two poles that lie on each other at a joint, the `k`th time.
fn turn((at, u, v, [r, s]): Joint, k: usize) -> [Vec3; 4] {
    let v = if u.dot(v) < 0.0 { -v } else { v };
    let (a, b, along) = match u.cross(v).try_normalize().filter(|_| u.dot(v) < 0.95) {
        Some(n) => {
            let along = (u + v).normalize();
            let wide = r.max(s) / u.dot(along) + CORD_R;
            ((u - v).normalize() * wide, n * (r + s + CORD_R), along)
        }
        // End to end.
        None => {
            let a = u.any_orthonormal_vector() * (1.4 * r.max(s) + CORD_R);
            (a, u.cross(a), u)
        }
    };
    let at = at + along * (2.0 * CORD_R * k as f32);
    [at - a - b, at + a - b, at + a + b, at - a + b]
}

const POLES: [f32; 2] = [POLE_R; 2];

fn way((a, b): Line) -> Vec3 {
    (b - a).normalize()
}

fn lean_to_joints(places: usize) -> Vec<Joint> {
    let shape = |places| Shape {
        tier: Tier::LeanTo,
        places,
    };
    let (up, down) = (way(rafter(0.0)), way(leg(0.0)));
    let on_ridge = |x: f32| (on_roof(x, 1.0, POLE_R), up, Vec3::X, POLES);
    let on_rafter = |x: f32, t: f32| (on_roof(x, t, 3.0 * POLE_R), up, Vec3::X, POLES);
    let mut joints = Vec::new();
    let [lo, hi] = shape(1).span();
    for x in [lo, hi] {
        joints.extend([leg_top(x, down), on_ridge(x)]);
    }
    joints.extend([-0.30, 0.0, 0.30].map(on_ridge));
    joints.extend(
        BATTENS
            .iter()
            .flat_map(|&t| [lo, hi].map(|x| on_rafter(x, t))),
    );
    for (x, side) in shape(places).span().into_iter().zip([-1.0, 1.0]) {
        for t in [0.44, 0.77] {
            let at = on_roof(x + side * POLE_R, t, 2.0 * POLE_R) - Vec3::Y * 0.03;
            joints.push((at, Vec3::Y, up, POLES));
        }
    }
    for n in 2..=places {
        let (side, end) = shape(n).added();
        let new = end + side * PLACE_M;
        joints.extend([
            leg_top(new, down),
            on_ridge(new),
            on_ridge(end + side * 0.30),
        ]);
        joints.push((ridge(end + side * 0.10, new).0, Vec3::X, Vec3::X, POLES));
        joints.extend(
            BATTENS
                .iter()
                .flat_map(|&t| [end, new].map(|x| on_rafter(x, t))),
        );
    }
    joints
}

fn leg_top(x: f32, down: Vec3) -> Joint {
    let (_, top) = leg(x);
    let ridge = Vec3::new(x, RIDGE.0, RIDGE.1);
    ((top - down * 0.12 + ridge) * 0.5, down, Vec3::X, POLES)
}

/// The ties a hut has besides those of a lean-to: both ends of every pole it has more, and one in
/// the middle of those across it.
fn hut_joints(places: usize) -> Vec<Joint> {
    let down = way(leg(0.0));
    let mut out = Vec::new();
    for line in hut_lines(places) {
        let run = way(line);
        if run.y.abs() > 0.5 {
            out.push(leg_top(line.0.x, down));
            continue;
        }
        let other = if run.x.abs() < 0.5 {
            Vec3::Y
        } else if line.0.z < 0.4 && line.0.y < RIDGE.0 && back_of(line) {
            back().up
        } else {
            down
        };
        let long = line.0.distance(line.1);
        let inset = 0.12_f32.min(long * 0.3);
        let mut at = vec![inset, long - inset];
        if long > 1.0 {
            at.push(long * 0.5);
        }
        out.extend(
            at.into_iter()
                .map(|d| (line.0 + run * d, run, other, POLES)),
        );
    }
    out
}

/// Whether a pole across a hut is on the slope behind.
fn back_of((a, _): Line) -> bool {
    let (back, front) = (back(), front());
    let off = |s: &Side| (a - s.foot - Vec3::X * a.x).dot(s.out).abs();
    off(&back) < off(&front)
}

fn house_joints(places: usize) -> Vec<Joint> {
    let roofs = house_roof();
    let mut out = Vec::new();
    // Beams on their posts.
    let logs = house_logs(places);
    for &(_, top) in logs.iter().filter(|(a, b)| a.y < 0.0 && b.y > 0.0) {
        out.push((top, Vec3::Y, Vec3::X, [LOG_R; 2]));
    }
    let mut lines = house_lines(places);
    lines.retain(|l| way(*l).y.abs() < 0.95);
    for line in lines {
        let run = way(line);
        let long = line.0.distance(line.1);
        if run.x.abs() < 0.5 && run.y.abs() > 0.2 {
            // A rafter, on the beam and on the ridge.
            let side = roofs[usize::from(line.0.z > 0.0)];
            for far in [0.0, side.long] {
                let at = side.at(line.0.x, far, POLE_R - LOG_R);
                out.push((at, run, Vec3::X, [POLE_R, LOG_R]));
            }
            continue;
        }
        // Poles across the roof on the rafters, and rails on the walls.
        let other = if line.0.y > EAVES_M {
            roofs[usize::from(line.0.z > 0.0)].up
        } else {
            Vec3::Y
        };
        let n = (long / 0.40).ceil() as usize;
        out.extend((0..=n).map(|i| {
            let d = 0.05 + (long - 0.10) * i as f32 / n as f32;
            (line.0 + run * d, run, other, POLES)
        }));
    }
    out
}

/// Sheets side by side over `from..to`, no further apart than they should be.
fn columns(from: f32, to: f32) -> Vec<f32> {
    let half = SHEET_M.x * 0.5;
    let (a, b) = (from + half, to - half);
    if b <= a {
        return vec![(from + to) * 0.5];
    }
    let n = ((b - a) / SHEETS_APART_M).round().max(1.0) as usize;
    (0..=n).map(|i| a + (b - a) * i as f32 / n as f32).collect()
}

/// A sheet with the middle of its foot at `foot`, `tall` high along `up`. The foot stands out a
/// little, over the sheet below it.
fn sheet(foot: Vec3, up: Vec3, out: Vec3, tall: f32, i: usize) -> Mat4 {
    let lift = 0.010 + 0.007 * (i % 2) as f32;
    let foot = foot + out * (lift + 0.022);
    let up = (up * tall - out * 0.022).normalize() * tall;
    let across = up.cross(out).normalize();
    // As wide as it is: the first column is its width.
    Mat4::from_cols(
        (across * SHEET_M.x).extend(0.0),
        up.extend(0.0),
        up.cross(across).normalize().extend(0.0) * -1.0,
        foot.extend(1.0),
    )
}

/// Sheets in rows up a slope, each row over the one below it.
fn sheets_up(side: &Side, off: f32, xs: &[f32], rows: &[(f32, f32)], out: &mut Vec<Mat4>) {
    for (r, &(far, tall)) in rows.iter().enumerate() {
        for (i, &x) in xs.iter().enumerate() {
            let foot = side.at(x, far, off + 0.012 * r as f32);
            out.push(sheet(foot, side.up, side.out, tall, i + r));
        }
    }
}

fn hut_sheets(places: usize) -> Vec<Mat4> {
    let shape = Shape {
        tier: Tier::BarkHut,
        places,
    };
    let [lo, hi] = shape.span();
    let (back, front) = (back(), front());
    let xs = columns(lo - 0.15, hi + 0.15);
    let mut out = Vec::new();
    // Ends first, so that the slopes reach over them.
    let height = |z: f32| {
        let of = |s: &Side| (z - s.foot.z) / s.up.z * s.up.y;
        of(&back).min(of(&front)).max(0.0)
    };
    for (x, side) in [(lo, -1.0), (hi, 1.0)] {
        let away = Vec3::X * side;
        for row in 0..2 {
            let y = 0.62 * row as f32;
            for (i, z) in columns(-DEEP_M - 0.02, DEEP_M + 0.02)
                .into_iter()
                .enumerate()
            {
                let tall = (height(z) + 0.06 - y).min(SHEET_M.y);
                if tall < 0.25 {
                    continue;
                }
                let foot = Vec3::new(x + side * (LEAVES_OUT_M + 0.012 * row as f32), y, z);
                out.push(sheet(foot, Vec3::Y, away, tall, i + row));
            }
        }
    }
    let top = back.long - SHEET_M.y + 0.10;
    let rows = [(0.0, SHEET_M.y), (top * 0.5, SHEET_M.y), (top, SHEET_M.y)];
    sheets_up(&back, LEAVES_OUT_M, &xs, &rows, &mut out);
    let bare = 5.0 * POLE_R;
    let beside: Vec<f32> = columns(lo - 0.15, HUT_DOOR[0])
        .into_iter()
        .chain(
            (hi > 0.7)
                .then(|| columns(HUT_DOOR[1], hi + 0.15))
                .into_iter()
                .flatten(),
        )
        .collect();
    sheets_up(&front, bare, &beside, &[(0.0, SHEET_M.y)], &mut out);
    let over = [(HUT_DOOR_UP, front.long - HUT_DOOR_UP + 0.06)];
    sheets_up(&front, bare + 0.012, &xs, &over, &mut out);
    out
}

fn house_sheets(places: usize) -> Vec<Mat4> {
    let shape = Shape {
        tier: Tier::PostHouse,
        places,
    };
    let [lo, hi] = shape.span();
    let mut out = Vec::new();
    // The gables, over the upper ends of the end walls.
    for (x, side) in [(lo, -1.0), (hi, 1.0)] {
        for (i, z) in columns(-HOUSE_DEEP_M, HOUSE_DEEP_M).into_iter().enumerate() {
            let high = EAVES_M + (HOUSE_RIDGE_M - EAVES_M) * (1.0 - z.abs() / HOUSE_DEEP_M);
            let foot = Vec3::new(x + side * 5.0 * POLE_R, EAVES_M - 0.25, z);
            let tall = (high + 0.02 - foot.y).min(SHEET_M.y);
            out.push(sheet(foot, Vec3::Y, Vec3::X * side, tall, i));
        }
    }
    let xs = columns(lo - 0.18, hi + 0.18);
    for (k, side) in house_roof().iter().enumerate() {
        // One side reaches over the ridge.
        let top = side.long - SHEET_M.y + if k == 0 { 0.12 } else { 0.0 };
        let rows = [(-OVERHANG_M - 0.04, SHEET_M.y), (top, SHEET_M.y)];
        sheets_up(side, 4.0 * POLE_R, &xs, &rows, &mut out);
    }
    out
}

impl Shape {
    pub fn new(tier: Tier, places: usize) -> Self {
        Self {
            tier,
            places: places.max(1),
        }
    }

    /// Heads lie as far from the low end of the roof as feet can go towards the fire, or towards the
    /// front that a hut has.
    pub fn bed_z(self) -> f32 {
        match self.tier {
            Tier::LeanTo => 0.17,
            Tier::BarkHut => 0.12,
            Tier::PostHouse => 0.0,
        }
    }

    pub fn house(self) -> bool {
        self.tier == Tier::PostHouse
    }

    /// Room for one more along the ridge, and what the first has on top of it.
    fn place(self) -> (f32, f32) {
        if self.house() {
            (HOUSE_PLACE_M, HOUSE_MORE_M)
        } else {
            (PLACE_M, PLACE_M)
        }
    }

    /// From where to where along its ridge it reaches. Places are added to the right and the left in
    /// turn.
    pub fn span(self) -> [f32; 2] {
        let (place, more) = self.place();
        let side = |n: usize| (place + more) * 0.5 + place * n as f32;
        [-side((self.places - 1) / 2), side(self.places / 2)]
    }

    /// The middle of place `seat`, along the ridge.
    pub fn place_x(self, seat: usize) -> f32 {
        let out = seat.div_ceil(2) as f32 * self.place().0;
        if seat % 2 == 1 { out } else { -out }
    }

    /// From its middle to the ends of its floor, back and front.
    pub fn deep(self) -> f32 {
        if self.house() { HOUSE_DEEP_M } else { DEEP_M }
    }

    pub fn high(self) -> f32 {
        if self.house() { 2.2 } else { 1.4 }
    }

    /// Which end the last place is added to, and where that end was before.
    fn added(self) -> (f32, f32) {
        let before = Self {
            places: self.places - 1,
            ..self
        };
        let [lo, hi] = before.span();
        if self.places.is_multiple_of(2) {
            (1.0, hi)
        } else {
            (-1.0, lo)
        }
    }

    /// The ground it stands on.
    pub fn floor(self, mid: Vec2, way: Vec2) -> Plot {
        let [lo, hi] = self.span();
        let whole = Plot {
            mid,
            way,
            half: Vec2::new((hi - lo) * 0.5, self.deep()),
        };
        Plot {
            mid: whole.at((lo + hi) * 0.5, 0.0),
            ..whole
        }
    }

    fn lines(self) -> Vec<Line> {
        match self.tier {
            Tier::LeanTo => lean_to_lines(self.places),
            Tier::BarkHut => {
                let mut out = lean_to_lines(self.places);
                out.extend(hut_lines(self.places));
                out
            }
            Tier::PostHouse => house_lines(self.places),
        }
    }

    /// The poles of the whole of it that weigh `kg` together.
    pub fn frame(self, kg: f32) -> Vec<Pole> {
        let lines = self.lines();
        let long: f32 = lines.iter().map(|(a, b)| a.distance(*b)).sum();
        let r = (kg.max(0.1) / (FIREWOOD_KG_M3 * PI * long)).sqrt();
        lines.into_iter().map(|(a, b)| (a, b, r)).collect()
    }

    /// Its posts and beams.
    pub fn logs(self) -> Vec<Pole> {
        if !self.house() {
            return Vec::new();
        }
        let of = |(a, b)| (a, b, LOG_R);
        house_logs(self.places).into_iter().map(of).collect()
    }

    /// Its ties in the order they are made, `metres` of them in all.
    pub fn ties(self, metres: f32) -> Vec<Vec<Pole>> {
        let joints = match self.tier {
            Tier::LeanTo => lean_to_joints(self.places),
            Tier::BarkHut => {
                let mut out = lean_to_joints(self.places);
                out.extend(hut_joints(self.places));
                out
            }
            Tier::PostHouse => house_joints(self.places),
        };
        let round = |c: &[Vec3; 4]| (0..4).map(|i| c[i].distance(c[(i + 1) % 4])).sum::<f32>();
        let once: f32 = joints.iter().map(|&j| round(&turn(j, 0))).sum();
        let times = metres / once;
        let mut out = Vec::new();
        for (j, &joint) in joints.iter().enumerate() {
            let n = (times * (j + 1) as f32).floor() - (times * j as f32).floor();
            out.push(
                (0..n as usize)
                    .flat_map(|k| {
                        let c = turn(joint, k);
                        (0..4).map(move |i| (c[i], c[(i + 1) % 4], CORD_R))
                    })
                    .collect(),
            );
        }
        out
    }

    /// Where each sheet of its bark goes, in the order they are laid.
    pub fn sheets(self) -> Vec<Mat4> {
        match self.tier {
            Tier::LeanTo => Vec::new(),
            Tier::BarkHut => hut_sheets(self.places),
            Tier::PostHouse => house_sheets(self.places),
        }
    }

    /// Where each bunch of its leaves goes, from the ground up.
    pub fn leaves(self) -> Vec<Mat4> {
        let mut out = if self.house() {
            self.packed_leaves()
        } else {
            self.laid_leaves()
        };
        out.sort_by(|a, b| a.w_axis.y.total_cmp(&b.w_axis.y));
        out
    }

    /// Between the poles of the walls of a house.
    fn packed_leaves(self) -> Vec<Mat4> {
        let [lo, hi] = self.span();
        let z = HOUSE_DEEP_M + LOG_R - 0.05;
        let door = [HOUSE_DOOR[0] - 0.14, HOUSE_DOOR[1] + 0.14];
        let v = Vec2::new;
        let walls = [
            (v(lo, -z), v(hi, -z), PI),
            (v(lo, z), v(door[0], z), 0.0),
            (v(door[1], z), v(hi, z), 0.0),
            (v(lo + 0.03, -z), v(lo + 0.03, z), -PI * 0.5),
            (v(hi - 0.03, -z), v(hi - 0.03, z), PI * 0.5),
        ];
        let mut out = Vec::new();
        for (k, (from, to, turn)) in walls.into_iter().enumerate() {
            let n = (from.distance(to) / 0.26).ceil().max(1.0) as usize;
            for row in 0..4 {
                let y = 0.25 * row as f32;
                for i in 0..n {
                    let at = from.lerp(to, (i as f32 + 0.5) / n as f32);
                    let wide = from.distance(to) / n as f32 / TUFT_M.x * 1.05;
                    let tall = ((EAVES_M - y) / TUFT_M.y).min(1.0);
                    let sway = 0.02 * (hash(k * 64 + row * 16 + i, 23) - 0.5);
                    out.push(
                        Mat4::from_translation(Vec3::new(at.x, y, at.y))
                            * Mat4::from_rotation_y(turn + sway)
                            * Mat4::from_scale(Vec3::new(wide.min(1.0), tall, 0.45)),
                    );
                }
            }
        }
        out
    }

    /// Over the slope behind, and up both end walls.
    fn laid_leaves(self) -> Vec<Mat4> {
        let mut out = Vec::new();
        let roof = back();
        let [lo, hi] = self.span();
        // The roof hangs over the end walls a little.
        let (from, to) = (lo + 0.07, hi - 0.07);
        let columns = ((to - from) / 0.27).ceil() as usize;
        for row in 0..7 {
            let t = 0.30 * row as f32 / roof.long;
            for i in 0..=columns {
                let shift = 0.04 * (hash(row * 16 + i, 21) - 0.5);
                let x = from + (to - from) * i as f32 / columns as f32 + shift;
                let at = on_roof(x, t, 5.0 * POLE_R);
                out.push(Mat4::from_cols(
                    Vec3::NEG_X.extend(0.0),
                    roof.up.extend(0.0),
                    roof.out.extend(0.0),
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
        out
    }

    /// Where somebody works on the frame that takes a shelter from `from` to this, with `up` of it
    /// done, from its middle: at what went up last, or for more hands at what did before. `hand`
    /// counts those at it.
    pub fn work_spot(self, from: Option<Self>, up: f32, hand: usize) -> Grip {
        let hand = hand % 3;
        let all: Vec<Line> = (self.logs().into_iter().map(|(a, b, _)| (a, b)))
            .chain(self.lines())
            .collect();
        let (logs, poles) = self.stands(from, up);
        let new = self.new_lines(from);
        let old = from.map(Self::lines).unwrap_or_default();
        let there: Vec<Line> = (old.into_iter())
            .chain(self.new_logs(from)[..logs].iter().map(|&(a, b, _)| (a, b)))
            .chain(new[..poles].iter().copied())
            .collect();
        let mut found = grips(&there, &all, hand + 1, |at| !self.in_a_pile(at, from));
        if found.len() > hand {
            return found.swap_remove(hand);
        }
        // Little of it stands yet: they hold what there is from beyond its ends.
        let [lo, hi] = self.span();
        let out = 0.62 + 0.70 * (hand / 2) as f32;
        let (x, face) = if hand % 2 == 1 {
            (hi + out, Vec2::NEG_X)
        } else {
            (lo - out, Vec2::X)
        };
        let stand = Vec2::new(x, 0.75);
        let to = stand + face * 0.42;
        Grip {
            stand,
            face,
            at: Vec3::new(to.x, 0.95, to.y),
            along: Vec3::Z,
        }
    }

    /// Whether somebody at `at` would stand in what was brought for it: poles and logs behind it, and
    /// bark at its right end.
    fn in_a_pile(self, at: Vec2, from: Option<Self>) -> bool {
        let [lo, hi] = self.span();
        let (half, far) = if self.house() {
            (1.2, 1.35)
        } else {
            (0.75, 0.65)
        };
        let behind = (at.x - (lo + hi) * 0.5).abs() < half + PILE_ROOM_M
            && (-self.deep() - far - PILE_ROOM_M..-self.deep() + 0.05).contains(&at.y);
        let bark = self.barked(from)
            && (hi..hi + 0.85 + PILE_ROOM_M).contains(&at.x)
            && (-1.90 - PILE_ROOM_M..0.22 + PILE_ROOM_M).contains(&at.y);
        behind || bark
    }

    /// How many of the new logs and of the new poles of a frame stand with `up` of the work done,
    /// the one being put up among them. Logs come first and bark last.
    fn stands(self, from: Option<Self>, up: f32) -> (usize, usize) {
        let up = if self.barked(from) {
            (up / FRAME_SHARE).min(1.0)
        } else {
            up
        };
        let new = self.new_lines(from);
        let (logs, up) = if self.house() && from.is_none_or(|s| !s.house()) {
            let logs = with_the_next(self.new_logs(from).len(), up * 3.0);
            (logs, ((up * 3.0 - 1.0) / 2.0).max(0.0))
        } else {
            (with_the_next(self.new_logs(from).len(), up * 3.0), up)
        };
        let mut poles = with_the_next(new.len(), up);
        // A leg has nothing to lean on but the pole that crosses it.
        if let Some(&[a, b]) = poles
            .checked_sub(1)
            .and_then(|i| new.get(i..i + 2)?.as_array())
            && a.0.x == b.0.x
            && a == leg(a.0.x)
            && b == rafter(b.0.x)
        {
            poles += 1;
        }
        (logs, poles)
    }

    fn new_logs(self, from: Option<Self>) -> Vec<Pole> {
        let old = from.map(Self::logs).unwrap_or_default();
        let mut logs = self.logs();
        logs.retain(|l| !old.contains(l));
        logs
    }

    /// Whether a roof of bark goes on it, which comes last.
    fn barked(self, from: Option<Self>) -> bool {
        from.map_or(0, |s| s.sheets().len()) < self.sheets().len()
    }

    /// Where somebody stands who lays leaves on it, and the way they face.
    pub fn cover_spot(self, left: bool) -> (Vec2, Vec2) {
        let [lo, hi] = self.span();
        if left {
            (Vec2::new(lo - 0.48, -0.35), Vec2::X)
        } else {
            (Vec2::new(hi + 0.48, -0.35), Vec2::NEG_X)
        }
    }

    /// The poles of it that were not in `from`.
    fn new_lines(self, from: Option<Self>) -> Vec<Line> {
        let old = from.map(Self::lines).unwrap_or_default();
        let mut lines = self.lines();
        lines.retain(|l| !old.contains(l));
        lines
    }
}

/// How far along `way` from `eye`, with the ground at 0, the roof of a lean-to over `floor` is met.
pub fn roof_hit(eye: Vec3, way: Vec3, floor: &Plot) -> Option<f32> {
    let own = |v: Vec2| Vec2::new(v.dot(right_of(floor.way)), v.dot(floor.way));
    let (from, go) = (own(plan(eye) - floor.mid), own(plan(way)));
    let roof = back();
    let (from, go) = (
        Vec3::new(from.x, eye.y, from.y),
        Vec3::new(go.x, way.y, go.y),
    );
    let far = (roof.foot - from).dot(roof.out) / go.dot(roof.out);
    let at = from + go * far;
    let up = (at - roof.foot).length_squared() - at.x * at.x;
    let on = far > 0.0 && at.x.abs() <= floor.half.x && at.y >= 0.0 && up <= roof.long * roof.long;
    on.then_some(far)
}

/// `share` of `all`, which may be none.
fn some_of(all: usize, share: f32) -> usize {
    part_of(all, share).min(all)
}

/// How much of the work on a better shelter comes before its bark goes on.
const FRAME_SHARE: f32 = 0.6;

/// A shelter as it is: what stands, what is up of what is being added, and what was brought for it
/// that still lies beside it.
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
    let wood = |i: usize| shade(LOG_BARK, 0.82 + 0.34 * hash(id + i, 75));
    let rind = |i: usize| {
        let c = mix(SHEET_BARK, LOG_BARK, 0.7 * hash(id + i, 83));
        shade(c, 0.72 + 0.46 * hash(id + i, 84))
    };

    if let Some(ruin) = hut.ruin {
        let kg = hut.frame_kg[0] as f32;
        draw_heap(seat, hut.will(), kg, &hut.wear, ruin.days, id, &mut put);
        return;
    }
    let wear = hut.wear;
    let seat = seat * wear.lean(id);

    let (now, will) = (hut.now(), hut.will());
    let [old_kg, new_kg] = hut.frame_kg.map(|kg| kg as f32);
    let up = hut.up;
    let barked = will.barked(now);
    let (frame_up, bark_up) = if barked {
        (
            (up / FRAME_SHARE).min(1.0),
            ((up - FRAME_SHARE) / (1.0 - FRAME_SHARE)).max(0.0),
        )
    } else {
        (up, 0.0)
    };

    // Posts and beams first.
    let old_logs = now.map(Shape::logs).unwrap_or_default();
    let new_logs = will.new_logs(now);
    let (posts_up, poles_up) = will.stands(now, up);
    for (i, &(a, b, r)) in old_logs.iter().chain(&new_logs[..posts_up]).enumerate() {
        let part = wear.part(LOGS, id, i);
        if i >= old_logs.len() || part != Part::Gone {
            put(Thing::Pole, seat * pole(a, b, r), aged(wood(i + 40), part));
        }
    }

    let standing = now.map(|s| s.frame(old_kg)).unwrap_or_default();
    let new = will.new_lines(now);
    let r = will.frame(new_kg)[0].2;
    // Poles of a hut that go into the house built over it stay in the hut until that is done.
    let each = (new_kg - old_kg).max(0.0) / new.len().max(1) as f32;
    let raised = will.house() && now.is_some_and(|s| !s.house());
    let kept = if raised { 1.0 - old_kg / new_kg } else { 1.0 };
    let share = if will.house() && now.is_none_or(|s| !s.house()) {
        ((frame_up * 3.0 - 1.0) / 2.0).max(0.0) * kept
    } else {
        frame_up
    };
    let poles_up = (poles_up as f32 * kept).floor() as usize;
    for (i, &(a, b, r)) in standing.iter().enumerate() {
        let part = wear.part(OF_POLES, id, i);
        let (a, b) = match part {
            Part::Gone => continue,
            Part::Bad => slipped(a, b, id + i),
            Part::Old | Part::New => (a, b),
        };
        put(Thing::Pole, seat * pole(a, b, r), aged(wood(i), part));
    }
    for (i, &(a, b)) in new[..poles_up].iter().enumerate() {
        put(Thing::Pole, seat * pole(a, b, r), wood(standing.len() + i));
    }

    let [old_m, new_m] = hut.frame_ties_m;
    let tied = now.map(|s| s.ties(old_m)).unwrap_or_default();
    let joints = will.ties(new_m);
    // A house is tied anew; anything else keeps the ties it has.
    let kept = if will.house() && now.is_some_and(|s| !s.house()) {
        0
    } else {
        tied.len().min(joints.len())
    };
    let more = some_of(joints.len() - kept, share.max(up.floor()));
    for (i, tie) in tied.iter().chain(&joints[kept..kept + more]).enumerate() {
        let part = wear.part(TIES, id, i);
        let c = aged(shade(TIE, 0.85 + 0.25 * hash(id + i, 78)), part);
        if i < tied.len() && part == Part::Gone {
            continue;
        }
        if i < tied.len() && part == Part::Bad {
            // It came undone, and an end of it hangs down.
            if let Some(&(a, _, r)) = tie.first() {
                put(Thing::Pole, seat * pole(a, a - Vec3::Y * 0.14, r), c);
            }
            continue;
        }
        for &(a, b, r) in tie {
            put(Thing::Pole, seat * pole(a, b, r), c);
        }
    }

    // Bark on it, and that laid on it by now.
    let on_now = now.map(Shape::sheets).unwrap_or_default();
    let on_new = if barked { will.sheets() } else { Vec::new() };
    let laid = some_of(on_new.len().saturating_sub(on_now.len()), bark_up);
    for (i, m) in on_now.iter().chain(&on_new[..laid]).enumerate() {
        let part = wear.part(BARK, id, i);
        let m = match part {
            Part::Gone if i < on_now.len() => continue,
            Part::Bad if i < on_now.len() => loose(*m, id + i),
            _ => *m,
        };
        put(Thing::Sheet, seat * m, aged(rind(i), part));
    }

    // The rest of what was brought lies behind it.
    let mid = plan(at);
    let door = plan(Vec3::from_array(hut.door_dir)).normalize_or(Vec2::Y);
    let plot = Plot {
        mid,
        way: door,
        half: Vec2::ONE,
    };
    let [lo, hi] = will.span();
    let middle = (lo + hi) * 0.5;
    let behind = will.deep();
    let mut lie = |x: [f32; 2], z: f32, y: f32, r: f32, c: [f32; 3]| {
        let ends = x.map(|x| {
            let p = plot.at(x, z);
            Vec3::new(p.x, ground.height(p.x, p.y) + y, p.y)
        });
        put(Thing::Pole, pole(ends[0], ends[1], r), c);
    };
    // What was brought to mend it lies there too until it is in its place.
    let [out_kg, _, out_bark, out_logs] = if wear.mending.is_some() {
        wear.gone
    } else {
        [0.0; 4]
    };
    let left_kg = hut.wood_kg as f32 - old_kg * (1.0 - out_kg) - each * poles_up as f32;
    let lying = if each > 0.0 || wear.mending.is_some() {
        (left_kg / (PI * r * r * 1.4 * FIREWOOD_KG_M3))
            .round()
            .max(0.0) as usize
    } else {
        0
    };
    for i in 0..lying {
        let (layer, k) = (i / 8, i % 8);
        let z = -behind - 0.14 - 2.1 * r * k as f32;
        let x = middle + 0.10 * (hash(id + i, 79) - 0.5);
        let y = r * (1.0 + 1.8 * layer as f32);
        lie([x - 0.7, x + 0.7], z, y, r, wood(i + 90));
    }
    let used = posts_up as f32 / new_logs.len().max(1) as f32;
    let in_place = |all: usize, out: f32| (all as f32 * (1.0 - out)).round() as usize;
    let brought = hut.logs.saturating_sub(in_place(old_logs.len(), out_logs));
    for i in 0..(brought as f32 * (1.0 - used)).round() as usize {
        let z = -behind - 0.60 - 2.05 * LOG_R * (i % 5) as f32;
        let y = LOG_R * (1.0 + 1.8 * (i / 5) as f32);
        lie([middle - 1.2, middle + 1.2], z, y, LOG_R, wood(i + 140));
    }
    let sheets = (hut.bark_m2 / (SHEET_M.x * SHEET_M.y)).round() as usize;
    for i in 0..sheets.saturating_sub(in_place(on_now.len(), out_bark) + laid) {
        let (pile, k) = (i % 2, i / 2);
        let p = plot.at(hi + 0.55, -0.30 - 1.05 * pile as f32);
        let y = ground.height(p.x, p.y) + 0.02 + 0.016 * k as f32;
        let turn = Mat4::from_rotation_y(door.x.atan2(door.y) + 0.12 * (hash(id + i, 85) - 0.5));
        let flat = Mat4::from_rotation_x(-PI * 0.5)
            * Mat4::from_scale(Vec3::new(SHEET_M.x, SHEET_M.y, 0.5));
        let at = Mat4::from_translation(Vec3::new(p.x, y, p.y));
        put(Thing::Sheet, at * turn * flat, rind(i));
    }

    let bunches = now.unwrap_or(will).leaves();
    let n = part_of(bunches.len(), hut.covered);
    // Bark presses them flat.
    let flat = if now.is_some_and(|s| s.tier == Tier::BarkHut) || bark_up > 0.0 {
        Mat4::from_scale(Vec3::new(1.0, 1.0, 0.55))
    } else {
        Mat4::IDENTITY
    };
    for (i, m) in bunches[..n].iter().enumerate() {
        let m = *m * flat;
        let h = |k: usize| hash(hut.builder_id * 47 + i, k);
        let c = mix(LEAVES, [0.50, 0.38, 0.19], h(76));
        let c = shade(c, 0.80 + 0.36 * h(77));
        let (what, c) = if h(78) < hut.bracken {
            (
                Thing::Thatch,
                shade([0.56, 0.39, 0.18], 0.80 + 0.36 * h(77)),
            )
        } else {
            (Thing::Tuft, c)
        };
        put(what, seat * m, c);
        // The same leaves from inside.
        let inside = Mat4::from_rotation_y(PI) * Mat4::from_scale(Vec3::new(1.0, 1.0, 0.5));
        put(what, seat * m * inside, shade(c, 0.85));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valley_core::config::ValleyConfig;
    use valley_core::huts::{Parts, parts};

    const TIERS: [Tier; 3] = [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse];

    /// Each kind in each size, with what the engine makes it of.
    fn sizes() -> impl Iterator<Item = (Shape, Parts)> {
        let config = ValleyConfig::default();
        TIERS.into_iter().flat_map(move |tier| {
            let config = config.clone();
            (1..=4).map(move |n| (Shape::new(tier, n), parts(&config, tier, n as i32)))
        })
    }

    fn lean_to(places: usize) -> Shape {
        Shape::new(Tier::LeanTo, places)
    }

    #[test]
    fn a_shelter_stands_on_its_real_floor_with_a_place_for_each_sleeper() {
        for (shape, parts) in sizes() {
            let plot = shape.floor(Vec2::ZERO, Vec2::Y);
            let drawn = 4.0 * plot.half.x * plot.half.y;
            let floor_m2 = parts.floor_dm2 as f32 * 0.01;
            assert!(
                (drawn / floor_m2 - 1.0).abs() < 0.04,
                "{shape:?}: {drawn} m²"
            );
            let [lo, hi] = shape.span();
            let n = shape.places;
            let mut places: Vec<f32> = (0..n).map(|k| shape.place_x(k)).collect();
            places.sort_by(f32::total_cmp);
            assert!(places.windows(2).all(|w| w[1] - w[0] > PLACE_M - 0.01));
            assert!(places[0] - PLACE_M * 0.5 >= lo && places[n - 1] + PLACE_M * 0.5 <= hi);
        }
    }

    #[test]
    fn the_poles_weigh_and_the_ties_measure_what_the_engine_says() {
        for (shape, parts) in sizes() {
            let (kg, tied_m) = (parts.wood.0 as f32, parts.ties.0 as f32 * 0.01);
            let poles = shape.frame(kg);
            let weight: f32 = poles
                .iter()
                .map(|(a, b, r)| PI * r * r * a.distance(*b) * FIREWOOD_KG_M3)
                .sum();
            assert!((weight / kg - 1.0).abs() < 0.01, "{shape:?}: {weight} kg");
            // As thick as something people break off or pick up: 3 to 5 cm.
            let r = poles[0].2;
            assert!((0.015..0.025).contains(&r), "{shape:?}: {r}");
            let cord: f32 = shape
                .ties(tied_m)
                .iter()
                .flatten()
                .map(|(a, b, _)| a.distance(*b))
                .sum();
            assert!((cord / tied_m - 1.0).abs() < 0.12, "{shape:?}: {cord} m");
        }
    }

    #[test]
    fn there_is_as_much_bark_on_it_as_was_peeled_for_it() {
        use crate::wound::STRIP_WIDE_M;
        for (shape, parts) in sizes() {
            let peeled = parts.bark.0 as f32 * 0.01 * STRIP_WIDE_M;
            let drawn: f32 = (shape.sheets().iter())
                .map(|m| m.x_axis.length() * m.y_axis.length())
                .sum();
            assert!(
                (drawn - peeled).abs() <= 0.12 * peeled,
                "{shape:?}: {drawn} of {peeled} m²"
            );
        }
    }

    #[test]
    fn a_house_is_made_of_the_logs_that_were_cut_for_it() {
        // As long as the one people carry.
        const LOG_M: f32 = 2.4;
        for (shape, parts) in sizes() {
            let long: f32 = shape.logs().iter().map(|(a, b, _)| a.distance(*b)).sum();
            let cut = parts.logs as f32 * LOG_M;
            assert!(
                (0.80 * cut..=cut).contains(&long) || cut == 0.0 && long == 0.0,
                "{shape:?}: {long} of {cut} m"
            );
        }
    }

    #[test]
    fn a_house_goes_up_over_the_hut_its_people_sleep_in() {
        for n in 1..=4 {
            let (hut, house) = (Shape::new(Tier::BarkHut, n), Shape::new(Tier::PostHouse, n));
            let ([a, b], [lo, hi]) = (hut.span(), house.span());
            assert!(lo <= a && hi >= b && house.deep() > hut.deep(), "{n}");
            for side in house_roof() {
                let ridge = Vec3::new(0.0, RIDGE.0 + 0.12, RIDGE.1);
                assert!((ridge - side.foot).dot(side.out) < 0.0, "{n}");
            }
        }
    }

    #[test]
    fn sheets_of_bark_lie_out_from_what_they_cover_and_leave_the_way_in_open() {
        for (shape, _) in sizes() {
            for m in shape.sheets() {
                let mid = m.transform_point3(Vec3::Y * 0.5);
                let out = m.transform_vector3(Vec3::Z);
                assert!((out.length() - 1.0).abs() < 0.01, "{shape:?}");
                let inside = Vec3::new(mid.x.clamp(-0.3, 0.3), 0.5, 0.0);
                assert!((mid - inside).dot(out) > 0.0, "{shape:?}: {mid} faces in");
            }
        }
        let front = front();
        let door = Vec3::new(0.30, 0.0, 0.0) + front.foot + front.up * 0.5;
        for n in 1..=4 {
            for m in Shape::new(Tier::BarkHut, n).sheets() {
                let p = m.inverse().transform_point3(door);
                let on = p.x.abs() < 0.5 && (0.0..1.0).contains(&p.y) && p.z.abs() < 0.2;
                assert!(!on, "{n}: bark over the way in");
            }
        }
    }

    #[test]
    fn a_place_more_leaves_what_stood_where_it_was() {
        for n in 2..=4 {
            let new = lean_to(n).new_lines(Some(lean_to(n - 1)));
            // Seven more, and the uprights of the end wall that goes to the new end.
            assert_eq!(new.len(), 7 + 2, "{n}");
        }
    }

    #[test]
    fn a_cover_grows_from_the_ground_up_and_no_leaf_lies_far_from_the_frame() {
        let mut before = 0;
        for n in 1..=4 {
            let bunches = lean_to(n).leaves();
            assert!(bunches.len() > before, "{n}");
            before = bunches.len();
            let height: Vec<f32> = bunches.iter().map(|m| m.w_axis.y).collect();
            assert!(height.is_sorted());
            assert!(height[0] < 0.1 && height[height.len() - 1] > 1.0);
            let [lo, hi] = lean_to(n).span();
            for m in &bunches {
                let top = m.transform_point3(Vec3::Y * TUFT_M.y);
                assert!((lo - 0.1..hi + 0.1).contains(&top.x), "{n}: {top}");
                assert!(top.y < RIDGE.0 + 0.25 && top.z < DEEP_M, "{n}: {top}");
            }
        }
    }

    #[test]
    fn a_roof_is_met_from_behind_and_above_and_not_through_the_open_front() {
        let floor = lean_to(2).floor(Vec2::new(5.0, 2.0), Vec2::X);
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
        for tier in TIERS {
            let shape = Shape::new(tier, 1);
            let sides = match tier {
                Tier::LeanTo => vec![back()],
                Tier::BarkHut => vec![back(), front()],
                Tier::PostHouse => house_roof().to_vec(),
            };
            for (tall, cycle) in [0.6, 0.94, 1.06]
                .into_iter()
                .flat_map(|t| (0..4).map(move |c| (t, c)))
            {
                let motion = Motion {
                    cycle: cycle as f32 * 0.25,
                    ..Motion::default()
                };
                let bed = crate::camp::bed_under(Vec2::ZERO, Vec2::Y, shape, 0);
                let lying = lie_down(Quat::IDENTITY);
                let at = Vec3::new(bed.mid.x, 0.0, bed.mid.y);
                let feet = asleep_at(at, Vec3::Y, lying, [tall; 2], 0.08);
                let root = Mat4::from_rotation_translation(lying, feet)
                    * Mat4::from_scale(Vec3::splat(tall));
                let pose = pose_for(task, motion, 1, &with);
                place_parts(&pose, root, task, motion, &with, 1.0, |part, m| {
                    let end = match part {
                        Part::Shin | Part::Thigh => -0.42,
                        Part::Forearm | Part::UpperArm => -0.27,
                        Part::Head => 0.18,
                        _ => return,
                    };
                    let p = m.transform_point3(Vec3::Y * end);
                    let half = PLACE_M * 0.5 + 0.04;
                    assert!(p.x.abs() < half, "{part:?} of {tall} at {p}");
                    let room = if part == Part::Head { 0.07 } else { 0.03 };
                    for (k, side) in sides.iter().enumerate() {
                        // The knees of the tallest are between the poles in front, inside the bark.
                        let room = if k == 0 || tier != Tier::BarkHut {
                            room
                        } else {
                            -0.05
                        };
                        let over = (p - side.foot).dot(side.out);
                        assert!(
                            over < -room && p.z.abs() < shape.deep(),
                            "{tier:?}: {part:?} of {tall} at {p}: {over}"
                        );
                    }
                });
            }
        }
    }

    #[test]
    fn those_who_work_on_it_stand_beside_the_piles() {
        for (shape, _) in sizes() {
            for up in 1..20 {
                for hand in 0..3 {
                    let at = shape.work_spot(None, up as f32 / 20.0, hand).stand;
                    assert!(!shape.in_a_pile(at, None), "{shape:?} {up} {hand}: {at}");
                }
            }
        }
    }

    #[test]
    fn those_who_work_on_it_stand_clear_of_its_poles_and_of_each_other() {
        for (shape, _) in sizes() {
            let n = shape;
            let spots: Vec<Vec2> = (0..3)
                .map(|k| shape.work_spot(None, 0.5, k).stand)
                .collect();
            for (i, at) in spots.iter().enumerate() {
                assert!(spots[..i].iter().all(|o| o.distance(*at) > 0.6), "{n:?}");
                for (a, b) in shape.lines() {
                    // Where the pole is at the height of their hips.
                    if (a.y.min(b.y)..a.y.max(b.y)).contains(&0.9) {
                        let p = a.lerp(b, (0.9 - a.y) / (b.y - a.y));
                        assert!(plan(p).distance(*at) > 0.2, "{n:?} {i}: {p}");
                    }
                }
            }
        }
    }
}
