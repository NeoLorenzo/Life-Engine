//! How a cape hangs on whoever wears it.
//!
//! It is one hide laid over the shoulders, open at the front. Lines of it run from the neck out over
//! the shoulders and fall from there, and whatever is in the way holds them up: the body, the arms,
//! the thighs, the ground. So it hangs right in every pose, and a hand that reaches out comes
//! through the opening.

use std::cmp::Ordering;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Mat4, Vec2, Vec3};

use crate::geometry::{MODEL_FLOATS_PER_VERT, ModelMeshData};
use crate::people::{FOREARM, Part, SHIN, THIGH, UPPER_ARM, WORN_FUR, WORN_HIDE};
use crate::season::visual_hash01;

/// Lines from the neck down to each side of the one along the spine, and points on each.
const SIDE: usize = 10;
const LINES: usize = 2 * SIDE + 1;
const ROWS: usize = 12;
/// Rows laid over the shoulders before it falls free, and how far apart the others are.
const LAID: usize = 5;
const STEP_M: f32 = 0.100;
/// The furthest two lines come apart: a hide does not stretch.
const APART_M: f32 = 0.150;
/// Half the thickness of the hide.
const THICK_M: f32 = 0.004;
/// Beyond this from the eye it is drawn as it hangs on someone who stands.
pub const NEAR_M: f32 = 35.0;

/// Vertices of one cape, the outside before the inside.
pub const CAPE_VERTS: usize = 2 * LINES * ROWS;

/// Where the limbs of somebody are that hold a cape up, as `place_parts` puts them.
#[derive(Debug, Clone, Default)]
pub struct Limbs {
    torso: Mat4,
    /// Upper arms, forearms, thighs and shins.
    each: [Vec<Mat4>; 4],
}

impl Limbs {
    pub fn note(&mut self, part: Part, at: Mat4) {
        let i = match part {
            Part::Torso => {
                self.torso = at;
                return;
            }
            Part::UpperArm => 0,
            Part::Forearm => 1,
            Part::Thigh => 2,
            Part::Shin => 3,
            _ => return,
        };
        self.each[i].push(at);
    }
}

/// A limb from joint to joint.
struct Limb {
    from: Vec3,
    /// To the other end, and one over the square of how far that is.
    way: Vec3,
    per: f32,
    r: [f32; 2],
    /// A ball round all of it.
    middle: Vec3,
    reach_sq: f32,
}

impl Limb {
    fn new(m: Mat4, long: f32, r: [f32; 2]) -> Self {
        let [from, to] = [0.0, -long].map(|y| m.transform_point3(Vec3::Y * y));
        let way = to - from;
        let reach = way.length() * 0.5 + r[0].max(r[1]);
        Self {
            from,
            way,
            per: 1.0 / way.length_squared(),
            r,
            middle: (from + to) * 0.5,
            reach_sq: reach * reach,
        }
    }

    /// `p`, moved out of it.
    fn clear(&self, p: Vec3) -> Vec3 {
        if p.distance_squared(self.middle) >= self.reach_sq {
            return p;
        }
        let along = ((p - self.from).dot(self.way) * self.per).clamp(0.0, 1.0);
        let on = self.from + self.way * along;
        let r = self.r[0] + (self.r[1] - self.r[0]) * along;
        let off = p - on;
        if off.length_squared() >= r * r {
            return p;
        }
        on + off.normalize_or(Vec3::Y) * r
    }
}

/// Height along the spine, half the width and half the depth of a body with a tunic on it.
const BODY: [[f32; 3]; 10] = [
    [-0.300, 0.170, 0.145],
    [-0.200, 0.205, 0.170],
    [-0.070, 0.214, 0.170],
    [0.035, 0.200, 0.146],
    [0.120, 0.180, 0.134],
    [0.220, 0.182, 0.136],
    [0.320, 0.202, 0.142],
    [0.410, 0.214, 0.134],
    [0.490, 0.170, 0.096],
    [0.530, 0.062, 0.058],
];

/// Where it lies on the shoulders: the same, from the neck out.
const SHOULDERS: [[f32; 3]; LAID] = [
    [0.548, 0.066, 0.066],
    [0.526, 0.130, 0.092],
    [0.496, 0.200, 0.122],
    [0.468, 0.246, 0.144],
    [0.415, 0.270, 0.156],
];

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `p`, or the nearest to it that a hide lets it come from `beside`.
fn within(p: Vec3, beside: Vec3) -> Vec3 {
    beside + (p - beside).clamp_length_max(APART_M)
}

/// What a cape hangs on, all of it as if they were 1.70 m tall and stood at the origin.
struct Wearer {
    torso: Mat4,
    out_of_torso: Mat4,
    limbs: Vec<Limb>,
    /// How far from the middle of the front each edge is, as an angle round the neck.
    edge: [f32; 2],
    down: Vec3,
    /// A point of the ground, and the way up from it.
    ground: (Vec3, Vec3),
}

impl Wearer {
    fn new(root: Mat4, limbs: &Limbs, ground: (Vec3, Vec3)) -> Self {
        let own = root.inverse();
        let torso = own * limbs.torso;
        let out_of_torso = torso.inverse();
        let [upper, fore, thigh, shin] = &limbs.each;
        let mut all = Vec::with_capacity(8);
        let mut edge = [0.0; 2];
        for i in 0..2 {
            let (upper, fore) = (own * upper[i], own * fore[i]);
            let spot = |m: Mat4, y: f32| (out_of_torso * m).transform_point3(Vec3::Y * y);
            let (shoulder, elbow, hand) = (
                spot(upper, 0.0),
                spot(fore, 0.0),
                spot(fore, -FOREARM - 0.05),
            );
            // A hand in front comes out through the opening. An arm that is lifted throws its side
            // of the cape back over the shoulder.
            let reaches = smooth(0.14, 0.36, hand.z);
            let lifted = smooth(-0.85, -0.25, (elbow.y - shoulder.y) / UPPER_ARM);
            let open = 0.24 + (0.95 - 0.24) * reaches;
            edge[i] = open + (FRAC_PI_2 + 0.30 - open) * lifted;
            all.push(Limb::new(upper, UPPER_ARM, [0.092, 0.070]));
            if reaches < 0.5 && lifted < 0.5 {
                all.push(Limb::new(fore, FOREARM + 0.05, [0.066, 0.086]));
            }
            all.push(Limb::new(own * thigh[i], THIGH, [0.124, 0.088]));
            all.push(Limb::new(own * shin[i], SHIN, [0.084, 0.058]));
        }
        Self {
            torso,
            out_of_torso,
            limbs: all,
            edge,
            down: own.transform_vector3(Vec3::NEG_Y).normalize(),
            ground: (
                own.transform_point3(ground.0),
                own.transform_vector3(ground.1).normalize(),
            ),
        }
    }

    /// `p`, moved to where nothing is in its way.
    fn clear(&self, mut p: Vec3) -> Vec3 {
        let q = self.out_of_torso.transform_point3(p);
        if let Some(pair) = BODY.windows(2).find(|w| (w[0][0]..w[1][0]).contains(&q.y)) {
            let t = (q.y - pair[0][0]) / (pair[1][0] - pair[0][0]);
            let [rx, rz] = [1, 2].map(|k| pair[0][k] + (pair[1][k] - pair[0][k]) * t);
            let round = Vec2::new(q.x / rx, q.z / rz).length();
            if round < 1.0 {
                let round = round.max(0.05);
                let out = Vec3::new(q.x / round, q.y, q.z / round);
                p = self.torso.transform_point3(out);
            }
        }
        for limb in &self.limbs {
            p = limb.clear(p);
        }
        let (foot, up) = self.ground;
        p + up * (0.012 - (p - foot).dot(up)).max(0.0)
    }
}

/// The points of a cape, line by line in every row, as if whoever wears it were 1.70 m tall.
fn hang(wearer: &Wearer, moving: bool, strides: f32) -> [[Vec3; LINES]; ROWS] {
    // 0 along the spine, to the left up to the edge on that side, and the same to the right.
    let angle = |k: usize| {
        let to = k as f32 / SIDE as f32 - 1.0;
        let edge = wearer.edge[usize::from(to < 0.0)];
        to * (PI - edge)
    };
    let mut points = [[Vec3::ZERO; LINES]; ROWS];
    let ways: [Vec3; LINES] = std::array::from_fn(|k| {
        let (s, c) = angle(k).sin_cos();
        Vec3::new(s, 0.0, -c)
    });
    for (row, [y, x, z]) in SHOULDERS.into_iter().enumerate() {
        for (k, way) in ways.iter().enumerate() {
            let p = Vec3::new(way.x * x, y, way.z * z);
            points[row][k] = wearer.clear(wearer.torso.transform_point3(p));
        }
    }
    let spine = wearer.torso.transform_vector3(Vec3::NEG_Y).normalize();
    // On somebody bent over or lying down it stays along the back.
    let along = 1.6 * (1.0 - wearer.down.dot(spine)).clamp(0.0, 1.0);
    let trail = if moving {
        let beat = (strides * 2.0 * TAU).sin();
        Vec3::new(0.0, 0.0, -0.13 - 0.03 * beat)
    } else {
        Vec3::ZERO
    };
    for row in LAID..ROWS {
        let far = (row - LAID) as f32 / (ROWS - LAID) as f32;
        let before = points[row - 1];
        // What has come down to the ground lies there in a heap.
        let (foot, up) = wearer.ground;
        let steps = before.map(|p| STEP_M * ((p - foot).dot(up) / STEP_M).clamp(0.25, 1.0));
        let mut now: [Vec3; LINES] = std::array::from_fn(|k| {
            let out = wearer.torso.transform_vector3(ways[k]);
            // It falls in a few soft folds.
            let fold = 0.10 + 0.12 * far * (k as f32 * PI * 0.62).cos();
            // The skin of the back is longer than that of the sides.
            let long = 1.0 + 0.07 * (2.0 * angle(k)).cos();
            let way = wearer.down + spine * along + out * fold + trail * (0.4 + far);
            before[k] + way.normalize() * (steps[k] * long)
        });
        for _ in 0..2 {
            let was = now;
            // From the spine outwards, so that each holds back the next.
            for k in (0..=SIDE).rev().chain(SIDE + 1..LINES) {
                let beside = match k {
                    0 => was[1],
                    _ if k == LINES - 1 => was[k - 1],
                    _ => (was[k - 1] + was[k + 1]) * 0.5,
                };
                // The edges are free.
                let pull = if k == 0 || k == LINES - 1 { 0.05 } else { 0.30 };
                let p = was[k].lerp(beside, pull);
                let step = (p - before[k]).normalize_or(wearer.down) * steps[k];
                let p = before[k] + step;
                let p = match k.cmp(&SIDE) {
                    Ordering::Less => within(p, now[k + 1]),
                    Ordering::Equal => p,
                    Ordering::Greater => within(p, now[k - 1]),
                };
                now[k] = wearer.clear(p);
            }
        }
        points[row] = now;
    }
    points
}

/// The colour of a point of it. Hares are small, so many of their skins are sewn side by side.
fn color(row: usize, k: usize, of_hare: bool) -> [f32; 3] {
    let roll = |i: usize| visual_hash01((i as u32 + 1) * 7_919);
    if of_hare {
        let skin = roll(100 + (row + 1) / 3 * 16 + (k + (row + 1) / 3) / 3);
        let seam = if (row + 1).is_multiple_of(3) {
            0.80
        } else {
            1.0
        };
        return WORN_FUR.map(|c| c * (0.80 + 0.36 * skin) * seam);
    }
    let worn = 0.88 + 0.16 * roll(row * LINES + k);
    // The back of a deer is darker than its flanks.
    let back = 1.0 - 0.14 * (1.0 - (k as f32 / SIDE as f32 - 1.0).abs() * 2.5).max(0.0);
    WORN_HIDE.map(|c| c * 0.90 * worn * back)
}

/// Appends the vertices of the cape somebody wears to `out`: `root` stands them where they are, and
/// `ground` is a point of the ground under them and the way up from it.
pub fn drape(
    root: Mat4,
    limbs: &Limbs,
    ground: (Vec3, Vec3),
    (moving, strides): (bool, f32),
    of_hare: bool,
    out: &mut Vec<f32>,
) {
    let points = hang(&Wearer::new(root, limbs, ground), moving, strides);
    let at = |row: usize, k: usize| points[row][k];
    let mut normals = [[Vec3::ZERO; LINES]; ROWS];
    for (row, line) in normals.iter_mut().enumerate() {
        for (k, n) in line.iter_mut().enumerate() {
            let across = at(row, (k + 1).min(LINES - 1)) - at(row, k.saturating_sub(1));
            let down = at((row + 1).min(ROWS - 1), k) - at(row.saturating_sub(1), k);
            *n = across.cross(down).normalize_or(Vec3::Y);
        }
    }
    let turn = root.inverse().transpose();
    out.reserve(CAPE_VERTS * MODEL_FLOATS_PER_VERT);
    for side in [1.0, -1.0] {
        for (row, line) in normals.iter().enumerate() {
            for (k, n) in line.iter().enumerate() {
                let p = root.transform_point3(at(row, k) + *n * (side * THICK_M));
                let n = turn.transform_vector3(*n).normalize() * side;
                let c = if side > 0.0 {
                    color(row, k, of_hare)
                } else {
                    // The flesh side, scraped clean.
                    WORN_HIDE.map(|c| c * 1.12)
                };
                out.extend_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z, c[0], c[1], c[2], 0.0]);
            }
        }
    }
}

/// The corners of the triangles between the vertices of one cape.
pub fn corners() -> Vec<u32> {
    let at = |side: usize, row: usize, k: usize| (side * LINES * ROWS + row * LINES + k) as u32;
    let mut out = Vec::new();
    let mut quad = |[a, b, c, d]: [u32; 4]| out.extend([a, b, c, a, c, d]);
    for row in 0..ROWS - 1 {
        for k in 0..LINES - 1 {
            let of = |side| {
                [
                    at(side, row, k),
                    at(side, row, k + 1),
                    at(side, row + 1, k + 1),
                    at(side, row + 1, k),
                ]
            };
            quad(of(0));
            let [a, b, c, d] = of(1);
            quad([a, d, c, b]);
        }
        // Its two edges, and then its neck and its hem.
        quad([
            at(0, row, 0),
            at(0, row + 1, 0),
            at(1, row + 1, 0),
            at(1, row, 0),
        ]);
        let last = LINES - 1;
        quad([
            at(0, row, last),
            at(1, row, last),
            at(1, row + 1, last),
            at(0, row + 1, last),
        ]);
    }
    for k in 0..LINES - 1 {
        quad([at(0, 0, k), at(1, 0, k), at(1, 0, k + 1), at(0, 0, k + 1)]);
        let hem = ROWS - 1;
        quad([
            at(0, hem, k),
            at(0, hem, k + 1),
            at(1, hem, k + 1),
            at(1, hem, k),
        ]);
    }
    out
}

/// The cape of someone who stands, from the middle of their hips.
pub fn standing(of_hare: bool) -> ModelMeshData {
    let mut limbs = Limbs::default();
    crate::people::stand(|part, m| limbs.note(part, m));
    let mut verts = Vec::new();
    let flat = (Vec3::ZERO, Vec3::Y);
    drape(
        Mat4::IDENTITY,
        &limbs,
        flat,
        (false, 0.0),
        of_hare,
        &mut verts,
    );
    let from_hips = limbs.torso.inverse();
    let verts = verts.as_chunks::<MODEL_FLOATS_PER_VERT>().0;
    let mut m = ModelMeshData::default();
    for corner in corners() {
        let mut v = verts[corner as usize];
        let p = from_hips.transform_point3(Vec3::new(v[0], v[1], v[2]));
        let n = from_hips.transform_vector3(Vec3::new(v[3], v[4], v[5]));
        v[..6].copy_from_slice(&[p.x, p.y, p.z, n.x, n.y, n.z]);
        m.floats.extend_from_slice(&v);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::SPINE;

    /// The points of the cape of somebody who stands on the ground, and their limbs.
    fn standing_points() -> (Vec<Vec3>, Limbs) {
        let mut limbs = Limbs::default();
        crate::people::stand(|part, m| limbs.note(part, m));
        let wearer = Wearer::new(Mat4::IDENTITY, &limbs, (Vec3::ZERO, Vec3::Y));
        (hang(&wearer, false, 0.0).concat(), limbs)
    }

    #[test]
    fn it_reaches_from_the_shoulders_to_the_thighs() {
        let (points, limbs) = standing_points();
        let hip = limbs.each[2][0].w_axis.y;
        let hem = &points[(ROWS - 1) * LINES..];
        for p in hem {
            let down = (hip - p.y) / THIGH;
            assert!((0.15..0.85).contains(&down), "{p} is {down} down the thigh");
        }
        let top = limbs.torso.transform_point3(Vec3::Y * SPINE).y;
        assert!(points[..LINES].iter().all(|p| p.y > top - 0.02));
    }

    #[test]
    fn it_covers_the_arms_and_is_open_in_front() {
        let (points, limbs) = standing_points();
        for (i, fore) in limbs.each[1].iter().enumerate() {
            let elbow = fore.w_axis.truncate();
            let level = points.iter().filter(|p| (p.y - elbow.y).abs() < 0.07);
            let out = level.map(|p| p.x * elbow.x.signum()).fold(0.0, f32::max);
            assert!(out > elbow.x.abs() + 0.04, "arm {i}: {out} round {elbow}");
        }
        for p in &points[LAID * LINES..] {
            assert!(p.z < 0.0 || p.x.abs() > 0.015, "{p} closes the front");
        }
    }
}
