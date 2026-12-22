//! Jointed figures and their movements.
//!
//! A pose is a list of joint angles. Each task has a looping pose, `place_parts` turns a pose into one
//! matrix per body part, and `Animator` blends between loops when a person changes task.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Quat, Vec3};
use valley_core::tasks::TaskKind;

use crate::geometry::ModelMeshData;
use crate::season::{
    BERRY_RED, HAIR_DARK, HUT_LOG, LEATHER_DARK, NUT_BROWN, ROCK_GREY, SHELTER_MAT, SKIN_TONE,
    TRUNK_BROWN,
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
}
pub const PARTS: [Part; 12] = [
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
}

/// What a person has with them, which changes how they move and what they hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Carrying {
    pub wood: bool,
    pub log: bool,
    pub food: bool,
    pub axe: bool,
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0 to 1 and back over `from..to`, flat at 1 for the middle of it.
fn pulse(t: f32, from: f32, to: f32) -> f32 {
    let ramp = (to - from) * 0.35;
    ease((t - from) / ramp) * ease((to - t) / ramp)
}

fn walking(t: f32, carrying: Carrying) -> Pose {
    let a = t * TAU * 0.95;
    let (s, c) = a.sin_cos();
    let mut p = Pose {
        lean: 0.08,
        twist: 0.10 * s,
        hip: [0.06 + 0.50 * s, 0.06 - 0.50 * s],
        knee: [0.12 + 0.95 * c.max(0.0), 0.12 + 0.95 * (-c).max(0.0)],
        shoulder: [-0.42 * s, 0.42 * s],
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
    }
    p
}

fn standing(t: f32, who: f32) -> Pose {
    let shift = (t * 0.55 + who).sin();
    Pose {
        lean: 0.02 + 0.012 * (t * 1.7).sin(),
        head_yaw: 0.55 * (t * 0.31 + who * 2.0).sin(),
        hip: [0.03 + 0.05 * shift, 0.03 - 0.05 * shift],
        knee: [
            0.06 + 0.12 * shift.max(0.0),
            0.06 + 0.12 * (-shift).max(0.0),
        ],
        elbow: [0.30, 0.22 + 0.1 * shift],
        ..STANDING
    }
}

fn resting(t: f32, who: f32, id: usize) -> Pose {
    let breath = 0.02 * (t * 1.5 + who).sin();
    let look = 0.5 * (t * 0.27 + who * 3.0).sin();
    match id % 3 {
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
            elbow: [0.75 + 0.12 * (t * 5.0).sin(), 0.75 - 0.12 * (t * 5.0).sin()],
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
fn picking(t: f32, who: f32, id: usize) -> Pose {
    let side = |phase: f32| pulse((t * 0.55 + phase).fract(), 0.05, 0.75);
    let (l, r) = (side(who), side(who + 0.5));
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
fn nutting(t: f32, who: f32) -> Pose {
    let c = (t * 0.42 + who).fract();
    let up = pulse(c, 0.0, 0.62);
    let tug = up * 0.10 * (t * 11.0).sin();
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
fn gathering_wood(t: f32, who: f32) -> Pose {
    let c = (t * 0.30 + who).fract();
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

/// A two-handed sideways axe swing into a trunk.
fn chopping(t: f32, who: f32) -> Pose {
    let c = (t * 0.62 + who).fract();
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

/// Cross-legged, striking a stone core held in the lap. Looks it over between bursts.
fn knapping(t: f32, who: f32) -> Pose {
    let c = (t * 0.16 + who).fract();
    let strike = (t * 2.1 * TAU).sin().max(0.0) * f32::from(u8::from(c < 0.68));
    let look = pulse(c, 0.68, 1.0);
    Pose {
        lean: 0.30 - 0.10 * look,
        head_pitch: 0.42 - 0.15 * look,
        shoulder: [0.70 + 0.45 * look, 0.85 + 0.30 * strike],
        arm_out: [-0.20, -0.10],
        elbow: [1.30 + 0.25 * look, 1.05 + 0.75 * strike],
        ..CROSS_LEGGED
    }
}

/// Standing over the water with a raised spear, striking now and then.
fn spear_fishing(t: f32, who: f32) -> Pose {
    let c = (t * 0.17 + who).fract();
    let stab = pulse(c, 0.78, 0.92);
    Pose {
        lean: 0.18 + 0.45 * stab,
        twist: -0.35 + 0.65 * stab,
        head_pitch: 0.35,
        head_yaw: 0.35 - 0.5 * stab + 0.08 * (t * 0.8).sin(),
        hip: [0.38 + 0.25 * stab, -0.05],
        hip_out: [0.12, 0.12],
        knee: [0.45 + 0.35 * stab, 0.22],
        shoulder: [0.75, 1.35 + 0.15 * stab],
        arm_out: [0.25, 0.30],
        elbow: [0.55, 1.75 - 1.45 * stab],
        ..STANDING
    }
}

/// Kneeling at the edge and lifting water in cupped hands.
fn drinking(t: f32, who: f32) -> Pose {
    let c = (t * 0.33 + who).fract();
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

/// Kneeling over the store and laying nuts in with alternate hands.
fn storing(t: f32, who: f32) -> Pose {
    let c = (t * 0.6 + who) * TAU;
    let (l, r) = (0.5 + 0.5 * c.sin(), 0.5 - 0.5 * c.sin());
    Pose {
        lean: 0.60,
        head_pitch: 0.25,
        shoulder: [0.55 + 0.65 * l, 0.55 + 0.65 * r],
        elbow: [1.10 - 0.85 * l, 1.10 - 0.85 * r],
        ..KNEELING
    }
}

fn eating(t: f32, who: f32) -> Pose {
    let bite = pulse((t * 0.38 + who).fract(), 0.2, 0.75);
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
fn sleeping(t: f32, who: f32) -> Pose {
    Pose {
        hips: Some(THIGH + SHIN),
        lean: 0.18 + 0.02 * (t * 0.9 + who).sin(),
        head_pitch: 0.2,
        hip: [0.75, 0.55],
        knee: [1.15, 0.95],
        shoulder: [0.9, 1.1],
        elbow: [1.5, 1.7],
        ..STANDING
    }
}

/// Riding on a parent's back.
fn carried(t: f32, who: f32) -> Pose {
    Pose {
        hips: Some(0.0),
        lean: 0.12,
        head_yaw: 0.5 * (t * 0.4 + who).sin(),
        hip: [1.25, 1.25],
        hip_out: [0.50, 0.50],
        knee: [1.20, 1.20],
        shoulder: [1.35, 1.35],
        arm_out: [-0.15, -0.15],
        elbow: [0.60, 0.60],
        ..STANDING
    }
}

/// The looping pose for `task` at `t` seconds. `moving` overrides work poses while a person steps
/// from one bush or tree to the next.
pub fn pose_for(task: Option<TaskKind>, moving: bool, t: f32, id: usize, with: Carrying) -> Pose {
    // Spread people through their loops so a camp does not move in step.
    let who = (id as f32 * 0.618_034).fract();
    if moving && !matches!(task, Some(TaskKind::Carried | TaskKind::Sleep)) {
        return walking(t + who, with);
    }
    match task {
        Some(TaskKind::Sleep) => sleeping(t, who * TAU),
        Some(TaskKind::Rest) => resting(t, who * TAU, id),
        Some(TaskKind::Pick) => picking(t, who, id),
        Some(TaskKind::Nuts) => nutting(t, who),
        Some(TaskKind::Fish) => spear_fishing(t, who),
        Some(TaskKind::Drink) => drinking(t, who),
        Some(TaskKind::Gather) => gathering_wood(t, who),
        Some(TaskKind::Cut) => chopping(t, who),
        Some(TaskKind::Make) => knapping(t, who),
        Some(TaskKind::Cook) => resting(t, who * TAU, id),
        Some(TaskKind::Build | TaskKind::Hang | TaskKind::Lay) => storing(t, who),
        Some(TaskKind::Leaves) => nutting(t, who),
        Some(TaskKind::Store) => storing(t, who),
        Some(TaskKind::EatStore) => eating(t, who),
        Some(TaskKind::Carried) => carried(t, who),
        Some(TaskKind::Walk) | None => standing(t, who * TAU),
    }
}

/// What the hands and back hold during a task.
fn props(task: Option<TaskKind>, moving: bool, with: Carrying) -> Vec<Held> {
    let mut out = Vec::new();
    let working = !moving;
    match task {
        Some(TaskKind::Cut) => out.push(Held::RightHand(Part::Axe)),
        Some(TaskKind::Fish) => out.push(Held::RightHand(Part::Spear)),
        Some(TaskKind::Make) if working => {
            out.push(Held::RightHand(Part::Cobble));
            out.push(Held::LeftHand(Part::Cobble));
        }
        Some(TaskKind::Pick) if working => out.push(Held::Ground(Part::Basket)),
        Some(TaskKind::Pick | TaskKind::Nuts) => out.push(Held::Hip(Part::Basket)),
        Some(TaskKind::Gather) => out.push(Held::LeftHand(Part::Sticks)),
        Some(TaskKind::Walk) => {
            if with.log {
                out.push(Held::Shoulder(Part::Log));
            }
            if with.wood {
                out.push(Held::Back(Part::Sticks));
            } else if with.food {
                out.push(Held::Hip(Part::Basket));
            }
            if with.axe && !with.log && !with.wood {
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
    moving: bool,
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
    for held in props(task, moving, with) {
        match held {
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

/// Seconds a change of task takes to blend in.
const BLEND_S: f32 = 0.35;
/// Seconds a person works at one bush or tree before stepping to the next.
const SPELL_S: f32 = 18.0;
const STROLL_MPS: f32 = 1.2;

#[derive(Debug, Clone, Copy)]
struct Blend {
    key: (Option<TaskKind>, bool),
    since: f32,
    /// Clock when last shown.
    at: f32,
    from: Pose,
    shown: Pose,
}

/// Remembers what each person was doing so that movements run into each other.
#[derive(Debug, Default)]
pub struct Animator {
    people: std::collections::BTreeMap<usize, Blend>,
}

impl Animator {
    pub fn pose(
        &mut self,
        id: usize,
        task: Option<TaskKind>,
        moving: bool,
        t: f32,
        with: Carrying,
    ) -> Pose {
        let target = pose_for(task, moving, t, id, with);
        let key = (task, moving);
        let b = self.people.entry(id).or_insert(Blend {
            key,
            since: t - BLEND_S,
            at: t,
            from: target,
            shown: target,
        });
        if b.key != key {
            // With the clock stopped there is no time to blend in: show the new task at once.
            let since = if t > b.at { t } else { t - BLEND_S };
            *b = Blend {
                key,
                since,
                at: t,
                from: b.shown,
                shown: b.shown,
            };
        }
        b.at = t;
        let k = (t - b.since) / BLEND_S;
        b.shown = if k < 1.0 {
            b.from.mix(&target, ease(k))
        } else {
            target
        };
        b.shown
    }

    pub fn clear(&mut self) {
        self.people.clear();
    }
}

/// Where someone working at a place stands right now: at the edge of one of its plants, facing it,
/// walking over to another every few seconds. `plants` holds `(position, radius to stand at)`.
/// Returns position, facing and whether they are between plants.
pub fn work_spot(plants: &[(Vec3, f32)], id: usize, t: f32) -> Option<(Vec3, Vec3, bool)> {
    if plants.is_empty() {
        return None;
    }
    let clock = t / SPELL_S + (id as f32 * 0.618_034).fract();
    let spell = clock.floor();
    // Plants are listed so that neighbours are close: work along the list, turn by turn.
    let spot = |n: usize| {
        let h =
            |k: u32| crate::season::visual_hash01((id as u32 * 7_919) ^ (n as u32 * 104_729) ^ k);
        let (pos, r) = plants[(id * 5 + n) % plants.len()];
        let a = h(2) * TAU;
        (pos + Vec3::new(a.sin(), 0.0, a.cos()) * r, pos)
    };
    let (here, plant) = spot(spell as usize);
    let (next, next_plant) = spot(spell as usize + 1);
    let way = next - here;
    let step_s = (way.length() / STROLL_MPS).clamp(0.5, SPELL_S * 0.35);
    let going = ((clock - spell) * SPELL_S - (SPELL_S - step_s)) / step_s;
    if going <= 0.0 || way.length() < 0.3 {
        let face = if going <= 0.0 {
            plant - here
        } else {
            next_plant - next
        };
        return Some((here, face.normalize_or(Vec3::Z), false));
    }
    Some((here + way * ease(going), way.normalize_or(Vec3::Z), true))
}

/// Lays a figure built upright down on its side, head along `-forward`.
pub fn lie_down(ground: Quat) -> Quat {
    ground * Quat::from_rotation_x(-PI * 0.5) * Quat::from_rotation_y(PI * 0.5)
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
        Part::Spear => {
            m.push_pole(
                v(0.0, 0.0, -0.75),
                v(0.0, -0.02, 1.15),
                0.014,
                0.012,
                5,
                TRUNK_BROWN,
                0.0,
            );
            for x in [-0.03, 0.03] {
                m.push_pole(
                    v(0.0, -0.02, 1.10),
                    v(x, -0.02, 1.36),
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
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    const TASKS: [Option<TaskKind>; 19] = [
        Some(TaskKind::Cook),
        Some(TaskKind::Build),
        Some(TaskKind::Hang),
        Some(TaskKind::Leaves),
        Some(TaskKind::Lay),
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

    /// Feet, knees and hands of a pose, in metres above the ground.
    fn heights(task: Option<TaskKind>, moving: bool, t: f32, id: usize) -> Vec<(Part, f32)> {
        let with = Carrying::default();
        let pose = pose_for(task, moving, t, id, with);
        let mut out = Vec::new();
        place_parts(&pose, Mat4::IDENTITY, task, moving, with, 1.0, |part, m| {
            let end = match part {
                Part::Shin => -SHIN,
                Part::Thigh => -THIGH,
                Part::Forearm => -FOREARM,
                _ => return,
            };
            out.push((part, m.transform_point3(Vec3::Y * end).y));
        });
        out
    }

    #[test]
    fn every_task_moves() {
        for task in TASKS {
            let with = Carrying::default();
            let moving = task == Some(TaskKind::Walk);
            let first = pose_for(task, moving, 0.0, 3, with);
            let differs = (1..40).any(|i| pose_for(task, moving, i as f32 * 0.1, 3, with) != first);
            assert!(differs, "{task:?} is frozen");
        }
    }

    #[test]
    fn limbs_stay_out_of_the_ground() {
        for task in TASKS {
            if matches!(task, Some(TaskKind::Sleep | TaskKind::Carried)) {
                continue;
            }
            for id in 0..6 {
                for step in 0..120 {
                    let moving = task == Some(TaskKind::Walk);
                    for (part, y) in heights(task, moving, step as f32 * 0.1, id) {
                        assert!(y > -0.12, "{task:?} person {id}: {part:?} at {y:.2} m");
                    }
                }
            }
        }
    }

    #[test]
    fn a_foot_is_always_on_the_ground_when_walking() {
        for step in 0..60 {
            let low = heights(Some(TaskKind::Walk), true, step as f32 * 0.05, 1)
                .into_iter()
                .filter(|(p, _)| *p == Part::Shin)
                .map(|(_, y)| y)
                .fold(f32::INFINITY, f32::min);
            assert!(low.abs() < 0.01, "lower foot at {low}");
        }
    }

    #[test]
    fn changing_task_blends_instead_of_jumping() {
        let mut a = Animator::default();
        let with = Carrying::default();
        let before = a.pose(1, Some(TaskKind::Rest), false, 10.0, with);
        let after = a.pose(1, Some(TaskKind::Walk), true, 10.01, with);
        assert!((before.hip_height() - after.hip_height()).abs() < 0.05);
        let stepped = a.pose(1, Some(TaskKind::Drink), false, 10.01, with);
        assert_eq!(
            stepped,
            pose_for(Some(TaskKind::Drink), false, 10.01, 1, with)
        );
        a.pose(1, Some(TaskKind::Walk), true, 11.0, with);
        let settled = a.pose(1, Some(TaskKind::Walk), true, 12.0, with);
        assert_eq!(settled, pose_for(Some(TaskKind::Walk), true, 12.0, 1, with));
    }

    #[test]
    fn workers_stand_beside_a_plant_and_face_it() {
        let plants = [
            (Vec3::new(5.0, 0.0, 5.0), 1.0),
            (Vec3::new(-5.0, 0.0, 2.0), 1.0),
        ];
        for step in 0..200 {
            let (pos, face, moving) = work_spot(&plants, 4, step as f32 * 0.5).expect("spot");
            if !moving {
                let ahead = pos + face;
                let near = plants
                    .iter()
                    .map(|p| p.0.distance(ahead))
                    .fold(9.0, f32::min);
                assert!(near < 0.01 || near > 1.0);
            }
        }
        assert!(work_spot(&[], 4, 0.0).is_none());
    }
}
