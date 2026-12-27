//! Work done with both hands on something: where the wood, the tool and the hands are at a moment
//! of it. The pose reaches for the same points at which the things are drawn, so that they cannot
//! come apart.
//!
//! All points are in metres from between the feet of somebody of 1.70 m who faces +Z, with +X to
//! their left. A cycle counts single strokes, and goes on from one to the next.

use super::*;
use crate::grip::{Grip, LOW_WORK_M};

/// How a pole is worked on at present.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reach {
    /// Where the hands are at it.
    pub at: Vec3,
    /// The way it runs, a metre long.
    pub along: Vec3,
}

impl Reach {
    /// What is worked on, from between the feet of somebody `tall` times 1.70 m.
    pub fn of(grip: &Grip, tall: f32) -> Self {
        let Grip { stand, face, .. } = *grip;
        let left = Vec2::new(face.y, -face.x);
        let own = |v: Vec2| (v.dot(left), v.dot(face));
        let (x, z) = own(Vec2::new(grip.at.x, grip.at.z) - stand);
        let (along_x, along_z) = own(Vec2::new(grip.along.x, grip.along.z));
        Self {
            at: Vec3::new(x, grip.at.y, z) / tall,
            along: Vec3::new(along_x, grip.along.y, along_z),
        }
    }
}

/// How far a bush shoot is sawn through before it falls and is trimmed.
const FELLED: f32 = 0.60;

/// Somebody at work: how they hold themselves, where their hands go, and everything they hold or
/// work on.
pub(super) struct Moment {
    pub pose: Pose,
    pub hands: [Vec3; 2],
    /// What they are at, where they look.
    pub at: Vec3,
    /// Moves with hand 0 or 1.
    in_hand: Vec<(usize, Part, Mat4)>,
    on_ground: Vec<(Part, Mat4)>,
}

impl Moment {
    fn new(pose: Pose, hands: [Vec3; 2]) -> Self {
        let pose = pose.bent_to(hands);
        Self {
            pose: pose.put(0, hands[0]).put(1, hands[1]),
            hands,
            at: between(hands),
            in_hand: Vec::new(),
            on_ground: Vec::new(),
        }
    }

    fn at(mut self, at: Vec3) -> Self {
        self.at = at;
        self
    }

    fn with(mut self, hand: usize, part: Part, at: Mat4) -> Self {
        self.in_hand.push((hand, part, at));
        self
    }

    fn standing(mut self, part: Part, at: Mat4) -> Self {
        self.on_ground.push((part, at));
        self
    }

    pub fn held(self) -> impl Iterator<Item = Held> {
        let hands = self.hands;
        let in_hand = self.in_hand.into_iter().map(move |(hand, part, m)| {
            Held::Turned(hand, part, Mat4::from_translation(-hands[hand]) * m)
        });
        let ground = self.on_ground.into_iter();
        in_hand.chain(ground.map(|(part, m)| Held::Ground(part, m)))
    }
}

impl Pose {
    fn torso(&self) -> Mat4 {
        Mat4::from_translation(Vec3::new(self.sway, self.hip_height(), 0.0))
            * Mat4::from_rotation_y(self.twist)
            * Mat4::from_rotation_x(self.lean)
    }

    /// How far the hands are from as far as the arms go, below zero where they reach.
    fn too_far(&self, hands: [Vec3; 2]) -> f32 {
        let own = self.torso().inverse();
        let far = |i: usize, side: f32| {
            let shoulder = Vec3::new(side * SHOULDER_HALF, SPINE - 0.03, 0.0);
            own.transform_point3(hands[i]).distance(shoulder)
        };
        far(0, 1.0).max(far(1, -1.0)) - (UPPER_ARM + FOREARM - 0.015)
    }

    /// Leans on until both hands are where they have to be, and no further.
    fn bent_to(self, hands: [Vec3; 2]) -> Self {
        let leaning = |more: f32| Self {
            lean: self.lean + more,
            ..self
        };
        if self.too_far(hands) <= 0.0 {
            return self;
        }
        let (mut short, mut enough) = (0.0, 0.5);
        for _ in 0..10 {
            let half = (short + enough) * 0.5;
            if leaning(half).too_far(hands) > 0.0 {
                short = half;
            } else {
                enough = half;
            }
        }
        leaning(enough)
    }

    /// Puts hand `i` at a point, or as near as it reaches, however the body is turned.
    pub(super) fn put(self, i: usize, at: Vec3) -> Self {
        let to = self.torso().inverse().transform_point3(at);
        self.hold(i, to)
    }
}

/// Where hands are at work, more at the right one.
fn between(hands: [Vec3; 2]) -> Vec3 {
    hands[0].lerp(hands[1], 0.7)
}

/// What the hands of somebody at `task` are at, from how they hold themselves; nothing if it is not
/// work of the hands.
pub(super) fn hands_at(task: Option<TaskKind>, pose: &Pose) -> Option<Vec3> {
    use TaskKind as T;
    let hands = [0, 1].map(|i| (pose.torso() * pose.arm(i)[2].w_axis).truncate());
    match task? {
        T::Cut => Some(BITE),
        // At what is over the fire at the end of the stick.
        T::Cook => Some(between(hands) + Vec3::Z * 0.40),
        T::Pick | T::Nuts | T::Store | T::Gather | T::Tidy | T::Make | T::Knap | T::Strip => {
            Some(between(hands))
        }
        T::Twist | T::Tend | T::Hang | T::Trap | T::Butcher | T::Skins | T::Lay | T::Leaves => {
            Some(between(hands))
        }
        _ => None,
    }
}

/// Where an axe bites a tree.
const BITE: Vec3 = Vec3::new(0.0, 0.75, 0.85);
/// How far a head turns to the side and nods, against the trunk.
const TURNS: f32 = 1.10;
const NODS: f32 = 0.95;

impl Pose {
    /// Turns the head to a point as far as the neck goes. What is right before the face, as water in
    /// the hands, leaves it as it is.
    pub(super) fn looking_at(mut self, at: Vec3) -> Self {
        let to = self.torso().inverse().transform_point3(at) - v(0.0, SPINE + 0.16, 0.0);
        let much = ease((to.length() - 0.22) / 0.15);
        let yaw = to.x.atan2(to.z.max(0.05)).clamp(-TURNS, TURNS);
        let nod = (-to.y).atan2(to.x.hypot(to.z)).clamp(-NODS, NODS);
        self.head_yaw = mix(self.head_yaw, yaw, much);
        self.head_pitch = mix(self.head_pitch, nod + self.lean * 0.6, much);
        self
    }
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A pole from `a` to `b`, `thick` times as thick as its mesh.
fn pole(a: Vec3, b: Vec3, thick: f32) -> Mat4 {
    let way = (b - a).normalize_or(Vec3::Y);
    Mat4::from_scale_rotation_translation(
        Vec3::new(thick, a.distance(b), thick),
        Quat::from_rotation_arc(Vec3::Y, way),
        a,
    )
}

/// From the palm to the edge of a large flake.
const BLADE_M: f32 = 0.085;

/// A flake whose edge lies along `edge` at `on`, held from the side `up` of it: where the palm is,
/// and the flake.
fn blade(on: Vec3, up: Vec3, edge: Vec3) -> (Vec3, Mat4) {
    let up = up.normalize();
    let edge = (edge - up * edge.dot(up)).normalize();
    let palm = on + up * BLADE_M;
    let turned = Mat4::from_cols(
        up.cross(edge).extend(0.0),
        up.extend(0.0),
        edge.extend(0.0),
        palm.extend(1.0),
    );
    (palm, turned)
}

/// 0 to 1 along a stroke and back, no two quite as long, `n` of them and then a pause: how far along,
/// and how much of a pause.
fn stroke(c: f32, n: f32, rest: f32) -> (f32, f32) {
    let t = c.rem_euclid(n + rest);
    if t >= n {
        return (0.0, pulse(t, n, n + rest));
    }
    let k = c.floor();
    let f = c - k;
    let s = if f < 0.55 {
        ease(f / 0.55)
    } else {
        1.0 - ease((f - 0.55) / 0.45)
    };
    (s * (0.72 + 0.28 * visual_hash01(k as u32)), 0.0)
}

/// On the heels, with the left knee up.
const LOW_KNEE: Pose = Pose {
    hip: [0.90, 1.876],
    knee: [2.48, 1.876],
    ..STANDING
};
const ON_KNEES: Pose = Pose {
    hip: [0.10, 0.10],
    knee: [1.68, 1.68],
    ..STANDING
};
const ON_HEELS: Pose = Pose {
    hip: [0.90, 0.90],
    knee: [2.48, 2.48],
    ..STANDING
};

/// How the work of `task` looks at a moment, where the hands have something to be at.
pub(super) fn moment(task: Option<TaskKind>, m: Motion, with: &Carrying) -> Option<Moment> {
    if m.moving {
        return None;
    }
    // Several quick movements go into what other people at these tasks do once.
    let c = m.cycle
        * match (task?, with.act) {
            (TaskKind::Tend, _) => 2.0,
            (TaskKind::Pick, Act::Dig) => 1.6,
            _ => 1.0,
        };
    Some(match (task?, with.act) {
        (TaskKind::Shape, Act::ScrapeASpear) => scraping_lengthwise(c, with.made * 2.0, 2.2, 1.0),
        (TaskKind::Shape, Act::ScrapeAnArrow) => scraping_lengthwise(c, with.made * 2.0, 0.9, 0.42),
        (TaskKind::Shape, Act::ScrapeABow) => shaving_a_stave(c, with.made),
        (TaskKind::Shape, Act::HardenASpear) => over_the_embers(c, true),
        (TaskKind::Shape, Act::HeatAnArrow) => over_the_embers(c, false),
        (TaskKind::Shape, _) => cutting_a_shoot(c, with),
        (TaskKind::Pick, Act::Dig) => digging(c),
        (TaskKind::Drink, _) => drinking(c),
        (TaskKind::Leach, _) => rinsing(c),
        (TaskKind::Strip, _) if with.peeled_m <= 0.0 => cutting_nettles(c),
        (TaskKind::Tend, Act::Weave) => weaving(c, with.woven),
        (TaskKind::Tend, Act::Knot | Act::TieNooses) => knotting(c, with),
        (TaskKind::Cook, _) if with.spit => turning_a_spit(c),
        (TaskKind::Trap, _) if !with.skinning => {
            // The stick across the near ends of the logs.
            tying(c, v(0.0, 0.10, 0.57), Vec3::X)
        }
        (TaskKind::Build, _) if with.digs => raking(c, with.antler),
        (TaskKind::Build, _) => match with.works_at {
            Some(Reach { at, along }) if along.y.abs() > 0.97 => planting(c, at),
            Some(Reach { at, along }) => tying(c, at, along),
            None if with.low => laying_a_stick(c),
            None => tying(c, v(0.0, 1.0, 0.42), Vec3::X),
        },
        _ => return None,
    })
}

/// What part of its work somebody is at, where they hold themselves differently for each.
pub(super) fn stage(with: &Carrying) -> u32 {
    let at = |r: Reach| {
        let p = (r.at * 8.0).round();
        (p.x + 31.0 * p.y + 97.0 * p.z + 1_000.0) as u32
    };
    u32::from(with.made >= FELLED) + 2 * with.works_at.map_or(0, at)
}

/// Thickness against the mesh and length of what somebody cuts from a bush.
fn shoot(with: &Carrying) -> (f32, f32) {
    match with.craft {
        Some(Craft::Stave) => (1.55, 1.7),
        Some(Craft::Shafts) => (0.55, 1.3),
        _ => (1.0, 2.3),
    }
}

/// Kneeling at a shoot of a bush: the left hand bends it over while the right saws through its foot
/// with a flake. Then it lies across the raised knee and its twigs come off.
fn cutting_a_shoot(c: f32, with: &Carrying) -> Moment {
    let (s, rest) = stroke(c, 8.0, 2.0);
    let (thick, long) = shoot(with);
    let root = v(0.05, 0.0, 0.58);
    let cut = root + Vec3::Y * 0.20;
    let stump = pole(root, cut, thick);
    let crown = |foot: Vec3, way: Vec3| {
        let turned = Quat::from_rotation_arc(Vec3::Y, way);
        let size = Vec3::splat(long / 2.3);
        Mat4::from_scale_rotation_translation(size, turned, foot + way * (long * 0.52))
    };
    if with.made < FELLED {
        let through = with.made / FELLED;
        // Held aside, clear of the head, it gives way as it is cut, and springs a little with
        // every stroke.
        let bent = mix(0.40, 0.95, through * through) + 0.04 * s + 0.03 * (c * 0.9).sin();
        let way = v(bent.sin() * 0.92, bent.cos(), bent.sin() * 0.39).normalize();
        let grip = cut + way * 0.42;
        let on = cut + v(-0.012 * thick, 0.004, -0.045 + 0.10 * s);
        let (palm, flake) = blade(on, v(-0.62, 0.62, -0.48), Vec3::Z);
        let pose = Pose {
            lean: 0.84 + 0.07 * s - 0.20 * rest,
            twist: 0.05 * s,
            ..LOW_KNEE
        };
        return Moment::new(pose, [grip, palm])
            .at(on)
            .with(1, Part::Scraper, flake)
            .with(0, Part::Rod, pole(cut, cut + way * long, thick))
            .with(0, Part::Crown, crown(cut, way))
            .standing(Part::Rod, stump);
    }
    let trimmed = (with.made - FELLED) / (1.0 - FELLED);
    let near = v(-0.09, 0.385, 0.41);
    let out = (long * 0.62).min(1.09);
    let way = v(-(out * out - 0.325 * 0.325).sqrt(), 0.325, -0.08).normalize();
    // It is drawn on under the flake as it comes clean.
    let foot = near - way * (out + (long - 1.45).clamp(0.08, 0.30) * (1.0 - trimmed));
    let hold = near - way * 0.40;
    let on = near + way * (0.06 + 0.28 * s) + Vec3::Y * 0.016 * thick;
    let (palm, flake) = blade(on, v(-0.35, 0.90, -0.10), Vec3::Z);
    let pose = Pose {
        lean: 0.42 + 0.10 * s,
        twist: -0.10 * s,
        ..LOW_KNEE
    };
    let mut moment = Moment::new(pose, [hold, palm])
        .at(on)
        .with(1, Part::Scraper, flake)
        .with(0, Part::Rod, pole(foot, foot + way * long, thick))
        .standing(Part::Rod, stump);
    if trimmed < 0.5 {
        moment = moment.with(0, Part::Crown, crown(foot, way));
    }
    moment
}

/// Sitting with a shaft across the lap: long strokes of a flake away from the holding hand, and now
/// and then it is lifted to the eye to look along it. `done` of its bark is off.
fn scraping_lengthwise(c: f32, done: f32, long: f32, thick: f32) -> Moment {
    let (s, look) = stroke(c, 9.0, 3.0);
    let done = done.clamp(0.0, 1.0);
    let end = if long > 1.0 {
        mix(-1.45, -0.50, done)
    } else {
        mix(-0.52, -0.40, done)
    };
    let lift = v(0.0, 0.33, -0.05) * look;
    let foot = v(end, 0.205, 0.30) + lift;
    let tip = foot + v(long, 0.045 * long, 0.02 * long);
    let on = |x: f32| foot + (tip - foot) * ((x - foot.x) / (tip.x - foot.x));
    // Out along the wood pressed down, and back a little above it.
    let back = 0.02 * pulse(c.fract(), 0.55, 1.0) * f32::from(u8::from(look == 0.0));
    let at = on(mix(mix(0.10, -0.34, s), -0.14, look)) + Vec3::Y * (0.013 * thick + back);
    let (palm, flake) = blade(at, v(-0.10, 0.95, -0.30), Vec3::Z);
    let pose = Pose {
        lean: 0.32 + 0.10 * s - 0.14 * look,
        twist: -0.16 * s,
        ..CROSS_LEGGED
    };
    let bare = on(0.12).lerp(foot, (done - 0.6).max(0.0) * 2.5);
    Moment::new(pose, [on(0.27), palm])
        .at(at)
        .with(1, Part::Scraper, flake)
        .with(0, Part::Rod, pole(foot, bare, thick))
        .with(0, Part::Peeled, pole(bare, tip, thick))
}

/// Kneeling with a stave leant against the left shoulder and its foot on the ground in front: the
/// flake is drawn down it in long strokes that the back goes along with.
fn shaving_a_stave(c: f32, done: f32) -> Moment {
    let (s, rest) = stroke(c, 8.0, 3.0);
    let (foot, top) = (v(0.05, 0.0, 0.95), v(0.33, 1.0, 0.0));
    let way = (top - foot).normalize();
    let out = v(0.0, way.z.abs(), way.y).normalize();
    let hold = foot + way * 1.04;
    let on = foot + way * mix(0.94, 0.56, s) + out * 0.020;
    let (palm, flake) = blade(on, out + way * 0.5 - Vec3::X * 0.25, Vec3::X);
    let pose = Pose {
        lean: 0.26 + 0.18 * s - 0.12 * rest,
        twist: 0.22 + 0.05 * s,
        ..KNEELING
    };
    // Turned to look at the other side of it in the pauses.
    let turn = Mat4::from_rotation_y(rest * PI);
    let shaved = foot + way * mix(0.30, 1.10, done.clamp(0.0, 1.0));
    Moment::new(pose, [hold, palm])
        .at(on)
        .with(1, Part::Scraper, flake)
        .with(0, Part::Peeled, pole(foot, shaved, 1.55) * turn)
        .with(0, Part::Rod, pole(shaved, foot + way * 1.52, 1.55) * turn)
}

/// Sitting with a shaft held out over the embers, turned between the hands, and drawn back now and
/// then to look at its point.
fn over_the_embers(c: f32, spear: bool) -> Moment {
    let t = c.rem_euclid(14.0);
    let look = pulse(t, 9.5, 14.0);
    let turn = 0.5 * (c * 1.3).sin() * (1.0 - look);
    let (rear, tip, apart) = if spear {
        (v(-0.33, 0.31, 0.08), v(0.0, 0.42, 1.20), 0.42)
    } else {
        (v(-0.24, 0.36, 0.22), v(0.0, 0.40, 1.02), 0.24)
    };
    let way = (tip - rear).normalize();
    let back = (Vec3::Y * 0.10 - way * 0.16) * look;
    let (rear, tip) = (rear + back, tip + back);
    let pose = Pose {
        lean: 0.30 + 0.02 * (c * 0.8).sin() - 0.12 * look,
        twist: -0.22,
        ..CROSS_LEGGED
    };
    let lies = Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Z, way), tip)
        * Mat4::from_rotation_z(turn * 3.0);
    let (part, half) = if spear {
        (Part::ThrowingSpear, 1.1)
    } else {
        (Part::Arrow, HALF_ARROW_M)
    };
    let lies = lies * Mat4::from_translation(Vec3::Z * -half);
    let roll = Vec3::Y * 0.012 * turn;
    Moment::new(pose, [rear + way * apart + roll, rear - roll])
        .at(tip)
        .with(1, part, lies)
}

/// Kneeling beside a root with the stick in both hands: three thrusts, a heave on its end, and then
/// the right hand takes hold of the root, pulls it out and lays it aside.
fn digging(c: f32) -> Moment {
    let n = c.rem_euclid(7.0);
    let t = n.fract();
    let (mut up, mut tilt, mut pull) = (0.0, 0.0, 0.0);
    if n < 3.0 {
        // Up slowly, down fast.
        let high = if t < 0.60 {
            ease(t / 0.60)
        } else {
            1.0 - ((t - 0.60) / 0.14).clamp(0.0, 1.0).powi(2)
        };
        up = 0.17 * high * (0.8 + 0.2 * visual_hash01(c.floor() as u32));
    } else if n < 4.4 {
        tilt = pulse(n, 3.0, 4.4);
    } else {
        pull = (n - 4.4) / 2.6;
    }
    let ground = v(-0.04, 0.0, 0.52);
    let top = v(-0.37, 0.84, 0.32) - v(0.02, 0.10, 0.08) * tilt;
    let way = (top - ground).normalize();
    let point = ground - way * (0.14 - up);
    let grasps = ease(pull / 0.24);
    let lifts = ease((pull - 0.32) / 0.20);
    let lays = ease((pull - 0.58) / 0.16);
    let back = ease((pull - 0.78) / 0.22);
    let bend = grasps * (1.0 - lifts);
    let pose = Pose {
        lean: 0.86 - 0.42 * up - 0.04 * tilt + 0.34 * bend - 0.10 * lifts * (1.0 - lays)
            + 0.22 * lays * (1.0 - back),
        twist: -0.05 + 0.22 * bend - 0.12 * lays * (1.0 - back),
        ..ON_KNEES
    };
    let left = point + way * mix(0.55, 0.50, bend);
    let rest = point + way * 0.76;
    let right = rest
        .lerp(v(0.03, 0.13, 0.54), grasps)
        .lerp(v(-0.08, 0.42, 0.50), lifts)
        .lerp(v(-0.40, 0.20, 0.38), lays)
        .lerp(rest, back);
    let stick =
        Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Y, way), point + way * 0.56);
    let moment = Moment::new(pose, [left, right])
        .at(ground.lerp(right, grasps * (1.0 - back)))
        .with(0, Part::DiggingStick, stick);
    if (0.25..0.76).contains(&pull) {
        let root = Mat4::from_translation(right + Vec3::Y * 0.02);
        return moment.with(1, Part::OneRoots, root * Mat4::from_scale(Vec3::splat(0.6)));
    }
    moment
}

/// Down on the heels at the edge: both hands scoop, come up cupped, and the head goes to them.
fn drinking(c: f32) -> Moment {
    let f = c.fract();
    let up = ease((f - 0.28) / 0.22) * (1.0 - ease((f - 0.80) / 0.20));
    let pose = Pose {
        lean: mix(1.22, 0.34, up),
        head_pitch: mix(0.15, -0.02 - 0.18 * pulse(f, 0.50, 0.80), up),
        ..ON_HEELS
    };
    let head = pose.torso()
        * Mat4::from_translation(Vec3::Y * (SPINE + 0.06))
        * Mat4::from_rotation_x(pose.head_pitch - pose.lean * 0.6);
    let mouth = head.transform_point3(v(0.0, 0.045, 0.155));
    // Apart as they go in, then together.
    let apart = 0.05 * (PI * (f / 0.20).min(1.0)).sin();
    let hands = [1.0, -1.0].map(|side: f32| {
        let dip = v(side * (0.035 + apart), 0.035, 0.66);
        dip.lerp(mouth + v(side * 0.03, -0.085, 0.0), up)
    });
    Moment::new(pose, hands)
}

/// On the knees at the water, stirring what lies in a hollow of the wet sand with both hands.
fn rinsing(c: f32) -> Moment {
    let a = c * TAU;
    let slow = 0.75 + 0.25 * (a * 0.13).sin();
    let pose = Pose {
        lean: 0.98 + 0.03 * a.sin(),
        twist: 0.05 * a.cos(),
        ..ON_HEELS
    };
    let round = |turn: f32| v((a + turn).cos() * 0.05, 0.0, (a + turn).sin() * 0.07) * slow;
    Moment::new(
        pose,
        [
            v(0.11, 0.06, 0.56) + round(0.0),
            v(-0.11, 0.06, 0.56) + round(PI),
        ],
    )
}

/// Stooping to cut a nettle at its foot, then standing with it across in front and drawing the fibre
/// off along the stem.
fn cutting_nettles(c: f32) -> Moment {
    let c = c.fract();
    let down = 1.0 - ease((c - 0.18) / 0.12) * ease((1.0 - c) / 0.14);
    let saw = 0.05 * (c * TAU * 8.0).sin() * down;
    let draw = pulse(
        ((c - 0.30) / 0.56 * 4.0).clamp(0.0, 4.0).fract(),
        0.05,
        0.95,
    ) * (1.0 - down);
    let pose = Pose {
        lean: 0.16 + 0.80 * down + 0.03 * draw,
        twist: -0.18 * draw,
        hip: [0.05 + 1.35 * down, 0.05 + 1.25 * down],
        knee: [0.10 + 1.95 * down, 0.10 + 1.90 * down],
        ..STANDING
    };
    let foot = v(0.0, 0.10, 0.60);
    // Bent over to the right where it grew, clear of the face, and across the front once it is cut.
    let way = v(-0.90, 0.22, 0.36)
        .normalize()
        .lerp(v(-0.80, 0.42, 0.42), down)
        .normalize();
    let grip = v(0.16, 1.02, 0.34).lerp(foot + way * 0.16, down);
    let along = grip + way * mix(0.10, 0.50, draw);
    let on = along.lerp(foot + v(-0.015, 0.02, saw), down);
    let up = v(0.0, 1.0, -0.15).lerp(v(-0.62, 0.62, -0.48), down);
    let (palm, flake) = blade(on, up, Vec3::Z);
    let stem = Mat4::from_rotation_translation(
        Quat::from_rotation_arc(v(0.10, 0.98, 0.12).normalize(), way),
        grip - way * (0.12 * down),
    );
    Moment::new(pose, [grip, palm])
        .with(1, Part::Scraper, flake)
        .with(0, Part::Nettle, stem)
}

/// How far in front the basket stands.
const BASKET_M: f32 = 0.56;

/// Sitting with a basket trap on its closed end: the left hand holds the rim, the right takes a rod
/// round it, in front of one and behind the next, and presses it down.
fn weaving(c: f32, done: f32) -> Moment {
    let long = 0.30 + 0.70 * done;
    let rim = 0.95 * long;
    let t = c.rem_euclid(6.0);
    let press = pulse(t, 4.4, 5.8);
    let round = ease(t / 4.4) * (1.0 - ease((t - 5.2) / 0.8));
    let weave = (c * TAU).sin() * (1.0 - press);
    let wide = 0.10 + 0.11 * done;
    // The higher it is, the nearer to the body the hand stays.
    let a = mix(mix(-0.35, 0.25, done), 1.2, round);
    let middle = v(0.0, rim, BASKET_M);
    let right = middle
        + v(-a.cos() * wide, 0.0, -a.sin() * wide)
        + v(0.0, 0.03 + 0.012 * weave - 0.05 * press, 0.018 * weave);
    let left = middle + v(wide, -0.03, -0.05);
    let pose = Pose {
        lean: 0.24 + 0.05 * press + 0.02 * (c * 0.7).sin(),
        twist: 0.10 * round,
        ..CROSS_LEGGED
    };
    let stands = Mat4::from_translation(v(0.0, 0.5 * long, BASKET_M))
        * Mat4::from_rotation_x(-PI * 0.5)
        * Mat4::from_scale(Vec3::new(1.0, 1.0, long))
        * Mat4::from_translation(Vec3::Y * -0.20);
    Moment::new(pose, [left, right]).standing(Part::Basket, stands)
}

/// Sitting with cord in both hands: a loop round the fingers of the left, through it, and the right
/// draws the knot tight with a long pull.
fn knotting(c: f32, with: &Carrying) -> Moment {
    let t = c.rem_euclid(4.0);
    let a = t * TAU * 0.8;
    let loops = ease(t / 0.4) * (1.0 - ease((t - 2.2) / 0.4));
    let pulls = pulse(t, 2.4, 3.8);
    let left = v(0.09, 0.40, 0.36);
    let right = left
        + v(-0.10, 0.02, 0.0)
        + v(-0.03 * a.cos(), 0.045 * a.sin(), 0.02 * a.cos()) * loops
        + v(-0.28, 0.07, 0.02) * pulls;
    let pose = Pose {
        lean: 0.27 - 0.04 * pulls + 0.02 * (c * 0.6).sin(),
        twist: -0.10 * pulls,
        ..CROSS_LEGGED
    };
    let moment = Moment::new(pose, [left, right]).with(1, Part::Twine, strip(left, right));
    if with.act == Act::Knot {
        // It hangs from the left hand over the shins.
        let size = Mat4::from_scale(Vec3::new(1.4, 0.55, 1.4) * (0.45 + 0.30 * with.woven));
        return moment.with(0, Part::NetBunch, Mat4::from_translation(left) * size);
    }
    // What is made of it so far hangs from the left hand.
    let hangs = Mat4::from_translation(left - Vec3::Y * 0.12)
        * Mat4::from_rotation_z(PI * 0.5)
        * Mat4::from_scale(Vec3::splat(0.8));
    moment.with(0, Part::Coil, hangs)
}

/// Kneeling at the end of a spit with the right hand round it, which gives it half a turn now and
/// then. The other hand rests on the knee.
fn turning_a_spit(c: f32) -> Moment {
    let a = c * TAU;
    // The same half turn as the roast makes.
    let turn = pulse(c.fract(), 0.50, 0.90);
    let wrist = 0.025 * turn * (c * TAU * 5.0).sin();
    let pose = Pose {
        lean: 0.18 + 0.012 * (a * 3.0).sin() + 0.07 * turn,
        twist: 0.18 + 0.05 * turn,
        ..KNEELING
    };
    let knee = v(0.13, pose.hip_height() + 0.03, 0.30);
    // The roast is further along it.
    Moment::new(pose, [knee, v(-0.16, 0.80 + wrist, 0.42)]).at(v(-0.14, 0.78, 0.85))
}

/// At a place where two poles meet, from the knees to above the head: the left hand holds them
/// together, the right winds a strip round them and draws it tight.
fn tying(c: f32, at: Vec3, along: Vec3) -> Moment {
    let t = c.rem_euclid(6.0);
    let tight = pulse(t, 4.2, 5.2);
    let winds = ease(t / 0.4) * (1.0 - ease((t - 4.0) / 0.3));
    let a = t * TAU * 0.8;
    // The end of it that is held is towards the left hand.
    let along = if along.x < -0.05 || (along.x.abs() <= 0.05 && along.y < 0.0) {
        -along
    } else {
        along
    };
    let sway = 0.03 * a.sin() * winds;
    let body = if at.y < LOW_WORK_M {
        let low = ease((LOW_WORK_M - at.y) / 0.40);
        Pose {
            lean: mix(0.45, 1.05, low) + sway - 0.05 * tight,
            ..ON_KNEES
        }
    } else {
        let high = ease((at.y - 0.95) / 0.45);
        let low = 1.0 - ease((at.y - LOW_WORK_M) / 0.40);
        Pose {
            lean: mix(0.34 + 0.30 * low, 0.10, high) + 0.6 * sway - 0.05 * tight,
            hip: [0.30 + 0.55 * low, 0.10 + 0.45 * low],
            knee: [0.34 + 0.85 * low, 0.26 + 0.75 * low],
            ..STANDING
        }
    };
    let aside = at.x.atan2(at.z.max(0.2));
    let pose = Pose {
        twist: 0.70 * aside,
        ..body
    };
    let left = at + along * 0.09 - v(0.0, 0.02, 0.02);
    let across = along.cross(Vec3::X).normalize_or(Vec3::Y);
    let across = if across.y < 0.0 { -across } else { across };
    let round = across * a.sin() * 0.055 - v(0.0, 0.0, 0.05) * a.cos();
    let right = at - along * 0.08 + (round - Vec3::Z * 0.01) * winds
        - v(0.02, 0.03, 0.10) * tight
        - Vec3::Z * 0.05 * (1.0 - winds) * (1.0 - tight);
    // From the joint to the hand that winds.
    let from = at - along * 0.03;
    let moment = Moment::new(pose, [left, right]).at(at);
    moment.with(1, Part::Twine, strip(from, right))
}

/// A strip of bast from one point to another, a finger wide.
pub(super) fn strip(from: Vec3, to: Vec3) -> Mat4 {
    Mat4::from_scale_rotation_translation(
        Vec3::new(from.distance(to), 2.5, 2.5),
        Quat::from_rotation_arc(Vec3::X, (to - from).normalize_or(Vec3::X)),
        from,
    )
}

/// Pressing an upright pole into the ground with both hands: a few heavy pushes with the whole back,
/// then it is rocked and looked at.
fn planting(c: f32, at: Vec3) -> Moment {
    let (s, rest) = stroke(c, 5.0, 2.0);
    let low = ease((1.05 - at.y) / 0.45);
    let body = if at.y < LOW_WORK_M {
        ON_KNEES
    } else {
        STANDING
    };
    let pose = Pose {
        lean: mix(0.16, 0.48, low) + 0.13 * s - 0.05 * rest,
        twist: 0.70 * at.x.atan2(at.z.max(0.2)),
        hip: if at.y < LOW_WORK_M {
            body.hip
        } else {
            [0.42 + 0.10 * s, 0.05 + 0.10 * s]
        },
        knee: if at.y < LOW_WORK_M {
            body.knee
        } else {
            [0.45 + 0.15 * s, 0.22 + 0.15 * s]
        },
        ..body
    };
    let near = Vec3::Z * 0.02;
    let slide = Vec3::Y * 0.02 * s;
    Moment::new(
        pose,
        [
            at + Vec3::Y * 0.13 - near - slide,
            at - Vec3::Y * 0.10 - near - slide,
        ],
    )
}

/// On the knees: a stick is taken up from beside them, laid down in front with both hands and pressed
/// into its place.
fn laying_a_stick(c: f32) -> Moment {
    let t = c.rem_euclid(3.0) / 3.0;
    // Over to the right for it, and to the front with it.
    let fetch = 1.0 - ease((t - 0.10) / 0.28) * (1.0 - ease((t - 0.84) / 0.16));
    let lift = (PI * ease((t - 0.10) / 0.35)).sin().max(0.0);
    let press = pulse(t, 0.46, 0.80);
    let middle = v(0.0, 0.10, 0.52).lerp(v(-0.26, 0.10, 0.42), fetch)
        + Vec3::Y * (0.16 * lift - 0.03 * press);
    let wiggle = Vec3::X * 0.02 * (c * TAU * 1.3).sin() * press;
    let pose = Pose {
        lean: 1.00 - 0.25 * lift + 0.06 * press,
        twist: -0.40 * fetch,
        ..ON_KNEES
    };
    let hands = [1.0, -1.0].map(|side: f32| middle + wiggle + Vec3::X * 0.15 * side);
    let moment = Moment::new(pose, hands);
    if (0.10..0.82).contains(&t) {
        return moment.with(1, Part::Stick, Mat4::from_translation(middle + wiggle));
    }
    moment
}

/// On the knees, drawing earth towards them with an antler in both hands, or with the hands alone.
fn raking(c: f32, antler: bool) -> Moment {
    let (s, rest) = stroke(c, 7.0, 2.0);
    let lift = pulse(c.fract(), 0.50, 1.0) * (1.0 - rest).min(1.0);
    let pose = Pose {
        lean: 1.12 - 0.22 * s - 0.20 * rest,
        twist: -0.06 * s,
        ..ON_KNEES
    };
    let reach = v(0.0, 0.09 + 0.10 * lift + 0.12 * rest, 0.70 - 0.24 * s);
    let (up, wide) = if antler { (0.16, 0.05) } else { (0.0, 0.11) };
    let hands = [1.0, -1.0].map(|side: f32| {
        reach
            + v(
                side * wide,
                up + side * wide * if antler { 1.2 } else { 0.0 },
                0.0,
            )
    });
    let moment = Moment::new(pose, hands);
    if antler {
        // Held by the bone, with the points down and forward.
        let turned = Mat4::from_rotation_x(2.3) * Mat4::from_scale(Vec3::splat(0.8));
        return moment.with(1, Part::Antlers, Mat4::from_translation(hands[1]) * turned);
    }
    moment
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camp::Piece;
    use crate::goods::Flesh;
    use std::sync::OnceLock;
    use valley_core::carcass::Remains;

    type Dress = fn(&mut Carrying);

    /// Every work with its own `moment`, at its different stages.
    fn crafts() -> Vec<(&'static str, TaskKind, Carrying)> {
        use TaskKind as T;
        let at = |x: f32, y: f32, z: f32, along: Vec3| {
            let at = v(x, y, z);
            Some(Reach { at, along })
        };
        let all: Vec<(&'static str, TaskKind, Dress)> = vec![
            ("cut", T::Shape, |c| c.made = 0.05),
            ("cut through", T::Shape, |c| c.made = 0.59),
            ("trim", T::Shape, |c| c.made = 0.61),
            ("trimmed", T::Shape, |c| c.made = 0.99),
            ("shafts", T::Shape, |c| {
                (c.craft, c.made) = (Some(Craft::Shafts), 0.8);
            }),
            ("spear", T::Shape, |c| c.act = Act::ScrapeASpear),
            ("bare spear", T::Shape, |c| {
                (c.act, c.made) = (Act::ScrapeASpear, 0.5);
            }),
            ("arrow", T::Shape, |c| c.act = Act::ScrapeAnArrow),
            ("bow", T::Shape, |c| c.act = Act::ScrapeABow),
            ("harden", T::Shape, |c| c.act = Act::HardenASpear),
            ("heat", T::Shape, |c| c.act = Act::HeatAnArrow),
            ("dig", T::Pick, |c| c.act = Act::Dig),
            ("drink", T::Drink, |_| {}),
            ("rinse", T::Leach, |_| {}),
            ("nettles", T::Strip, |_| {}),
            ("weave", T::Tend, |c| (c.act, c.woven) = (Act::Weave, 0.1)),
            ("weave more", T::Tend, |c| {
                (c.act, c.woven) = (Act::Weave, 0.9);
            }),
            ("knot", T::Tend, |c| (c.act, c.woven) = (Act::Knot, 0.5)),
            ("nooses", T::Tend, |c| c.act = Act::TieNooses),
            ("spit", T::Cook, |c| c.spit = true),
            ("trap", T::Trap, |_| {}),
            ("lay a stick", T::Build, |c| c.low = true),
            ("rake", T::Build, |c| c.digs = true),
            ("rake with an antler", T::Build, |c| {
                (c.digs, c.antler) = (true, true);
            }),
        ];
        let mut out: Vec<_> = (all.into_iter())
            .map(|(name, task, dress)| {
                let mut with = Carrying::default();
                dress(&mut with);
                (name, task, with)
            })
            .collect();
        for (name, works_at) in [
            ("tie high", at(0.0, 1.41, 0.42, Vec3::X)),
            ("tie", at(0.0, 1.0, 0.42, Vec3::X)),
            ("tie low", at(0.0, 0.7, 0.42, Vec3::X)),
            ("tie at the knees", at(0.0, 0.46, 0.42, Vec3::X)),
            ("tie a slope", at(0.0, 1.1, 0.42, v(0.6, 0.8, 0.0))),
            ("tie a slope away", at(0.0, 1.1, 0.42, v(0.0, 0.8, 0.6))),
            ("plant", at(0.0, 1.1, 0.42, Vec3::Y)),
            ("plant low", at(0.0, 0.56, 0.42, Vec3::Y)),
        ] {
            let with = Carrying {
                works_at,
                ..Carrying::default()
            };
            out.push((name, T::Build, with));
        }
        out
    }

    fn at_work(cycle: f32) -> Motion {
        Motion {
            cycle,
            ..Motion::default()
        }
    }

    /// Points on all edges of the mesh of a thing, not a hand's breadth apart.
    fn points(part: Part) -> &'static [Vec3] {
        static ALL: OnceLock<Vec<Vec<Vec3>>> = OnceLock::new();
        let of = |part: Part| {
            let mesh = part_mesh(part);
            let at: Vec<Vec3> = (mesh.floats.chunks(10))
                .map(|f| v(f[0], f[1], f[2]))
                .collect();
            let mut out = Vec::new();
            for t in at.chunks(3) {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    let n = (a.distance(b) / 0.05).ceil().max(1.0) as usize;
                    out.extend((0..n).map(|i| a.lerp(b, i as f32 / n as f32)));
                }
            }
            out
        };
        &ALL.get_or_init(|| PARTS.map(of).to_vec())[part as usize]
    }

    /// How deep a point is in the trunk or the head, from 0 at the skin to 1 in the middle.
    fn deep(torso_inv: Mat4, head_inv: Mat4, p: Vec3) -> f32 {
        let t = torso_inv.transform_point3(p);
        let h = head_inv.transform_point3(p) - Vec3::Y * 0.09;
        let trunk = if (0.0..SPINE - 0.03).contains(&t.y) {
            1.0 - Vec2::new(t.x / 0.15, t.z / 0.09).length()
        } else {
            0.0
        };
        trunk.max(1.0 - h.length() / 0.085)
    }

    #[test]
    fn hands_are_at_what_they_work_on() {
        let mut wrong = Vec::new();
        for (name, task, with) in crafts() {
            let mut worst = (0.0_f32, 0.0, 0);
            for i in 0..600 {
                let c = i as f32 * 0.05;
                let moment = moment(Some(task), at_work(c), &with).expect("a moment");
                for (hand, to) in moment.hands.into_iter().enumerate() {
                    let palm = moment.pose.torso() * moment.pose.arm(hand)[2].w_axis;
                    let gap = palm.truncate().distance(to);
                    if gap > worst.0 {
                        worst = (gap, c, hand);
                    }
                }
            }
            if worst.0 > 0.03 {
                wrong.push(format!(
                    "{name}: hand {} off by {:.3} at {:.2}",
                    worst.2, worst.0, worst.1
                ));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The deepest that anything somebody has with them is in their trunk or head.
    fn deepest(task: TaskKind, m: Motion, with: &Carrying, worn: &[Part]) -> (f32, Part) {
        let pose = pose_for(Some(task), m, 1, with);
        let (mut torso, mut head) = (Mat4::IDENTITY, Mat4::IDENTITY);
        let mut things = Vec::new();
        place_parts(
            &pose,
            Mat4::IDENTITY,
            Some(task),
            m,
            with,
            1.0,
            |part, at| match part {
                Part::Torso => torso = at.inverse(),
                Part::Head => head = at.inverse(),
                _ if !worn.contains(&part) => things.push((part, at)),
                _ => {}
            },
        );
        let mut most = (0.0, Part::Torso);
        for (part, at) in things {
            for &p in points(part) {
                let d = deep(torso, head, at.transform_point3(p));
                if d > most.0 {
                    most = (d, part);
                }
            }
        }
        most
    }

    /// What is on somebody who has nothing with them.
    fn body() -> Vec<Part> {
        let mut out = Vec::new();
        let (pose, none) = (STANDING, Carrying::default());
        let still = Motion::default();
        place_parts(&pose, Mat4::IDENTITY, None, still, &none, 1.0, |part, _| {
            out.push(part)
        });
        out
    }

    #[test]
    fn nothing_worked_on_goes_through_the_body() {
        let body = body();
        let mut wrong = Vec::new();
        for (name, task, with) in crafts() {
            let worst = (0..80)
                .map(|i| deepest(task, at_work(i as f32 * 0.19), &with, &body))
                .fold((0.0, Part::Torso), |a, b| if b.0 > a.0 { b } else { a });
            if worst.0 > 0.0 {
                wrong.push(format!("{name}: {:?} {:.2} deep", worst.1, worst.0));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn limbs_of_people_at_work_are_above_the_ground() {
        let mut wrong = Vec::new();
        for (name, task, with) in crafts() {
            let mut low = (9.0_f32, Part::Torso);
            for i in 0..400 {
                let m = at_work(i as f32 * 0.05);
                let pose = pose_for(Some(task), m, 1, &with);
                place_parts(
                    &pose,
                    Mat4::IDENTITY,
                    None,
                    m,
                    &Carrying::default(),
                    1.0,
                    |part, at| {
                        let end = match part {
                            Part::Shin => ANKLE - SHIN,
                            Part::Thigh => -THIGH,
                            Part::Forearm => -FOREARM,
                            _ => return,
                        };
                        let y = at.transform_point3(Vec3::Y * end).y;
                        if y < low.0 {
                            low = (y, part);
                        }
                    },
                );
            }
            if low.0 < 0.0 {
                wrong.push(format!("{name}: {:?} at {:.3}", low.1, low.0));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Where their face is, and the way it looks.
    fn face(task: TaskKind, m: Motion, with: &Carrying) -> Mat4 {
        let pose = pose_for(Some(task), m, 1, with);
        let mut head = Mat4::IDENTITY;
        let none = Carrying::default();
        place_parts(&pose, Mat4::IDENTITY, None, m, &none, 1.0, |part, at| {
            if part == Part::Head {
                head = at;
            }
        });
        head * Mat4::from_translation(Vec3::Y * 0.10)
    }

    #[test]
    fn people_look_at_what_their_hands_are_at() {
        let mut wrong = Vec::new();
        for (name, task, with) in crafts() {
            let mut most = (0.0_f32, 0.0);
            for i in 0..400 {
                let m = at_work(i as f32 * 0.05);
                let at = moment(Some(task), m, &with).expect("a moment").at;
                let to = face(task, m, &with).inverse().transform_point3(at);
                let off = to.angle_between(Vec3::Z);
                // Water in the hands is at the mouth.
                if to.length() > 0.40 && off > most.0 {
                    most = (off, m.cycle);
                }
            }
            // The eyes do the rest.
            if most.0 > 0.45 {
                wrong.push(format!("{name}: {:.2} off at {:.2}", most.0, most.1));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_nettle_is_cut_clear_of_the_face() {
        let with = Carrying::default();
        for i in 0..100 {
            let m = at_work(i as f32 * 0.01);
            let face = face(TaskKind::Strip, m, &with).inverse();
            let pose = pose_for(Some(TaskKind::Strip), m, 1, &with);
            let task = Some(TaskKind::Strip);
            place_parts(&pose, Mat4::IDENTITY, task, m, &with, 1.0, |part, at| {
                if part != Part::Nettle {
                    return;
                }
                for &p in points(part) {
                    let p = face.transform_point3(at.transform_point3(p));
                    let before = p.x.abs() < 0.10 && p.y.abs() < 0.12 && (0.0..0.30).contains(&p.z);
                    assert!(!before, "at {}: {p}", m.cycle);
                }
            });
        }
    }

    /// Hands in real time go no faster than hands do.
    #[test]
    fn work_goes_on_without_a_jump() {
        const STEP: f32 = 0.0025;
        let mut wrong = Vec::new();
        for (name, task, with) in crafts() {
            let mut last: Option<[Vec3; 2]> = None;
            let mut most = (0.0_f32, 0.0);
            for i in 0..12_000 {
                let c = i as f32 * STEP;
                let hands = moment(Some(task), at_work(c), &with)
                    .expect("a moment")
                    .hands;
                if let Some(last) = last {
                    let far = hands[0].distance(last[0]).max(hands[1].distance(last[1]));
                    let speed = far / STEP * rhythm(Some(task)).0;
                    if speed > most.0 {
                        most = (speed, c);
                    }
                }
                last = Some(hands);
            }
            if most.0 > 4.0 {
                wrong.push(format!("{name}: {:.1} m/s at {:.2}", most.0, most.1));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn nothing_carried_goes_through_the_body() {
        let body = body();
        let fish = Piece {
            flesh: Flesh::Fish,
            kg: 0.5,
        };
        let loads: Vec<(&str, Carrying)> = {
            let of = |dress: &dyn Fn(&mut Carrying)| {
                let mut c = Carrying::default();
                dress(&mut c);
                c
            };
            vec![
                ("log", of(&|c| c.log = true)),
                (
                    "log, spear, axe",
                    of(&|c| (c.log, c.spears, c.axe) = (true, 1, true)),
                ),
                ("bark", of(&|c| c.bark = true)),
                ("sticks", of(&|c| c.sticks = 9)),
                (
                    "sticks on the back, spears",
                    of(&|c| {
                        (c.strap, c.sticks, c.on_back) = (true, 14, 14);
                        c.spears = 2;
                    }),
                ),
                (
                    "tray, bow, axe",
                    of(&|c| {
                        (c.tray, c.berries_kg, c.bows, c.arrows, c.axe) = (true, 2.0, 1, 3, true);
                    }),
                ),
                (
                    "fish, spear for them",
                    of(&|c| {
                        c.strung = vec![fish; 3];
                        c.spear = true;
                    }),
                ),
                (
                    "fish, spears, bow",
                    of(&|c| {
                        c.strung = vec![fish; 3];
                        (c.spears, c.bows, c.arrows) = (2, 1, 3);
                    }),
                ),
                (
                    "venison, spear",
                    of(&|c| {
                        (c.venison_kg, c.spears) = (12.0, 1);
                    }),
                ),
                (
                    "hide, spear",
                    of(&|c| {
                        c.spears = 1;
                        c.bag = Remains {
                            hides: 1,
                            ..Remains::default()
                        };
                    }),
                ),
                ("basket, net", of(&|c| c.sets = [1, 6, 0])),
                ("nooses, axe", of(&|c| (c.sets, c.axe) = ([0, 0, 1], true))),
                (
                    "skins, bow, spears, axe",
                    of(&|c| {
                        (c.skins, c.bows, c.spears, c.axe) = (true, 1, 1, true);
                    }),
                ),
                ("leaves, axe", of(&|c| (c.leaves_kg, c.axe) = (4.0, true))),
                ("bracken", of(&|c| (c.leaves_kg, c.bracken) = (5.0, 1.0))),
                (
                    "child, spear, bow",
                    of(&|c| {
                        (c.child, c.spears, c.bows) = (true, 1, 1);
                    }),
                ),
            ]
        };
        let mut wrong = Vec::new();
        for (name, with) in loads {
            let worst = (0..24)
                .map(|i| {
                    let t = i as f32 / 24.0;
                    let m = Motion {
                        moving: true,
                        cycle: t,
                        strides: t,
                        stride: 1.35,
                        ..Motion::default()
                    };
                    deepest(TaskKind::Walk, m, &with, &body)
                })
                .fold((0.0, Part::Torso), |a, b| if b.0 > a.0 { b } else { a });
            if worst.0 > 0.05 {
                wrong.push(format!("{name}: {:?} {:.2} deep", worst.1, worst.0));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
