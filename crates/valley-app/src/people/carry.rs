//! What goes where on somebody who walks: which hand holds what, and what hangs from the belt or
//! lies on the back because both hands are full.

use super::*;

/// How far from the middle of the body the thigh reaches, with what is worn on it.
const THIGH_OUT_M: f32 = 0.21;

/// Lets arm `i` hang with something `wide` metres across in the hand, clear of the leg and hardly
/// swinging. `swing` is how far the free arm would go. For anything carried in one hand: draw it
/// with [`Held::Below`].
pub fn carry_in_hand(mut pose: Pose, i: usize, wide: f32, swing: f32) -> Pose {
    let out = THIGH_OUT_M + wide * 0.5 - SHOULDER_HALF;
    pose.arm_out[i] = (out / (UPPER_ARM + FOREARM)).clamp(0.05, 0.60).asin();
    pose.arm_in[i] = 0.0;
    pose.shoulder[i] = pose.lean + 0.06 - 0.10 * swing;
    pose.elbow[i] = 0.10;
    pose
}

/// Which hand each thing is in on the way. What is in neither is on the back or at the belt.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Hands {
    pub bucket: Option<usize>,
    pub spears: Option<usize>,
    pub bow: Option<usize>,
    /// The spear for fish.
    pub fish_spear: Option<usize>,
    pub net: Option<usize>,
    pub catch: Option<usize>,
    pub nooses: Option<usize>,
    pub skins: Option<usize>,
    pub axe: Option<usize>,
    /// The shanks of the joints that lie over the shoulders, left and right.
    pub shanks: [bool; 2],
    /// Under the child on the back.
    pub child: [bool; 2],
}

impl Hands {
    pub fn of(with: &Carrying) -> Self {
        // One hand steadies what is on the right shoulder.
        let right = !(with.log || with.bark || with.stone);
        let full = with.armful() || with.body;
        let mut free = [!full, !full && right];
        let mut take = |there: bool, order: [usize; 2]| {
            let i = order.into_iter().find(|&i| there && free[i])?;
            free[i] = false;
            Some(i)
        };
        let [_, net, nooses] = with.sets;
        let mut hands = Self {
            // It spills on the back or at the belt.
            bucket: take(with.bucket.is_some(), [0, 1]),
            spears: take(with.spears > 0, [1, 1]),
            bow: take(with.bows + with.arrows > 0, [0, 0]),
            fish_spear: take(with.spear, [0, 1]),
            net: take(net > 0, [0, 1]),
            catch: take(!with.strung.is_empty(), [1, 0]),
            nooses: take(nooses > 0, [0, 1]),
            skins: take(with.skins, [0, 1]),
            ..Self::default()
        };
        // A child on the back needs both of them more than an axe does.
        if with.child {
            hands.child = free;
            free = [false; 2];
        }
        let joints = with.joints();
        if joints > 0 && free[0] {
            (hands.shanks[0], free[0]) = (true, false);
        }
        if joints > 1 && free[1] {
            (hands.shanks[1], free[1]) = (true, false);
        }
        if with.axe {
            hands.axe = [1, 0].into_iter().find(|&i| free[i]);
        }
        hands
    }
}

/// How somebody who walks holds their arms, with all they have. `swing` is how far the left arm
/// would go back, and the right one forward.
pub(super) fn arms(mut p: Pose, with: &Carrying, swing: f32) -> Pose {
    let hands = Hands::of(with);
    let of = |i: usize| if i == 0 { swing } else { -swing };
    if with.body {
        // Bent under it, with a hand on it at either side of the neck.
        p.lean = 0.24;
        p.head_pitch = -0.05;
        p.twist = 0.0;
        return p
            .hold(0, Vec3::new(0.30, SPINE + 0.02, 0.17))
            .hold(1, Vec3::new(-0.30, SPINE + 0.02, 0.17));
    }
    if with.log || with.bark {
        p.lean = 0.10;
        p.twist *= 0.4;
        // The hand lies on top of it, in front of the shoulder.
        p = p.hold(1, Vec3::new(-0.22, SPINE + 0.165, 0.26));
    } else if with.in_arms() > 0 || with.food_kg() > 0.0 {
        // On both forearms, held against the chest.
        p.lean = 0.02;
        p.twist *= 0.4;
        p.shoulder = [CRADLE[0]; 2];
        p.elbow = [CRADLE[1]; 2];
        p.arm_out = [-0.08, -0.08];
        return p;
    } else if with.leaves_kg > 0.0 {
        // Both arms round a bundle, the hands low on its far side.
        p.lean = -0.05;
        p.twist *= 0.4;
        return p
            .hold(0, Vec3::new(0.13, 0.17, 0.36))
            .hold(1, Vec3::new(-0.13, 0.14, 0.36));
    }
    if with.stone && !with.log && !with.bark {
        p = carry_in_hand(p, 1, 0.12, of(1));
        p.elbow[1] = 0.85;
    }
    for (hand, wide) in [
        (hands.bucket, 0.24),
        (hands.net, 0.26),
        (hands.catch, 0.26),
        (hands.nooses, 0.16),
        (hands.skins, 0.16),
        (hands.axe, 0.08),
    ] {
        if let Some(i) = hand {
            p = carry_in_hand(p, i, wide, of(i));
        }
    }
    for i in [hands.spears, hands.bow, hands.fish_spear]
        .into_iter()
        .flatten()
    {
        // At the trail: the arm hardly swings.
        p.arm_out[i] = 0.15;
        p.shoulder[i] = p.lean + 0.02 - 0.10 * of(i);
        p.elbow[i] = 0.50;
    }
    for (i, side) in [1.0, -1.0].into_iter().enumerate() {
        if hands.shanks[i] {
            p = p.hold(i, Vec3::new(side * 0.20, SPINE + 0.04, 0.15));
        }
        if hands.child[i] {
            // Behind the back, under its thighs.
            p.shoulder[i] = 0.01;
            p.arm_out[i] = 0.263;
            p.arm_in[i] = 3.125;
            p.elbow[i] = 0.781;
            p.lean = 0.14;
            p.twist *= 0.3;
        }
    }
    p
}

/// Where a string of catch, a skin or a coil hangs from the belt, from the hips along the spine.
pub(super) const AT_THE_BELT: [Vec3; 2] =
    [Vec3::new(0.23, 0.02, -0.05), Vec3::new(-0.23, 0.02, -0.05)];

/// An axe in the hand, head forward and edge down, and one in the belt with its head up.
pub(super) fn axe_in_hand() -> Mat4 {
    Mat4::from_translation(Vec3::Z * -0.22) * Mat4::from_rotation_z(-PI * 0.5)
}

pub(super) fn axe_in_belt() -> Mat4 {
    // The handle hangs back and out from the belt, clear of the leg.
    Mat4::from_translation(Vec3::new(-0.235, BELT_M, -0.05))
        * Mat4::from_rotation_z(-0.04)
        * Mat4::from_rotation_x(0.22)
        * Mat4::from_translation(Vec3::Y * -0.44)
        * Mat4::from_rotation_y(PI * 0.5)
        * Mat4::from_rotation_x(-PI * 0.5)
}

/// How high the belt is round the hips.
const BELT_M: f32 = 0.03;

/// A cord round the hips, with a loop on each of the `sides` (1 left, -1 right) where something
/// hangs.
pub(super) fn belt(sides: impl Iterator<Item = f32>) -> impl Iterator<Item = (Part, Mat4)> {
    let round =
        Mat4::from_translation(Vec3::Y * BELT_M) * Mat4::from_scale(Vec3::new(1.07, 1.0, 1.0));
    let loops = sides.flat_map(|side| {
        let at = |x: f32, z: f32| Vec3::new(side * x, BELT_M, z);
        line(&[
            at(0.16, -0.08),
            at(0.26, -0.075),
            at(0.26, -0.025),
            at(0.17, -0.02),
        ])
    });
    std::iter::once((Part::Turn, round)).chain(loops)
}

/// Cord along `points`.
fn line(points: &[Vec3]) -> Vec<(Part, Mat4)> {
    (points.windows(2))
        .map(|ends| (Part::Twine, craft::strip(ends[0], ends[1])))
        .collect()
}

/// `n` sticks flat against the back, four one above the other in each layer, and the two loops of
/// the strap that go under and behind them and over the shoulders.
pub(super) fn bundle_on_the_back(n: usize) -> Vec<(Part, Mat4)> {
    const FIRST_M: f32 = -0.155;
    const MIDDLE_M: f32 = 0.27;
    let mut behind = 0.0_f32;
    let mut out: Vec<_> = armful_of(n)
        .map(|(out, up)| {
            behind = behind.max(out);
            let wild = visual_hash01((out * 9_000.0 + up * 700.0) as i32 as u32) - 0.5;
            let at = Vec3::new(0.10 * wild, MIDDLE_M + up, FIRST_M - out);
            (Part::Stick, Mat4::from_translation(at))
        })
        .collect();
    let back = FIRST_M - behind - 0.035;
    let (low, high) = (MIDDLE_M - 0.115, MIDDLE_M + 0.115);
    for side in [-1.0, 1.0] {
        let at = |x: f32, y: f32, z: f32| Vec3::new(side * x, y, z);
        out.extend(line(&[
            at(0.185, 0.18, 0.0),
            at(0.11, low, -0.12),
            at(0.11, low, back),
            at(0.11, high, back),
            at(0.11, 0.47, -0.11),
            at(0.12, 0.535, 0.0),
            at(0.13, 0.43, 0.12),
            at(0.17, 0.24, 0.09),
            at(0.185, 0.18, 0.0),
        ]));
    }
    out
}

/// What is slung on the back, along +Z before it is slung: from the right hip up over the left
/// shoulder, behind anything else that is there. `long` things are carried higher.
pub(super) fn slung(with: &Carrying, long: bool) -> Mat4 {
    let behind = if with.on_back > 0 || with.sets[0] > 0 || with.bag.hides > 0 {
        -0.46
    } else if with.child {
        -0.40
    } else {
        -0.17
    };
    let high = if long { 0.28 } else { 0.0 };
    Mat4::from_translation(Vec3::new(-0.06, 0.32, behind))
        * Mat4::from_rotation_z(-0.60)
        * Mat4::from_translation(Vec3::Y * high)
        * Mat4::from_rotation_x(-PI * 0.5)
}
