//! Bare wood where bark has been peeled off a trunk, and the pulls it comes off with.
//!
//! A wound is drawn as one mesh a strip, which `valley.wgsl` bends round the trunk it is on.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::camp::plan;
use crate::geometry::ModelMeshData;
use crate::people::ease;
use crate::plants::{DrawnPlant, tall_of, yaw_of};
use crate::season::visual_hash01;

/// Length and width of one strip on the trunk, and the height it begins at.
pub const STRIP_CM: i32 = 200;
pub const STRIP_WIDE_M: f32 = 0.055;
const FROM_M: f32 = 0.20;
/// A broad-leaved trunk of size 1 at its corners, half a metre under the ground and 3.2 m up. It has
/// eight sides. As in `valley.wgsl`.
pub const TRUNK_M: [f32; 2] = [0.36, 0.26];
/// How far a strip narrows to a point at its upper end, and how blunt it is while it still tears.
const TIP_M: f32 = 0.30;
const TEARS_M: f32 = 0.06;

/// What comes off with one pull, and the parts of it: taking hold further up, and pulling.
const PULL_CM: f32 = 25.0;
const GRIPPED: f32 = 0.30;
const PULLED: f32 = 0.85;
/// The last pull is over earlier, so that the strip can be gathered up.
const FREED: f32 = 0.62;

/// Fresh bark and the wood under it. What is made of it has these colours too.
pub const RIND: [f32; 3] = [0.34, 0.29, 0.24];
pub const INNER: [f32; 3] = [0.62, 0.42, 0.26];
pub const FRESH: [f32; 3] = [0.83, 0.69, 0.45];

fn roll(plant: usize, k: u32) -> f32 {
    visual_hash01((plant as u32).wrapping_mul(7_919) ^ k.wrapping_mul(104_729))
}

/// A trunk as it stands.
#[derive(Debug, Clone, Copy)]
pub struct Trunk {
    tree: usize,
    pub foot: Vec3,
    size: f32,
    tall: f32,
    yaw: f32,
}

impl Trunk {
    pub fn of(tree: usize, plant: &DrawnPlant) -> Self {
        Self {
            tree,
            foot: plant.pos,
            size: plant.size,
            tall: tall_of(plant),
            yaw: yaw_of(plant),
        }
    }

    /// From the middle to a corner, `up` above the foot.
    fn corner(&self, up: f32) -> f32 {
        let [low, high] = TRUNK_M;
        (low + (high - low) * (up / self.tall + 0.5) / 3.7) * self.size
    }

    /// The bark on the side that faces `way`, `up` above the foot.
    pub fn on(&self, way: f32, up: f32) -> Vec3 {
        let off = (way - self.yaw).rem_euclid(FRAC_PI_4) - FRAC_PI_4 * 0.5;
        let out = self.corner(up) * (PI / 8.0).cos() / off.cos();
        self.foot + Vec3::new(way.sin() * out, up, way.cos() * out)
    }

    /// The way strip `i` faces, side by side round the trunk.
    pub fn way(&self, i: i32) -> f32 {
        roll(self.tree, 1) * TAU + i as f32 * STRIP_WIDE_M / self.corner(1.2)
    }

    fn from(&self, i: i32) -> f32 {
        FROM_M + 0.14 * (roll(self.tree, 60 + i as u32) - 0.5)
    }

    /// Where strip `i` is still fast when `long` metres of it are off.
    pub fn tear(&self, i: i32, long: f32) -> Vec3 {
        self.on(self.way(i), self.from(i) + long)
    }

    /// Where someone `tall` metres high stands to peel strip `i`, and the way they face.
    pub fn stand(&self, i: i32, tall: f32) -> (Vec2, Vec2) {
        let way = self.way(i);
        let out = Vec2::new(way.sin(), way.cos());
        (plan(self.on(way, 1.0)) + out * PEEL_M * tall / 1.70, -out)
    }

    /// Calls `put` with every strip of the wound. `ages` says how much was off when, and `year` how
    /// many days a year has.
    pub fn wound(
        &self,
        bare: Bare,
        ages: &[(i32, i64)],
        (now, year): (f64, i64),
        mut put: impl FnMut(Mat4, [f32; 3]),
    ) {
        let strips = (bare.cm / STRIP_CM as f32).ceil() as i32;
        let long = |k: i32| {
            if (0..strips).contains(&k) {
                bare.long(k)
            } else {
                0.0
            }
        };
        let tip = |k: i32| {
            let sharp = 0.5 + 1.1 * roll(self.tree, 100 + k as u32);
            (bare.tip(k) * sharp).min(long(k) * 0.6)
        };
        // A neighbour covers the side of a strip up to where it begins to narrow.
        let beside = |k: i32| {
            if long(k) > 0.0 {
                self.from(k) + long(k) - tip(k) * 0.8
            } else {
                0.0
            }
        };
        for k in 0..strips {
            if long(k) < 0.004 {
                continue;
            }
            let off = ((k + 1) * STRIP_CM).min(bare.cm as i32);
            let since = ages.iter().find(|(cm, _)| *cm >= off);
            let days = since.map_or(0.0, |(_, at)| (now - *at as f64).max(0.0) / 1_440.0) as f32;
            let m = Mat4::from_cols(
                Vec4::new(
                    self.yaw,
                    self.way(k) - self.yaw,
                    self.from(k),
                    roll(self.tree, 80 + k as u32),
                ),
                Vec4::new(long(k), self.tall, beside(k - 1), beside(k + 1)),
                Vec4::new(self.size, wet(days), tip(k), 0.0),
                self.foot.extend(1.0),
            );
            let shade = 0.93 + 0.12 * roll(self.tree, 40 + k as u32);
            put(m, wood(days, year as f32).map(|c| c * shade));
        }
    }
}

/// How far from the trunk somebody of 1.70 m stands to peel it.
pub const PEEL_M: f32 = 0.56;

/// Strip off a tree by now, in cm, and by the time whoever peels it stops. Without a peeler both are
/// the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bare {
    pub cm: f32,
    pub end: f32,
}

impl Bare {
    pub fn still(cm: i32) -> Self {
        let cm = cm as f32;
        Self { cm, end: cm }
    }

    /// The strip coming off now, and cm of it that are off.
    pub fn now(&self) -> (i32, f32) {
        let one = STRIP_CM as f32;
        let cm = self.cm.min(self.end - 0.01).max(0.0);
        ((cm / one) as i32, cm % one)
    }

    /// Metres of strip `k` that are bare. It tears from the bottom up, a pull at a time.
    pub fn long(&self, k: i32) -> f32 {
        let off = (self.cm - (k * STRIP_CM) as f32).clamp(0.0, STRIP_CM as f32);
        if self.end > self.cm && off < STRIP_CM as f32 {
            torn(off) * 0.01
        } else {
            off * 0.01
        }
    }

    fn tip(&self, k: i32) -> f32 {
        let end = self.end.min(((k + 1) * STRIP_CM) as f32);
        let near = 1.0 - (end - self.cm.min(end)) / PULL_CM;
        TEARS_M + (TIP_M - TEARS_M) * ease(near)
    }
}

/// Which pull at a strip it is when `cm` are due to be off, and how far through it is.
pub fn pull(cm: f32) -> (i32, f32) {
    let pulls = cm / PULL_CM;
    (pulls as i32, pulls.fract())
}

const PULLS: i32 = STRIP_CM / PULL_CM as i32;

/// How far one pull has got: 0 while they take hold and 1 when it is over.
pub fn pulled(n: i32, f: f32) -> f32 {
    let over = if n == PULLS - 1 { FREED } else { PULLED };
    ease((f - GRIPPED) / (over - GRIPPED))
}

/// How far they have taken hold higher up with hand 0 or 1, one after the other.
pub fn gripped(hand: usize, f: f32) -> f32 {
    ease((f - 0.10 * hand as f32) / (GRIPPED - 0.10))
}

/// How far the strip that came off with the last pull is gathered up.
pub fn gathered(n: i32, f: f32) -> f32 {
    if n == PULLS - 1 {
        ease((f - FREED) / (1.0 - FREED))
    } else {
        0.0
    }
}

/// Cm really off a strip when `cm` are due to be: a pull at a time, and as many after each.
fn torn(cm: f32) -> f32 {
    let (n, f) = pull(cm);
    (n as f32 + pulled(n, f)) * PULL_CM
}

/// Bare wood dries within days, browns over the summer and greys over the years.
fn wood(days: f32, year: f32) -> [f32; 3] {
    let years = days / year.max(1.0);
    let ages = [
        (0.0, FRESH),
        (6.0 / 365.0, [0.70, 0.51, 0.32]),
        (0.25, [0.52, 0.41, 0.31]),
        (1.5, [0.46, 0.42, 0.37]),
        (8.0, [0.40, 0.39, 0.36]),
    ];
    let next = ages.partition_point(|(at, _)| *at <= years);
    if next == ages.len() {
        return ages[next - 1].1;
    }
    let ((a, from), (b, to)) = (ages[next - 1], ages[next]);
    let t = (years - a) / (b - a);
    [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * t)
}

fn wet(days: f32) -> f32 {
    (1.0 - days / 2.0).clamp(0.0, 1.0)
}

/// One strip of a wound for `valley.wgsl` to bend round a trunk: x goes across it in widths of a
/// strip, y up from 0 to 1 below its narrow end and from there to 2, and z out from the bark in
/// metres. The wood has material 6; the bark that lifts along its left and right edge 6.25 and 6.5.
pub fn strip_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let h = |k: usize| visual_hash01(k as u32 * 977 + 13);
    const ROWS: usize = 14;
    const BODY: usize = 9;
    const ACROSS: usize = 4;
    let up = |row: usize| {
        if row <= BODY {
            row as f32 / BODY as f32
        } else {
            1.0 + (row - BODY) as f32 / (ROWS - BODY) as f32
        }
    };
    // Across at a row, from -1 to 1: full width, and then to a point.
    let across = |row: usize, side: f32| {
        let t = (up(row) - 1.0).max(0.0);
        0.5 * side * (1.0 - t.powf(1.6))
    };
    let wood = |row: usize, i: usize| {
        let side = i as f32 / ACROSS as f32 * 2.0 - 1.0;
        let cut = if row == 0 { 0.012 * h(i + 3) } else { 0.0 };
        Vec3::new(across(row, side), up(row) + cut, 0.0)
    };
    for row in 0..ROWS {
        for i in 0..ACROSS {
            let c = [0.98 + 0.04 * h(row * 7 + i); 3];
            let (a, b) = (wood(row, i), wood(row, i + 1));
            let (d, e) = (wood(row + 1, i), wood(row + 1, i + 1));
            m.push_quad(a, b, e, d, c, 6.0);
        }
    }
    for (side, kind) in [(-1.0, 6.25), (1.0, 6.5)] {
        // The torn edge laps over the wood, stands off it and runs back down to the bark.
        let lip = |row: usize| {
            let k = row * 3 + if side > 0.0 { 100 } else { 0 };
            let end = 1.0 - (up(row) - 1.0).max(0.0).powi(3);
            let edge = across(row, side);
            let v = |x: f32, z: f32| Vec3::new(edge + side * x, up(row), z);
            [
                v(-0.13 * h(k) * end, 0.003),
                v(
                    (0.02 - 0.07 * h(k)) * end,
                    (0.007 + 0.013 * h(k + 1)) * end + 0.002,
                ),
                v((0.20 + 0.16 * h(k + 2)) * end + 0.02, -0.004),
            ]
        };
        for row in 0..ROWS {
            let (low, high) = (lip(row), lip(row + 1));
            let shade = 0.88 + 0.20 * h(row + if side > 0.0 { 40 } else { 60 });
            for (i, c) in [(0, INNER), (1, RIND)] {
                let c = c.map(|c| c * shade);
                let quad = [low[i], low[i + 1], high[i + 1], high[i]];
                let [a, b, e, d] = if side > 0.0 {
                    quad
                } else {
                    [quad[1], quad[0], quad[3], quad[2]]
                };
                m.push_quad(a, b, e, d, c, kind);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use glam::Quat;

    use super::*;
    use crate::flora;
    use crate::plants::{PlantKind, PlantState};
    use valley_core::places::TreeKind;

    fn trunk(tree: usize, size: f32) -> Trunk {
        Trunk::of(
            tree,
            &DrawnPlant {
                pos: Vec3::new(tree as f32 * 3.7, 1.0, -8.0),
                size,
                kind: PlantKind::Tree,
                tree: TreeKind::Broadleaf,
                state: PlantState::Standing,
            },
        )
    }

    #[test]
    fn bare_wood_lies_on_the_bark_of_thin_and_thick_trunks() {
        let mesh = flora::broadleaf_near();
        let corners: Vec<Vec3> = mesh
            .floats
            .chunks(10)
            .map(|v| Vec3::from_slice(v))
            .collect();
        for (tree, size) in [(3, 0.7), (14, 0.82), (159, 1.0), (265, 1.18), (358, 1.4)] {
            let trunk = trunk(tree, size);
            let turn = Quat::from_rotation_y(trunk.yaw);
            let place = |p: Vec3| turn * (p * Vec3::new(size, trunk.tall, size));
            // The trunk is what the mesh begins with: 8 sides of 4 triangles.
            let sides: Vec<[Vec3; 3]> = corners[..8 * 12]
                .chunks(3)
                .map(|t| [t[0], t[1], t[2]].map(place))
                .filter(|t| (t[1] - t[0]).cross(t[2] - t[0]).normalize().y.abs() < 0.5)
                .collect();
            assert_eq!(sides.len(), 16);
            for k in 0..400 {
                let (way, up) = (k as f32 * 0.7, 0.2 + (k % 23) as f32 * 0.1);
                let at = trunk.on(way, up) - trunk.foot;
                let out = |t: &[Vec3; 3]| {
                    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize();
                    let middle = (t[0] + t[1] + t[2]) / 3.0;
                    n.dot(at - t[0]) * n.dot(middle.with_y(0.0)).signum()
                };
                let off = sides.iter().map(out).fold(f32::MIN, f32::max);
                assert!(off.abs() < 0.002, "{off} m off a trunk of {size}");
            }
        }
    }

    #[test]
    fn the_shader_knows_the_same_trunk() {
        let shader = include_str!("valley.wgsl");
        let [low, high] = TRUNK_M;
        for (name, value) in [("LOW", low), ("HIGH", high)] {
            assert!(shader.contains(&format!("const TRUNK_{name}: f32 = {value};")));
        }
        assert!(shader.contains(&format!("const STRIP_WIDE: f32 = {STRIP_WIDE_M};")));
    }

    #[test]
    fn as_much_is_bare_as_was_taken() {
        for cm in [40, 200, 330, 1_999, 2_000] {
            let bare = Bare::still(cm);
            let all: f32 = (0..10).map(|k| bare.long(k)).sum();
            assert!((all - cm as f32 * 0.01).abs() < 1e-3);
        }
        // Someone at work is at most one pull behind or ahead, and nothing grows back.
        let mut last = 0.0;
        for cm in 0..=400 {
            let cm = cm as f32;
            let bare = Bare { cm, end: 400.0 };
            let all: f32 = (0..10).map(|k| bare.long(k)).sum();
            assert!((all - cm * 0.01).abs() < 0.25, "{all} m of {cm} cm");
            assert!(all >= last - 1e-4);
            last = all;
        }
        assert!((last - 4.0).abs() < 1e-3);
    }

    #[test]
    fn strips_side_by_side_join_and_everyone_stands_at_arms_length() {
        for tree in 0..200 {
            let trunk = trunk(tree, 0.8 + (tree % 7) as f32 * 0.1);
            for i in 0..9 {
                let (a, b) = (trunk.tear(i, 1.0), trunk.tear(i + 1, 1.0));
                let apart = plan(a).distance(plan(b));
                assert!((0.045..0.065).contains(&apart), "{apart} m apart");
                let (at, way) = trunk.stand(i, 1.6);
                let to = plan(a) - at;
                assert!((to.length() - PEEL_M * 1.6 / 1.7).abs() < 0.03);
                assert!(to.normalize().dot(way) > 0.98);
            }
        }
    }

    #[test]
    fn a_wound_dries_and_greys() {
        let grey = |c: [f32; 3]| c[0] - c[2];
        let ages = [0.0, 3.0, 40.0, 200.0, 800.0, 9_000.0].map(|d| wood(d, 365.0));
        for pair in ages.windows(2) {
            assert!(grey(pair[1]) <= grey(pair[0]) && pair[1][0] <= pair[0][0]);
        }
        assert_eq!(ages[0], FRESH);
        assert!(grey(ages[5]) < 0.05);
        assert_eq!((wet(0.0), wet(3.0)), (1.0, 0.0));
    }
}
