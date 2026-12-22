//! Jointed figures and their movements.
//!
//! A pose is a list of joint angles. Each task has a looping pose, `place_parts` turns a pose into one
//! matrix per body part, and `Animator` walks people to where the simulation has them and runs one
//! movement into the next.
//!
//! Everything is timed in simulated seconds, so at real time people move as in life and at a minute a
//! second sixty times as fast. A screen cannot show limbs going that fast, so `repeats_per_s` holds
//! them to a few repeats a second, more at each faster speed. Where people are is never held back.
//! Past `STILLS_ABOVE` a whole task is over between two frames, and the picture becomes a time-lapse:
//! a new still of everyone several times a second.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Quat, Vec3};
use valley_core::tasks::TaskKind;

use crate::geometry::ModelMeshData;
use crate::goods::{FUR, fish_mesh, meat_mesh, push_leaf, skin_mesh};
use crate::season::{
    BERRY_RED, HAIR_DARK, HUT_LOG, LEATHER_DARK, NUT_BROWN, ROCK_GREY, SHELTER_MAT, SKIN_TONE,
    TRUNK_BROWN, visual_hash01,
};

const THIGH: f32 = 0.43;
const SHIN: f32 = 0.45;
const UPPER_ARM: f32 = 0.29;
const FOREARM: f32 = 0.28;
const SPINE: f32 = 0.50;
const HIP_HALF: f32 = 0.09;
const SHOULDER_HALF: f32 = 0.20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Torso,
    Head,
    UpperArm,
    Forearm,
    Thigh,
    Shin,
    Axe,
    Spear,
    Basket,
    Sticks,
    Log,
    Cobble,
    /// A fish on a stick to hold over the fire.
    Skewer,
    /// Fish strung together by the gills.
    FishString,
    OneFish,
    Leaves,
    /// The same three with halves of hare.
    HareSkewer,
    HareString,
    OneHalf,
    /// A hare's skin hanging from the hand.
    Pelt,
}
pub const PARTS: [Part; 20] = [
    Part::Torso,
    Part::Head,
    Part::UpperArm,
    Part::Forearm,
    Part::Thigh,
    Part::Shin,
    Part::Axe,
    Part::Spear,
    Part::Basket,
    Part::Sticks,
    Part::Log,
    Part::Cobble,
    Part::Skewer,
    Part::FishString,
    Part::OneFish,
    Part::Leaves,
    Part::HareSkewer,
    Part::HareString,
    Part::OneHalf,
    Part::Pelt,
];

/// Joint angles in radians. Positive swings a limb forward or folds a joint shut. Pairs are
/// `[left, right]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Height of the hips above the ground for a 1.70 m person, or `None` to stand on the lower foot.
    pub hips: Option<f32>,
    pub lean: f32,
    pub twist: f32,
    pub head_pitch: f32,
    pub head_yaw: f32,
    pub hip: [f32; 2],
    pub hip_out: [f32; 2],
    pub knee: [f32; 2],
    pub shoulder: [f32; 2],
    pub arm_out: [f32; 2],
    pub elbow: [f32; 2],
}

const STANDING: Pose = Pose {
    hips: None,
    lean: 0.02,
    twist: 0.0,
    head_pitch: 0.0,
    head_yaw: 0.0,
    hip: [0.03, 0.03],
    hip_out: [0.06, 0.06],
    knee: [0.06, 0.06],
    shoulder: [0.05, 0.05],
    arm_out: [0.14, 0.14],
    elbow: [0.25, 0.25],
};

const KNEELING: Pose = Pose {
    hips: Some(0.46),
    hip: [0.10, 1.35],
    knee: [1.60, 1.40],
    ..STANDING
};

const CROSS_LEGGED: Pose = Pose {
    hips: Some(0.13),
    lean: 0.12,
    hip: [1.38, 1.38],
    hip_out: [0.85, 0.85],
    knee: [2.25, 2.25],
    shoulder: [0.55, 0.55],
    elbow: [0.85, 0.85],
    ..STANDING
};

impl Pose {
    fn mix(&self, to: &Pose, t: f32) -> Pose {
        let l = |a: f32, b: f32| a + (b - a) * t;
        let p = |a: [f32; 2], b: [f32; 2]| [l(a[0], b[0]), l(a[1], b[1])];
        Pose {
            hips: Some(l(self.hip_height(), to.hip_height())),
            lean: l(self.lean, to.lean),
            twist: l(self.twist, to.twist),
            head_pitch: l(self.head_pitch, to.head_pitch),
            head_yaw: l(self.head_yaw, to.head_yaw),
            hip: p(self.hip, to.hip),
            hip_out: p(self.hip_out, to.hip_out),
            knee: p(self.knee, to.knee),
            shoulder: p(self.shoulder, to.shoulder),
            arm_out: p(self.arm_out, to.arm_out),
            elbow: p(self.elbow, to.elbow),
        }
    }

    fn hip_height(&self) -> f32 {
        self.hips.unwrap_or_else(|| {
            let reach = |i: usize| {
                let down = THIGH * self.hip[i].cos() + SHIN * (self.hip[i] - self.knee[i]).cos();
                down * self.hip_out[i].cos()
            };
            reach(0).max(reach(1))
        })
    }

    /// Bends arm `i` so that its hand is `z` in front of the hips and `y` above the ground, or as
    /// near as it reaches.
    fn hand(mut self, i: usize, z: f32, y: f32) -> Self {
        let up = SPINE - 0.03;
        let (dz, dy) = (
            z - up * self.lean.sin(),
            y - self.hip_height() - up * self.lean.cos(),
        );
        let far = dz.hypot(dy).clamp(0.12, UPPER_ARM + FOREARM - 0.01);
        let cos = |a: f32, b: f32, c: f32| ((a * a + b * b - c * c) / (2.0 * a * b)).acos();
        self.elbow[i] = PI - cos(UPPER_ARM, FOREARM, far);
        self.shoulder[i] = self.lean + dz.atan2(-dy) - cos(UPPER_ARM, far, FOREARM);
        self
    }
}

/// How far a hand is to the left, how far in front and how high, in metres from between the feet.
type Spot = (f32, f32, f32);

impl Pose {
    /// As `hand`, but also to the side. For a body that is not twisted.
    fn reach(mut self, i: usize, (x, z, y): Spot) -> Self {
        let side = if i == 0 { 1.0 } else { -1.0 };
        let (s, c) = self.lean.sin_cos();
        let up = SPINE - 0.03;
        let (sz, sy) = (up * s, self.hip_height() + up * c);
        // From the shoulder, along the spine and out in front of the chest.
        let (dz, dy, dx) = (z - sz, y - sy, x - side * SHOULDER_HALF);
        let (along, front) = (dy * c + dz * s, dz * c - dy * s);
        self.arm_out[i] = side * dx.atan2(-along);
        let along = -dx.hypot(along);
        self.hand(i, along * s + front * c + sz, along * c - front * s + sy)
    }
}

/// What a person has with them, which changes how they move and what they hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Carrying {
    pub wood: bool,
    pub log: bool,
    /// Berries or nuts.
    pub food: bool,
    pub fish: bool,
    pub hare: bool,
    /// Raw skins on the way home.
    pub skins: bool,
    /// Takes the skin off a hare.
    pub skinning: bool,
    /// Rubs a skin soft.
    pub rubbing: bool,
    pub leaves: bool,
    /// Cooks on a spit, not on a stick in the hand.
    pub spit: bool,
    /// What they build is laid on the ground.
    pub low: bool,
    pub axe: bool,
}

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0 to 1 and back over `from..to`, flat at 1 for the middle of it.
fn pulse(t: f32, from: f32, to: f32) -> f32 {
    let ramp = (to - from) * 0.35;
    ease((t - from) / ramp) * ease((to - t) / ramp)
}

/// How far through its movements a figure is.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Motion {
    /// Walking, or stepping from one plant to the next.
    pub moving: bool,
    /// Repeats of the task's movement so far, and how many a second are being shown.
    pub cycle: f32,
    pub rate: f32,
    /// Strides so far and the length of one (two steps), in metres for a 1.70 m person.
    pub strides: f32,
    pub stride: f32,
}

/// Hip and knee angles that put the foot `z` in front of the hip with the knee bent by `knee`.
fn leg_to(z: f32, knee: f32) -> [f32; 2] {
    let (down, back) = (THIGH + SHIN * knee.cos(), SHIN * knee.sin());
    [(z / down.hypot(back)).asin() + back.atan2(down), knee]
}

/// The foot on the ground goes back exactly as fast as the body goes forward, so it does not slide.
fn walking(m: Motion, carrying: Carrying) -> Pose {
    let reach = m.stride * 0.25;
    let leg = |phase: f32| {
        let p = (m.strides + phase).rem_euclid(1.0) * 2.0;
        if p < 1.0 {
            (reach * (1.0 - 2.0 * p), 0.06)
        } else {
            let lift = (0.65 * m.stride).min(1.0) * ((p - 1.0) * PI).sin();
            (reach * (2.0 * ease(p - 1.0) - 1.0), 0.06 + lift)
        }
    };
    let (left, right) = (leg(0.0), leg(0.5));
    let (hip, knee) = {
        let (l, r) = (leg_to(left.0, left.1), leg_to(right.0, right.1));
        ([l[0], r[0]], [l[1], r[1]])
    };
    // Arms swing against the legs.
    let s = (left.0 - right.0) * 1.15;
    let mut p = Pose {
        lean: 0.07,
        twist: 0.2 * s,
        hip,
        knee,
        shoulder: [-0.45 * s, 0.45 * s],
        elbow: [0.35 - 0.15 * s, 0.35 + 0.15 * s],
        ..STANDING
    };
    if carrying.wood {
        // Leaning into a back load with both hands on the straps.
        p.lean = 0.30;
        p.head_pitch = -0.20;
        p.shoulder = [0.55, 0.55];
        p.elbow = [2.0, 2.0];
    } else if carrying.log {
        p.lean = 0.12;
        p.shoulder[1] = 1.15;
        p.elbow[1] = 2.1;
    } else if carrying.food {
        // A basket held on the left hip.
        p.shoulder[0] = 0.15;
        p.arm_out[0] = 0.5;
        p.elbow[0] = 1.2;
    } else if carrying.leaves {
        // Both arms round a bundle.
        p.lean = -0.04;
        p.arm_out = [0.10, 0.10];
        p = p.hand(0, 0.36, 1.02).hand(1, 0.36, 1.02);
    }
    p
}

fn standing(c: f32) -> Pose {
    let a = c * TAU;
    let shift = (a * 2.0).sin();
    Pose {
        lean: 0.02 + 0.012 * (a * 5.0).sin(),
        head_yaw: 0.55 * a.sin(),
        hip: [0.03 + 0.05 * shift, 0.03 - 0.05 * shift],
        knee: [
            0.06 + 0.12 * shift.max(0.0),
            0.06 + 0.12 * (-shift).max(0.0),
        ],
        elbow: [0.30, 0.22 + 0.1 * shift],
        ..STANDING
    }
}

/// How someone at rest sits, which they change every few minutes.
fn seat_style(c: f32, id: usize) -> u32 {
    let spell = (c / 12.0) as u32;
    (visual_hash01((id as u32 * 7_919) ^ (spell * 104_729)) * 3.0) as u32
}

fn resting(c: f32, id: usize) -> Pose {
    let a = c * TAU;
    let breath = 0.02 * (a * 5.0).sin();
    let look = 0.5 * a.sin();
    // Hands are rubbed for part of the time.
    let rub = 0.12 * (a * 14.0).sin() * pulse(c.fract(), 0.1, 0.5);
    match seat_style(c, id) {
        0 => Pose {
            lean: 0.12 + breath,
            head_yaw: look,
            ..CROSS_LEGGED
        },
        // Squatting, rubbing hands.
        1 => Pose {
            hips: Some(0.22),
            lean: 0.35 + breath,
            head_pitch: -0.2,
            head_yaw: look * 0.6,
            hip: [2.05, 2.05],
            hip_out: [0.28, 0.28],
            knee: [2.45, 2.45],
            shoulder: [1.0, 1.0],
            arm_out: [-0.18, -0.18],
            elbow: [0.75 + rub, 0.75 - rub],
            ..STANDING
        },
        // Sitting with arms round drawn-up knees.
        _ => Pose {
            hips: Some(0.13),
            lean: 0.22 + breath,
            head_yaw: look,
            hip: [2.1, 2.1],
            hip_out: [0.12, 0.12],
            knee: [2.15, 2.15],
            shoulder: [1.15, 1.15],
            arm_out: [-0.25, -0.25],
            elbow: [0.45, 0.45],
            ..STANDING
        },
    }
}

/// Crouched at a low bush: one hand into the leaves, then down to the basket, turn about.
fn picking(c: f32, id: usize) -> Pose {
    let side = |phase: f32| pulse((c + phase).fract(), 0.05, 0.75);
    let (l, r) = (side(0.0), side(0.5));
    let base = if id.is_multiple_of(2) {
        Pose {
            lean: 0.45,
            ..KNEELING
        }
    } else {
        Pose {
            lean: 0.85,
            hip: [0.35, 0.25],
            hip_out: [0.16, 0.16],
            knee: [0.55, 0.45],
            ..STANDING
        }
    };
    Pose {
        head_pitch: 0.10,
        twist: 0.16 * (l - r),
        shoulder: [0.45 + 0.95 * l, 0.45 + 0.95 * r],
        arm_out: [0.35 - 0.3 * l, 0.35 - 0.3 * r],
        elbow: [1.25 - 0.95 * l, 1.25 - 0.95 * r],
        ..base
    }
}

/// Reaching up into hazel branches, then dropping nuts into a basket at the waist.
fn nutting(c: f32) -> Pose {
    let c = c.fract();
    let up = pulse(c, 0.0, 0.62);
    let tug = up * 0.10 * (c * TAU * 4.0).sin();
    Pose {
        lean: 0.02 - 0.08 * up,
        head_pitch: 0.15 - 0.60 * up,
        shoulder: [0.35 + 1.0 * up, 0.45 + 2.15 * up + tug],
        arm_out: [0.25, 0.22 - 0.1 * up],
        elbow: [1.35 - 0.2 * up, 1.35 - 1.1 * up],
        ..STANDING
    }
}

/// Stooping for a stick and tucking it under the left arm.
fn gathering_wood(c: f32) -> Pose {
    let c = c.fract();
    let down = pulse(c, 0.05, 0.62);
    let tuck = pulse(c, 0.58, 0.95);
    Pose {
        lean: 0.06 + 1.05 * down,
        twist: 0.3 * tuck,
        head_pitch: 0.2 * down,
        hip: [0.05 + 0.65 * down, 0.05 + 0.45 * down],
        knee: [0.10 + 0.95 * down, 0.10 + 0.75 * down],
        shoulder: [0.35, 0.20 + 1.0 * down + 0.6 * tuck],
        arm_out: [0.15, 0.12 - 0.5 * tuck],
        elbow: [1.6, 0.25 + 1.4 * tuck],
        ..STANDING
    }
}

/// A two-handed sideways axe swing into a trunk, with a breather after every dozen strokes.
fn chopping(c: f32) -> Pose {
    if c.rem_euclid(15.0) >= 12.0 {
        return Pose {
            shoulder: [0.35, 0.45],
            elbow: [0.9, 0.8],
            ..standing(c / 6.0)
        };
    }
    let c = c.fract();
    // Wind up slowly, strike fast, rest the blade a moment.
    let back = if c < 0.58 {
        ease(c / 0.58)
    } else {
        1.0 - ((c - 0.58) / 0.10).clamp(0.0, 1.0).powi(2)
    };
    Pose {
        lean: 0.28 - 0.14 * back,
        twist: 0.30 - 1.15 * back,
        head_yaw: 0.75 * back - 0.2,
        hip: [0.32, 0.02],
        hip_out: [0.20, 0.20],
        knee: [0.40, 0.18 + 0.12 * back],
        shoulder: [1.05 + 0.35 * back, 1.00 + 0.55 * back],
        arm_out: [-0.45, -0.25 + 0.45 * back],
        elbow: [0.45 + 0.25 * back, 0.50 + 0.75 * back],
        ..STANDING
    }
}

/// Cross-legged, striking a stone core held in the lap. Looks it over after every nine strikes.
fn knapping(c: f32) -> Pose {
    let turn = c.rem_euclid(14.0);
    let strike = (c * TAU).sin().max(0.0) * f32::from(u8::from(turn < 9.0));
    let look = pulse(turn, 9.0, 14.0);
    Pose {
        lean: 0.30 - 0.10 * look,
        head_pitch: 0.42 - 0.15 * look,
        shoulder: [0.70 + 0.45 * look, 0.85 + 0.30 * strike],
        arm_out: [-0.20, -0.10],
        elbow: [1.30 + 0.25 * look, 1.05 + 0.75 * strike],
        ..CROSS_LEGGED
    }
}

/// Shortest time on screen a fisher's thrust may take, and how long one takes in life.
const THRUST_S: f32 = 0.22;
const THRUST_LIFE_S: f32 = 1.6;

/// Standing still in the water with the spear ready, watching. One thrust ends each long wait.
fn spear_fishing(c: f32, rate: f32) -> Pose {
    let a = c * TAU;
    let length = (THRUST_LIFE_S * rhythm(Some(TaskKind::Fish)).0)
        .max(THRUST_S * rate)
        .min(0.5);
    let c = (c.fract() - (1.0 - length)) / length;
    // Drawn back a little, driven down fast, held, then slowly up again.
    let draw = pulse(c, 0.0, 0.34);
    let stab = ease((c - 0.26) / 0.12) * ease((1.0 - c) / 0.45);
    let sway = (a * 2.0).sin();
    Pose {
        lean: 0.14 + 0.012 * (a * 18.0).sin() - 0.10 * draw + 0.48 * stab,
        twist: -0.35 - 0.10 * draw + 0.65 * stab,
        head_pitch: 0.38,
        head_yaw: 0.35 - 0.5 * stab + 0.16 * (a * 3.0).sin(),
        hip: [0.24 + 0.03 * sway + 0.32 * stab, -0.05 - 0.03 * sway],
        hip_out: [0.12, 0.12],
        knee: [
            0.26 + 0.06 * sway.max(0.0) + 0.40 * stab,
            0.14 + 0.06 * (-sway).max(0.0),
        ],
        shoulder: [0.60, 1.35 + 0.20 * draw + 0.10 * stab],
        arm_out: [0.35, 0.30],
        elbow: [0.70, 1.75 + 0.15 * draw - 1.45 * stab],
        ..STANDING
    }
}

/// Kneeling at the edge and lifting water in cupped hands.
fn drinking(c: f32) -> Pose {
    let c = c.fract();
    let sip = pulse(c, 0.45, 0.95);
    Pose {
        hips: Some(0.44),
        lean: 1.00 - 0.60 * sip,
        head_pitch: 0.15 + 0.20 * sip,
        shoulder: [0.95 + 0.15 * sip, 0.95 + 0.15 * sip],
        arm_out: [-0.28, -0.28],
        elbow: [0.15 + 1.95 * sip, 0.15 + 1.95 * sip],
        ..KNEELING
    }
}

/// Hand over hand, one going out while the other comes back.
fn by_turns(c: f32) -> [f32; 2] {
    let s = (c * TAU).sin();
    [0.5 + 0.5 * s, 0.5 - 0.5 * s]
}

/// Kneeling at the end of a spit with the right hand on it, which gives it half a turn now and then.
fn turning_a_spit(c: f32) -> Pose {
    let a = c * TAU;
    let turn = pulse(c.fract(), 0.50, 0.90);
    let grip = 0.03 * turn;
    let p = Pose {
        lean: 0.14 + 0.012 * (a * 3.0).sin() + 0.05 * turn,
        head_pitch: 0.18,
        head_yaw: 0.20 * a.sin() * (1.0 - turn),
        arm_out: [0.05, -0.05],
        ..KNEELING
    };
    p.hand(0, 0.30, 0.52)
        .hand(1, 0.46, 0.79 - 0.02 * turn + grip * (c * TAU * 6.0).sin())
}

/// Squatting at the fire with a fish on a stick held out over it, turned now and then.
fn cooking(c: f32) -> Pose {
    let a = c * TAU;
    let turn = pulse(c.fract(), 0.55, 0.85);
    let p = Pose {
        lean: 0.30 + 0.015 * (a * 3.0).sin(),
        head_pitch: 0.24,
        head_yaw: 0.18 * a.sin() * (1.0 - turn),
        hip: [2.05, 2.05],
        hip_out: [0.22, 0.22],
        knee: [2.45, 2.45],
        arm_out: [-0.05, -0.18],
        ..STANDING
    };
    // Both hands on the stick, the right in front.
    p.hand(0, 0.36, 0.50).hand(1, 0.52, 0.50 + 0.03 * turn)
}

/// Taking a fish off the string in the left hand and hanging it over the top pole of a rack.
fn hanging(c: f32) -> Pose {
    let c = c.fract();
    let take = pulse(c, 0.0, 0.34);
    let up = pulse(c, 0.36, 0.98);
    let rest = 1.0 - take.max(up);
    let p = Pose {
        lean: 0.03 + 0.10 * take + 0.03 * up,
        twist: 0.35 * take,
        head_pitch: 0.10 + 0.25 * take - 0.12 * up,
        head_yaw: 0.25 * take,
        arm_out: [0.22, 0.05 - 0.35 * take],
        ..STANDING
    };
    p.hand(0, 0.14, 0.88).hand(
        1,
        0.26 * rest + 0.24 * take + 0.50 * up,
        1.05 * rest + 0.86 * take + 1.44 * up,
    )
}

/// Setting a pole in place and binding it, one hand holding while the other winds. What is `low` is
/// done on the knees.
fn building(c: f32, low: bool) -> Pose {
    let c = c.fract();
    let set = pulse(c, 0.0, 0.40);
    let wind = pulse(c, 0.42, 0.98);
    let round = Vec3::new((c * TAU * 6.0).cos(), (c * TAU * 6.0).sin(), 0.0) * wind;
    if low {
        let p = Pose {
            lean: 0.75 + 0.12 * set,
            head_pitch: 0.10,
            arm_out: [0.12, 0.0],
            ..KNEELING
        };
        return p.hand(0, 0.56 + 0.10 * set, 0.24).hand(
            1,
            0.56 + 0.10 * set + 0.05 * round.x,
            0.26 + 0.06 * round.y,
        );
    }
    let p = Pose {
        lean: 0.16 + 0.14 * set,
        head_pitch: 0.28,
        hip: [0.35 + 0.15 * set, 0.12 + 0.15 * set],
        knee: [0.40 + 0.20 * set, 0.30 + 0.20 * set],
        arm_out: [0.02, -0.06],
        ..STANDING
    };
    let y = 0.92 - 0.12 * set;
    p.hand(0, 0.44, y - 0.05)
        .hand(1, 0.44 + 0.05 * round.x, y + 0.06 * round.y)
}

/// Bending to the scattered sticks, picking up an armful and laying it down again in line.
fn tidying(c: f32) -> Pose {
    let c = c.fract();
    let pick = pulse(c, 0.0, 0.46);
    let lay = pulse(c, 0.50, 0.98);
    let down = pick.max(lay);
    let p = Pose {
        lean: 0.12 + 0.80 * down,
        twist: 0.45 * lay - 0.15 * pick,
        head_pitch: 0.10 * down,
        hip: [0.10 + 0.95 * down, 0.10 + 0.75 * down],
        knee: [0.15 + 1.35 * down, 0.15 + 1.25 * down],
        arm_out: [0.05, 0.05],
        ..STANDING
    };
    let y = 0.95 - 0.70 * down;
    p.hand(0, 0.32 + 0.22 * down, y)
        .hand(1, 0.32 + 0.22 * down, y)
}

/// Kneeling to spread leaves, patting them down.
fn laying_leaves(c: f32) -> Pose {
    let [l, r] = by_turns(c);
    let p = Pose {
        lean: 0.78,
        head_pitch: 0.10,
        arm_out: [0.10 + 0.25 * l, 0.10 + 0.25 * r],
        ..KNEELING
    };
    p.hand(0, 0.45 + 0.20 * l, 0.16 + 0.10 * r)
        .hand(1, 0.45 + 0.20 * r, 0.16 + 0.10 * l)
}

/// Kneeling over a skin or a hare, one hand holding it and the other drawing a sharp stone over it.
fn scraping(c: f32) -> Pose {
    let stroke = 0.5 - 0.5 * (c * TAU).cos();
    let p = Pose {
        lean: 1.26 + 0.05 * stroke,
        head_pitch: 0.10,
        ..KNEELING
    };
    // Pressed down on the way back, lifted on the way out.
    let lift = 0.03 * (c * TAU).sin().max(0.0);
    p.reach(0, (0.13, 0.52, 0.06))
        .reach(1, (-0.02, 0.38 + 0.19 * stroke, 0.08 + lift))
}

/// Sitting with a skin between the hands, one going up as the other goes down.
fn rubbing(c: f32) -> Pose {
    let [l, r] = by_turns(c);
    let p = Pose {
        lean: 0.20,
        head_pitch: 0.22,
        arm_out: [-0.10, -0.10],
        ..CROSS_LEGGED
    };
    p.hand(0, 0.36, 0.42 + 0.10 * l)
        .hand(1, 0.36, 0.42 + 0.10 * r)
}

/// How far round the fish on a spit are: half a turn at a time.
pub fn roast_turn(c: f32) -> f32 {
    (c.floor() + ease((c.fract() - 0.55) / 0.30)) * PI
}

fn eating(c: f32) -> Pose {
    let bite = pulse(c.fract(), 0.2, 0.75);
    Pose {
        lean: 0.18,
        head_pitch: 0.25 - 0.15 * bite,
        shoulder: [0.60, 0.55 + 0.45 * bite],
        arm_out: [0.0, 0.05 - 0.3 * bite],
        elbow: [1.20, 0.95 + 1.30 * bite],
        ..CROSS_LEGGED
    }
}

/// On one side with knees drawn up; the renderer lays the whole figure down.
fn sleeping(c: f32) -> Pose {
    Pose {
        hips: Some(THIGH + SHIN),
        lean: 0.18 + 0.02 * (c * TAU).sin(),
        head_pitch: 0.2,
        hip: [0.75, 0.55],
        // On the left side, with the upper leg and arm let down on the lower ones.
        hip_out: [0.0, -0.26],
        knee: [1.15, 0.95],
        shoulder: [0.9, 0.8],
        arm_out: [0.0, -0.75],
        elbow: [1.5, 1.2],
        ..STANDING
    }
}

/// Riding on a parent's back.
fn carried(c: f32) -> Pose {
    Pose {
        hips: Some(0.0),
        lean: 0.12,
        head_yaw: 0.5 * (c * TAU).sin(),
        hip: [1.25, 1.25],
        hip_out: [0.50, 0.50],
        knee: [1.20, 1.20],
        shoulder: [1.35, 1.35],
        arm_out: [-0.15, -0.15],
        elbow: [0.60, 0.60],
        ..STANDING
    }
}

/// How often a task's movement repeats in life, a second, and how lively it may look when sped up,
/// where 1 is hard work and someone sitting still stays the calmest.
fn rhythm(task: Option<TaskKind>) -> (f32, f32) {
    match task {
        Some(TaskKind::Pick) => (0.35, 1.0),
        Some(TaskKind::Nuts | TaskKind::Store) => (0.28, 1.0),
        Some(TaskKind::Gather) => (0.22, 1.0),
        Some(TaskKind::Cut) => (0.50, 1.0),
        Some(TaskKind::Make) => (1.10, 1.0),
        Some(TaskKind::Lay) => (0.45, 1.0),
        Some(TaskKind::Leaves) => (0.30, 1.0),
        Some(TaskKind::Hang | TaskKind::Tidy) => (0.20, 1.0),
        Some(TaskKind::Build | TaskKind::Trap) => (0.35, 1.0),
        Some(TaskKind::Skins) => (0.80, 1.0),
        // The stick is turned a few times a minute.
        Some(TaskKind::Cook) => (0.06, 0.3),
        Some(TaskKind::EatStore | TaskKind::Drink) => (0.28, 0.7),
        // A thrust every minute and a half: a few fish an hour is a good catch.
        Some(TaskKind::Fish) => (0.011, 0.2),
        Some(TaskKind::Sleep) => (0.22, 0.25),
        Some(TaskKind::Rest | TaskKind::Carried | TaskKind::Walk) | None => (0.045, 0.2),
    }
}

/// Repeats a second to show of a movement that takes `hz` a second in life, at `pace` simulated
/// seconds a second. True to the speed until the eye would lose it; from there three a second at
/// 1 min/s, five at 10 min/s and seven at 1 hr/s, times `calm`.
pub fn repeats_per_s(pace: f32, (hz, calm): (f32, f32)) -> f32 {
    let most = (2.2 * pace.max(1.0).log10() - 0.9).clamp(1.0, 8.0);
    (hz * pace).min((most * calm).max(hz))
}

/// Largest part of a repeat between two frames. More than this and it would seem to run backwards.
const MOST_A_FRAME: f32 = 0.2;

/// The pose for `task` at a moment of its movement.
pub fn pose_for(task: Option<TaskKind>, m: Motion, id: usize, with: Carrying) -> Pose {
    if m.moving && task != Some(TaskKind::Carried) {
        return walking(m, with);
    }
    let c = m.cycle;
    match task {
        Some(TaskKind::Sleep) => sleeping(c),
        Some(TaskKind::Rest) => resting(c, id),
        Some(TaskKind::Pick) => picking(c, id),
        Some(TaskKind::Nuts | TaskKind::Store) => nutting(c),
        Some(TaskKind::Fish) => spear_fishing(c, m.rate),
        Some(TaskKind::Drink) => drinking(c),
        Some(TaskKind::Gather) => gathering_wood(c),
        Some(TaskKind::Cut) => chopping(c),
        Some(TaskKind::Make) => knapping(c),
        Some(TaskKind::Cook) if with.spit => turning_a_spit(c),
        Some(TaskKind::Cook) => cooking(c),
        Some(TaskKind::Hang) => hanging(c),
        Some(TaskKind::Build) => building(c, with.low),
        Some(TaskKind::Trap) if with.skinning => scraping(c),
        Some(TaskKind::Trap) => building(c, true),
        Some(TaskKind::Skins) if with.rubbing => rubbing(c),
        Some(TaskKind::Skins) => scraping(c),
        Some(TaskKind::Tidy) => tidying(c),
        Some(TaskKind::Lay) => laying_leaves(c),
        Some(TaskKind::Leaves) => nutting(c),
        Some(TaskKind::EatStore) => eating(c),
        Some(TaskKind::Carried) => carried(c),
        Some(TaskKind::Walk) | None => standing(c),
    }
}

/// What the hands and back hold during a task.
fn props(task: Option<TaskKind>, moving: bool, cycle: f32, with: Carrying) -> Vec<Held> {
    let mut out = Vec::new();
    let working = !moving;
    // Raw fish and raw hare are cooked and hung together: the fish is what shows.
    let or_hare = |fish: Part, hare: Part| if with.hare && !with.fish { hare } else { fish };
    match task {
        Some(TaskKind::Cut) => out.push(Held::RightHand(Part::Axe)),
        Some(TaskKind::Fish) => out.push(Held::RightHand(Part::Spear)),
        Some(TaskKind::Make) if working => {
            out.push(Held::RightHand(Part::Cobble));
            out.push(Held::LeftHand(Part::Cobble));
        }
        Some(TaskKind::Pick) if working => out.push(Held::Ground(Part::Basket)),
        Some(TaskKind::Pick | TaskKind::Nuts | TaskKind::Store) => {
            out.push(Held::Hip(Part::Basket))
        }
        Some(TaskKind::Gather) => out.push(Held::LeftHand(Part::Sticks)),
        Some(TaskKind::Cook) if working && !with.spit => {
            out.push(Held::Between(or_hare(Part::Skewer, Part::HareSkewer)));
        }
        Some(TaskKind::Hang) if working => {
            out.push(Held::Below(0, or_hare(Part::FishString, Part::HareString)));
            // On its way up to the pole.
            if (0.20..0.70).contains(&cycle.fract()) {
                out.push(Held::Below(1, or_hare(Part::OneFish, Part::OneHalf)));
            }
        }
        Some(TaskKind::Trap) if working && with.skinning => {
            out.push(Held::RightHand(Part::Cobble));
        }
        Some(TaskKind::Skins) if working && with.rubbing => out.push(Held::Between(Part::Pelt)),
        Some(TaskKind::Skins) if working => out.push(Held::RightHand(Part::Cobble)),
        Some(TaskKind::Tidy) if working && (0.24..0.72).contains(&cycle.fract()) => {
            out.push(Held::Between(Part::Sticks));
        }
        Some(TaskKind::Walk) => {
            if with.log {
                out.push(Held::Shoulder(Part::Log));
            }
            if with.wood {
                out.push(Held::Back(Part::Sticks));
            } else if with.food {
                out.push(Held::Hip(Part::Basket));
            } else if with.leaves {
                out.push(Held::Between(Part::Leaves));
            }
            if with.skins && !with.wood && !with.leaves && !with.food {
                out.push(Held::Below(0, Part::Pelt));
            }
            if (with.fish || with.hare) && !with.wood {
                out.push(Held::Below(1, or_hare(Part::FishString, Part::HareString)));
            } else if with.axe && !with.log && !with.wood && !with.leaves {
                out.push(Held::RightHand(Part::Axe));
            }
        }
        _ => {}
    }
    out
}

enum Held {
    RightHand(Part),
    LeftHand(Part),
    /// Straight down from hand 0 or 1.
    Below(usize, Part),
    /// Midway between the hands, turned as the body is.
    Between(Part),
    Hip(Part),
    Ground(Part),
    Back(Part),
    Shoulder(Part),
}

/// Calls `put` with the matrix of every body part and prop. `root` stands the figure at its feet,
/// facing +Z, scaled so that 1.70 m is 1.
pub fn place_parts(
    pose: &Pose,
    root: Mat4,
    task: Option<TaskKind>,
    (moving, cycle): (bool, f32),
    with: Carrying,
    head_scale: f32,
    mut put: impl FnMut(Part, Mat4),
) {
    let at = Mat4::from_translation;
    let hips = root * at(Vec3::Y * pose.hip_height());
    let torso = hips * Mat4::from_rotation_y(pose.twist) * Mat4::from_rotation_x(pose.lean);
    put(Part::Torso, torso);
    let neck = torso * at(Vec3::new(0.0, SPINE + 0.06, 0.0));
    let head_turn = Mat4::from_rotation_y(pose.head_yaw)
        * Mat4::from_rotation_x(pose.head_pitch - pose.lean * 0.6);
    put(
        Part::Head,
        neck * head_turn * Mat4::from_scale(Vec3::splat(head_scale)),
    );
    let mut hands = [Mat4::IDENTITY; 2];
    for i in 0..2 {
        let side = if i == 0 { 1.0 } else { -1.0 };
        let thigh = hips
            * at(Vec3::new(side * HIP_HALF, 0.0, 0.0))
            * Mat4::from_rotation_z(side * pose.hip_out[i])
            * Mat4::from_rotation_x(-pose.hip[i]);
        put(Part::Thigh, thigh);
        let shin = thigh * at(Vec3::Y * -THIGH) * Mat4::from_rotation_x(pose.knee[i]);
        put(Part::Shin, shin);
        let upper = torso
            * at(Vec3::new(side * SHOULDER_HALF, SPINE - 0.03, 0.0))
            * Mat4::from_rotation_z(side * pose.arm_out[i])
            * Mat4::from_rotation_x(-pose.shoulder[i]);
        put(Part::UpperArm, upper);
        let fore = upper * at(Vec3::Y * -UPPER_ARM) * Mat4::from_rotation_x(-pose.elbow[i]);
        put(Part::Forearm, fore);
        hands[i] = fore * at(Vec3::Y * -FOREARM);
    }
    let palm = |i: usize| (root.inverse() * hands[i]).transform_point3(Vec3::ZERO);
    for held in props(task, moving, cycle, with) {
        match held {
            Held::Below(i, p) => put(p, root * at(palm(i))),
            Held::Between(p) => {
                let turn = Mat4::from_rotation_y(pose.twist);
                put(p, root * at((palm(0) + palm(1)) * 0.5) * turn);
            }
            Held::LeftHand(p) => put(p, hands[0]),
            Held::RightHand(p) => put(p, hands[1]),
            Held::Hip(p) => put(p, hips * at(Vec3::new(0.27, 0.0, 0.08))),
            Held::Ground(p) => put(p, root * at(Vec3::new(0.42, 0.0, 0.28))),
            Held::Back(p) => put(
                p,
                torso
                    * at(Vec3::new(0.0, 0.30, -0.24))
                    * Mat4::from_scale(Vec3::new(1.3, 2.4, 2.4)),
            ),
            Held::Shoulder(p) => put(p, torso * at(Vec3::new(-0.20, SPINE + 0.09, 0.0))),
        }
    }
}

/// Seconds a change of movement takes in life, and the least it takes on screen.
const BLEND_LIFE_S: f32 = 0.6;
const BLEND_S: f32 = 0.10;
/// Walking over to a spot, and hurrying after a route that has already set off, in metres a second.
const STROLL_MPS: f32 = 1.3;
const CATCH_UP_MPS: f32 = 1.8;
const SPEED_UP_MPS2: f32 = 1.6;
const TURN_RAD_S: f32 = 3.2;
/// Turns and short hops ease out over about this long on screen, however fast time runs.
const GLIDE_S: f32 = 0.045;
/// Simulated seconds a second above which people are shown as stills, and the time each still stays.
pub const STILLS_ABOVE: f32 = 2.0 * 3_600.0;
pub const STILL_S: f32 = 0.2;

/// Time since the last picture.
#[derive(Debug, Clone, Copy)]
pub struct Tick {
    /// Seconds of watching. None while paused.
    pub dt: f32,
    /// Simulated seconds in each of them.
    pub pace: f32,
    /// Put everyone where they are at once: a minute was stepped by hand.
    pub place: bool,
}

/// Where the simulation has someone, and what they are doing there.
#[derive(Debug, Clone, Copy)]
pub struct Goal {
    pub pos: Vec3,
    pub facing: Vec3,
    /// On a route, so `pos` itself moves.
    pub walking: bool,
    pub task: Option<TaskKind>,
    pub with: Carrying,
    pub carried_by: Option<usize>,
    /// Height against 1.70 m.
    pub height: f32,
    /// Walking speed against dry ground.
    pub ease: f32,
    /// Middle and doorway direction of the hut `pos` is in.
    pub hut: Option<(Vec3, Vec3)>,
}

/// Someone as shown.
#[derive(Debug, Clone, Copy)]
pub struct Figure {
    pub pos: Vec3,
    pub task: Option<TaskKind>,
    pub with: Carrying,
    pub carried_by: Option<usize>,
    pub motion: Motion,
    pub pose: Pose,
    /// 0 upright, 1 lying down.
    pub lying: f32,
    /// 0 on the ground at `left`, 1 on the carrier's back.
    pub riding: f32,
    pub left: Vec3,
    yaw: f32,
    speed: f32,
    hut: Option<(Vec3, Vec3)>,
    key: (Option<TaskKind>, bool, u32),
    from: Pose,
    blend: f32,
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

fn heading(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0.0, yaw.cos())
}

fn stride_at(mps: f32) -> f32 {
    (1.35 * (mps / 1.25).max(0.0).sqrt()).clamp(0.35, 1.65)
}

impl Figure {
    fn at(id: usize, to: &Goal) -> Self {
        let mut f = Self {
            pos: to.pos,
            task: to.task,
            with: to.with,
            carried_by: to.carried_by,
            motion: Motion {
                cycle: (id as f32 * 0.618_034).fract(),
                strides: (id as f32 * 0.381_966).fract(),
                stride: stride_at(1.25),
                ..Motion::default()
            },
            pose: STANDING,
            lying: 0.0,
            riding: 0.0,
            left: to.pos,
            yaw: 0.0,
            speed: 0.0,
            hut: None,
            key: (None, false, 0),
            from: STANDING,
            blend: 1.0,
        };
        f.place(id, to);
        f
    }

    pub fn facing(&self) -> Vec3 {
        heading(self.yaw)
    }

    fn take(&mut self, to: &Goal) {
        self.task = to.task;
        self.with = to.with;
        self.carried_by = to.carried_by;
    }

    fn key(&self, id: usize) -> (Option<TaskKind>, bool, u32) {
        let style = match self.task {
            Some(TaskKind::Rest) => seat_style(self.motion.cycle, id),
            _ => u32::from(self.with.skinning) + 2 * u32::from(self.with.rubbing),
        };
        (self.task, self.motion.moving, style)
    }

    /// Exactly where they are, in the middle of what they are doing.
    fn place(&mut self, id: usize, to: &Goal) {
        self.take(to);
        self.pos = to.pos;
        self.left = to.pos;
        self.yaw = to.facing.x.atan2(to.facing.z);
        self.speed = if to.walking { 1.25 } else { 0.0 };
        self.hut = to.hut;
        self.motion.moving = to.walking;
        self.motion.stride = stride_at(1.25);
        self.lying = f32::from(u8::from(to.task == Some(TaskKind::Sleep)));
        self.riding = f32::from(u8::from(to.carried_by.is_some()));
        self.key = self.key(id);
        self.pose = pose_for(self.task, self.motion, id, self.with);
        self.blend = 1.0;
    }

    /// Someone goes in and out of a hut by its door.
    fn by_the_door(&mut self, to: &Goal) -> Vec3 {
        let out = |(middle, door): (Vec3, Vec3)| flat(self.pos - middle).dot(door);
        if let Some(hut) = self.hut
            && to.hut.is_none()
        {
            if out(hut) < 1.7 {
                return hut.0 + hut.1 * 2.0;
            }
            self.hut = None;
        }
        if let Some(hut) = to.hut
            && self.hut.is_none()
        {
            let step = hut.0 + hut.1 * 2.0;
            if flat(self.pos - step).length() > 0.4 {
                return step;
            }
            self.hut = to.hut;
        }
        to.pos
    }

    fn walk(&mut self, to: &Goal, tick: Tick, fires: &[Vec3]) {
        let s = tick.dt * tick.pace;
        let close_up = s < 0.5;
        let goal = if close_up {
            self.by_the_door(to)
        } else {
            self.hut = to.hut;
            to.pos
        };
        let way = flat(goal - self.pos);
        let dist = way.length();
        let mut dir = way.normalize_or(to.facing);
        if close_up {
            // Round a fire, not through it.
            for fire in fires {
                let rel = flat(*fire - self.pos);
                let ahead = rel.dot(dir);
                let aside = rel - dir * ahead;
                if ahead > 0.0 && ahead < dist.min(3.0) && aside.length() < 1.2 {
                    let away = -aside.normalize_or(Vec3::Y.cross(dir));
                    let bend = (1.2 - aside.length()) / ahead.max(0.5);
                    dir = (dir + away * bend).normalize_or(dir);
                }
            }
        }
        // A quarter of a metre is not worth getting up for.
        let near = if self.motion.moving { 0.04 } else { 0.25 };
        let moving = to.walking || dist > near;
        let look = if moving && dist > 0.05 {
            dir
        } else {
            to.facing
        };
        let turn = (look.x.atan2(look.z) - self.yaw + PI).rem_euclid(TAU) - PI;
        let glide = 1.0 - (-tick.dt / GLIDE_S).exp();
        let most = TURN_RAD_S * s;
        self.yaw += (turn * glide).clamp(-most, most);

        let before = self.pos;
        if moving {
            let mut top = if to.walking { CATCH_UP_MPS } else { STROLL_MPS } * to.ease;
            if close_up {
                top *= turn.cos().max(0.1);
            }
            self.speed = (self.speed + SPEED_UP_MPS2 * s)
                .min(top)
                .min((2.0 * SPEED_UP_MPS2 * dist).sqrt());
            let mut step = (self.speed * s).min(dist);
            if !to.walking {
                step = step.min(dist * glide + 0.01);
            }
            self.pos += dir * step;
        } else {
            self.speed = 0.0;
        }
        self.motion.moving = moving;

        let went = flat(self.pos - before).length() / to.height.max(0.2);
        if went > 0.0 {
            let mps = went / s;
            let stride = stride_at(mps);
            let calm = 1.0 - (-tick.dt / 0.15).exp();
            self.motion.stride += (stride - self.motion.stride) * calm;
            let most = repeats_per_s(tick.pace, (mps / stride, 1.3)) * tick.dt;
            let most = if tick.pace > 1.5 { most } else { f32::INFINITY };
            self.motion.strides += (went / self.motion.stride).min(most).min(MOST_A_FRAME);
        }
    }

    fn step(&mut self, id: usize, to: &Goal, tick: Tick, fires: &[Vec3]) {
        if self.task != to.task {
            self.motion.cycle = (id as f32 * 0.618_034).fract() * 0.5;
        }
        self.take(to);
        self.walk(to, tick, fires);
        self.motion.rate = repeats_per_s(tick.pace, rhythm(self.task));
        if !self.motion.moving {
            self.motion.cycle += (self.motion.rate * tick.dt).min(MOST_A_FRAME);
        }
        let share = tick.dt / (BLEND_LIFE_S / tick.pace).max(BLEND_S);
        let toward = |from: f32, on: bool| {
            let step = share * 0.6;
            (from + if on { step } else { -step }).clamp(0.0, 1.0)
        };
        let still = !self.motion.moving;
        self.lying = toward(self.lying, still && self.task == Some(TaskKind::Sleep));
        self.riding = toward(self.riding, self.carried_by.is_some());
        let target = pose_for(self.task, self.motion, id, self.with);
        let key = self.key(id);
        if key != self.key {
            self.key = key;
            self.from = self.pose;
            self.blend = 0.0;
        }
        self.blend = (self.blend + share).min(1.0);
        self.pose = if self.blend < 1.0 {
            self.from.mix(&target, ease(self.blend))
        } else {
            target
        };
    }
}

/// Everyone as last shown.
#[derive(Debug, Default)]
pub struct Animator {
    people: std::collections::BTreeMap<usize, Figure>,
    still_age: f32,
}

impl Animator {
    pub fn get(&self, id: usize) -> Option<&Figure> {
        self.people.get(&id)
    }

    /// Start a new picture. `None` when nobody moves in it: while paused, and until the next still
    /// is due.
    pub fn begin(&mut self, tick: Tick) -> Option<Tick> {
        if tick.dt > 0.0 && tick.pace > STILLS_ABOVE {
            self.still_age += tick.dt;
            if self.still_age < STILL_S {
                return None;
            }
            self.still_age = 0.0;
            return Some(Tick {
                place: true,
                ..tick
            });
        }
        self.still_age = STILL_S;
        (tick.dt > 0.0 || tick.place).then_some(tick)
    }

    /// Move someone on. `tick` is what `begin` returned; someone new is put in place whatever it is.
    pub fn step(&mut self, id: usize, to: &Goal, tick: Option<Tick>, fires: &[Vec3]) {
        let Some(f) = self.people.get_mut(&id) else {
            self.people.insert(id, Figure::at(id, to));
            return;
        };
        match tick {
            Some(tick) if tick.place => {
                // Another moment of the same work.
                let m = &mut f.motion;
                m.cycle = m.cycle.floor()
                    + 1.0
                    + visual_hash01((id as u32 * 31) ^ (m.cycle.to_bits() >> 3));
                m.strides += 0.381_966;
                f.place(id, to);
            }
            Some(tick) => f.step(id, to, tick, fires),
            None => {}
        }
    }

    /// Keep someone carried with whoever carries them, for when they are put down.
    pub fn ride(&mut self, id: usize, carrier: usize) {
        let Some((pos, yaw)) = self.people.get(&carrier).map(|c| (c.pos, c.yaw)) else {
            return;
        };
        if let Some(f) = self.people.get_mut(&id) {
            if f.riding <= 0.0 {
                f.left = f.pos;
            }
            (f.pos, f.yaw) = (pos, yaw);
        }
    }

    pub fn keep(&mut self, alive: impl Fn(usize) -> bool) {
        self.people.retain(|id, _| alive(*id));
    }

    pub fn clear(&mut self) {
        self.people.clear();
    }
}

/// How far from the middle of a tree of this size someone with an axe stands: the reach of the axe,
/// and the trunk, which is 16 cm thick from its middle in a birch and 23 cm in a pine.
pub fn chop_reach_m(size: f32) -> f32 {
    0.80 + 0.19 * size
}

/// Which of the spots round their plant someone has got to. A few sticks are picked up at each, more
/// berries and nuts, and a tree is chopped from one side for minutes.
pub fn spell(task: Option<TaskKind>, cycle: f32) -> usize {
    let repeats = match task {
        Some(TaskKind::Gather) => 2.0,
        Some(TaskKind::Pick | TaskKind::Nuts) => 14.0,
        Some(TaskKind::Fish) => 3.0,
        _ => 150.0,
    };
    (cycle / repeats) as usize
}

/// Where someone stands to work at a plant, `reach` from its middle. Each spell is a bit further
/// round, so nobody walks through it. Returns the spot and the way to face.
pub fn work_spot(plant: Vec3, reach: f32, id: usize, spell: usize) -> (Vec3, Vec3) {
    let h = |k: u32| visual_hash01((id as u32 * 7_919) ^ k);
    let way = if h(1) < 0.5 { -1.0 } else { 1.0 };
    let a = h(2) * TAU + way * (spell as f32 * 0.8 + 0.3 * h(3 + spell as u32 * 104_729));
    let out = Vec3::new(a.sin(), 0.0, a.cos());
    (plant + out * reach, -out)
}

/// Lays a figure built upright down on its side, head along `-forward`.
pub fn lie_down(ground: Quat) -> Quat {
    ground * Quat::from_rotation_x(-PI * 0.5) * Quat::from_rotation_y(PI * 0.5)
}

const FRESH: [f32; 3] = [0.60, 0.66, 0.66];
const FRESH_HARE: [f32; 3] = [0.60, 0.25, 0.20];

/// A fish, or half a hare, with its tail at `tail` and its head along `way`; `side` is its flat side's
/// normal.
fn push_catch(
    m: &mut ModelMeshData,
    hare: bool,
    tail: Vec3,
    way: Vec3,
    side: Vec3,
    color: [f32; 3],
) {
    let turn = Mat4::from_cols(
        (-way).cross(side).extend(0.0),
        (-way).extend(0.0),
        side.extend(0.0),
        tail.extend(1.0),
    );
    let mesh = if hare { meat_mesh() } else { fish_mesh() };
    m.push_mesh(&mesh, turn, color);
}

/// Unit mesh for a part, with its joint at the origin and limbs hanging down -Y.
pub fn part_mesh(part: Part) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    const CLOTH: [f32; 3] = [1.0, 1.0, 1.0];
    const TINTED: f32 = 3.0;
    let v = Vec3::new;
    match part {
        Part::Torso => {
            m.push_blob(v(0.0, 0.02, 0.0), 0.165, 0.13, 0.125, 9, 5, CLOTH, TINTED);
            m.push_pole(
                v(0.0, -0.16, 0.0),
                v(0.0, 0.06, 0.0),
                0.19,
                0.155,
                9,
                CLOTH,
                TINTED,
            );
            m.push_pole(
                v(0.0, 0.05, 0.0),
                v(0.0, 0.42, 0.0),
                0.150,
                0.175,
                9,
                CLOTH,
                TINTED,
            );
            m.push_blob(v(0.0, 0.42, 0.0), 0.215, 0.10, 0.125, 9, 5, CLOTH, TINTED);
            m.push_pole(
                v(0.0, 0.05, 0.0),
                v(0.0, 0.11, 0.0),
                0.162,
                0.162,
                9,
                LEATHER_DARK,
                0.0,
            );
            m.push_pole(
                v(0.0, 0.48, 0.0),
                v(0.0, 0.60, 0.01),
                0.055,
                0.05,
                7,
                SKIN_TONE,
                0.0,
            );
        }
        Part::Head => {
            m.push_blob(
                v(0.0, 0.12, 0.015),
                0.088,
                0.125,
                0.105,
                10,
                7,
                SKIN_TONE,
                0.0,
            );
            m.push_blob(
                v(0.0, 0.155, -0.02),
                0.100,
                0.112,
                0.108,
                10,
                6,
                HAIR_DARK,
                0.0,
            );
            m.push_blob(
                v(0.0, 0.06, -0.07),
                0.085,
                0.11,
                0.055,
                8,
                5,
                HAIR_DARK,
                0.0,
            );
            m.push_blob(
                v(0.0, 0.11, 0.122),
                0.014,
                0.024,
                0.018,
                5,
                3,
                SKIN_TONE,
                0.0,
            );
        }
        Part::UpperArm => {
            m.push_blob(v(0.0, -0.01, 0.0), 0.062, 0.065, 0.062, 7, 4, CLOTH, TINTED);
            m.push_pole(
                v(0.0, 0.0, 0.0),
                v(0.0, -0.19, 0.0),
                0.060,
                0.052,
                7,
                CLOTH,
                TINTED,
            );
            m.push_pole(
                v(0.0, -0.16, 0.0),
                v(0.0, -UPPER_ARM, 0.0),
                0.042,
                0.038,
                7,
                SKIN_TONE,
                0.0,
            );
            m.push_blob(
                v(0.0, -UPPER_ARM, 0.0),
                0.039,
                0.039,
                0.039,
                6,
                4,
                SKIN_TONE,
                0.0,
            );
        }
        Part::Forearm => {
            m.push_pole(
                v(0.0, 0.0, 0.0),
                v(0.0, -0.23, 0.0),
                0.039,
                0.028,
                7,
                SKIN_TONE,
                0.0,
            );
            m.push_blob(
                v(0.0, -0.27, 0.008),
                0.032,
                0.058,
                0.026,
                7,
                4,
                SKIN_TONE,
                0.0,
            );
        }
        Part::Thigh => {
            let hide = [0.36, 0.28, 0.21];
            m.push_pole(
                v(0.0, 0.04, 0.0),
                v(0.0, -THIGH, 0.0),
                0.088,
                0.058,
                8,
                hide,
                0.0,
            );
            m.push_blob(v(0.0, -THIGH, 0.0), 0.059, 0.059, 0.059, 7, 4, hide, 0.0);
        }
        Part::Shin => {
            let hide = [0.33, 0.26, 0.20];
            m.push_pole(
                v(0.0, 0.0, 0.0),
                v(0.0, -SHIN + 0.06, 0.0),
                0.058,
                0.042,
                8,
                hide,
                0.0,
            );
            let foot = v(0.0, -SHIN + 0.04, 0.045);
            m.push_blob(foot, 0.046, 0.042, 0.125, 8, 4, LEATHER_DARK, 0.0);
        }
        // Held across the hand, blade forward.
        Part::Axe => {
            m.push_pole(
                v(0.0, 0.0, -0.12),
                v(0.0, -0.03, 0.56),
                0.016,
                0.019,
                6,
                TRUNK_BROWN,
                0.0,
            );
            m.push_pole(
                v(0.11, -0.03, 0.52),
                v(-0.06, -0.03, 0.52),
                0.012,
                0.042,
                5,
                ROCK_GREY,
                0.0,
            );
        }
        // Points forward from a raised hand and down from one thrust out.
        Part::Spear => {
            m.push_pole(
                v(0.0, 0.0, 0.75),
                v(0.0, -0.02, -1.15),
                0.014,
                0.012,
                5,
                TRUNK_BROWN,
                0.0,
            );
            for x in [-0.03, 0.03] {
                m.push_pole(
                    v(0.0, -0.02, -1.10),
                    v(x, -0.02, -1.36),
                    0.009,
                    0.002,
                    4,
                    SHELTER_MAT,
                    0.0,
                );
            }
        }
        Part::Basket => {
            m.push_cylinder(v(0.0, 0.0, 0.0), 0.12, 0.17, 0.20, 9, SHELTER_MAT, 0.0);
            m.push_blob(v(0.0, 0.19, 0.0), 0.15, 0.05, 0.15, 8, 4, NUT_BROWN, 0.0);
            m.push_blob(v(0.05, 0.22, 0.03), 0.05, 0.03, 0.05, 6, 3, BERRY_RED, 0.0);
        }
        Part::Sticks => {
            for (i, y) in [0.0, 0.035, 0.03, -0.03, 0.0].into_iter().enumerate() {
                let z = (i as f32 - 2.0) * 0.03;
                let tilt = (i as f32 - 2.0) * 0.03;
                m.push_pole(
                    v(-0.36, y - tilt, z),
                    v(0.38, y + tilt, z),
                    0.016,
                    0.011,
                    5,
                    TRUNK_BROWN,
                    0.0,
                );
            }
        }
        Part::Log => {
            m.push_pole(
                v(0.0, 0.0, -1.1),
                v(0.0, 0.0, 1.3),
                0.075,
                0.065,
                9,
                HUT_LOG,
                0.0,
            );
        }
        Part::Cobble => {
            m.push_blob(v(0.0, -0.02, 0.03), 0.05, 0.04, 0.055, 6, 4, ROCK_GREY, 0.0);
        }
        Part::Skewer | Part::HareSkewer => {
            let (hare, color) = match part {
                Part::HareSkewer => (true, [0.48, 0.25, 0.13]),
                _ => (false, [0.66, 0.44, 0.24]),
            };
            let along = v(0.0, 0.10, 1.0).normalize();
            m.push_pole(along * -0.22, along * 0.98, 0.011, 0.008, 5, HUT_LOG, 0.0);
            // On the stick through its back, belly to the fire.
            push_catch(&mut m, hare, along * 0.96, -along, Vec3::X, color);
        }
        Part::FishString | Part::HareString => {
            let hare = part == Part::HareString;
            let color = if hare { FRESH_HARE } else { FRESH };
            m.push_pole(
                Vec3::ZERO,
                v(0.0, -0.10, 0.0),
                0.004,
                0.004,
                4,
                SHELTER_MAT,
                0.0,
            );
            for (k, y) in [-0.05, -0.09, -0.06].into_iter().enumerate() {
                let a = k as f32 * TAU / 3.0 + 0.4;
                let out = v(a.cos(), 0.0, a.sin());
                let tail = out * 0.035 + Vec3::Y * y;
                push_catch(&mut m, hare, tail, -Vec3::Y, out, color);
            }
        }
        Part::OneFish => push_catch(&mut m, false, Vec3::ZERO, -Vec3::Y, Vec3::X, FRESH),
        Part::OneHalf => push_catch(&mut m, true, Vec3::ZERO, -Vec3::Y, Vec3::X, FRESH_HARE),
        Part::Pelt => {
            // Hanging from the neck with the fur out.
            let hang = Mat4::from_translation(v(0.0, -0.19, 0.0))
                * Mat4::from_rotation_z(PI * 0.5)
                * Mat4::from_rotation_x(-PI * 0.5);
            m.push_mesh(&skin_mesh(true), hang, FUR);
        }
        Part::Leaves => {
            m.push_blob(
                v(0.0, 0.10, 0.02),
                0.25,
                0.17,
                0.17,
                9,
                6,
                [0.24, 0.25, 0.11],
                0.0,
            );
            for i in 0..150_u32 {
                let h = |k: u32| visual_hash01(i.wrapping_mul(7_919) ^ (k * 104_729));
                let up = 1.0 - 2.0 * (i as f32 + 0.5) / 150.0;
                let a = i as f32 * 2.399_963;
                let n = v(
                    a.cos() * (1.0 - up * up).sqrt(),
                    up,
                    a.sin() * (1.0 - up * up).sqrt(),
                );
                let stalk = v(0.0, 0.10, 0.02) + n * v(0.25, 0.17, 0.17);
                let way = n.cross(v(h(1) - 0.5, h(2) - 0.5, h(3) - 0.5)).normalize();
                let c = [0.36 + 0.16 * h(4), 0.40 + 0.06 * h(5), 0.17];
                push_leaf(&mut m, stalk, way, n, 0.11 + 0.04 * h(6), c, 0.0);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    const TASKS: [Option<TaskKind>; 22] = [
        Some(TaskKind::Trap),
        Some(TaskKind::Skins),
        Some(TaskKind::Cook),
        Some(TaskKind::Build),
        Some(TaskKind::Hang),
        Some(TaskKind::Leaves),
        Some(TaskKind::Lay),
        Some(TaskKind::Tidy),
        None,
        Some(TaskKind::Sleep),
        Some(TaskKind::Rest),
        Some(TaskKind::Walk),
        Some(TaskKind::Pick),
        Some(TaskKind::Nuts),
        Some(TaskKind::Fish),
        Some(TaskKind::Drink),
        Some(TaskKind::Gather),
        Some(TaskKind::Cut),
        Some(TaskKind::Make),
        Some(TaskKind::Store),
        Some(TaskKind::EatStore),
        Some(TaskKind::Carried),
    ];

    const DT: f32 = 1.0 / 60.0;
    const LIFE: f32 = 1.0;
    /// Simulated seconds a second at 1 min/s, 10 min/s and 1 hr/s.
    const SPED_UP: [f32; 3] = [60.0, 600.0, 3_600.0];

    fn motion(task: Option<TaskKind>, moving: bool, t: f32) -> Motion {
        let rate = rhythm(task).0;
        Motion {
            moving,
            cycle: t * rate,
            rate,
            strides: t * 0.93,
            stride: stride_at(1.25),
        }
    }

    fn goal(task: TaskKind, x: f32) -> Goal {
        Goal {
            pos: Vec3::X * x,
            facing: Vec3::Z,
            walking: false,
            task: Some(task),
            with: Carrying::default(),
            carried_by: None,
            height: 1.0,
            ease: 1.0,
            hut: None,
        }
    }

    fn tick(pace: f32) -> Tick {
        Tick {
            dt: DT,
            pace,
            place: false,
        }
    }

    fn feet(pose: &Pose, moving: bool) -> [Vec3; 2] {
        let mut out = Vec::new();
        let with = Carrying::default();
        place_parts(
            pose,
            Mat4::IDENTITY,
            None,
            (moving, 0.0),
            with,
            1.0,
            |part, m| {
                if part == Part::Shin {
                    out.push(m.transform_point3(Vec3::Y * -SHIN));
                }
            },
        );
        [out[0], out[1]]
    }

    /// Feet, knees and hands of a pose, in metres above the ground.
    fn heights(task: Option<TaskKind>, moving: bool, t: f32, id: usize) -> Vec<(Part, f32)> {
        let with = Carrying::default();
        let pose = pose_for(task, motion(task, moving, t), id, with);
        let mut out = Vec::new();
        place_parts(
            &pose,
            Mat4::IDENTITY,
            task,
            (moving, 0.0),
            with,
            1.0,
            |part, m| {
                let end = match part {
                    Part::Shin => -SHIN,
                    Part::Thigh => -THIGH,
                    Part::Forearm => -FOREARM,
                    _ => return,
                };
                out.push((part, m.transform_point3(Vec3::Y * end).y));
            },
        );
        out
    }

    /// Where the hands of a pose are.
    fn palms(pose: &Pose) -> [Vec3; 2] {
        let mut out = Vec::new();
        let with = Carrying::default();
        let put = |part, m: Mat4| {
            if part == Part::Forearm {
                out.push(m.transform_point3(Vec3::Y * -FOREARM));
            }
        };
        place_parts(pose, Mat4::IDENTITY, None, (false, 0.0), with, 1.0, put);
        [out[0], out[1]]
    }

    #[test]
    fn the_stone_goes_back_and_forth_over_the_skin_the_other_hand_holds() {
        // The skin lies across, its middle this far in front of the knees.
        let middle =
            crate::camp::SKINS_HALF.y + crate::camp::SCRAPING_FROM - crate::goods::RAW_AT.y;
        for i in 0..20 {
            for at in palms(&scraping(i as f32 / 20.0)) {
                let off = (at.x.abs(), (at.z - middle).abs());
                assert!(off.0 < 0.17 && off.1 < 0.14, "{at} from {middle}");
                assert!((0.02..0.17).contains(&at.y), "{at}");
            }
        }
    }

    #[test]
    fn every_task_moves() {
        for task in TASKS {
            let with = Carrying::default();
            let moving = task == Some(TaskKind::Walk);
            let pose = |t: f32| pose_for(task, motion(task, moving, t), 3, with);
            let differs = (1..40).any(|i| pose(i as f32 * 0.1) != pose(0.0));
            assert!(differs, "{task:?} is frozen");
        }
    }

    #[test]
    fn an_axe_bites_the_bark_and_does_not_sink_into_the_tree() {
        let task = Some(TaskKind::Cut);
        let with = Carrying::default();
        let head = |c: f32| {
            let mut m = motion(task, false, 0.0);
            m.cycle = c;
            let pose = pose_for(task, m, 1, with);
            let mut at = Vec3::ZERO;
            place_parts(
                &pose,
                Mat4::IDENTITY,
                task,
                (false, 0.0),
                with,
                1.0,
                |part, m| {
                    if part == Part::Axe {
                        at = m.transform_point3(Vec3::new(0.0, -0.03, 0.52));
                    }
                },
            );
            at
        };
        let strike = head(0.8);
        for size in [0.7, 1.0, 1.4] {
            for trunk in [0.16, 0.23] {
                let gap = Vec3::new(strike.x, 0.0, chop_reach_m(size) - strike.z).length();
                let deep = trunk * size - gap;
                assert!(
                    (-0.02..0.12).contains(&deep),
                    "{deep} m into a tree of {size}"
                );
            }
        }
    }

    #[test]
    fn limbs_stay_out_of_the_ground() {
        for task in TASKS {
            if matches!(task, Some(TaskKind::Sleep | TaskKind::Carried)) {
                continue;
            }
            for id in 0..6 {
                for step in 0..1_200 {
                    let moving = task == Some(TaskKind::Walk);
                    for (part, y) in heights(task, moving, step as f32 * 0.1, id) {
                        assert!(y > -0.12, "{task:?} person {id}: {part:?} at {y:.2} m");
                    }
                }
            }
        }
    }

    #[test]
    fn feet_stay_put_on_the_ground_when_walking() {
        let with = Carrying::default();
        let mut m = motion(Some(TaskKind::Walk), true, 0.0);
        for stride in [0.5, 1.0, 1.35, 1.65] {
            m.stride = stride;
            let foot = |strides: f32, i: usize| {
                let pose = pose_for(None, Motion { strides, ..m }, 1, with);
                feet(&pose, true)[i] + Vec3::Z * strides * stride
            };
            // The left foot is down for the first half of a stride, the right for the second.
            for (i, from) in [(0, 0.0), (1, 0.5)] {
                let first = foot(from + 0.01, i);
                for n in 1..49 {
                    let now = foot(from + 0.01 + n as f32 * 0.01, i);
                    assert!((now.z - first.z).abs() < 0.01, "slid {}", now.z - first.z);
                    assert!(now.y.abs() < 0.01, "foot at {}", now.y);
                }
            }
        }
    }

    #[test]
    fn movements_keep_time_with_life_until_the_eye_would_lose_them() {
        for task in TASKS {
            let (hz, calm) = rhythm(task);
            assert_eq!(repeats_per_s(LIFE, (hz, calm)), hz, "{task:?}");
            let rates = SPED_UP.map(|pace| repeats_per_s(pace, (hz, calm)));
            for (rate, pace) in rates.iter().zip(SPED_UP) {
                assert!(*rate <= hz * pace && *rate <= 8.0, "{task:?} {rates:?}");
            }
            assert!(rates.is_sorted_by(|a, b| a < b), "{task:?} {rates:?}");
        }
        // Picking up sticks at 10 min/s is far from the calm stick every few seconds of life.
        let wood = rhythm(Some(TaskKind::Gather));
        assert!(repeats_per_s(600.0, wood) > 20.0 * wood.0);
    }

    #[test]
    fn people_walk_over_at_a_human_pace_in_real_time() {
        let mut a = Animator::default();
        a.step(1, &goal(TaskKind::Rest, 0.0), None, &[]);
        let there = goal(TaskKind::Gather, 8.0);
        let (mut seconds, mut last) = (0.0, *a.get(1).unwrap());
        while last.pos.x < 7.9 {
            a.step(1, &there, Some(tick(LIFE)), &[]);
            let now = *a.get(1).unwrap();
            assert!(now.pos.distance(last.pos) <= STROLL_MPS * DT + 1e-4);
            assert!((now.yaw - last.yaw).abs() <= TURN_RAD_S * DT + 1e-4);
            seconds += DT;
            last = now;
            assert!(seconds < 12.0, "still at {}", now.pos);
        }
        assert!(seconds > 6.0, "8 m in {seconds} s");
    }

    #[test]
    fn walkers_keep_up_with_their_route_at_every_speed() {
        for pace in [LIFE, 60.0, 600.0, 3_600.0] {
            let mut a = Animator::default();
            let mut to = goal(TaskKind::Walk, 0.0);
            a.step(1, &to, None, &[]);
            to.walking = true;
            for _ in 0..600 {
                to.pos.x += 1.25 * pace * DT;
                a.step(1, &to, Some(tick(pace)), &[]);
            }
            let behind = to.pos.x - a.get(1).unwrap().pos.x;
            assert!(behind.abs() < 1.0, "{behind} m behind at {pace}");
        }
    }

    #[test]
    fn nobody_moves_while_paused_and_a_step_puts_them_in_place() {
        let mut a = Animator::default();
        a.step(1, &goal(TaskKind::Rest, 0.0), None, &[]);
        let there = goal(TaskKind::Drink, 30.0);
        a.step(1, &there, Some(tick(LIFE)), &[]);
        let before = *a.get(1).unwrap();
        let paused = Tick {
            dt: 0.0,
            pace: LIFE,
            place: false,
        };
        let t = a.begin(paused);
        a.step(1, &there, t, &[]);
        assert_eq!(a.get(1).unwrap().pos, before.pos);
        assert_eq!(a.get(1).unwrap().pose, before.pose);
        let t = a.begin(Tick {
            place: true,
            ..paused
        });
        a.step(1, &there, t, &[]);
        assert_eq!(a.get(1).unwrap().pos, there.pos);
    }

    #[test]
    fn very_fast_speeds_show_stills_that_agree_with_the_simulation() {
        let mut a = Animator::default();
        a.step(1, &goal(TaskKind::Rest, 0.0), None, &[]);
        let mut changes = 0;
        for frame in 0..60 {
            let to = goal(TaskKind::Pick, frame as f32);
            let t = a.begin(tick(86_400.0));
            let before = a.get(1).unwrap().pos;
            a.step(1, &to, t, &[]);
            let now = a.get(1).unwrap().pos;
            if now != before {
                changes += 1;
                assert_eq!(now, to.pos);
            }
        }
        assert!((4..=6).contains(&changes), "{changes} stills in a second");
    }

    #[test]
    fn changing_task_blends_instead_of_jumping() {
        let mut a = Animator::default();
        a.step(1, &goal(TaskKind::Rest, 0.0), None, &[]);
        let mut last = a.get(1).unwrap().pose.hip_height();
        for _ in 0..90 {
            a.step(1, &goal(TaskKind::Make, 0.0), Some(tick(LIFE)), &[]);
            let hips = a.get(1).unwrap().pose.hip_height();
            assert!((hips - last).abs() < 0.06);
            last = hips;
        }
        assert!((last - CROSS_LEGGED.hip_height()).abs() < 0.01);
    }

    #[test]
    fn a_fisher_waits_far_longer_than_they_thrust() {
        for pace in [LIFE, 60.0, 600.0, 3_600.0] {
            let rate = repeats_per_s(pace, rhythm(Some(TaskKind::Fish)));
            assert!(rate < 1.5, "{rate} thrusts a second at {pace}");
            let ready = spear_fishing(0.0, rate).elbow[1];
            let thrusting = (0..1_000)
                .filter(|n| spear_fishing(*n as f32 / 1_000.0, rate).elbow[1] < ready - 0.2)
                .count();
            assert!((1..350).contains(&thrusting), "{thrusting} at {pace}");
        }
        assert!(1.0 / rhythm(Some(TaskKind::Fish)).0 > 60.0);
    }

    #[test]
    fn workers_go_round_their_plant_and_face_it() {
        let plant = Vec3::new(5.0, 0.0, 5.0);
        for spell in 0..40 {
            let (pos, face) = work_spot(plant, 1.0, 4, spell);
            assert!((pos + face).distance(plant) < 1e-4);
            let next = work_spot(plant, 1.0, 4, spell + 1).0;
            assert!(pos.midpoint(next).distance(plant) > 0.7);
            assert!(pos.distance(next) > 0.25);
        }
    }
}
