//! Drawing the hares: lying up, feeding, sitting up, hopping and running off.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Quat, Vec3};
use valley_core::config::ValleyConfig;
use valley_core::hares::{Doing, Hare, Hares, Pose};
use valley_core::units::Minute;

use crate::geometry::ModelMeshData;
use crate::goods::Thing;
use crate::ground::Ground;
use crate::season::visual_hash01;

/// Hares farther off than this are less than a pixel across.
const DRAW_M: f32 = 450.0;
/// Past this a hare is one simple shape.
const JOINTED_M: f32 = 90.0;
const GROWN_GRAMS: f32 = 3_300.0;
const TINTED: f32 = 3.0;
const TINT: [f32; 3] = [1.0; 3];
const BELLY: [f32; 3] = [0.80, 0.77, 0.72];
const WHITE: [f32; 3] = [0.93, 0.93, 0.91];
const BLACK: [f32; 3] = [0.07, 0.06, 0.05];
const SUMMER_COAT: Vec3 = Vec3::new(0.47, 0.37, 0.26);
const WINTER_COAT: Vec3 = Vec3::new(0.90, 0.90, 0.88);

/// The meshes of a hare that faces +z. Each part hangs from its joint at the origin.
pub fn hare_meshes() -> [ModelMeshData; 6] {
    let v = Vec3::new;
    let mut body = ModelMeshData::default();
    body.push_blob(v(0.0, 0.0, -0.02), 0.078, 0.092, 0.125, 9, 6, TINT, TINTED);
    body.push_blob(
        v(0.0, -0.008, 0.10),
        0.060,
        0.070,
        0.115,
        9,
        6,
        TINT,
        TINTED,
    );
    body.push_blob(v(0.0, -0.040, 0.06), 0.050, 0.048, 0.120, 7, 4, BELLY, 0.0);
    body.push_blob(v(0.0, 0.020, -0.150), 0.026, 0.030, 0.030, 6, 4, WHITE, 0.0);

    let mut head = ModelMeshData::default();
    head.push_pole(
        v(0.0, -0.03, -0.03),
        v(0.0, 0.025, 0.03),
        0.045,
        0.032,
        7,
        TINT,
        TINTED,
    );
    head.push_blob(
        v(0.0, 0.030, 0.045),
        0.033,
        0.037,
        0.048,
        8,
        5,
        TINT,
        TINTED,
    );
    head.push_blob(
        v(0.0, 0.020, 0.085),
        0.021,
        0.022,
        0.028,
        7,
        4,
        TINT,
        TINTED,
    );
    head.push_blob(v(0.0, 0.026, 0.111), 0.006, 0.005, 0.005, 5, 3, BLACK, 0.0);
    for side in [-1.0, 1.0] {
        head.push_blob(
            v(side * 0.030, 0.040, 0.054),
            0.006,
            0.008,
            0.008,
            6,
            4,
            BLACK,
            0.0,
        );
    }

    let mut ears = ModelMeshData::default();
    for side in [-1.0, 1.0] {
        let (root, middle, tip) = (
            v(side * 0.012, 0.0, 0.0),
            v(side * 0.021, 0.060, -0.004),
            v(side * 0.024, 0.098, -0.008),
        );
        ears.push_pole(root, middle, 0.008, 0.013, 6, TINT, TINTED);
        ears.push_pole(middle, tip, 0.013, 0.003, 6, BLACK, 0.0);
    }

    let mut hind = ModelMeshData::default();
    hind.push_blob(
        v(0.0, -0.030, 0.005),
        0.034,
        0.062,
        0.062,
        7,
        5,
        TINT,
        TINTED,
    );
    hind.push_pole(
        v(0.0, -0.060, -0.030),
        v(0.0, -0.118, -0.035),
        0.022,
        0.014,
        6,
        TINT,
        TINTED,
    );
    hind.push_pole(
        v(0.0, -0.118, -0.045),
        v(0.0, -0.120, 0.075),
        0.015,
        0.012,
        6,
        TINT,
        TINTED,
    );

    let mut fore = ModelMeshData::default();
    fore.push_pole(
        v(0.0, 0.010, 0.0),
        v(0.0, -0.100, 0.0),
        0.019,
        0.010,
        6,
        TINT,
        TINTED,
    );
    fore.push_pole(
        v(0.0, -0.098, -0.008),
        v(0.0, -0.100, 0.026),
        0.011,
        0.009,
        6,
        TINT,
        TINTED,
    );

    let mut far = ModelMeshData::default();
    far.push_blob(v(0.0, 0.110, 0.0), 0.072, 0.095, 0.190, 6, 4, TINT, TINTED);
    far.push_blob(
        v(0.0, 0.180, 0.170),
        0.034,
        0.040,
        0.070,
        5,
        4,
        TINT,
        TINTED,
    );
    far.push_pole(
        v(0.0, 0.200, 0.150),
        v(0.0, 0.300, 0.130),
        0.022,
        0.012,
        4,
        TINT,
        TINTED,
    );
    [body, head, ears, hind, fore, far]
}

/// White in winter, brown in summer; it changes over a few weeks in autumn and in spring.
pub fn coat(year_fraction: f32) -> [f32; 3] {
    let ease = |from: f32, to: f32, x: f32| {
        let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let f = year_fraction.rem_euclid(1.0);
    let white = ease(0.58, 0.70, f) + 1.0 - ease(0.02, 0.14, f);
    SUMMER_COAT.lerp(WINTER_COAT, white.min(1.0)).to_array()
}

/// How a hare holds itself. Angles are in radians; a positive one tips the front down.
#[derive(Debug, Clone, Copy)]
pub struct Stance {
    /// Height of the hips, and how far the body tips about them.
    hips: f32,
    tip: f32,
    head: f32,
    /// How far back the ears lie: 0 up, 1 flat along the back.
    ears: f32,
    /// Swing of the hind and of the fore legs, forward if negative.
    hind: f32,
    fore: f32,
    /// How far the legs are folded under the body: 0 standing, 1 lying.
    tucked: f32,
}

impl Stance {
    pub const LYING: Self = Self {
        hips: 0.080,
        tip: 0.05,
        head: 0.10,
        ears: 0.95,
        hind: 0.0,
        fore: 0.0,
        tucked: 1.0,
    };
    const FEEDING: Self = Self {
        hips: 0.118,
        tip: 0.18,
        head: 0.75,
        ears: 0.35,
        hind: 0.0,
        fore: 0.0,
        tucked: 0.0,
    };
    const SITTING_UP: Self = Self {
        hips: 0.112,
        tip: -0.95,
        head: 0.80,
        ears: 0.0,
        hind: 0.0,
        fore: 0.55,
        tucked: 0.0,
    };
    /// Limp on its side.
    pub const DEAD: Self = Self {
        hips: 0.0,
        tip: 0.0,
        head: 0.45,
        ears: 0.8,
        hind: 0.55,
        fore: -0.35,
        tucked: 0.0,
    };

    /// Every way a hare holds itself, for pictures.
    #[cfg(test)]
    pub fn all() -> [Self; 8] {
        [
            Self::LYING,
            Self::FEEDING,
            Self::SITTING_UP,
            Self::bounding(0.25, false),
            Self::bounding(0.75, false),
            Self::bounding(0.25, true),
            Self::bounding(0.75, true),
            Self::DEAD,
        ]
    }

    /// Part of a bound, `cycle` counting them.
    fn bounding(cycle: f32, hard: bool) -> Self {
        let (sin, cos) = (cycle * TAU).sin_cos();
        let reach = if hard { 1.0 } else { 0.55 };
        Self {
            hips: 0.125 + 0.07 * reach * (0.5 + 0.5 * sin),
            tip: 0.30 * reach * cos,
            head: -0.20 * reach * cos,
            ears: if hard { 0.9 } else { 0.4 },
            // Thrown back at the push, brought forward past the fore legs to land.
            hind: 1.0 * reach * sin,
            fore: -0.9 * reach * sin,
            tucked: 0.0,
        }
    }

    /// How a hare holds itself `time` seconds into doing something.
    fn of(doing: Doing, time: f32) -> Self {
        match doing {
            Doing::Resting | Doing::Caught => Self::LYING,
            Doing::Feeding => {
                let nibbling = Self {
                    head: 0.75 + 0.07 * (time * 1.6 * TAU).sin(),
                    ..Self::FEEDING
                };
                // Now and then it sits up to look about.
                let c = (time / 14.0).fract() * 14.0;
                let up = ((c - 10.9) / 0.4).min((14.0 - c) / 0.4).clamp(0.0, 1.0);
                nibbling.mix(Self::SITTING_UP, up * up * (3.0 - 2.0 * up))
            }
            Doing::Hopping => Self::bounding(time * 2.0, false),
            Doing::Running => Self::bounding(time * 4.0, true),
        }
    }

    fn mix(self, other: Self, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Self {
            hips: m(self.hips, other.hips),
            tip: m(self.tip, other.tip),
            head: m(self.head, other.head),
            ears: m(self.ears, other.ears),
            hind: m(self.hind, other.hind),
            fore: m(self.fore, other.fore),
            tucked: m(self.tucked, other.tucked),
        }
    }
}

/// Puts the parts of a hare whose feet are at `root`.
pub fn place_hare(
    root: Mat4,
    s: &Stance,
    coat: [f32; 3],
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let turn = Mat4::from_rotation_x;
    let hips = root * Mat4::from_translation(Vec3::Y * s.hips);
    let body = hips * turn(s.tip);
    put(Thing::HareBody, body, coat);
    let head = body * Mat4::from_translation(Vec3::new(0.0, 0.035, 0.185)) * turn(s.head);
    put(Thing::HareHead, head, coat);
    let ears = head * Mat4::from_translation(Vec3::new(0.0, 0.058, 0.025));
    put(Thing::HareEars, ears * turn(-1.45 * s.ears), coat);
    for side in [-1.0, 1.0] {
        let fold = 1.0 - 0.38 * s.tucked;
        let legs = Mat4::from_scale(Vec3::new(1.0, fold, 1.0));
        let hind = hips * Mat4::from_translation(Vec3::new(side * 0.052, 0.0, -0.035));
        put(Thing::HareHind, hind * turn(s.hind) * legs, coat);
        let fore = body * Mat4::from_translation(Vec3::new(side * 0.030, -0.030, 0.150));
        put(Thing::HareFore, fore * turn(s.fore - s.tip) * legs, coat);
    }
}

pub fn size_of(hare: &Hare, config: &ValleyConfig, minute: Minute) -> f32 {
    size_of_grams(hare.grams(config, minute))
}

pub fn size_of_grams(grams: i32) -> f32 {
    (grams as f32 / GROWN_GRAMS).cbrt()
}

/// What the hares are drawn with.
pub struct HareView<'a> {
    pub config: &'a ValleyConfig,
    pub half_cm: f32,
    pub display_minute: f64,
    /// Seconds of watching, which set the pace of the bounds however fast the valley runs.
    pub watched: f32,
    pub coat: [f32; 3],
    pub eye: Vec3,
}

pub fn draw_hares(
    hares: &Hares,
    view: &HareView<'_>,
    ground: &mut Ground<'_>,
    put: impl FnMut(u32, Thing, Mat4, [f32; 3]),
) {
    draw_on(hares, view, |x, z| ground.lay(x, z, 0.2), put);
}

/// `lay` is the ground at a place with its slope.
fn draw_on(
    hares: &Hares,
    view: &HareView<'_>,
    mut lay: impl FnMut(f32, f32) -> Mat4,
    mut put: impl FnMut(u32, Thing, Mat4, [f32; 3]),
) {
    let exact = view.display_minute * 60.0;
    let second = exact.floor() as i64;
    let part = (exact - exact.floor()) as f32;
    let minute = Minute(second.div_euclid(60));
    let metres = |cm: i32| (cm as f32 - view.half_cm) * 0.01;
    let next = hares.poses(view.config, second + 1);
    for ((hare, now), (_, next)) in hares.poses(view.config, second).zip(next) {
        let mut put = |thing, m, c| put(hare.id, thing, m, c);
        // Drawn with the trap it is in.
        if now.doing == Doing::Caught {
            continue;
        }
        let a = Vec3::new(metres(now.point.x.0), 0.0, metres(now.point.y.0));
        if (a - view.eye * Vec3::new(1.0, 0.0, 1.0)).length() > DRAW_M {
            continue;
        }
        let b = Vec3::new(metres(next.point.x.0), 0.0, metres(next.point.y.0));
        let at = a.lerp(b, part);
        let near = (at - view.eye).length() <= JOINTED_M;
        let mut yaw = way(&now, &next);
        // It turns, sits up and gets going over the two seconds round a change.
        let round = near.then(|| {
            let pose = |second| hares.pose(view.config, hare, second);
            (pose(second - 1), pose(second + 2))
        });
        if let Some((before, later)) = &round {
            let lean = |other: f32| (other - yaw + PI).rem_euclid(TAU) - PI;
            yaw += 0.5 * (lean(way(before, &now)) * (1.0 - part) + lean(way(&next, later)) * part);
        }
        let size = size_of(hare, view.config, minute);
        let root = lay(at.x, at.z)
            * Mat4::from_scale_rotation_translation(
                Vec3::splat(size),
                Quat::from_rotation_y(yaw),
                Vec3::ZERO,
            );
        let Some((before, _)) = round else {
            put(Thing::HareFar, root, view.coat);
            continue;
        };
        let time = view.watched + visual_hash01(hare.id.wrapping_mul(977)) * 20.0;
        let held = |pose: &Pose| Stance::of(pose.doing, time);
        let stance = held(&before).mix(held(&next), part).mix(held(&now), 0.5);
        place_hare(root, &stance, view.coat, &mut put);
    }
}

/// Which way a hare faces in the second from `a` to `b`: where it goes, or some way of its own at
/// each place where it stays.
fn way(a: &Pose, b: &Pose) -> f32 {
    let (x, y) = (b.point.x.0 - a.point.x.0, b.point.y.0 - a.point.y.0);
    if x * x + y * y > 25 {
        (x as f32).atan2(y as f32)
    } else {
        visual_hash01(a.point.x.0 as u32 ^ (a.point.y.0 as u32).wrapping_mul(977)) * TAU
    }
}

/// A dead hare on its side with its middle at `at`, its head along `way`.
pub fn lying_dead(at: Mat4, way: f32) -> Mat4 {
    at * Mat4::from_rotation_y(way)
        * Mat4::from_translation(Vec3::Y * 0.065)
        * Mat4::from_rotation_z(PI * 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hare_changes_what_it_does_without_a_jump() {
        let land = crate::settings::RunSettings {
            world_km: 2,
            ..Default::default()
        };
        let config = land.to_valley_config().expect("valid");
        let state = valley_core::engine::create_valley(config).expect("valley");
        let config = &state.config;
        let hare = &state.hares.list[0];
        let half_cm = config.valley_size_cm.0 as f32 * 0.5;
        let mut one = state.hares.clone();
        one.list.truncate(1);
        let mut kinds = std::collections::BTreeSet::new();
        let day = 24 * 3_600;
        let doing = |s| state.hares.pose(config, hare, s).doing;
        let all: Vec<i64> = (1..day).filter(|&s| doing(s) != doing(s - 1)).collect();
        let rests = |s: &&i64| [doing(**s), doing(**s - 1)].contains(&Doing::Resting);
        let (some, few) = (all.iter().take(12), all.iter().filter(rests).take(4));
        for &change in some.chain(few) {
            let mut before: Option<Vec<Mat4>> = None;
            for k in -120..=120 {
                let at = change as f64 + f64::from(k) / 60.0;
                let p = state.hares.pose(config, hare, at.floor() as i64);
                kinds.insert(format!("{:?}", p.doing));
                let metres = |cm: i32| (cm as f32 - half_cm) * 0.01;
                let view = HareView {
                    config,
                    half_cm,
                    display_minute: at / 60.0,
                    watched: at as f32 % 100.0,
                    coat: TINT,
                    eye: Vec3::new(metres(p.point.x.0), 3.0, metres(p.point.y.0)),
                };
                let mut now = Vec::new();
                let level = |x: f32, z: f32| Mat4::from_translation(Vec3::new(x, 0.0, z));
                draw_on(&one, &view, level, |_, _, m, _| now.push(m));
                for (a, b) in now.iter().zip(before.iter().flatten()) {
                    // The nose of a hare that turns round goes 25 cm to each side.
                    let nose = Vec3::Z * 0.15;
                    let went = a.transform_point3(nose).distance(b.transform_point3(nose));
                    assert!(went < 0.10, "{:?} {k}: {went:.3} m", p.doing);
                }
                before = Some(now);
            }
        }
        assert!(kinds.len() >= 3, "{kinds:?}");
    }

    #[test]
    fn hares_are_white_in_midwinter_and_brown_in_midsummer() {
        let brown = SUMMER_COAT.to_array();
        assert_eq!(coat(0.75), WINTER_COAT.to_array());
        assert_eq!(coat(0.25), brown);
        // Half way through the change in autumn and in spring.
        for f in [0.64, 0.08] {
            assert!(coat(f)[0] > brown[0] + 0.1 && coat(f)[0] < WINTER_COAT.x - 0.1);
        }
        // No jump at the turn of the year.
        assert!((coat(0.999)[0] - coat(0.001)[0]).abs() < 0.01);
    }
}
