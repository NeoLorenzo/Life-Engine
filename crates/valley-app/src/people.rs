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

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use valley_core::carcass::Remains;
use valley_core::clothes::Garment;
use valley_core::engine::{Forager, ValleyState};
use valley_core::nets::SetKind;
use valley_core::tasks::{ActionReason, TaskKind};

use crate::camp::Piece;
use crate::ducks::clutch_mesh;
use crate::evening::{self, Sitting};
use crate::fibre::push_nettle;
use crate::geometry::{MODEL_FLOATS_PER_VERT, ModelMeshData};
use crate::goods::{
    FUR, Flesh, INNER_BARK, SHEET_BARK, TIE, coil_turn, push_leaf, shade, skin_mesh,
};
use crate::hunt::{
    BRACED_M, DRAWN_M, HALF_ARROW_M, antlers_mesh, arrow_mesh, bow_mesh, bow_pieces, joint_mesh,
    limb_mesh, lying_bow, rolled_hide_mesh, spear_mesh, stave_mesh, string_mesh,
};
use crate::season::{
    BERRY_RED, HAIR_DARK, HUT_LOG, NUT_BROWN, ROCK_GREY, SKIN_TONE, TRUNK_BROWN, visual_hash01,
};
use crate::sets::{NET_BUNCH_M2, basket_mesh, bunch_mesh};
use crate::wild::digging_stick;
use crate::wound::{FRESH, PEEL_M, RIND, gathered, gripped, pulled};
use valley_core::view::PlaceKind;
use valley_core::weapons::Craft;

/// Wood hardened in the fire.
const CHARRED: [f32; 3] = [0.10, 0.085, 0.075];
pub const THIGH: f32 = 0.43;
pub const SHIN: f32 = 0.45;
/// The ankle above the sole.
const ANKLE: f32 = 0.065;
pub const UPPER_ARM: f32 = 0.29;
pub const FOREARM: f32 = 0.28;
pub const SPINE: f32 = 0.50;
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
    Foot,
    Axe,
    Spear,
    /// One stick of firewood, along x.
    Stick,
    /// A kilogram of each, in a heap.
    Berries,
    Nuts,
    Log,
    /// Sheets of bark rolled into each other.
    BarkRoll,
    Cobble,
    /// A stick to hold over the fire.
    Skewer,
    /// The green twig fish are strung on by the gills, and halves of hare by the leg.
    Twig,
    OneFish,
    /// A full bundle of leaves, `LEAF_BUNDLE_KG`.
    Leaves,
    OneHalf,
    /// The same off the fire.
    RoastFish,
    RoastHalf,
    /// A hare's skin hanging from the hand.
    Pelt,
    /// A sharp flake struck off a stone.
    Flake,
    /// A metre of bark strip hanging from the hand.
    Ribbon,
    /// A cut nettle held by its foot.
    Nettle,
    /// A length of cord across, between the hands.
    Twine,
    /// One turn of strip or cord lying in a coil, and one round the waist.
    Coil,
    Turn,
    /// A sheet of bark folded up and tied at the corners.
    Tray,
    /// A bucket of birch bark by its cord, with the hand at the origin, and the top of the water.
    Bucket,
    Water,
    /// The two loops of a strap for the back, round the shoulders.
    Strap,
    /// A straight pole with a point, along +z, held near its middle at the origin.
    ThrowingSpear,
    OneCut,
    RoastCut,
    /// A kilogram of roots tied by their tops, and the same off the fire.
    OneRoots,
    RoastRoots,
    /// A duck by its feet, and the same off the fire.
    OneDuck,
    RoastDuck,
    /// Half a kilogram of duck eggs.
    Eggs,
    /// Upright and held at the origin.
    DiggingStick,
    /// A kilogram of venison on the bone, along z.
    Joint,
    /// A deer's hide rolled up, along x, with the fur in.
    RolledHide,
    /// A pair of antlers with the bone between them.
    Antlers,
    /// As the spear.
    Arrow,
    /// A strung bow, one of its limbs, and a metre of its string along +y.
    Bow,
    Limb,
    BowString,
    Stave,
    /// A basket trap along z with its mouth at the front, and a net gathered up.
    Basket,
    NetBunch,
    /// What people wear, of the hide of deer and of the skins of hares.
    Tunic,
    Sleeve,
    Cape,
    Trouser,
    Gaiter,
    Shoe,
    TunicOfHare,
    SleeveOfHare,
    CapeOfHare,
    TrouserOfHare,
    GaiterOfHare,
    ShoeOfHare,
}
pub const PARTS: [Part; 64] = [
    Part::Torso,
    Part::Head,
    Part::UpperArm,
    Part::Forearm,
    Part::Thigh,
    Part::Shin,
    Part::Foot,
    Part::Axe,
    Part::Spear,
    Part::Stick,
    Part::Berries,
    Part::Nuts,
    Part::Log,
    Part::BarkRoll,
    Part::Cobble,
    Part::Skewer,
    Part::Twig,
    Part::OneFish,
    Part::Leaves,
    Part::OneHalf,
    Part::RoastFish,
    Part::RoastHalf,
    Part::Pelt,
    Part::Flake,
    Part::Ribbon,
    Part::Nettle,
    Part::Twine,
    Part::Coil,
    Part::Turn,
    Part::Tray,
    Part::Bucket,
    Part::Water,
    Part::Strap,
    Part::ThrowingSpear,
    Part::RoastCut,
    Part::OneCut,
    Part::Joint,
    Part::RolledHide,
    Part::Antlers,
    Part::Arrow,
    Part::Bow,
    Part::Limb,
    Part::BowString,
    Part::Stave,
    Part::OneRoots,
    Part::RoastRoots,
    Part::OneDuck,
    Part::RoastDuck,
    Part::Eggs,
    Part::DiggingStick,
    Part::Basket,
    Part::NetBunch,
    Part::Tunic,
    Part::Sleeve,
    Part::Cape,
    Part::Trouser,
    Part::Gaiter,
    Part::Shoe,
    Part::TunicOfHare,
    Part::SleeveOfHare,
    Part::CapeOfHare,
    Part::TrouserOfHare,
    Part::GaiterOfHare,
    Part::ShoeOfHare,
];

impl Part {
    /// A piece of it, raw.
    const fn one(flesh: Flesh) -> Self {
        match flesh {
            Flesh::Fish => Self::OneFish,
            Flesh::Hare => Self::OneHalf,
            Flesh::Venison => Self::OneCut,
            Flesh::Root => Self::OneRoots,
            Flesh::Duck => Self::OneDuck,
        }
    }

    const fn roast(flesh: Flesh) -> Self {
        match flesh {
            Flesh::Fish => Self::RoastFish,
            Flesh::Hare => Self::RoastHalf,
            Flesh::Venison => Self::RoastCut,
            Flesh::Root => Self::RoastRoots,
            Flesh::Duck => Self::RoastDuck,
        }
    }
}

/// Joint angles in radians. Positive swings a limb forward or folds a joint shut. Pairs are
/// `[left, right]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Height of the hips above the ground for a 1.70 m person, or `None` to rest on whatever is
    /// lowest.
    pub hips: Option<f32>,
    /// How far they stand over to the left.
    pub sway: f32,
    pub lean: f32,
    pub twist: f32,
    pub head_pitch: f32,
    pub head_yaw: f32,
    pub hip: [f32; 2],
    pub hip_out: [f32; 2],
    /// How far each knee is turned out, to sit with the legs crossed.
    pub hip_turn: [f32; 2],
    pub knee: [f32; 2],
    pub shoulder: [f32; 2],
    pub arm_out: [f32; 2],
    /// How far each arm is turned in towards the other hand.
    pub arm_in: [f32; 2],
    pub elbow: [f32; 2],
}

const STANDING: Pose = Pose {
    hips: None,
    sway: 0.0,
    lean: 0.02,
    twist: 0.0,
    head_pitch: 0.0,
    head_yaw: 0.0,
    hip: [0.03, 0.03],
    hip_out: [0.06, 0.06],
    hip_turn: [0.0, 0.0],
    knee: [0.06, 0.06],
    shoulder: [0.05, 0.05],
    arm_out: [0.14, 0.14],
    arm_in: [0.0, 0.0],
    elbow: [0.25, 0.25],
};

const KNEELING: Pose = Pose {
    hip: [0.10, 1.49],
    // The shin and the top of the foot lie on the ground.
    knee: [1.68, 1.49],
    ..STANDING
};

const CROSS_LEGGED: Pose = Pose {
    lean: 0.12,
    hip: [1.50, 1.46],
    // The right shin over the left one.
    hip_out: [-1.38, -1.60],
    hip_turn: [0.80, 0.80],
    knee: [2.35, 2.30],
    shoulder: [0.55, 0.55],
    elbow: [0.85, 0.85],
    ..STANDING
};

impl Pose {
    pub const fn cross_legged() -> Self {
        CROSS_LEGGED
    }

    fn mix(&self, to: &Pose, t: f32) -> Pose {
        let l = |a: f32, b: f32| a + (b - a) * t;
        let p = |a: [f32; 2], b: [f32; 2]| [l(a[0], b[0]), l(a[1], b[1])];
        let mut mixed = Pose {
            hips: None,
            sway: l(self.sway, to.sway),
            lean: l(self.lean, to.lean),
            twist: l(self.twist, to.twist),
            head_pitch: l(self.head_pitch, to.head_pitch),
            head_yaw: l(self.head_yaw, to.head_yaw),
            hip: p(self.hip, to.hip),
            hip_out: p(self.hip_out, to.hip_out),
            hip_turn: p(self.hip_turn, to.hip_turn),
            knee: p(self.knee, to.knee),
            shoulder: p(self.shoulder, to.shoulder),
            arm_out: p(self.arm_out, to.arm_out),
            arm_in: p(self.arm_in, to.arm_in),
            elbow: p(self.elbow, to.elbow),
        };
        // On the ground all the way when they are at both ends.
        let off = |p: &Pose| p.hips.map_or(0.0, |up| up + p.low());
        mixed.hips = Some(l(off(self), off(to)) - mixed.low());
        mixed
    }

    /// Thigh, shin and foot of leg `i`, from the hips.
    fn leg(&self, i: usize) -> [Mat4; 3] {
        let side = if i == 0 { 1.0 } else { -1.0 };
        let thigh = Mat4::from_translation(Vec3::X * side * HIP_HALF)
            * Mat4::from_rotation_y(side * self.hip_turn[i])
            * Mat4::from_rotation_z(side * self.hip_out[i])
            * Mat4::from_rotation_x(-self.hip[i]);
        let shin =
            thigh * Mat4::from_translation(Vec3::Y * -THIGH) * Mat4::from_rotation_x(self.knee[i]);
        // Flat on the ground as far as an ankle bends, and stretched when the shin lies down.
        let back = self.knee[i] - self.hip[i];
        let flat = (-back).clamp(-0.45, 0.90);
        let bend = flat + (1.20 - flat) * ease((back - 0.70) / 0.80);
        let foot =
            shin * Mat4::from_translation(Vec3::Y * (ANKLE - SHIN)) * Mat4::from_rotation_x(bend);
        [thigh, shin, foot]
    }

    /// Upper arm, forearm and hand of arm `i`, from the hips along the spine.
    fn arm(&self, i: usize) -> [Mat4; 3] {
        let side = if i == 0 { 1.0 } else { -1.0 };
        let down = |m: f32| Mat4::from_translation(Vec3::Y * -m);
        let upper = Mat4::from_translation(Vec3::new(side * SHOULDER_HALF, SPINE - 0.03, 0.0))
            * Mat4::from_rotation_y(-side * self.arm_in[i])
            * Mat4::from_rotation_z(side * self.arm_out[i])
            * Mat4::from_rotation_x(-self.shoulder[i]);
        let fore = upper * down(UPPER_ARM) * Mat4::from_rotation_x(-self.elbow[i]);
        [upper, fore, fore * down(FOREARM)]
    }

    /// The lowest they reach, from the hips.
    fn low(&self) -> f32 {
        const SEAT: f32 = -0.115;
        let feet = [
            Vec3::new(0.0, -ANKLE, -0.05),
            Vec3::new(0.0, -ANKLE, 0.15),
            Vec3::new(0.0, -0.04, 0.16),
        ];
        (0..2).fold(SEAT, |low, i| {
            let [_, shin, foot] = self.leg(i);
            let sole = feet.map(|p| foot.transform_point3(p).y);
            sole.into_iter()
                .fold(low, f32::min)
                .min(shin.w_axis.y - 0.05)
        })
    }

    fn hip_height(&self) -> f32 {
        self.hips.unwrap_or_else(|| -self.low())
    }

    /// Stands over to the left by `m` with the feet where they are.
    fn swayed(mut self, m: f32) -> Self {
        self.sway = m;
        for (i, side) in [1.0, -1.0].into_iter().enumerate() {
            self.hip_out[i] -= side * m / (THIGH + SHIN - ANKLE);
        }
        self
    }

    /// Bends arm `i` so that its hand is `z` in front of the hips and `y` above the ground, or as
    /// near as it reaches.
    fn hand(mut self, i: usize, z: f32, y: f32) -> Self {
        let up = SPINE - 0.03;
        let (dz, dy) = (
            (z - up * self.lean.sin()) / self.arm_in[i].cos(),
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

    /// As `reach`, but turning the arm in at the shoulder and not letting it hang, for what is in
    /// front of the chest or higher. For a body that is not twisted.
    fn grab(self, i: usize, (x, z, y): Spot) -> Self {
        let (s, c) = self.lean.sin_cos();
        let (dz, dy) = (z, y - self.hip_height());
        let up = dy * c + dz * s;
        let front = dz * c - dy * s;
        self.hold(i, Vec3::new(x, up, front))
    }

    /// Puts hand `i` at `to`, measured from the hips along the spine.
    fn hold(mut self, i: usize, to: Vec3) -> Self {
        let side = if i == 0 { 1.0 } else { -1.0 };
        let (up, front) = (to.y - (SPINE - 0.03), to.z);
        let aside = to.x - side * SHOULDER_HALF;
        let ahead = front.hypot(aside);
        let far = ahead.hypot(up).clamp(0.12, UPPER_ARM + FOREARM - 0.01);
        let cos = |a: f32, b: f32, c: f32| ((a * a + b * b - c * c) / (2.0 * a * b)).acos();
        self.arm_out[i] = 0.0;
        self.arm_in[i] = (-side * aside).atan2(front);
        self.elbow[i] = PI - cos(UPPER_ARM, FOREARM, far);
        self.shoulder[i] = ahead.atan2(-up) - cos(UPPER_ARM, far, FOREARM);
        self
    }
}

/// What a person has with them, which changes how they move and what they hold. Without a strap or a
/// tray everything is in their arms or put down beside them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Carrying {
    /// Sticks of firewood, a kilogram each, and whether the last is still in the right hand.
    pub sticks: usize,
    pub in_hand: bool,
    /// Those of them slung on the back.
    pub on_back: usize,
    pub log: bool,
    /// Someone dead over the shoulders.
    pub body: bool,
    /// Digs with an antler.
    pub antler: bool,
    /// Sheets of bark, rolled up.
    pub bark: bool,
    pub berries_kg: f32,
    pub nuts_kg: f32,
    pub eggs_kg: f32,
    /// Fish and halves of hare, each by itself.
    pub strung: Vec<Piece>,
    /// What they are just hanging up.
    pub hangs: Option<Piece>,
    /// What they hold over the fire on a stick.
    pub over_fire: Vec<Piece>,
    pub venison_kg: f32,
    /// Raw skins on the way home.
    pub skins: bool,
    /// What they wear, and whether it is of the skins of hares.
    pub worn: [Option<bool>; Garment::COUNT],
    /// Takes the skin off a hare.
    pub skinning: bool,
    /// Rubs a skin soft.
    pub rubbing: bool,
    pub leaves_kg: f32,
    pub stone: bool,
    /// Cooks on a spit, not on a stick in the hand.
    pub spit: bool,
    /// What they build is laid on the ground.
    pub low: bool,
    /// What they tie is above their head.
    pub high: bool,
    /// The leaves they take have fallen.
    pub fallen: bool,
    pub axe: bool,
    pub spear: bool,
    pub strap: bool,
    pub tray: bool,
    /// The bucket in their hand.
    pub bucket: Option<crate::bucket::Held>,
    /// Baskets, square metres of net and rows of nooses on the way to the water.
    pub sets: [i32; 3],
    /// How much of the one they are making is done.
    pub woven: f32,
    /// Metres of strip and cord wound round the waist.
    pub tied_m: f32,
    /// Metres of strip hanging from the hands, coming off a tree.
    pub peeled_m: f32,
    /// How they are peeling it, when it is known to the hand's breadth.
    pub peel: Option<Peel>,
    /// Metres of the cord they are twisting.
    pub twisted_m: f32,
    /// How high the fruit they are picking hangs, against a height of 1.70 m, when it is known.
    pub fruit_up: Option<f32>,
    /// How far through driving the spear down at a fish.
    pub thrust: Option<f32>,
    pub act: Act,
    /// How they sit by the fire of an evening.
    pub sitting: Option<Sitting>,
    /// Seconds since they let go of a spear or an arrow, or before that until they do, below 0.
    pub throwing: Option<f32>,
    /// Whether that is an arrow.
    pub with_bow: bool,
    /// What they have in their hands of each.
    pub spears: usize,
    pub bows: usize,
    pub arrows: usize,
    /// What they have of a deer besides its meat.
    pub bag: Remains,
    /// Pulls in their arms against the cold or the rain.
    pub huddled: bool,
}

/// A strip of bark coming off a trunk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Peel {
    /// Where it is still fast, in the world, and how high that is for someone of 1.70 m.
    pub tear: Vec3,
    pub up: f32,
    /// Which pull at it this is, and how far through they are.
    pub pull: i32,
    pub through: f32,
}

/// How somebody moves on a hunt and at the work for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Act {
    #[default]
    None,
    /// Walks bent over the tracks.
    Track,
    /// Stands bent and looks for them.
    Search,
    /// Goes crouched.
    Stalk,
    /// Kneels without moving.
    LieInWait,
    CutAPole,
    ScrapeASpear,
    /// Turns its point over the fire.
    HardenASpear,
    ScrapeABow,
    ScrapeAnArrow,
    /// Warms the shaft over the fire, to straighten it and to harden its point.
    HeatAnArrow,
    /// Digs for roots with a stick, or with the hands alone.
    Dig,
    Grub,
    /// Make a basket trap, a net or nooses.
    Weave,
    Knot,
    TieNooses,
    /// Takes the eggs from a nest on the ground.
    AtANest,
    /// Sets one of them in the water, or takes out what it caught.
    AtTheWater,
    /// Drinks from the bucket at a hearth.
    AtABucket,
}

impl Act {
    pub fn of(state: &ValleyState, p: &Forager) -> Self {
        let Some(task) = &p.task else {
            return Self::None;
        };
        match task.reason {
            ActionReason::FollowingATrail | ActionReason::LookingForDeer => Self::Track,
            ActionReason::SearchingForATrail => Self::Search,
            ActionReason::StalkingDeer | ActionReason::StalkingAHare => Self::Stalk,
            ActionReason::WaitingForDeer => Self::LieInWait,
            ActionReason::CuttingAPole
            | ActionReason::CuttingAStave
            | ActionReason::CuttingShafts => Self::CutAPole,
            ActionReason::MakingABow => Self::ScrapeABow,
            ActionReason::Making(SetKind::Basket) => Self::Weave,
            ActionReason::Making(SetKind::Net) => Self::Knot,
            ActionReason::Making(SetKind::Nooses) => Self::TieNooses,
            ActionReason::TakingEggs => Self::AtANest,
            ActionReason::DrinkingFromABucket => Self::AtABucket,
            ActionReason::Setting(_) | ActionReason::Emptying(_) => Self::AtTheWater,
            ActionReason::MakingASpear | ActionReason::MakingAnArrow => {
                let craft = Craft::of(task.reason).expect("they shape something");
                let before = p.weapons.worked[craft as usize];
                let done = before + state.minute.0 - task.start_minute.0;
                let scrapes = done * 2 < craft.minutes(&state.config);
                match (craft, scrapes) {
                    (Craft::Spear, true) => Self::ScrapeASpear,
                    (Craft::Spear, false) => Self::HardenASpear,
                    (_, true) => Self::ScrapeAnArrow,
                    (_, false) => Self::HeatAnArrow,
                }
            }
            _ if matches!(task.kind, TaskKind::Pick | TaskKind::Store) => {
                match task.place_id.map(|id| state.layout.places.kind[id]) {
                    Some(PlaceKind::Burdock) if p.digging_stick.is_some() => Self::Dig,
                    Some(kind) if kind.is_root() || kind == PlaceKind::Mushrooms => Self::Grub,
                    Some(PlaceKind::Oak) => Self::Grub,
                    _ => Self::None,
                }
            }
            _ => Self::None,
        }
    }
}

impl Carrying {
    /// Is at work on a spear, a bow or an arrow by the fire.
    pub fn shapes_wood(&self) -> bool {
        matches!(
            self.act,
            Act::ScrapeASpear
                | Act::HardenASpear
                | Act::ScrapeABow
                | Act::ScrapeAnArrow
                | Act::HeatAnArrow
        )
    }

    pub fn food_kg(&self) -> f32 {
        self.berries_kg + self.nuts_kg + self.eggs_kg
    }

    /// Both arms are full.
    fn armful(&self) -> bool {
        self.in_arms() > 0 || self.food_kg() > 0.0 || self.leaves_kg > 0.0
    }

    /// Legs and shoulders of deer, as few as can be carried.
    fn joints(&self) -> usize {
        if self.venison_kg > 0.05 {
            (self.venison_kg / 12.0).ceil().min(3.0) as usize
        } else {
            0
        }
    }

    /// Sticks on the forearms, with the one in the hand.
    fn in_arms(&self) -> usize {
        self.sticks.saturating_sub(self.on_back)
    }
}

/// The leaves in the mesh of a bundle.
const LEAF_BUNDLE_KG: f32 = 5.0;

pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0 to 1 and back over `from..to`, flat at 1 for the middle of it.
pub fn pulse(t: f32, from: f32, to: f32) -> f32 {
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
    /// The other half of a task of two: gutting a fish before hanging it, or laying down an armful
    /// that has been picked up.
    pub pause: bool,
}

/// Hip and knee angles that put the ankle `z` in front of the hip with the knee bent by `knee`.
fn leg_to(z: f32, knee: f32) -> [f32; 2] {
    const TO_ANKLE: f32 = SHIN - ANKLE;
    let (down, back) = (THIGH + TO_ANKLE * knee.cos(), TO_ANKLE * knee.sin());
    [(z / down.hypot(back)).asin() + back.atan2(down), knee]
}

/// The foot on the ground goes back exactly as fast as the body goes forward, so it does not slide.
fn walking(m: Motion, carrying: &Carrying) -> Pose {
    let reach = m.stride * 0.25;
    // Creeping up on something, they go with bent legs.
    let bent = if carrying.act == Act::Stalk {
        0.95
    } else {
        0.06
    };
    let leg = |phase: f32| {
        let p = (m.strides + phase).rem_euclid(1.0) * 2.0;
        if p < 1.0 {
            (reach * (1.0 - 2.0 * p), bent)
        } else {
            let lift = (0.65 * m.stride).min(1.0) * ((p - 1.0) * PI).sin();
            (reach * (2.0 * ease(p - 1.0) - 1.0), bent + lift)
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
    if carrying.body {
        // Bent under it, holding an arm and a leg of it in front.
        p.lean = 0.22;
        p.head_pitch = -0.05;
        p.twist = 0.0;
        p.shoulder = [0.75, 0.75];
        p.elbow = [1.75, 1.75];
        p.arm_out = [0.25, 0.25];
    } else if carrying.log || carrying.bark {
        p.lean = 0.12;
        p.shoulder[1] = 1.15;
        p.elbow[1] = 2.1;
    } else if carrying.in_arms() > 0 || carrying.food_kg() > 0.0 {
        // On both forearms, held against the chest.
        p.lean = 0.02;
        p.twist *= 0.4;
        p.shoulder = [CRADLE[0]; 2];
        p.elbow = [CRADLE[1]; 2];
        p.arm_out = [-0.08, -0.08];
    } else if carrying.leaves_kg > 0.0 {
        // Both arms round a bundle.
        p.lean = -0.04;
        p.arm_out = [0.10, 0.10];
        p = p.hand(0, 0.36, 1.02).hand(1, 0.36, 1.02);
    }
    let joints = carrying.joints();
    if joints > 0 && !carrying.armful() && !carrying.log && !carrying.bark {
        // A hand on the shank of each that lies over a shoulder, unless it holds a weapon.
        let shank = |side: f32| Vec3::new(side * 0.20, SPINE + 0.04, 0.15);
        if carrying.bows + carrying.arrows == 0 {
            p = p.hold(0, shank(1.0));
        }
        if joints > 1 && carrying.spears == 0 {
            p = p.hold(1, shank(-1.0));
        }
    }
    match carrying.act {
        Act::Stalk => {
            p.lean = 0.62;
            p.head_pitch = -0.30;
            p.twist *= 0.5;
        }
        Act::Track => {
            // From side to side over the ground ahead.
            p.lean = 0.24;
            p.head_pitch = 0.42;
            p.head_yaw = 0.35 * (m.strides * 0.9).sin();
        }
        _ => {}
    }
    if carrying.spears > 0 && !carrying.armful() {
        // The arm with the spear hardly swings.
        p.shoulder[1] = p.lean + 0.10 * s;
        p.elbow[1] = 0.55;
    }
    p
}

/// Kneeling low and still, with only the eyes going round.
fn lying_in_wait(c: f32) -> Pose {
    let a = c * TAU;
    Pose {
        lean: 0.22 + 0.008 * (a * 5.0).sin(),
        head_yaw: 0.60 * a.sin(),
        ..KNEELING
    }
    .hand(0, 0.30, 0.52)
    .hand(1, 0.34, 0.62)
}

/// Bent over the ground, looking for a track or a drop of blood.
fn searching(c: f32) -> Pose {
    let a = c * TAU;
    Pose {
        lean: 0.62 + 0.06 * (a * 3.0).sin(),
        twist: 0.35 * a.sin(),
        head_pitch: 0.45,
        head_yaw: 0.45 * (a * 2.0).sin(),
        hip: [0.42, 0.20],
        knee: [0.45, 0.35],
        shoulder: [0.75, 0.60],
        elbow: [0.35, 0.45],
        ..STANDING
    }
}

/// Kneeling at the foot of a bush: one hand bends the pole over, the other saws at it.
fn cutting_a_pole(c: f32) -> Pose {
    let saw = 0.05 * (c * TAU).sin();
    Pose {
        lean: 0.62,
        head_pitch: 0.25,
        ..KNEELING
    }
    .hand(0, 0.52, 0.62)
    .hand(1, 0.46 + saw, 0.20)
}

/// Sitting with the spear across the lap, drawing a flake along it.
fn scraping_a_spear(c: f32) -> Pose {
    let c = c.fract();
    let along = 0.13 * (0.5 - pulse(c, 0.0, 0.75));
    Pose {
        lean: 0.28,
        head_pitch: 0.35,
        ..CROSS_LEGGED
    }
    .reach(0, (0.24, 0.36, 0.36))
    .reach(1, (-0.13 + along, 0.38, 0.40))
}

/// Sitting with the point of the spear over the embers, turning it in both hands.
fn hardening_a_spear(c: f32) -> Pose {
    let a = c * TAU * 0.25;
    let turn = 0.02 * a.sin();
    Pose {
        lean: 0.16 + 0.01 * (a * 0.7).sin(),
        head_pitch: 0.15,
        ..CROSS_LEGGED
    }
    .reach(0, (0.03, 0.42, 0.44 + turn))
    .reach(1, (-0.05, 0.14, 0.42 - turn))
}

/// Where the hand with the spear is when it lets go, in front of the hips and above the ground.
pub const LETS_GO: [f32; 2] = [0.40, 1.68];
/// Seconds before letting go at which they draw back, and until they stand easy again.
pub const DRAWS_S: f32 = 1.3;
pub const EASES_S: f32 = 1.2;

/// Throwing: the arm goes back, the whole body goes after the spear, and the arm swings through.
/// `t` counts from the moment it is let go.
fn throwing(t: f32) -> Pose {
    let back = ease((t + DRAWS_S) / 0.7);
    let whip = ease((t + 0.22) / 0.22);
    let through = ease(t / 0.35);
    let over = ease((t - 0.45) / (EASES_S - 0.45));
    let mix = |from: f32, back_to: f32, go: f32, end: f32| {
        let v = from + (back_to - from) * back;
        let v = v + (go - v) * whip;
        let v = v + (end - v) * through;
        v + (from - v) * over
    };
    let mut p = Pose {
        lean: mix(0.05, -0.16, 0.16, 0.46),
        twist: mix(0.0, -0.55, 0.05, 0.40),
        head_pitch: mix(0.0, 0.05, -0.05, -0.25),
        head_yaw: mix(0.0, 0.50, -0.05, -0.35),
        // The left foot steps out in front.
        hip: [mix(0.10, 0.42, 0.40, 0.45), mix(0.0, -0.08, -0.22, -0.30)],
        knee: [mix(0.10, 0.14, 0.30, 0.42), mix(0.06, 0.22, 0.12, 0.30)],
        shoulder: [mix(0.30, 1.45, 0.60, 0.05), 0.0],
        elbow: [mix(0.40, 0.25, 0.60, 0.50), 0.0],
        arm_out: [mix(0.14, 0.30, 0.25, 0.20), mix(0.12, 0.40, 0.10, -0.10)],
        ..STANDING
    };
    let z = mix(0.16, -0.24, LETS_GO[0], 0.34);
    let y = mix(1.20, 1.62, LETS_GO[1], 0.72);
    p = p.hand(1, z, y);
    p
}

/// How far the bow is on its way from hanging level by the side to standing up in front.
fn bow_up(t: f32) -> f32 {
    ease((t + DRAWS_S) / 0.45) * (1.0 - ease((t - 0.4) / (EASES_S - 0.4)))
}

/// How far behind the grip the string is, `t` seconds after an arrow is let go.
fn drawn(t: f32) -> f32 {
    if t >= 0.0 {
        return BRACED_M;
    }
    BRACED_M + (DRAWN_M - BRACED_M) * ease((t + 1.0) / 0.55)
}

/// Shooting: the left shoulder goes forward and the bow up, the right hand draws the string to the
/// cheek and holds it there until it lets go. `t` counts from that moment.
fn shooting(t: f32) -> Pose {
    let up = bow_up(t);
    let mix = |low: f32, high: f32| low + (high - low) * up;
    let turned = mix(0.0, -SIDEWAYS);
    let pose = Pose {
        lean: 0.02,
        twist: turned,
        // The head stays on the mark.
        head_yaw: -turned,
        hip: [mix(0.05, 0.22), mix(0.0, -0.20)],
        knee: [0.06, 0.08],
        ..STANDING
    };
    let grip = Vec3::new(mix(0.20, 0.06), mix(0.95, BOW_UP_M), mix(0.38, 0.60));
    // After the shot the hand goes back a little, off the string.
    let back = if t < 0.0 {
        drawn(t)
    } else {
        DRAWN_M + 0.06 * ease(t / 0.15)
    };
    let nock = grip + Vec3::new(mix(-0.10, 0.0), 0.0, -mix(BRACED_M, back));
    let in_chest = |at: Vec3| {
        let at = Mat4::from_rotation_y(-turned).transform_point3(at);
        (at.x, at.z, at.y)
    };
    pose.reach(0, in_chest(grip)).reach(1, in_chest(nock))
}

/// How far somebody turns their left shoulder forward to shoot, and how high they hold the bow.
const SIDEWAYS: f32 = 1.05;
const BOW_UP_M: f32 = 1.42;

/// Shoulder and elbow of an arm with a load on it.
const CRADLE: [f32; 2] = [0.35, 1.42];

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
    .swayed(0.035 * shift)
}

/// How someone at rest sits, which they change every few minutes.
fn seat_style(c: f32, id: usize) -> u32 {
    let spell = (c / 12.0) as u32;
    (visual_hash01((id as u32 * 7_919) ^ (spell * 104_729)) * 3.0) as u32
}

pub fn resting(c: f32, id: usize) -> Pose {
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
        }
        // Hands on the knees.
        .reach(0, (0.33, 0.29, 0.20))
        .reach(1, (-0.31, 0.30, 0.20)),
        // Squatting, rubbing hands.
        1 => Pose {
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
            lean: 0.24 + breath,
            head_yaw: look,
            hip: [2.33, 2.30],
            hip_out: [0.10, 0.10],
            knee: [2.06, 2.05],
            ..STANDING
        }
        .grab(0, (0.05, 0.44, 0.33))
        .grab(1, (-0.03, 0.45, 0.30)),
    }
}

/// Crouched at a low bush: one hand into the leaves, then down to the heap, turn about.
fn picking(c: f32, id: usize, up: Option<f32>) -> Pose {
    let up = up.unwrap_or(0.40).clamp(0.20, 0.70);
    let p = if id.is_multiple_of(2) {
        Pose {
            // The lower it hangs, the deeper they bend.
            lean: 0.85 - 1.2 * (up - 0.28).max(0.0),
            head_pitch: 0.10,
            ..KNEELING
        }
    } else {
        Pose {
            lean: 0.50,
            head_pitch: 0.20,
            hip: [2.05, 2.05],
            hip_out: [0.30, 0.30],
            knee: [2.45, 2.45],
            ..STANDING
        }
    };
    // Each hand is at the fruit at the start of its turn, then goes to what is picked.
    let hand = |phase: f32, side: f32| {
        let out = pulse((c + phase + 0.35).fract(), 0.0, 0.70);
        let to = |from: f32, fruit: f32| from + (fruit - from) * out;
        (to(0.18, 0.06) * side, to(0.34, BERRY_M), to(0.34, up))
    };
    p.reach(0, hand(0.0, 1.0)).reach(1, hand(0.5, -1.0))
}

/// How the digging stick leans towards whoever pushes it.
const DIG_LEAN: f32 = -0.22;

/// How high the digging stick is lifted at a moment of the work, and how far it is levered over: three
/// pushes into the ground, then a heave.
fn dig_stroke(c: f32) -> (f32, f32) {
    let four = c.rem_euclid(4.0);
    let t = four.fract();
    if four >= 3.0 {
        return (0.0, -0.45 * pulse(t, 0.05, 0.95));
    }
    // Up slowly, down fast.
    let up = if t < 0.60 {
        ease(t / 0.60)
    } else {
        1.0 - ((t - 0.60) / 0.14).clamp(0.0, 1.0).powi(2)
    };
    (0.20 * up, 0.0)
}

/// Kneeling and driving the digging stick in beside a root with both hands.
fn digging(c: f32) -> Pose {
    let (up, tilt) = dig_stroke(c);
    let p = Pose {
        lean: 0.62 - 0.9 * up,
        head_pitch: 0.18,
        ..KNEELING
    };
    let back = 0.50 * tilt;
    p.reach(0, (0.03, 0.42 + back, 0.54 + up))
        .reach(1, (-0.03, 0.44 + back, 0.42 + up))
}

/// Reaching up to a hazel shoot, which the left hand bends down, then down again with the nuts. The
/// right hand is at them at the start of each turn.
fn nutting(c: f32, up: Option<f32>) -> Pose {
    let up = up.unwrap_or(1.65).clamp(0.90, 1.95);
    let c = (c + 0.35).fract();
    let out = pulse(c, 0.0, 0.70);
    let to = |from: f32, fruit: f32| from + (fruit - from) * out;
    let tug = 0.02 * out * (c * TAU * 4.0).sin();
    let p = Pose {
        lean: 0.02 + 0.06 * out,
        head_pitch: 0.25 - 0.70 * out,
        ..STANDING
    };
    p.reach(0, (0.16, to(0.26, NUT_M), to(0.95, up + 0.06) + tug))
        .reach(1, (-to(0.16, 0.05), to(0.24, NUT_M), to(0.92, up)))
}

/// Squatting for the one stick or stone in front, which the right hand takes at 0.5 of the way, and
/// laying it on the left arm.
fn gathering(c: f32) -> Pose {
    let c = c.fract();
    let down = pulse(c, 0.06, 0.86);
    let tuck = pulse(c, 0.68, 1.0);
    let p = Pose {
        lean: 0.04 + 0.96 * down,
        twist: 0.15 * tuck,
        head_pitch: 0.12 * down,
        hip: [0.04 + 1.36 * down, 0.04 + 1.30 * down],
        knee: [0.08 + 2.20 * down, 0.08 + 2.14 * down],
        shoulder: [CRADLE[0], 0.0],
        elbow: [CRADLE[1], 0.0],
        arm_out: [-0.08, 0.10 - 0.25 * tuck],
        ..STANDING
    };
    p.hand(
        1,
        0.16 + (PICK_M - 0.16) * down + 0.12 * tuck * (1.0 - down),
        0.82 - 0.77 * down + 0.26 * tuck * (1.0 - down),
    )
}

/// How far in front of someone of 1.70 m lies what they pick up.
pub const PICK_M: f32 = 0.46;

/// Laying an armful down in front, both hands under it. It is let go at 0.5 of the way.
fn putting_down(c: f32) -> Pose {
    let down = pulse(c.fract(), 0.06, 0.94);
    let p = Pose {
        lean: 0.04 + 0.92 * down,
        head_pitch: 0.12 * down,
        hip: [0.04 + 1.30 * down, 0.04 + 1.24 * down],
        knee: [0.08 + 2.10 * down, 0.08 + 2.04 * down],
        arm_out: [-0.05, -0.05],
        ..STANDING
    };
    let (z, y) = (0.34 + 0.14 * down, 1.02 - 0.82 * down);
    p.hand(0, z, y).hand(1, z, y)
}

/// Stripping leaves from a low branch: each hand goes up in turn, closes round the twig and is drawn
/// down along it.
fn stripping(c: f32) -> Pose {
    let hand = |phase: f32| {
        let c = (c + phase).fract();
        let up = pulse(c, 0.0, 0.70);
        (0.30 + 0.24 * up, 0.92 + 0.42 * up)
    };
    let (l, r) = (hand(0.0), hand(0.5));
    let p = Pose {
        lean: 0.10,
        twist: 0.12 * (r.1 - l.1),
        head_pitch: 0.10,
        arm_out: [0.10, 0.10],
        ..STANDING
    };
    p.hand(0, l.0, l.1).hand(1, r.0, r.1)
}

/// Where the hands are on `long` metres of strip that are fast at `up`: just below, and once it is
/// pulled off further. A short end is held closer.
fn hold_on(up: f32, long: f32, pulled: f32) -> Vec2 {
    let s = (long / 0.5).clamp(0.5, 1.0);
    let low = Vec2::new(PEEL_M - 0.07, (up - 0.11).clamp(0.16, 1.70));
    let out = Vec2::new(PEEL_M - 0.32 * s, (up - 0.21 * s).clamp(0.16, 1.62));
    low.lerp(out, pulled)
}

/// Pulling a strip of bark off a trunk with both hands: they take hold of it close to where it is
/// still fast, one hand after the other, lean back until it has torn on, and take hold again.
fn peeling(c: f32, with: &Carrying) -> Pose {
    let peel = with.peel.unwrap_or(Peel {
        tear: Vec3::ZERO,
        up: 0.22 + with.peeled_m,
        pull: 1,
        through: c.fract(),
    });
    let (n, f) = (peel.pull, peel.through);
    let (off, up_again) = (pulled(n, f), gathered(n, f));
    // Where it was fast before this pull.
    let from = peel.up - off * 0.25;
    let long = with.peeled_m - off * 0.25;
    let lap = Vec2::new(0.24, 1.02);
    let before = if n == 0 {
        lap
    } else {
        hold_on(from, long, 1.0)
    };
    let at = |hand: usize| {
        let held = before.lerp(hold_on(from, long, 0.0), gripped(hand, f));
        let out = hold_on(from + 0.25, long + 0.25, 1.0);
        held.lerp(out, off).lerp(lap, up_again)
    };
    let (left, right) = (at(0), at(1));
    let down = ((1.12 - (left.y + right.y) * 0.5) / 0.92).clamp(0.0, 1.0);
    let still = if n == 0 { 0.0 } else { 1.0 - gripped(1, f) };
    let back = off.max(still) * (1.0 - up_again);
    let p = Pose {
        lean: 0.14 + 0.66 * down - 0.15 * back,
        head_pitch: 0.10 * down + 0.45 * (1.12 - right.y).min(0.0),
        // One foot is put forward.
        hip: [0.26 + 1.34 * down, 0.02 + 1.20 * down],
        knee: [0.30 + 1.85 * down + 0.10 * back, 0.14 + 2.15 * down],
        ..STANDING
    };
    let lower = 0.11 * ((long + off * 0.25) / 0.5).clamp(0.5, 1.0);
    p.grab(0, (0.03, left.x - 0.03, left.y - lower))
        .grab(1, (-0.015, right.x, right.y))
}

/// The strip of bark somebody peels: from where it is still fast on the trunk to their right hand,
/// their left hand and down to the ground, in short straight pieces.
fn strip_in_hand(
    peel: &Peel,
    long: f32,
    root: Mat4,
    [left, right]: [Vec3; 2],
    mut put: impl FnMut(Mat4),
) {
    let gathered = gathered(peel.pull, peel.through);
    let tear = root.inverse().transform_point3(peel.tear);
    // The end that came off last falls over the hand.
    let fast = tear.lerp(right + Vec3::new(-0.05, -0.12, 0.06), ease(gathered * 2.5));
    let out = (fast.z - right.z).max(0.05);
    // A short end is pulled straight.
    let spare = (long - right.distance(left)) / fast.distance(right).max(0.01) - 1.0;
    let slack = (spare * 4.0).clamp(0.0, 1.0);
    let bend = [
        Vec3::new(0.0, 0.01, -0.35 * out),
        Vec3::new(0.0, 0.5 * (fast.y - right.y).abs() + 0.03, 0.30 * out),
    ];
    let bend = [
        fast.lerp(right, 0.33).lerp(fast + bend[0], slack),
        fast.lerp(right, 0.67).lerp(right + bend[1], slack),
    ];
    let mut points = vec![fast];
    points.extend((1..=8).map(|i| {
        let t = i as f32 / 8.0;
        let s = 1.0 - t;
        fast * (s * s * s)
            + bend[0] * (3.0 * s * s * t)
            + bend[1] * (3.0 * s * t * t)
            + right * (t * t * t)
    }));
    points.push(left);
    let gone: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    // What is left hangs down and lies in loops by their feet.
    const PIECE: f32 = 0.09;
    let (mut at, mut fallen) = (left, 0.0);
    for i in 0..((long - gone) / PIECE).max(0.0) as usize {
        let a = i as f32 * 0.55;
        let hangs = at.y > 0.03;
        let way = if hangs {
            // Clear of the trunk.
            let back = ((0.20 - at.z) * 2.5).clamp(-0.6, 0.2);
            Vec3::new(0.10 * a.sin(), -1.0, back + 0.06 * (a * 0.7).cos())
        } else {
            fallen += 1.0;
            let a: f32 = 0.6 + fallen * 0.42;
            Vec3::new(a.sin(), 0.0, a.cos() * 0.7)
        };
        at += way.normalize() * PIECE;
        at.y = at.y.max(0.02);
        points.push(at);
    }
    let mut left_over = long;
    for (i, pair) in points.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        let piece = from.distance(to).min(left_over);
        if piece < 0.004 {
            break;
        }
        left_over -= piece;
        let y = (from - to).normalize();
        // It turns over as it hangs.
        let turn = Quat::from_axis_angle(y, (i as f32 - 9.0).max(0.0) * 0.07);
        let x = turn * (Vec3::X - y * y.x).normalize_or(Vec3::Z);
        let at = Mat4::from_cols(
            x.extend(0.0),
            (y * piece * 1.05).extend(0.0),
            x.cross(y).extend(0.0),
            from.extend(1.0),
        );
        put(root * at);
    }
}

/// Bent down to cut a nettle at its foot, then drawing the fibre off along the stem.
fn cutting_nettles(c: f32) -> Pose {
    let c = c.fract();
    let down = pulse(c, 0.0, 0.24);
    let draw = pulse((c * 5.0).fract(), 0.05, 0.95) * (1.0 - down);
    let p = Pose {
        lean: 0.12 + 0.75 * down,
        head_pitch: 0.30 - 0.15 * down,
        hip: [0.05 + 0.75 * down, 0.05 + 0.60 * down],
        knee: [0.10 + 1.05 * down, 0.10 + 0.95 * down],
        arm_out: [0.05, 0.05],
        ..STANDING
    };
    p.hand(0, 0.34 + 0.14 * down, 0.98 - 0.72 * down).hand(
        1,
        0.36 + 0.12 * down,
        1.02 - 0.84 * down + 0.20 * draw,
    )
}

/// Sitting, rolling two strands down the thigh and back.
fn twisting(c: f32) -> Pose {
    let roll = pulse(c.fract(), 0.0, 0.8);
    let p = Pose {
        lean: 0.30,
        head_pitch: 0.42,
        arm_out: [-0.20, -0.20],
        ..CROSS_LEGGED
    };
    p.hand(0, 0.30, 0.42)
        .hand(1, 0.26 + 0.14 * roll, 0.36 - 0.05 * roll)
}

/// Sitting, the hands working at what stands before them.
fn weaving(c: f32) -> Pose {
    let a = c * TAU;
    let p = Pose {
        lean: 0.26,
        head_pitch: 0.46,
        arm_out: [-0.12, -0.12],
        ..CROSS_LEGGED
    };
    p.hand(0, 0.40 + 0.02 * a.sin(), 0.44).hand(
        1,
        0.40 + 0.05 * (a * 2.0).cos(),
        0.44 + 0.05 * (a * 2.0).sin(),
    )
}

/// On the knees with a fish on the ground in front, opening it with small strokes.
fn gutting(c: f32) -> Pose {
    let a = c * TAU;
    let p = Pose {
        lean: 0.62 + 0.01 * a.sin(),
        head_pitch: 0.25,
        arm_out: [0.0, 0.0],
        ..KNEELING
    };
    p.hand(0, 0.44, 0.12)
        .hand(1, 0.42 + 0.06 * (a * 5.0).sin(), 0.13)
}

/// A two-handed sideways axe swing into a trunk, with a breather after every dozen strokes.
fn chopping(c: f32) -> Pose {
    // Three strokes' rest after every twelve, with the axe held low in both hands.
    let turn = c.rem_euclid(15.0);
    let rest = pulse(turn, 12.0, 15.0).min(0.5) * 2.0;
    let c = if turn < 12.0 { c.fract() } else { 0.0 };
    // Wind up slowly, strike fast, rest the blade a moment.
    let back = if c < 0.58 {
        ease(c / 0.58)
    } else {
        1.0 - ((c - 0.58) / 0.10).clamp(0.0, 1.0).powi(2)
    };
    let chops = Pose {
        lean: 0.48 - 0.34 * back,
        twist: -0.85 * back,
        head_yaw: 0.75 * back - 0.2,
        hip: [0.32, 0.02],
        hip_out: [0.20, 0.20],
        knee: [0.40, 0.18 + 0.12 * back],
        shoulder: [1.05 + 0.35 * back, 1.00 + 0.55 * back],
        arm_out: [-0.45, -0.25 + 0.45 * back],
        arm_in: [0.0, 0.52 - 0.37 * back],
        elbow: [0.45 + 0.25 * back, 0.56 + 0.69 * back],
        ..STANDING
    };
    let rests = Pose {
        lean: 0.10,
        shoulder: [0.35, 0.45],
        elbow: [0.9, 0.8],
        ..chops
    };
    let p = chops.mix(&rests, rest);
    // The other hand behind the first on the handle, a little nearer to it in the swing.
    let slides = 0.14 * back * (1.0 - back);
    let handle = p.arm(1)[2].transform_point3(Vec3::new(0.0, -0.006, slides - 0.07));
    p.hold(0, handle)
}

/// Cross-legged, striking a stone core held in the lap. Looks it over after every nine strikes.
fn knapping(c: f32) -> Pose {
    let turn = c.rem_euclid(14.0);
    let strike = (c * TAU).sin().max(0.0) * f32::from(u8::from(turn < 9.0));
    let look = pulse(turn, 9.0, 14.0);
    Pose {
        lean: 0.30 - 0.10 * look,
        head_pitch: 0.42 - 0.15 * look,
        arm_out: [0.10, 0.10],
        arm_in: [0.62, 0.62],
        ..CROSS_LEGGED
    }
    .hand(0, 0.37, 0.29 + 0.18 * look)
    .hand(1, 0.37, 0.37 + 0.15 * strike)
}

/// How far in front of someone of 1.70 m their hand takes berries and nuts.
pub const BERRY_M: f32 = 0.52;
pub const NUT_M: f32 = 0.32;

/// Shortest time on screen a fisher's thrust may take, and how long one takes in life.
const THRUST_S: f32 = 0.22;
const THRUST_LIFE_S: f32 = 1.6;
/// How far through a thrust the spear is all the way down, and the fish on it.
pub const LANDS_AT: f32 = 0.38;

/// How far through a thrust someone is so many minutes after landing a fish with it, if at all.
pub fn thrust_at(since: f64, pace: f32) -> Option<f32> {
    let long = THRUST_LIFE_S.max(THRUST_S * pace);
    let way = (since * 60.0) as f32 / long + LANDS_AT;
    (0.0..1.0).contains(&way).then_some(way)
}

/// Standing still in the water with the spear ready, watching. They thrust only when a fish comes.
fn spear_fishing(c: f32, thrust: Option<f32>) -> Pose {
    let a = c * TAU;
    let c = thrust.unwrap_or(0.0);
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

/// Bent low in the water with both hands under it, feeling slowly along the bank and the stones.
/// They grab only when there is a fish, and both hands come up with it.
fn fishing_by_hand(c: f32, thrust: Option<f32>) -> Pose {
    let a = c * TAU;
    let c = thrust.unwrap_or(0.0);
    let grab = ease(c / 0.15) * ease((0.45 - c) / 0.15);
    let lift = ease((c - 0.25) / 0.25) * ease((1.0 - c) / 0.40);
    let feel = (a * 9.0).sin();
    let step = (a * 2.0).sin();
    let reach = 1.34 + 0.10 * grab - 0.35 * lift;
    Pose {
        lean: 1.32 + 0.05 * grab - 0.70 * lift,
        twist: 0.16 * step * (1.0 - lift),
        head_pitch: -0.25 + 0.30 * lift,
        head_yaw: 0.25 * step,
        hip: [
            0.95 + 0.05 * step - 0.35 * lift,
            0.85 - 0.05 * step - 0.35 * lift,
        ],
        hip_out: [0.20, 0.20],
        knee: [1.35 - 0.50 * lift, 1.25 - 0.50 * lift],
        shoulder: [reach + 0.18 * feel, reach - 0.18 * feel],
        arm_out: [0.22 - 0.24 * grab, 0.22 - 0.24 * grab],
        elbow: [
            0.22 + 0.12 * feel + 1.05 * lift,
            0.22 - 0.12 * feel + 1.05 * lift,
        ],
        ..STANDING
    }
}

/// Kneeling at the edge and lifting water in cupped hands.
fn drinking(c: f32) -> Pose {
    let c = c.fract();
    let sip = pulse(c, 0.45, 0.95);
    Pose {
        lean: 1.00 - 0.60 * sip,
        head_pitch: 0.15 + 0.20 * sip,
        shoulder: [0.95 + 0.15 * sip, 0.95 + 0.15 * sip],
        arm_out: [-0.28, -0.28],
        elbow: [0.15 + 1.95 * sip, 0.15 + 1.95 * sip],
        ..KNEELING
    }
}

/// On the knees at the edge, holding a bucket down into the water.
fn dipping(c: f32) -> Pose {
    let low = 0.24 + 0.03 * (c * TAU).sin();
    let p = Pose {
        lean: 0.70,
        head_pitch: 0.20,
        ..KNEELING
    };
    p.reach(0, (0.21, 0.52, low)).reach(1, (0.02, 0.52, low))
}

/// On the knees at the water, stirring what lies in a hollow of the wet sand with both hands.
fn rinsing(c: f32) -> Pose {
    let a = c * TAU;
    let p = Pose {
        lean: 0.78 + 0.03 * a.sin(),
        head_pitch: 0.20,
        ..KNEELING
    };
    p.reach(0, (0.10, 0.10, 0.50 + 0.07 * a.sin()))
        .reach(1, (-0.10, 0.10, 0.50 - 0.07 * a.sin()))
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
    let middle = Vec3::new(0.0, 0.50 + 0.015 * turn, 0.44);
    let on = |far: f32| (middle + stick_way() * far).to_array();
    let [[_, low, near], [_, high, far]] = [on(-0.09), on(0.09)];
    p.grab(0, (0.0, near, low)).grab(1, (0.0, far, high))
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
/// done on the knees, and `high` is above the head.
fn building(c: f32, low: bool, high: bool) -> Pose {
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
    if high {
        let p = Pose {
            lean: 0.30,
            head_pitch: -0.45,
            arm_out: [-0.15, -0.20],
            ..STANDING
        };
        return p
            .hand(0, 0.62, 1.62)
            .hand(1, 0.62 + 0.05 * round.x, 1.64 + 0.06 * round.y);
    }
    let y = 0.92 - 0.12 * set;
    p.hand(0, 0.44, y - 0.05)
        .hand(1, 0.44 + 0.05 * round.x, y + 0.06 * round.y)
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
        hip: [0.80, 0.62],
        // On the left side, with the upper leg and arm let down on the lower ones.
        hip_out: [0.10, -0.22],
        knee: [1.20, 1.06],
        ..STANDING
    }
    // Hands under the chin.
    .grab(0, (0.17, 0.33, 1.36))
    .grab(1, (0.10, 0.34, 1.30))
}

/// Sitting on the left hip with the legs to the other side, on the way to lying down and up again.
fn tucked() -> Pose {
    Pose {
        lean: 0.10,
        twist: 0.15,
        hip: [1.45, 1.40],
        hip_out: [-1.42, 1.38],
        knee: [1.75, 1.90],
        ..STANDING
    }
    .reach(0, (0.40, 0.10, 0.06))
    .reach(1, (0.10, 0.36, 0.20))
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

/// Hanging down on either side of the shoulders that carry them.
pub fn limp() -> Pose {
    Pose {
        hips: Some(THIGH + SHIN),
        lean: 0.55,
        head_pitch: 0.9,
        hip: [0.75, 0.70],
        knee: [0.45, 0.40],
        shoulder: [1.75, 1.65],
        elbow: [0.25, 0.30],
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
        Some(TaskKind::Make | TaskKind::Knap) => (1.10, 1.0),
        Some(TaskKind::Strip) => (0.12, 1.0),
        Some(TaskKind::Twist) => (0.45, 1.0),
        Some(TaskKind::Leach | TaskKind::Fill) => (0.40, 1.0),
        Some(TaskKind::Tend) => (0.25, 1.0),
        Some(TaskKind::Lay) => (0.45, 1.0),
        Some(TaskKind::Leaves) => (0.35, 1.0),
        Some(TaskKind::Hang | TaskKind::Tidy) => (0.20, 1.0),
        Some(TaskKind::Build | TaskKind::Trap) => (0.35, 1.0),
        Some(TaskKind::Skins) => (0.80, 1.0),
        // The stick is turned a few times a minute.
        Some(TaskKind::Cook) => (0.06, 0.3),
        Some(TaskKind::EatStore | TaskKind::Drink) => (0.28, 0.7),
        // Shifting their weight and looking about while they wait.
        Some(TaskKind::Fish) => (0.011, 0.2),
        Some(TaskKind::Sleep) => (0.22, 0.25),
        Some(TaskKind::Shape | TaskKind::Butcher) => (0.80, 1.0),
        Some(
            TaskKind::Rest | TaskKind::Carried | TaskKind::Walk | TaskKind::Wait | TaskKind::Throw,
        )
        | None => (0.045, 0.2),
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
pub fn pose_for(task: Option<TaskKind>, m: Motion, id: usize, with: &Carrying) -> Pose {
    let pose = pose_in_fair_weather(task, m, id, with);
    let idle = matches!(task, Some(TaskKind::Rest | TaskKind::Walk) | None);
    if with.huddled && idle && !with.armful() {
        huddled(pose, m.cycle, m.moving)
    } else {
        pose
    }
}

/// Bent forward with the arms crossed on the chest and the head down, shivering a little.
fn huddled(pose: Pose, c: f32, moving: bool) -> Pose {
    let shiver = 0.015 * (c * TAU * 23.0).sin();
    Pose {
        lean: pose.lean + if moving { 0.16 } else { 0.10 } + shiver,
        head_pitch: pose.head_pitch + 0.22,
        head_yaw: pose.head_yaw * 0.4,
        shoulder: [0.62, 0.55],
        arm_out: [0.06, 0.06],
        arm_in: [0.70, 0.62],
        elbow: [1.75 + shiver, 1.65 - shiver],
        ..pose
    }
}

fn pose_in_fair_weather(task: Option<TaskKind>, m: Motion, id: usize, with: &Carrying) -> Pose {
    if m.moving && task != Some(TaskKind::Carried) {
        return walking(m, with);
    }
    let c = m.cycle;
    match task {
        Some(TaskKind::Sleep) => sleeping(c),
        Some(TaskKind::Rest) => match &with.sitting {
            Some(sitting) => evening::pose(c, id, sitting),
            None => resting(c, id),
        },
        Some(TaskKind::Pick) if with.act == Act::Dig => digging(c),
        Some(TaskKind::Pick) => picking(c, id, with.fruit_up),
        Some(TaskKind::Store) if with.act == Act::Grub => picking(c, id, with.fruit_up),
        Some(TaskKind::Nuts | TaskKind::Store) => nutting(c, with.fruit_up),
        Some(TaskKind::Fish) if with.spear => spear_fishing(c, with.thrust),
        Some(TaskKind::Fish) => fishing_by_hand(c, with.thrust),
        Some(TaskKind::Drink) => drinking(c),
        Some(TaskKind::Gather) => gathering(c),
        Some(TaskKind::Cut) => chopping(c),
        Some(TaskKind::Make | TaskKind::Knap) => knapping(c),
        Some(TaskKind::Strip) if with.peeled_m > 0.0 => peeling(c, with),
        Some(TaskKind::Strip) => cutting_nettles(c),
        Some(TaskKind::Twist) => twisting(c),
        Some(TaskKind::Leach) => rinsing(c),
        Some(TaskKind::Fill) => dipping(c),
        Some(TaskKind::Tend) => match with.act {
            Act::Weave | Act::Knot | Act::TieNooses => weaving(c),
            _ => gathering(c),
        },
        Some(TaskKind::Cook) if with.spit => turning_a_spit(c),
        Some(TaskKind::Cook) => cooking(c),
        Some(TaskKind::Hang) if m.pause => gutting(c),
        Some(TaskKind::Hang) => hanging(c),
        Some(TaskKind::Build) => building(c, with.low, with.high),
        Some(TaskKind::Trap) if with.skinning => scraping(c),
        Some(TaskKind::Trap) => building(c, true, false),
        Some(TaskKind::Skins) if with.rubbing => rubbing(c),
        Some(TaskKind::Skins) => scraping(c),
        Some(TaskKind::Tidy) if m.pause => putting_down(c),
        Some(TaskKind::Tidy) => gathering(c),
        Some(TaskKind::Lay) => laying_leaves(c),
        Some(TaskKind::Leaves) if with.fallen => laying_leaves(c),
        Some(TaskKind::Leaves) => stripping(c),
        Some(TaskKind::EatStore) => eating(c),
        Some(TaskKind::Carried) => carried(c),
        Some(TaskKind::Shape) => match with.act {
            Act::ScrapeASpear | Act::ScrapeABow | Act::ScrapeAnArrow => scraping_a_spear(c),
            Act::HardenASpear | Act::HeatAnArrow => hardening_a_spear(c),
            _ => cutting_a_pole(c),
        },
        Some(TaskKind::Wait) if with.act == Act::Search => searching(c),
        Some(TaskKind::Wait) => lying_in_wait(c),
        Some(TaskKind::Butcher) => scraping(c),
        Some(TaskKind::Throw) if with.throwing.is_some() => {
            let t = with.throwing.unwrap_or_default();
            if with.with_bow {
                shooting(t)
            } else {
                throwing(t)
            }
        }
        Some(TaskKind::Throw | TaskKind::Walk) | None => standing(c),
    }
}

/// Tools and food in the hands during a task.
fn props(task: Option<TaskKind>, m: Motion, with: &Carrying) -> Vec<Held> {
    let at = |x: f32, y: f32, z: f32| Mat4::from_translation(Vec3::new(x, y, z));
    let mut out = Vec::new();
    let working = !m.moving;
    match task {
        Some(TaskKind::Pick) if working && with.act == Act::Dig => {
            let (_, tilt) = dig_stroke(m.cycle);
            let stick = Mat4::from_rotation_x(DIG_LEAN + tilt);
            out.push(Held::Between(Part::DiggingStick, stick));
        }
        Some(TaskKind::Cut) => out.push(Held::RightHand(Part::Axe)),
        Some(TaskKind::Fish) if with.spear => out.push(Held::RightHand(Part::Spear)),
        Some(TaskKind::Strip) if working && with.peeled_m > 0.0 => {}
        Some(TaskKind::Strip) if working => {
            out.push(Held::Below(0, Part::Nettle, 1.0));
            out.push(Held::RightHand(Part::Flake));
        }
        Some(TaskKind::Hang) if working && m.pause => out.push(Held::RightHand(Part::Flake)),
        Some(TaskKind::Twist) if working => out.push(Held::FromHandToHand(Part::Twine)),
        Some(TaskKind::Tend) if working => match with.act {
            // It stands on its closed end and grows from there.
            Act::Weave => {
                let long = 0.30 + 0.70 * with.woven;
                let stands = at(0.0, 0.55 * long, 0.62) * Mat4::from_rotation_x(-PI * 0.5);
                let size = Mat4::from_scale(Vec3::new(1.0, 1.0, long)) * at(0.0, -0.20, 0.0);
                out.push(Held::Ground(Part::Basket, stands * size));
            }
            Act::Knot => {
                let size = Mat4::from_scale(Vec3::splat(0.35 + 0.35 * with.woven));
                out.push(Held::Between(Part::NetBunch, size));
                out.push(Held::FromHandToHand(Part::Twine));
            }
            Act::TieNooses => out.push(Held::FromHandToHand(Part::Twine)),
            _ => {}
        },
        Some(TaskKind::Make | TaskKind::Knap) if working => {
            out.push(Held::RightHand(Part::Cobble));
            out.push(Held::LeftHand(Part::Cobble));
        }
        Some(TaskKind::Cook) if working && !with.spit => {
            let still = Mat4::IDENTITY;
            out.push(Held::Between(Part::Skewer, still));
            out.extend(on_a_stick(&with.over_fire).map(|(part, at)| Held::Between(part, at)));
        }
        // On its way up to the pole.
        Some(TaskKind::Hang) if working && !m.pause && (0.20..0.70).contains(&m.cycle.fract()) => {
            if let Some(piece) = with.hangs {
                out.push(Held::Below(1, Part::one(piece.flesh), piece.size()));
            }
        }
        Some(TaskKind::Trap) if working && with.skinning => {
            out.push(Held::RightHand(Part::Flake));
        }
        Some(TaskKind::Skins) if working && with.rubbing => {
            out.push(Held::Between(Part::Pelt, Mat4::IDENTITY))
        }
        Some(TaskKind::Skins) if working => out.push(Held::RightHand(Part::Cobble)),
        Some(TaskKind::Butcher) if working => out.push(Held::RightHand(Part::Flake)),
        Some(TaskKind::Shape) if working => match with.act {
            Act::HardenASpear => {
                // Its point is over the edge of the fire.
                let m = Mat4::from_rotation_x(-0.05) * at(0.0, 0.0, -0.35);
                out.push(Held::Turned(0, Part::ThrowingSpear, m));
            }
            Act::ScrapeASpear => {
                out.push(Held::RightHand(Part::Flake));
                let m = Mat4::from_rotation_y(-PI * 0.5) * at(0.0, 0.0, -0.55);
                out.push(Held::Turned(0, Part::ThrowingSpear, m));
            }
            Act::HeatAnArrow => {
                let m = Mat4::from_rotation_x(-0.05) * at(0.0, 0.0, 0.32);
                out.push(Held::Turned(0, Part::Arrow, m));
            }
            Act::ScrapeAnArrow => {
                out.push(Held::RightHand(Part::Flake));
                let m = Mat4::from_rotation_y(-PI * 0.5) * at(0.0, 0.0, 0.15);
                out.push(Held::Turned(0, Part::Arrow, m));
            }
            Act::ScrapeABow => {
                out.push(Held::RightHand(Part::Flake));
                let m = Mat4::from_rotation_z(PI * 0.5) * at(0.0, 0.25, 0.0);
                out.push(Held::Turned(0, Part::Stave, m));
            }
            _ => out.push(Held::RightHand(Part::Flake)),
        },
        Some(TaskKind::Build) if working && with.antler => {
            out.push(Held::RightHand(Part::Antlers));
        }
        Some(TaskKind::Walk) if with.body => {}
        Some(TaskKind::Walk) => {
            if with.skins && !with.armful() {
                out.push(Held::Below(0, Part::Pelt, 1.0));
            }
            if with.axe
                && !with.log
                && !with.armful()
                && with.strung.is_empty()
                && with.spears + with.bows == 0
            {
                out.push(Held::RightHand(Part::Axe));
            }
            if with.spear && !with.log && !with.armful() && with.bucket.is_none() {
                out.push(Held::LeftHand(Part::Spear));
            }
        }
        _ => {}
    }
    if let Some(held) = with.bucket {
        let grip = at(0.0, crate::bucket::GRIP, 0.0);
        let hold = |part, on: Mat4| match task {
            _ if m.moving => Held::Turned(0, part, on),
            Some(TaskKind::Fill) => Held::Ground(part, at(0.11, 0.06, 0.52) * grip * on),
            _ => Held::Ground(part, at(0.45, 0.0, 0.20) * grip * on),
        };
        out.push(hold(Part::Bucket, Mat4::IDENTITY));
        out.extend(crate::bucket::water_in_hand(held).map(|on| hold(Part::Water, on)));
    }
    let [baskets, net, nooses] = with.sets;
    if baskets > 0 {
        let upright = Mat4::from_rotation_x(-PI * 0.5) * at(0.0, -0.20, 0.0);
        out.push(if m.moving {
            Held::Back(Part::Basket, at(0.0, 0.0, -0.20) * upright)
        } else {
            Held::Ground(Part::Basket, at(-0.65, 0.0, 0.10))
        });
    }
    if net > 0 {
        let size = (net as f32 / NET_BUNCH_M2).cbrt();
        out.push(if m.moving {
            Held::Below(0, Part::NetBunch, size)
        } else {
            let lies = Mat4::from_rotation_x(PI * 0.5) * Mat4::from_scale(Vec3::splat(size));
            Held::Ground(Part::NetBunch, at(-0.55, 0.08, 0.0) * lies)
        });
    }
    if nooses > 0 {
        let hangs = Mat4::from_rotation_z(PI * 0.5) * Mat4::from_scale(Vec3::splat(0.8));
        out.push(if m.moving {
            Held::Turned(0, Part::Coil, at(0.0, -0.12, 0.0) * hangs)
        } else {
            Held::Ground(Part::Coil, at(-0.50, 0.01, 0.10))
        });
    }
    if with.spears > 0 {
        out.extend(spears_held(task, m, with));
    }
    if with.bows + with.arrows > 0 {
        out.extend(bow_held(task, m, with));
    }
    out
}

/// The bow somebody has with them and their arrows: drawn as they shoot, with an arrow on the
/// string until it is let go; otherwise in the left hand, or on the back when their arms are full.
/// There is no quiver.
fn bow_held(task: Option<TaskKind>, m: Motion, with: &Carrying) -> Vec<Held> {
    let at = |x: f32, y: f32, z: f32| Mat4::from_translation(Vec3::new(x, y, z));
    let bunch = |i: usize| {
        at(
            0.011 * (i % 3) as f32,
            -0.011 * (i / 3) as f32,
            0.02 * (i % 4) as f32,
        )
    };
    let shoots = with.throwing.filter(|_| with.with_bow && with.bows > 0);
    if let Some(t) = shoots.filter(|_| task == Some(TaskKind::Throw)) {
        let drawn = drawn(t);
        let (limbs, halves) = bow_pieces(drawn);
        let hangs = Mat4::from_rotation_x(PI * 0.5 * (1.0 - bow_up(t)));
        let mut out: Vec<Held> = limbs.map(|l| Held::Turned(0, Part::Limb, hangs * l)).into();
        out.extend(halves.map(|s| Held::Turned(0, Part::BowString, hangs * s)));
        let on_string = !(0.0..EASES_S * 0.8).contains(&t) && with.arrows > 0;
        if on_string {
            let nock = at(0.012, 0.01, HALF_ARROW_M - drawn);
            out.push(Held::Turned(0, Part::Arrow, nock));
        }
        // The others are stuck in the ground beside them, ready to take up.
        let upright = |i: usize| {
            at(-0.45 - 0.05 * i as f32, HALF_ARROW_M - 0.06, 0.15) * Mat4::from_rotation_x(PI * 0.5)
        };
        out.extend(
            (usize::from(on_string)..with.arrows).map(|i| Held::Ground(Part::Arrow, upright(i))),
        );
        return out;
    }
    let full = with.armful() || with.log;
    let walks = m.moving || task == Some(TaskKind::Walk);
    let waits = matches!(task, Some(TaskKind::Wait | TaskKind::Throw));
    let bows = 0..with.bows;
    let arrows = 0..with.arrows;
    if walks && full {
        return bows
            .map(|_| Held::Back(Part::Bow, at(0.0, 0.0, -0.03)))
            .chain(arrows.map(|i| Held::Back(Part::Arrow, at(0.10, 0.0, -0.02) * bunch(i))))
            .collect();
    }
    if walks || waits {
        // Along their side, with the string down.
        let level = Mat4::from_rotation_x(PI * 0.5);
        return bows
            .map(|i| Held::Turned(0, Part::Bow, at(0.03 * i as f32, 0.0, 0.0) * level))
            // The first already as far forward as when it is laid on the string.
            .chain(arrows.map(|i| {
                let first = at(0.012, 0.01, HALF_ARROW_M - BRACED_M);
                Held::Turned(0, Part::Arrow, first * bunch(i))
            }))
            .collect();
    }
    bows.map(|i| {
        Held::Ground(
            Part::Bow,
            at(-0.80, 0.02 + 0.04 * i as f32, 0.0) * lying_bow(),
        )
    })
    .chain(arrows.map(|i| Held::Ground(Part::Arrow, at(-0.95, 0.03, 0.0) * bunch(i))))
    .collect()
}

/// The spears somebody has with them: one ready in the right hand and the others beside it, or all
/// of them on the shoulder when their arms are full.
fn spears_held(task: Option<TaskKind>, m: Motion, with: &Carrying) -> Vec<Held> {
    let at = |x: f32, y: f32, z: f32| Mat4::from_translation(Vec3::new(x, y, z));
    let tilt = |up: f32| Mat4::from_rotation_x(-up);
    let beside = |i: usize| at(0.032 * i as f32, -0.012 * i as f32, -0.10 * i as f32);
    let ready = match task {
        Some(TaskKind::Walk) if with.armful() || with.log => None,
        Some(TaskKind::Walk) => Some(tilt(0.10)),
        Some(TaskKind::Wait) if with.act == Act::Search => Some(tilt(-0.25)),
        Some(TaskKind::Wait) => Some(tilt(0.16)),
        Some(TaskKind::Throw) => Some(tilt(0.12)),
        _ if m.moving => Some(tilt(0.10)),
        _ => {
            // Put down beside them.
            return (0..with.spears)
                .map(|i| Held::Ground(Part::ThrowingSpear, at(-0.62 - 0.05 * i as f32, 0.02, 0.0)))
                .collect();
        }
    };
    let Some(ready) = ready else {
        return (0..with.spears)
            .map(|i| Held::Back(Part::ThrowingSpear, at(0.0, 0.0, 0.0) * beside(i)))
            .collect();
    };
    if task == Some(TaskKind::Throw) {
        // The one that is let go is in the air from then on, and the next is taken up afterwards.
        let gone = with
            .throwing
            .is_some_and(|t| (0.0..EASES_S * 0.8).contains(&t));
        let first = Held::Turned(1, Part::ThrowingSpear, ready);
        let rest = (usize::from(!gone)..with.spears)
            .map(|i| Held::Turned(0, Part::ThrowingSpear, ready * beside(i)));
        return (!gone).then_some(first).into_iter().chain(rest).collect();
    }
    (0..with.spears)
        .map(|i| Held::Turned(1, Part::ThrowingSpear, ready * beside(i)))
        .collect()
}

enum Held {
    /// In hand 0 or 1, turned against the way they face, not with the hand.
    Turned(usize, Part, Mat4),
    /// On the ground by their feet, and slung on the back.
    Ground(Part, Mat4),
    Back(Part, Mat4),
    RightHand(Part),
    LeftHand(Part),
    /// Straight down from hand 0 or 1, at this size.
    Below(usize, Part, f32),
    /// A metre of it, stretched from the left hand to the right.
    FromHandToHand(Part),
    /// Midway between the hands, turned as the body is, and from there as given.
    Between(Part, Mat4),
}

/// The way the stick someone holds over the fire points, from the middle between the hands.
fn stick_way() -> Vec3 {
    Vec3::new(0.0, 0.10, 1.0).normalize()
}

/// Where what is cooked on a stick held in the hand sits on it: one alone lengthwise, with the stick
/// through its back, and several side by side across the end of it.
fn on_a_stick(food: &[Piece]) -> impl Iterator<Item = (Part, Mat4)> {
    let along = stick_way();
    let alone = food.len() == 1;
    let thick: f32 = food.iter().map(Piece::size).sum::<f32>() * 0.075;
    let close: f32 = (0.55 / thick).min(1.0);
    let mut out = 0.95;
    food.iter().map(move |piece| {
        let size = piece.size();
        let part = Part::roast(piece.flesh);
        let wide = 0.075 * size * close;
        let up = if alone { along } else { Vec3::X.cross(-along) };
        let side = if alone { Vec3::X } else { along };
        let turn = Mat4::from_cols(
            up.cross(side).extend(0.0),
            up.extend(0.0),
            side.extend(0.0),
            Vec4::W,
        );
        let at = if alone {
            along * 0.96
        } else {
            along * (out - 0.5 * wide) + up * 0.24 * size
        };
        out -= wide;
        (
            part,
            Mat4::from_translation(at) * turn * Mat4::from_scale(Vec3::splat(size)),
        )
    })
}

/// Where the sticks of an armful lie on the forearms: up and forward from the chest, four abreast and
/// each row in the hollows of the one below.
fn armful_of(n: usize) -> impl Iterator<Item = (f32, f32)> {
    (0..n).map(|i| {
        let (pair, k) = (i / 7, i % 7);
        let (row, k, wide) = if k < 4 { (0, k, 4) } else { (1, k - 4, 3) };
        let up = (pair * 2 + row) as f32 * 0.044;
        (up, (k as f32 - (wide - 1) as f32 * 0.5) * 0.051)
    })
}

/// What someone has with them: in their arms while they walk, and otherwise put down beside them,
/// but for what they are just gathering up.
fn loads(
    task: Option<TaskKind>,
    m: Motion,
    with: &Carrying,
    [root, torso, left, right]: [Mat4; 4],
    turn: Mat4,
    put: &mut impl FnMut(Part, Mat4),
) {
    let at = |x: f32, y: f32, z: f32| Mat4::from_translation(Vec3::new(x, y, z));
    if matches!(task, Some(TaskKind::Carried)) {
        return;
    }
    let taking = matches!(task, Some(TaskKind::Gather | TaskKind::Tidy));
    let ground = |k: f32| root * at(0.60, 0.0, 0.30 - 0.42 * k);
    // Forearms at the height of the elbows.
    let chest = torso * at(0.0, 0.235, 0.24);
    if with.strap {
        put(Part::Strap, torso);
    }
    // Five turns one above the other, then a layer over them.
    for i in 0..with.tied_m.ceil() as usize {
        let (layer, k) = ((i / 5) as f32, (i % 5) as f32);
        let wide = 1.0 + 0.05 * layer;
        let turn = Mat4::from_scale(Vec3::new(wide, 1.0, wide));
        put(Part::Turn, torso * at(0.0, 0.055 + 0.014 * k, 0.0) * turn);
    }
    if with.peeled_m > 0.0 && !m.moving {
        let hands = [left, right].map(|m| m.w_axis.truncate());
        if let Some(peel) = &with.peel {
            let long = with.peeled_m / root.y_axis.length();
            strip_in_hand(peel, long, root, hands, |m| put(Part::Ribbon, m));
        } else {
            let hang = Vec3::new(1.0, with.peeled_m.min(hands[1].y / 1.05), 1.0);
            let m = Mat4::from_translation(hands[1]) * Mat4::from_scale(hang);
            put(Part::Ribbon, root * m);
        }
    }
    if with.twisted_m > 0.0 && !m.moving {
        for i in 0..with.twisted_m.ceil() as usize {
            put(Part::Coil, root * at(0.30, 0.0, 0.34) * coil_turn(i));
        }
    }
    let on_back = with.on_back.min(with.sticks);
    if on_back > 0 && (m.moving || taking) {
        let back = torso * at(0.0, 0.06, -0.24);
        for (y, z) in armful_of(on_back) {
            let wild = visual_hash01((y * 9_000.0 + z * 700.0) as i32 as u32) - 0.5;
            put(Part::Stick, back * at(0.10 * wild, y, z));
        }
    }
    let mut up = 0.0;
    if with.sticks > 0 && (with.sticks > on_back || !(m.moving || taking)) {
        let held = with.sticks - usize::from(with.in_hand);
        let held = if m.moving || taking {
            held - on_back
        } else {
            held
        };
        let laying = m.pause && !m.moving;
        let bundle = if !m.moving && !taking {
            ground(1.0) * at(0.0, 0.03, 0.0) * Mat4::from_rotation_y(PI * 0.5)
        } else if laying {
            root * Mat4::from_translation((left.w_axis + right.w_axis).truncate() * 0.5) * turn
        } else {
            chest
        };
        for (y, z) in armful_of(held) {
            let wild = visual_hash01((y * 9_000.0 + z * 700.0) as i32 as u32) - 0.5;
            put(Part::Stick, bundle * at(0.10 * wild, y, z));
            up = y + 0.05;
        }
        if with.in_hand {
            put(Part::Stick, root * right * turn);
        }
    }
    // A tray goes under the food, or by the side when there is none.
    if with.tray {
        let seat = match (with.food_kg() > 0.0, m.moving) {
            (true, true) => chest * at(0.0, up - 0.03, 0.0),
            (true, false) => ground(0.0),
            (false, true) => root * left * Mat4::from_rotation_z(PI * 0.5) * at(-0.12, 0.0, 0.0),
            (false, false) => ground(-0.6),
        };
        put(Part::Tray, seat);
        if with.food_kg() > 0.0 {
            up += 0.01;
        }
    }
    let mut food = 0.0;
    for (kg, part) in [(with.berries_kg, Part::Berries), (with.nuts_kg, Part::Nuts)] {
        if kg <= 0.0 {
            continue;
        }
        let size = Mat4::from_scale(Vec3::splat(kg.cbrt()));
        let seat = if m.moving {
            chest * at(0.0, up + 0.04 * kg.cbrt(), 0.0)
        } else {
            ground(food)
        };
        put(part, seat * size);
        (up, food) = (up + 0.12 * kg.cbrt(), food + 1.0);
    }
    if with.eggs_kg > 0.0 {
        let seat = if m.moving {
            chest * at(0.0, up + 0.02, 0.0)
        } else {
            ground(food)
        };
        put(Part::Eggs, seat);
        up += 0.06;
    }
    if with.leaves_kg > 0.0 {
        let size = (with.leaves_kg / LEAF_BUNDLE_KG).cbrt();
        let seat = if !m.moving {
            root * at(-0.62, 0.05, 0.10)
        } else if up > 0.0 {
            chest * at(0.0, up + 0.05, 0.0)
        } else {
            root * Mat4::from_translation((left.w_axis + right.w_axis).truncate() * 0.5) * turn
        };
        put(Part::Leaves, seat * Mat4::from_scale(Vec3::splat(size)));
    }
    if !with.strung.is_empty() && task != Some(TaskKind::Cook) {
        // From the left hand while they fish or hang them up, and with the arms full too.
        let hand = match task {
            Some(TaskKind::Fish) if !with.spear => None,
            Some(TaskKind::Fish | TaskKind::Hang) => Some(left),
            _ if m.moving => Some(right),
            _ => None,
        };
        // Someone who fishes with both hands has them at their hip.
        let at_hip = task == Some(TaskKind::Fish) && hand.is_none();
        let lying = (hand.is_none() && !at_hip) || (task == Some(TaskKind::Hang) && m.pause);
        let string = match hand {
            _ if at_hip => {
                let hip = torso * at(0.19, 0.0, -0.04);
                Mat4::from_translation(hip.w_axis.truncate())
            }
            Some(hand) if !lying => root * Mat4::from_translation(hand.w_axis.truncate()),
            _ => root * at(0.62, 0.05, -0.25) * Mat4::from_rotation_x(-PI * 0.5),
        };
        put(Part::Twig, string);
        let mut down = 0.04;
        for (i, piece) in with.strung.iter().enumerate() {
            let a = i as f32 * 2.4 + 0.4;
            let out = Vec3::new(
                a.cos(),
                if lying { 0.3 * a.sin() } else { a.sin() } * 1.0,
                0.0,
            );
            let out = if lying {
                out
            } else {
                Vec3::new(a.cos(), 0.0, a.sin())
            };
            let size = piece.size();
            let m = Mat4::from_translation(out * 0.035 - Vec3::Y * down)
                * Mat4::from_rotation_y(-a)
                * Mat4::from_scale(Vec3::splat(size));
            down += 0.022 * size;
            put(Part::one(piece.flesh), string * m);
        }
    }
    if with.joints() > 0 && task != Some(TaskKind::Cook) {
        // Over one shoulder, the other, and across the back.
        let n = with.joints();
        let size = Mat4::from_scale(Vec3::splat((with.venison_kg / n as f32).cbrt()));
        for i in 0..n {
            let seat = match i {
                _ if !m.moving => ground(0.4 - 0.9 * i as f32) * at(0.12, 0.02, 0.0),
                0 => torso * at(0.20, SPINE + 0.05, -0.18),
                1 => torso * at(-0.20, SPINE + 0.05, -0.18),
                _ => torso * at(0.0, 0.30, -0.24) * Mat4::from_rotation_y(PI * 0.5),
            };
            put(Part::Joint, seat * size);
        }
    }
    if with.bag.hides > 0 {
        for i in 0..with.bag.hides {
            let up = 0.16 * i as f32;
            put(
                Part::RolledHide,
                if m.moving {
                    torso * at(0.0, 0.12 + up, -0.22)
                } else {
                    root * at(-0.80, 0.09 + up, -0.30)
                },
            );
        }
    }
    if with.bag.antlers > 0 {
        // The points go up behind the shoulders.
        let seat = if m.moving {
            torso * at(0.0, 0.36, -0.22) * Mat4::from_rotation_x(-0.5)
        } else {
            root * at(-0.85, 0.05, 0.35)
        };
        put(Part::Antlers, seat);
    }
    if with.stone && !with.log && (m.moving || task == Some(TaskKind::Gather)) {
        put(Part::Cobble, root * right);
    }
    if with.log {
        if m.moving {
            put(Part::Log, torso * at(-0.20, SPINE + 0.09, 0.0));
        } else if task != Some(TaskKind::Cut) {
            put(Part::Log, root * at(-0.75, 0.07, 0.0));
        }
    }
    if with.bark && !with.log {
        if m.moving {
            put(Part::BarkRoll, torso * at(-0.21, SPINE + 0.13, 0.0));
        } else {
            put(Part::BarkRoll, root * at(-0.80, 0.11, 0.0));
        }
    }
}

/// Calls `put` with the matrix of every body part and of what they have with them. `root` stands the
/// figure at its feet, facing +Z, scaled so that 1.70 m is 1.
pub fn place_parts(
    pose: &Pose,
    root: Mat4,
    task: Option<TaskKind>,
    motion: Motion,
    with: &Carrying,
    head_scale: f32,
    mut put: impl FnMut(Part, Mat4),
) {
    let at = Mat4::from_translation;
    let hips = root * at(Vec3::new(pose.sway, pose.hip_height(), 0.0));
    let torso = hips * Mat4::from_rotation_y(pose.twist) * Mat4::from_rotation_x(pose.lean);
    put(Part::Torso, torso);
    let wears = |garment: Garment, hide: Part, fur: Part| {
        with.worn[garment as usize].map(|of_hare| if of_hare { fur } else { hide })
    };
    let sleeve = wears(Garment::Tunic, Part::Sleeve, Part::SleeveOfHare);
    let shoe = wears(Garment::Shoes, Part::Shoe, Part::ShoeOfHare);
    let trouser = wears(Garment::Leggings, Part::Trouser, Part::TrouserOfHare);
    let gaiter = wears(Garment::Leggings, Part::Gaiter, Part::GaiterOfHare);
    for part in [
        wears(Garment::Tunic, Part::Tunic, Part::TunicOfHare),
        wears(Garment::Cape, Part::Cape, Part::CapeOfHare),
    ]
    .into_iter()
    .flatten()
    {
        put(part, torso);
    }
    let neck = torso * at(Vec3::new(0.0, SPINE + 0.06, 0.0));
    let head_turn = Mat4::from_rotation_y(pose.head_yaw)
        * Mat4::from_rotation_x(pose.head_pitch - pose.lean * 0.6);
    put(
        Part::Head,
        neck * head_turn * Mat4::from_scale(Vec3::splat(head_scale)),
    );
    let hands = [0, 1].map(|i| {
        let side = if i == 0 { 1.0 } else { -1.0 };
        for ((part, on), m) in [
            (Part::Thigh, trouser),
            (Part::Shin, gaiter),
            (Part::Foot, shoe),
        ]
        .into_iter()
        .zip(pose.leg(i))
        {
            put(part, hips * m);
            if let Some(on) = on {
                put(on, hips * m);
            }
        }
        let [upper, fore, hand] = pose.arm(i);
        let clear = torso * elbow_out(side, [upper, fore, hand].map(|m| m.w_axis.truncate()));
        put(Part::UpperArm, clear * upper);
        if let Some(sleeve) = sleeve {
            put(sleeve, clear * upper);
        }
        put(Part::Forearm, clear * fore);
        torso * hand
    });
    let palm = |i: usize| (root.inverse() * hands[i]).transform_point3(Vec3::ZERO);
    let turn = Mat4::from_rotation_y(pose.twist);
    for held in props(task, motion, with) {
        match held {
            Held::Below(i, p, size) => {
                put(p, root * at(palm(i)) * Mat4::from_scale(Vec3::splat(size)));
            }
            Held::FromHandToHand(p) => {
                let (a, b) = (palm(0), palm(1));
                let turned = Quat::from_rotation_arc(Vec3::X, (b - a).normalize_or(Vec3::X));
                let long = Vec3::new(a.distance(b), 1.0, 1.0);
                put(
                    p,
                    root * Mat4::from_scale_rotation_translation(long, turned, a),
                );
            }
            Held::Between(p, on) => put(p, root * at((palm(0) + palm(1)) * 0.5) * turn * on),
            Held::LeftHand(p) => put(p, hands[0]),
            Held::Turned(i, p, m) => put(p, root * at(palm(i)) * m),
            Held::Ground(p, m) => put(p, root * m),
            Held::Back(p, m) => {
                let slung = at(Vec3::new(-0.10, 0.34, -0.17)) * Mat4::from_rotation_z(-0.45);
                put(p, torso * slung * Mat4::from_rotation_x(-PI * 0.5) * m);
            }
            Held::RightHand(p) => put(p, hands[1]),
        }
    }
    if pose.hips == Some(THIGH + SHIN) {
        // Lying down: the whole figure is turned.
        return;
    }
    let palms = [0, 1].map(|i| at(palm(i)));
    loads(
        task,
        motion,
        with,
        [root, torso, palms[0], palms[1]],
        turn,
        &mut put,
    );
}

/// The parts of someone who just stands there.
pub fn stand(put: impl FnMut(Part, Mat4)) {
    let (still, bare) = (Motion::default(), Carrying::default());
    place_parts(&STANDING, Mat4::IDENTITY, None, still, &bare, 1.0, put);
}

/// Turns an arm about the line from the shoulder to the hand until its elbow is out of the body. All
/// from the hips, along the spine.
fn elbow_out(side: f32, [shoulder, elbow, hand]: [Vec3; 3]) -> Mat4 {
    let clear = |p: Vec3| {
        let round = Vec2::new(p.x / 0.215, p.z / 0.155).length();
        side * p.x > 0.0 && round >= 1.0
    };
    let beside = (-0.10..SPINE - 0.03).contains(&elbow.y);
    let line = (hand - shoulder).normalize_or_zero();
    if !beside || clear(elbow) || line == Vec3::ZERO {
        return Mat4::IDENTITY;
    }
    let bent = elbow - shoulder;
    let way = (side * line.cross(bent).x).signum();
    let turned = |a: f32| Quat::from_axis_angle(line, way * a);
    let at = |a: f32| shoulder + turned(a) * bent;
    let Some(far) = (1..=20).map(|k| k as f32 * 0.1).find(|a| clear(at(*a))) else {
        return Mat4::IDENTITY;
    };
    let (mut low, mut high) = (far - 0.1, far);
    for _ in 0..5 {
        let mid = (low + high) * 0.5;
        if clear(at(mid)) {
            high = mid;
        } else {
            low = mid;
        }
    }
    Mat4::from_translation(shoulder)
        * Mat4::from_quat(turned(high))
        * Mat4::from_translation(-shoulder)
}

/// Seconds a change of movement takes in life, and the least it takes on screen.
const BLEND_LIFE_S: f32 = 0.6;
const BLEND_S: f32 = 0.10;
/// Seconds it takes to lie down or get up.
const LIE_DOWN_S: f32 = 2.4;
/// Walking over to a spot, and hurrying after a route that has already set off, in metres a second.
const STROLL_MPS: f32 = 1.3;
const CATCH_UP_MPS: f32 = 1.8;
/// How near the middle of a trunk someone walks.
const BESIDE_M: f32 = 0.35;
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
#[derive(Debug, Clone)]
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
    /// How far through its movements the task is, when it is shown one real thing at a time, and
    /// whether that is the `pause` of [`Motion`].
    pub beat: Option<(f32, bool)>,
    /// Trunks to walk round.
    pub trunks: Vec<Vec3>,
}

/// Someone as shown.
#[derive(Debug, Clone)]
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
    /// How they would be if they were not lying down or about to.
    upright: Pose,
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
            with: to.with.clone(),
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
            upright: STANDING,
        };
        f.place(id, to);
        f
    }

    pub fn facing(&self) -> Vec3 {
        heading(self.yaw)
    }

    /// Someone in the middle of something, for a picture.
    #[cfg(test)]
    pub fn staged(task: Option<TaskKind>, motion: Motion, id: usize, with: Carrying) -> Self {
        let goal = Goal {
            pos: Vec3::ZERO,
            facing: Vec3::Z,
            walking: motion.moving,
            task,
            with,
            carried_by: None,
            height: 1.0,
            ease: 1.0,
            hut: None,
            beat: None,
            trunks: Vec::new(),
        };
        let mut f = Self::at(id, &goal);
        f.motion = motion;
        f.pose = pose_for(task, motion, id, &f.with);
        f
    }

    fn take(&mut self, to: &Goal) {
        self.task = to.task;
        self.with.clone_from(&to.with);
        self.carried_by = to.carried_by;
    }

    fn key(&self, id: usize) -> (Option<TaskKind>, bool, u32) {
        let style = match self.task {
            Some(TaskKind::Rest) => {
                let sitting = self.with.sitting.map_or(0, |s| 1 + s.style());
                seat_style(self.motion.cycle, id) + 3 * sitting
            }
            _ => {
                u32::from(self.motion.pause)
                    + 2 * u32::from(self.with.skinning)
                    + 4 * u32::from(self.with.rubbing)
                    + 8 * u32::from(self.with.throwing.is_some())
                    + 16 * self.with.act as u32
            }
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
        if let Some((cycle, pause)) = to.beat {
            (self.motion.cycle, self.motion.pause) = (cycle, pause);
        }
        self.lying = f32::from(u8::from(to.task == Some(TaskKind::Sleep)));
        self.riding = f32::from(u8::from(to.carried_by.is_some()));
        self.key = self.key(id);
        self.pose = pose_for(self.task, self.motion, id, &self.with);
        self.upright = if self.lying > 0.0 {
            CROSS_LEGGED
        } else {
            self.pose
        };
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
        if close_up && self.lying > 0.0 {
            // Nobody walks off before they are on their feet.
            self.speed = 0.0;
            self.motion.moving = false;
            return;
        }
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
            // Round a fire or a trunk, not through it.
            let fires = fires.iter().map(|f| (*f, 1.2));
            for (fire, wide) in fires.chain(to.trunks.iter().map(|t| (*t, 0.8))) {
                let rel = flat(fire - self.pos);
                let ahead = rel.dot(dir);
                let aside = rel - dir * ahead;
                if ahead > 0.0 && ahead < dist.min(3.0) && aside.length() < wide {
                    let away = -aside.normalize_or(Vec3::Y.cross(dir));
                    let bend = (wide - aside.length()) / ahead.max(0.5);
                    dir = (dir + away * bend).normalize_or(dir);
                }
            }
        }
        // A quarter of a metre is not worth getting up for.
        let near = if self.motion.moving || to.beat.is_some() {
            0.04
        } else {
            0.25
        };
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
            if !close_up {
                // They came round it since the picture before.
                for trunk in &to.trunks {
                    let rel = flat(self.pos - trunk);
                    if rel.length() < BESIDE_M {
                        self.pos +=
                            rel.normalize_or(Vec3::Y.cross(dir)) * (BESIDE_M - rel.length());
                    }
                }
            }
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
        if let Some((cycle, pause)) = to.beat {
            (self.motion.cycle, self.motion.pause) = (cycle, pause);
        } else if !self.motion.moving {
            self.motion.pause = false;
            self.motion.cycle += (self.motion.rate * tick.dt).min(MOST_A_FRAME);
        }
        let share = tick.dt / (BLEND_LIFE_S / tick.pace).max(BLEND_S);
        let toward = |from: f32, on: bool| {
            let step = share * 0.6;
            (from + if on { step } else { -step }).clamp(0.0, 1.0)
        };
        let still = !self.motion.moving;
        let sleeps = still && self.task == Some(TaskKind::Sleep);
        let step = tick.dt / (LIE_DOWN_S / tick.pace).max(BLEND_S * 1.6);
        self.lying = (self.lying + if sleeps { step } else { -step }).clamp(0.0, 1.0);
        self.riding = toward(self.riding, self.carried_by.is_some());
        let target = pose_for(self.task, self.motion, id, &self.with);
        let key = self.key(id);
        if key != self.key {
            self.key = key;
            self.from = self.upright;
            self.blend = 0.0;
        }
        self.blend = (self.blend + share).min(1.0);
        if sleeps {
            // Down onto the seat, and over from there.
            let (down, over) = (ease(self.lying * 2.0), ease(self.lying * 2.0 - 1.0));
            self.pose = if over > 0.0 {
                tucked().mix(&target, over)
            } else {
                self.upright.mix(&tucked(), down)
            };
            return;
        }
        self.upright = if self.blend < 1.0 {
            self.from.mix(&target, ease(self.blend))
        } else {
            target
        };
        self.pose = if self.lying > 0.5 {
            tucked().mix(&sleeping(self.motion.cycle), ease(self.lying * 2.0 - 1.0))
        } else {
            self.upright.mix(&tucked(), ease(self.lying * 2.0))
        };
    }
}

/// How far from where they are now someone is still shown on their way there after this step.
pub fn step_m(tick: Tick) -> f32 {
    (CATCH_UP_MPS * tick.dt * tick.pace).max(0.5)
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

    #[cfg(test)]
    pub fn stage(&mut self, id: usize, figure: Figure) {
        self.people.insert(id, figure);
    }

    pub fn iter(&self) -> impl Iterator<Item = (usize, &Figure)> {
        self.people.iter().map(|(&id, f)| (id, f))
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

/// Where a figure is on its way down to lying or up again: its feet go from `from` to `to`, turned
/// from `up` to `lying`, and what is lowest of it rests on something `soft` thick on the ground.
pub fn half_lying(
    figure: &Figure,
    (up, from): (Quat, Vec3),
    (lying, to): (Quat, Vec3),
    ground: Vec3,
    scale: Vec3,
    soft: f32,
) -> Mat4 {
    let k = ease(figure.lying * 2.0 - 1.0);
    let hips = |p: &Pose| Vec3::Y * p.hip_height() * scale;
    let (sits, lies) = (hips(&tucked()), hips(&sleeping(0.0)));
    let middle = (from + up * sits).lerp(to + lying * lies, k);
    let turned = up.slerp(lying, k);
    let at = middle - turned * hips(&figure.pose);
    let m = Mat4::from_rotation_translation(turned, at) * Mat4::from_scale(scale);
    let mut low = f32::INFINITY;
    let mut touch = |m: Mat4, p: Vec3, r: f32| {
        low = low.min((m.transform_point3(p) - from).dot(ground) - r * scale.x);
    };
    let (v, still) = (Vec3::new, Motion::default());
    let put = |part, m| match part {
        Part::Torso => {
            touch(m, v(0.0, -0.02, 0.0), 0.10);
            touch(m, v(0.07, -0.01, 0.0), 0.10);
            touch(m, v(-0.07, -0.01, 0.0), 0.10);
            touch(m, v(0.09, 0.42, 0.0), 0.10);
            touch(m, v(-0.09, 0.42, 0.0), 0.10);
        }
        Part::Head => touch(m, v(0.0, 0.12, 0.0), 0.11),
        Part::Thigh => touch(m, v(0.0, -THIGH, 0.0), 0.052),
        Part::Shin => touch(m, v(0.0, ANKLE - SHIN, 0.0), 0.032),
        Part::UpperArm => touch(m, v(0.0, -UPPER_ARM, 0.0), 0.036),
        Part::Foot => {
            touch(m, v(0.0, -ANKLE, -0.05), 0.0);
            touch(m, v(0.0, -ANKLE, 0.15), 0.0);
        }
        _ => {}
    };
    place_parts(&figure.pose, m, None, still, &Carrying::default(), 1.0, put);
    Mat4::from_translation(ground * (soft * k - low)) * m
}

/// Lays a figure built upright down on its side, head along `-forward`.
pub fn lie_down(ground: Quat) -> Quat {
    ground * Quat::from_rotation_x(-PI * 0.5) * Quat::from_rotation_y(PI * 0.5)
}

/// How far in front of its spine the middle of someone asleep is, with their knees drawn up.
const ASLEEP_MID_M: f32 = 0.10;

/// Where the feet of a figure that lies asleep at `at` go, on something `soft` thick. `up` is out of
/// the ground, and `wide` and `tall` how large they are.
pub fn asleep_at(at: Vec3, up: Vec3, lying: Quat, [wide, tall]: [f32; 2], soft: f32) -> Vec3 {
    at + up * (0.21 * wide + soft) - lying * (Vec3::new(0.0, 0.95, ASLEEP_MID_M) * tall)
}

/// A fish, or half a hare, with its tail at `tail` and its head along `way`; `side` is its flat side's
/// normal.
fn push_catch(
    m: &mut ModelMeshData,
    flesh: Flesh,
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
    m.push_mesh(&flesh.mesh(), turn, color);
}

/// Unit mesh for a part. People wear nothing yet: clothes will be meshes of kind 3.0, which take the
/// colour of the instance. With its joint at the origin and limbs hanging down -Y.
/// `limb` a little thicker, about the line `middle` metres up from its joint where it is flat.
fn round_the(limb: Part, [wide, high]: [f32; 2], middle: f32, color: [f32; 3]) -> ModelMeshData {
    let mut m = part_mesh(limb);
    for v in m.floats.as_chunks_mut::<MODEL_FLOATS_PER_VERT>().0 {
        v[0] *= wide;
        v[1] = middle + (v[1] - middle) * high;
        v[2] *= wide;
        let worn = 0.92 + 0.16 * visual_hash01((v[1] * 9_000.0) as i32 as u32);
        v[6..9].copy_from_slice(&color.map(|c| c * worn));
    }
    m
}

/// Smoked hide, and the fur of hares.
pub const WORN_HIDE: [f32; 3] = [0.43, 0.29, 0.16];
pub const WORN_FUR: [f32; 3] = [0.55, 0.49, 0.40];

pub fn part_mesh(part: Part) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    // Height, half the width and half the depth.
    let ring = |[y, x, z]: [f32; 3]| [v(0.0, y, 0.0), v(x, 0.0, 0.0), v(0.0, 0.0, z)];
    match part {
        Part::Torso => {
            // Height, half the width and half the depth, from between the legs to inside the head.
            const BODY: [[f32; 3]; 15] = [
                [-0.120, 0.020, 0.030],
                [-0.105, 0.080, 0.070],
                [-0.070, 0.140, 0.105],
                [-0.020, 0.170, 0.120],
                [0.035, 0.171, 0.118],
                [0.120, 0.146, 0.104],
                [0.220, 0.152, 0.108],
                [0.320, 0.176, 0.116],
                [0.400, 0.192, 0.111],
                [0.450, 0.186, 0.093],
                [0.485, 0.150, 0.072],
                [0.510, 0.090, 0.058],
                [0.535, 0.055, 0.052],
                [0.590, 0.048, 0.047],
                [0.625, 0.020, 0.020],
            ];
            m.push_tube(&BODY.map(ring), 14, SKIN_TONE);
        }
        Part::Tunic | Part::TunicOfHare => {
            const TUNIC: [[f32; 3]; 11] = [
                [-0.150, 0.100, 0.080],
                [-0.160, 0.196, 0.150],
                [-0.070, 0.196, 0.146],
                [0.035, 0.190, 0.136],
                [0.120, 0.168, 0.124],
                [0.220, 0.170, 0.126],
                [0.320, 0.192, 0.132],
                [0.400, 0.206, 0.126],
                [0.455, 0.198, 0.106],
                [0.490, 0.160, 0.086],
                [0.512, 0.095, 0.066],
            ];
            let of_hare = part == Part::TunicOfHare;
            let color = if of_hare { WORN_FUR } else { WORN_HIDE };
            m.push_tube(&TUNIC.map(ring), 14, color);
        }
        Part::Cape => return crate::cape::standing(false),
        Part::CapeOfHare => return crate::cape::standing(true),
        Part::Sleeve => return round_the(Part::UpperArm, [1.20, 1.0], 0.0, WORN_HIDE),
        Part::SleeveOfHare => return round_the(Part::UpperArm, [1.24, 1.0], 0.0, WORN_FUR),
        Part::Trouser => return round_the(Part::Thigh, [1.13, 1.0], 0.0, WORN_HIDE),
        Part::TrouserOfHare => return round_the(Part::Thigh, [1.16, 1.0], 0.0, WORN_FUR),
        Part::Gaiter => return round_the(Part::Shin, [1.20, 1.0], 0.0, WORN_HIDE),
        Part::GaiterOfHare => return round_the(Part::Shin, [1.24, 1.0], 0.0, WORN_FUR),
        Part::Shoe => {
            return round_the(
                Part::Foot,
                [1.10, 1.14],
                0.02 - ANKLE,
                shade(WORN_HIDE, 0.75),
            );
        }
        Part::ShoeOfHare => {
            return round_the(Part::Foot, [1.12, 1.18], 0.02 - ANKLE, WORN_FUR);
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
        // Limbs are round at both ends, so that a bent joint stays closed.
        Part::UpperArm => {
            const ARM: [[f32; 3]; 10] = [
                [0.052, 0.012, 0.012],
                [0.042, 0.036, 0.036],
                [0.012, 0.054, 0.056],
                [-0.040, 0.055, 0.060],
                [-0.105, 0.046, 0.053],
                [-0.170, 0.042, 0.049],
                [-0.235, 0.038, 0.041],
                [-UPPER_ARM, 0.036, 0.036],
                [-UPPER_ARM - 0.022, 0.028, 0.028],
                [-UPPER_ARM - 0.033, 0.010, 0.010],
            ];
            m.push_tube(&ARM.map(ring), 8, SKIN_TONE);
        }
        Part::Forearm => {
            const ARM: [[f32; 3]; 12] = [
                [0.036, 0.010, 0.010],
                [0.025, 0.029, 0.029],
                [0.000, 0.038, 0.038],
                [-0.060, 0.038, 0.041],
                [-0.120, 0.033, 0.036],
                [-0.190, 0.024, 0.027],
                [-0.228, 0.022, 0.026],
                // The hand, half closed.
                [-0.250, 0.026, 0.033],
                [-0.282, 0.027, 0.036],
                [-0.312, 0.023, 0.032],
                [-0.334, 0.015, 0.022],
                [-0.342, 0.005, 0.008],
            ];
            m.push_tube(&ARM.map(ring), 8, SKIN_TONE);
            let thumb = [
                (0.018, 0.012),
                (0.036, 0.011),
                (0.052, 0.009),
                (0.058, 0.003),
            ];
            let thumb = thumb.map(|(z, r)| {
                let at = v(0.0, -0.232 - z, z);
                [at, v(r, 0.0, 0.0), v(0.0, -r, -r) * 0.7]
            });
            m.push_tube(&thumb, 5, SKIN_TONE);
        }
        Part::Thigh => {
            const LEG: [[f32; 3]; 11] = [
                [0.078, 0.020, 0.020],
                [0.062, 0.056, 0.060],
                [0.030, 0.079, 0.086],
                [-0.020, 0.084, 0.094],
                [-0.110, 0.080, 0.090],
                [-0.220, 0.069, 0.077],
                [-0.330, 0.057, 0.062],
                [-0.395, 0.053, 0.056],
                [-THIGH, 0.052, 0.054],
                [-THIGH - 0.034, 0.040, 0.041],
                [-THIGH - 0.050, 0.014, 0.014],
            ];
            m.push_tube(&LEG.map(ring), 9, SKIN_TONE);
        }
        Part::Shin => {
            const LEG: [[f32; 4]; 11] = [
                [0.053, 0.014, 0.014, 0.0],
                [0.038, 0.041, 0.043, 0.0],
                [0.000, 0.054, 0.057, 0.0],
                [-0.050, 0.050, 0.055, -0.002],
                [-0.110, 0.053, 0.060, -0.010],
                [-0.180, 0.049, 0.055, -0.010],
                [-0.260, 0.038, 0.042, -0.005],
                [-0.340, 0.031, 0.034, 0.0],
                [-0.385, 0.031, 0.034, 0.0],
                [-0.405, 0.024, 0.027, 0.0],
                [-0.415, 0.010, 0.012, 0.0],
            ];
            let leg = LEG.map(|[y, x, z, back]| [v(0.0, y, back), v(x, 0.0, 0.0), v(0.0, 0.0, z)]);
            m.push_tube(&leg, 9, SKIN_TONE);
        }
        Part::Foot => {
            // Along the foot: half the width, and the height of the instep above the sole.
            const FOOT: [[f32; 3]; 8] = [
                [-0.062, 0.016, 0.030],
                [-0.050, 0.029, 0.052],
                [-0.010, 0.034, 0.078],
                [0.035, 0.037, 0.070],
                [0.085, 0.043, 0.046],
                [0.125, 0.044, 0.034],
                [0.155, 0.035, 0.026],
                [0.168, 0.016, 0.016],
            ];
            let foot = FOOT.map(|[z, x, high]| {
                let up = high * 0.5;
                [
                    v(0.0, 0.004 - ANKLE + up, z),
                    v(x, 0.0, 0.0),
                    v(0.0, up, 0.0),
                ]
            });
            m.push_tube(&foot, 8, SKIN_TONE);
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
                0.015,
                0.013,
                5,
                TRUNK_BROWN,
                0.0,
            );
            // The end charred in the fire and scraped to a point.
            m.push_pole(
                v(0.0, -0.02, -1.15),
                v(0.0, -0.02, -1.38),
                0.013,
                0.002,
                5,
                CHARRED,
                0.0,
            );
        }
        Part::Stick => {
            let bend = v(-0.05, 0.004, 0.010);
            m.push_pole(v(-0.40, 0.0, 0.0), bend, 0.026, 0.025, 6, TRUNK_BROWN, 0.0);
            m.push_pole(bend, v(0.40, 0.0, 0.0), 0.025, 0.021, 6, TRUNK_BROWN, 0.0);
        }
        // Nuts weigh about 550 g a litre and berries 600.
        Part::Berries | Part::Nuts => {
            let (color, r) = if part == Part::Nuts {
                (NUT_BROWN, 0.0065)
            } else {
                (BERRY_RED, 0.005)
            };
            let half = v(0.095, 0.052, 0.085);
            let dark = color.map(|c| c * 0.6);
            m.push_blob(v(0.0, 0.03, 0.0), half.x, half.y, half.z, 9, 5, dark, 0.0);
            for i in 0..170_u32 {
                let up = 1.0 - 1.5 * (i as f32 + 0.5) / 170.0;
                let a = i as f32 * 2.399_963;
                let flat = (1.0 - up * up).max(0.0).sqrt();
                let p = v(0.0, 0.03, 0.0) + v(a.cos() * flat, up, a.sin() * flat) * half;
                let c = color.map(|c| c * (0.8 + 0.4 * visual_hash01(i * 7_919)));
                m.push_blob(p, r, r, r, 5, 3, c, 0.0);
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
        Part::BarkRoll => {
            // Wound round and round, the outside of the bark outwards.
            const ROUND: usize = 14;
            for turn in 0..3 {
                let r = 0.105 - 0.026 * turn as f32;
                for i in 0..ROUND {
                    let on = |i: usize, z: f32, thick: f32| {
                        let a = i as f32 / ROUND as f32 * TAU;
                        let r = r - 0.006 * i as f32 / ROUND as f32 - thick;
                        v(a.cos() * r, a.sin() * r, z)
                    };
                    let at = |i, z| on(i, z, 0.0);
                    let within = |i, z| on(i, z, 0.004);
                    let shade = 0.80 + 0.30 * visual_hash01((turn * 31 + i) as u32 * 7_919);
                    let (z, w) = (-0.42 + 0.02 * turn as f32, 0.58 - 0.03 * turn as f32);
                    let c = SHEET_BARK.map(|c| c * shade);
                    m.push_quad(at(i, z), at(i + 1, z), at(i + 1, w), at(i, w), c, 0.0);
                    m.push_quad(
                        within(i, z),
                        within(i, w),
                        within(i + 1, w),
                        within(i + 1, z),
                        INNER_BARK,
                        0.0,
                    );
                }
            }
        }
        Part::Cobble => {
            m.push_blob(v(0.0, -0.02, 0.03), 0.05, 0.04, 0.055, 6, 4, ROCK_GREY, 0.0);
        }
        Part::Skewer => {
            let along = stick_way();
            m.push_pole(along * -0.22, along * 0.98, 0.011, 0.008, 5, HUT_LOG, 0.0);
        }
        Part::Twig => {
            m.push_pole(
                v(0.0, 0.05, 0.0),
                v(0.0, -0.32, 0.0),
                0.006,
                0.004,
                5,
                TRUNK_BROWN,
                0.0,
            );
        }
        Part::Flake => {
            // Long and thin with a sharp edge along each side.
            let (tip, end) = (v(0.0, -0.01, 0.075), v(0.0, 0.0, -0.01));
            let (l, r, top) = (
                v(0.017, -0.004, 0.025),
                v(-0.015, -0.004, 0.03),
                v(0.0, 0.007, 0.03),
            );
            let flint = [0.36, 0.36, 0.37];
            for (a, b, c) in [(end, l, top), (l, tip, top), (tip, r, top), (r, end, top)] {
                m.push_tri(a, c, b, flint, 0.0);
            }
            m.push_tri(end, l, tip, flint, 0.0);
            m.push_tri(end, tip, r, flint, 0.0);
        }
        Part::Ribbon => {
            let (a, b) = (v(0.026, 0.0, 0.0), v(-0.026, 0.0, 0.0));
            let (c, d) = (v(-0.024, -1.0, 0.0), v(0.024, -1.0, 0.0));
            // As thick as bark, so that each side shows its own colour.
            let [e, f, g, h] = [a, b, c, d].map(|p| p + Vec3::Z * 0.003);
            m.push_quad(a, b, c, d, RIND, 0.0);
            m.push_quad(h, g, f, e, FRESH, 0.0);
        }
        Part::Nettle => push_nettle(
            &mut m,
            v(0.0, -0.06, 0.0),
            v(0.10, 0.92, 0.12),
            false,
            0.0,
            5,
        ),
        Part::Twine => {
            m.push_pole(
                v(0.0, 0.0, 0.0),
                v(1.0, 0.0, 0.0),
                0.004,
                0.004,
                5,
                TIE,
                0.0,
            );
        }
        Part::Coil | Part::Turn => {
            // A metre round a circle, or the waist of someone of 1.70 m.
            let (x, z) = if part == Part::Coil {
                (0.159, 0.159)
            } else {
                (0.166, 0.128)
            };
            const SIDES: usize = 16;
            let on = |i: usize| {
                let a = i as f32 / SIDES as f32 * TAU;
                v(a.cos() * x, 0.0, a.sin() * z)
            };
            for i in 0..SIDES {
                m.push_pole(on(i), on(i + 1), 0.006, 0.006, 4, TIE, 0.0);
            }
        }
        Part::Tray => {
            let (bark, inside) = (SHEET_BARK, INNER_BARK);
            let floor = [
                v(-0.15, 0.02, -0.10),
                v(0.15, 0.02, -0.10),
                v(0.15, 0.02, 0.10),
                v(-0.15, 0.02, 0.10),
            ];
            let rim = [
                v(-0.21, 0.10, -0.15),
                v(0.21, 0.10, -0.15),
                v(0.21, 0.10, 0.15),
                v(-0.21, 0.10, 0.15),
            ];
            m.push_quad(floor[3], floor[2], floor[1], floor[0], inside, 0.0);
            // The outside is the thickness of the bark further out.
            let out = |p: Vec3| Vec3::new(p.x * 1.03, p.y - 0.006, p.z * 1.05);
            let (under, edge) = (floor.map(out), rim.map(out));
            m.push_quad(under[0], under[1], under[2], under[3], bark, 0.0);
            for i in 0..4 {
                let j = (i + 1) % 4;
                m.push_quad(floor[i], floor[j], rim[j], rim[i], inside, 0.0);
                m.push_quad(edge[i], edge[j], under[j], under[i], bark, 0.0);
                // Tied where two sides meet.
                m.push_blob(rim[i] * 0.97, 0.012, 0.016, 0.012, 5, 3, TIE, 0.0);
            }
        }
        Part::Strap => {
            for side in [-1.0, 1.0] {
                let round = [
                    v(side * 0.10, 0.10, -0.13),
                    v(side * 0.11, 0.44, -0.12),
                    v(side * 0.12, 0.535, 0.0),
                    v(side * 0.13, 0.43, 0.12),
                    v(side * 0.17, 0.24, 0.09),
                    v(side * 0.185, 0.18, 0.0),
                    v(side * 0.10, 0.10, -0.13),
                ];
                for ends in round.windows(2) {
                    m.push_pole(ends[0], ends[1], 0.009, 0.009, 5, TIE, 0.0);
                }
            }
        }
        Part::Bucket => m = crate::bucket::bucket_mesh(true),
        Part::Water => m = crate::bucket::water_mesh(false),
        Part::Eggs => m = clutch_mesh(),
        Part::RoastFish | Part::RoastHalf | Part::RoastCut | Part::RoastRoots | Part::RoastDuck => {
            let flesh = match part {
                Part::RoastRoots => Flesh::Root,
                Part::RoastDuck => Flesh::Duck,
                Part::RoastHalf => Flesh::Hare,
                Part::RoastCut => Flesh::Venison,
                _ => Flesh::Fish,
            };
            push_catch(&mut m, flesh, Vec3::ZERO, -Vec3::Y, Vec3::X, flesh.roast());
        }
        Part::OneFish | Part::OneHalf | Part::OneCut | Part::OneRoots | Part::OneDuck => {
            let flesh = match part {
                Part::OneRoots => Flesh::Root,
                Part::OneDuck => Flesh::Duck,
                Part::OneHalf => Flesh::Hare,
                Part::OneCut => Flesh::Venison,
                _ => Flesh::Fish,
            };
            push_catch(&mut m, flesh, Vec3::ZERO, -Vec3::Y, Vec3::X, flesh.fresh());
        }
        Part::DiggingStick => m = digging_stick(),
        Part::Basket => m = basket_mesh(),
        Part::NetBunch => m = bunch_mesh(),
        Part::ThrowingSpear => m = spear_mesh(),
        Part::Arrow => m = arrow_mesh(),
        Part::Bow => m = bow_mesh(),
        Part::Limb => m = limb_mesh(),
        Part::BowString => m = string_mesh(),
        Part::Stave => m = stave_mesh(),
        Part::Joint => m = joint_mesh(),
        Part::RolledHide => m = rolled_hide_mesh(),
        Part::Antlers => m = antlers_mesh(),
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
    use crate::wound::{Bare, STRIP_CM, pull};

    const TASKS: [Option<TaskKind>; 32] = [
        Some(TaskKind::Leach),
        Some(TaskKind::Fill),
        Some(TaskKind::Tend),
        Some(TaskKind::Shape),
        Some(TaskKind::Wait),
        Some(TaskKind::Throw),
        Some(TaskKind::Butcher),
        Some(TaskKind::Trap),
        Some(TaskKind::Skins),
        Some(TaskKind::Knap),
        Some(TaskKind::Strip),
        Some(TaskKind::Twist),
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
            pause: false,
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
            beat: None,
            trunks: Vec::new(),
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
            Motion {
                moving,
                ..Motion::default()
            },
            &with,
            1.0,
            |part, m| {
                if part == Part::Foot {
                    out.push(m.transform_point3(Vec3::Y * -ANKLE));
                }
            },
        );
        [out[0], out[1]]
    }

    /// Feet, knees and hands of a pose, in metres above the ground.
    fn heights(task: Option<TaskKind>, moving: bool, t: f32, id: usize) -> Vec<(Part, f32)> {
        let with = Carrying::default();
        let pose = pose_for(task, motion(task, moving, t), id, &with);
        let mut out = Vec::new();
        place_parts(
            &pose,
            Mat4::IDENTITY,
            task,
            Motion {
                moving,
                ..Motion::default()
            },
            &with,
            1.0,
            |part, m| {
                let end = match part {
                    Part::Shin => ANKLE - SHIN,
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
        let still = Motion::default();
        place_parts(pose, Mat4::IDENTITY, None, still, &with, 1.0, put);
        [out[0], out[1]]
    }

    #[test]
    fn many_small_fish_fit_side_by_side_on_a_stick() {
        let fish = Piece {
            kg: 0.06,
            flesh: Flesh::Fish,
        };
        let at: Vec<f32> = on_a_stick(&[fish; 16])
            .map(|(_, m)| m.transform_point3(Vec3::Y * -0.24).dot(stick_way()))
            .collect();
        assert!(at.windows(2).all(|w| w[0] - w[1] > 0.02), "{at:?}");
        assert!(at[0] < 0.97 && at[15] > 0.25, "{at:?}");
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
    fn a_cape_stays_whole_and_above_the_ground_in_every_pose() {
        let with = Carrying::default();
        for (task, moving) in TASKS.into_iter().map(|t| (t, false)).chain([(None, true)]) {
            for t in [0.0, 0.3, 0.55, 0.8] {
                let motion = motion(task, moving, t);
                let pose = pose_for(task, motion, 1, &with);
                let mut limbs = crate::cape::Limbs::default();
                let note = |part, m| limbs.note(part, m);
                place_parts(&pose, Mat4::IDENTITY, task, motion, &with, 1.0, note);
                let mut out = Vec::new();
                let flat = (Vec3::ZERO, Vec3::Y);
                let gait = (moving, motion.strides);
                crate::cape::drape(Mat4::IDENTITY, &limbs, flat, gait, false, &mut out);
                assert_eq!(out.len(), crate::cape::CAPE_VERTS * 10);
                let at: Vec<Vec3> = out.chunks(10).map(Vec3::from_slice).collect();
                assert!(at.iter().all(|p| p.y > -0.001), "{task:?} at {t}");
                for tri in crate::cape::corners().chunks(3) {
                    let [a, b] = [tri[0], tri[1]].map(|i| at[i as usize]);
                    assert!(a.distance(b) < 0.30, "{task:?} at {t}: {a} to {b}");
                }
            }
        }
    }

    /// Somebody at one of the works of a hunt.
    fn hunter(act: Act, throwing: Option<f32>) -> Carrying {
        Carrying {
            act,
            throwing,
            spears: 1,
            ..Carrying::default()
        }
    }

    #[test]
    fn hunters_keep_their_limbs_off_the_ground_and_move() {
        for (kind, act) in ACTS {
            let (task, moving) = (Some(kind), kind == TaskKind::Walk);
            let with = hunter(act, None);
            let pose = |t: f32| pose_for(task, motion(task, moving, t), 1, &with);
            assert!(
                (1..60).any(|i| pose(i as f32 * 0.1) != pose(0.0)),
                "{act:?}"
            );
            for i in 0..200 {
                let still = Motion {
                    moving,
                    ..Motion::default()
                };
                let pose = pose(i as f32 * 0.1);
                place_parts(&pose, Mat4::IDENTITY, task, still, &with, 1.0, |part, m| {
                    let end = match part {
                        Part::Shin => SHIN,
                        Part::Forearm => FOREARM,
                        _ => return,
                    };
                    let y = m.transform_point3(Vec3::Y * -end).y;
                    assert!(y > -0.12, "{act:?}: {part:?} at {y}");
                });
            }
        }
    }

    #[test]
    fn a_spear_leaves_the_hand_where_it_is_in_the_air() {
        let with = hunter(Act::None, Some(0.0));
        let hand = palms(&pose_for(
            Some(TaskKind::Throw),
            motion(Some(TaskKind::Throw), false, 0.0),
            1,
            &with,
        ))[1];
        assert!((hand.y - 1.70).abs() < 0.12, "{hand}");
        assert!((hand.z - 0.4).abs() < 0.15, "{hand}");
    }

    /// Somebody who shoots, with so many arrows left.
    fn archer(throwing: f32, arrows: usize) -> Carrying {
        Carrying {
            act: Act::None,
            throwing: Some(throwing),
            with_bow: true,
            bows: 1,
            arrows,
            ..Carrying::default()
        }
    }

    #[test]
    fn a_drawn_arrow_points_at_the_mark_from_the_cheek() {
        let task = Some(TaskKind::Throw);
        let [bow, string] = palms(&pose_for(
            task,
            motion(task, false, 0.0),
            1,
            &archer(-0.01, 1),
        ));
        assert!(
            (bow.y - 1.42).abs() < 0.06 && (string.y - bow.y).abs() < 0.05,
            "{bow} {string}"
        );
        assert!(
            (bow.x - string.x).abs() < 0.06,
            "straight ahead: {bow} {string}"
        );
        assert!((bow.z - string.z - DRAWN_M).abs() < 0.08, "{bow} {string}");
        let relaxed = palms(&pose_for(
            task,
            motion(task, false, 0.0),
            1,
            &archer(-2.0, 1),
        ));
        assert!(relaxed[0].y < 1.15, "{}", relaxed[0]);
    }

    #[test]
    fn an_arrow_is_on_the_string_until_it_is_let_go() {
        let on_string = |throwing: f32, left: usize| {
            let held = props(
                Some(TaskKind::Throw),
                Motion::default(),
                &archer(throwing, left),
            );
            let arrow = |h: &&Held| matches!(h, Held::Turned(_, Part::Arrow, _));
            held.iter().filter(arrow).count()
        };
        assert_eq!(
            (on_string(-0.5, 2), on_string(0.1, 1), on_string(0.1, 0)),
            (1, 0, 0)
        );
        // The string goes back with the arrow, and does not stretch.
        for i in 0..20 {
            let (limbs, halves) = bow_pieces(BRACED_M + (DRAWN_M - BRACED_M) * i as f32 / 19.0);
            for (limb, half) in limbs.iter().zip(halves) {
                let long = half.transform_vector3(Vec3::Y).length();
                assert!((long - 0.73).abs() < 0.002, "{long}");
                let tip = limb.transform_point3(Vec3::Y * 0.745);
                assert!(tip.distance(half.transform_point3(Vec3::ZERO)) < 1e-4 && tip.z < 0.0);
            }
        }
    }

    #[test]
    fn a_thrown_spear_is_no_longer_in_the_hand() {
        let spears = |throwing: f32, left: usize| {
            let with = Carrying {
                spears: left,
                ..hunter(Act::None, Some(throwing))
            };
            let still = Motion::default();
            let held = props(Some(TaskKind::Throw), still, &with);
            held.iter()
                .filter(|h| matches!(h, Held::Turned(..)))
                .count()
        };
        // Two in hand, and one once the other flies.
        assert_eq!(spears(-0.5, 2), 2);
        assert_eq!(spears(0.1, 1), 1);
        assert_eq!(spears(0.1, 0), 0);
    }

    #[test]
    fn every_task_moves() {
        for task in TASKS {
            let with = Carrying::default();
            let moving = task == Some(TaskKind::Walk);
            let pose = |t: f32| pose_for(task, motion(task, moving, t), 3, &with);
            let differs = (1..40).any(|i| pose(i as f32 * 0.1) != pose(0.0));
            assert!(differs, "{task:?} is frozen");
        }
    }

    /// Someone of 1.70 m who peels the first strip off, with `cm` of it due to be off. The trunk
    /// is where it is from their feet.
    fn peeler(cm: f32) -> (Pose, Carrying) {
        let bare = Bare {
            cm,
            end: STRIP_CM as f32,
        };
        let up = 0.2 + bare.long(0);
        let (pull, through) = pull(cm);
        let with = Carrying {
            peeled_m: bare.long(0),
            peel: Some(Peel {
                tear: Vec3::new(0.0, up, PEEL_M),
                up,
                pull,
                through,
            }),
            ..Carrying::default()
        };
        (peeling(0.0, &with), with)
    }

    #[test]
    fn a_peeler_holds_the_strip_from_the_tear_to_the_ground() {
        for cm in 1..STRIP_CM {
            let (pose, with) = peeler(cm as f32);
            let [left, right] = palms(&pose);
            let (n, f) = pull(cm as f32);
            let up = with.peel.expect("peels").up;
            assert!(right.z < PEEL_M - 0.03, "a hand in the trunk at {cm} cm");
            // Once they have hold of it, the hand is just below the tear.
            if f > 0.35 && f < 0.6 && up < 1.9 {
                let tear = with.peel.expect("peels").tear;
                let far = right.distance(tear);
                assert!(far < 0.45, "{far} m from the tear at {cm} cm");
            }
            let mut ends = Vec::new();
            let peel = with.peel.expect("peels");
            strip_in_hand(&peel, with.peeled_m, Mat4::IDENTITY, [left, right], |m| {
                ends.push([m.w_axis.truncate(), m.transform_point3(-Vec3::Y)]);
            });
            for pair in ends.windows(2) {
                assert!(pair[0][1].distance(pair[1][0]) < 0.02, "torn at {cm} cm");
            }
            let long: f32 = ends.iter().map(|[a, b]| a.distance(*b)).sum();
            assert!(long < with.peeled_m * 1.06 + 0.01, "{long} m at {cm} cm");
            let low = |p: &[Vec3; 2]| p[0].y.min(p[1].y) > -0.02;
            assert!(ends.iter().all(low), "in the ground at {cm} cm");
            if n > 0 {
                let near = |hand: Vec3| {
                    let far = ends.iter().flatten().map(|a| a.distance(hand));
                    far.fold(f32::MAX, f32::min)
                };
                assert!(near(right) < 0.08, "{} m at {cm} cm", near(right));
                assert!(near(left) < 0.08, "{} m at {cm} cm", near(left));
            }
        }
    }

    #[test]
    fn a_peeler_goes_from_one_pull_into_the_next() {
        // Three and a third cm a second.
        let hands = |frame: i32| palms(&peeler(frame as f32 / 18.0).0);
        for frame in 0..STRIP_CM * 18 - 1 {
            let (a, b) = (hands(frame), hands(frame + 1));
            for i in 0..2 {
                let far = a[i].distance(b[i]);
                assert!(far < 0.035, "hand {i} jumps {far} m in frame {frame}");
            }
        }
    }

    #[test]
    fn an_axe_bites_the_bark_and_does_not_sink_into_the_tree() {
        let task = Some(TaskKind::Cut);
        let with = Carrying::default();
        let head = |c: f32| {
            let mut m = motion(task, false, 0.0);
            m.cycle = c;
            let pose = pose_for(task, m, 1, &with);
            let mut at = Vec3::ZERO;
            place_parts(
                &pose,
                Mat4::IDENTITY,
                task,
                Motion::default(),
                &with,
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

    const ACTS: [(TaskKind, Act); 10] = [
        (TaskKind::Shape, Act::CutAPole),
        (TaskKind::Shape, Act::ScrapeASpear),
        (TaskKind::Shape, Act::HardenASpear),
        (TaskKind::Shape, Act::ScrapeABow),
        (TaskKind::Shape, Act::ScrapeAnArrow),
        (TaskKind::Shape, Act::HeatAnArrow),
        (TaskKind::Wait, Act::LieInWait),
        (TaskKind::Wait, Act::Search),
        (TaskKind::Walk, Act::Stalk),
        (TaskKind::Walk, Act::Track),
    ];

    /// Head, hands and feet of a pose.
    fn ends(pose: &Pose) -> Vec<Vec3> {
        let mut out = Vec::new();
        let (with, still) = (Carrying::default(), Motion::default());
        place_parts(pose, Mat4::IDENTITY, None, still, &with, 1.0, |part, m| {
            let down = match part {
                Part::Head => 0.0,
                Part::Forearm => -FOREARM,
                Part::Foot => -ANKLE,
                _ => return,
            };
            out.push(m.transform_point3(Vec3::Y * down));
        });
        out
    }

    #[test]
    fn nobody_jumps_in_the_middle_of_a_movement() {
        // A millisecond, in which the fastest blow goes about a centimetre.
        const MS: f32 = 0.001;
        let plain = TASKS.map(|t| (t, Carrying::default()));
        let hunts = ACTS.map(|(t, act)| (Some(t), hunter(act, None)));
        let mut wrong = Vec::new();
        for (task, with) in plain.into_iter().chain(hunts) {
            let moving = task == Some(TaskKind::Walk);
            for id in 0..2 {
                let at = |ms: u32| {
                    let m = motion(task, moving, ms as f32 * MS);
                    ends(&pose_for(task, m, id, &with))
                };
                let mut last = at(0);
                for ms in 1..60_000 {
                    let now = at(ms);
                    let far = |(a, b): (&Vec3, &Vec3)| a.distance(*b);
                    let jump = last.iter().zip(&now).map(far).fold(0.0, f32::max);
                    if jump > 0.03 {
                        wrong.push(format!(
                            "{task:?} {:?} {id}: {jump:.2} m at {ms} ms",
                            with.act
                        ));
                        break;
                    }
                    last = now;
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn everyone_stays_on_the_ground_from_one_movement_to_any_other() {
        let pose = |task: Option<TaskKind>, t: f32| {
            let m = motion(task, task == Some(TaskKind::Walk), t);
            pose_for(task, m, 1, &Carrying::default())
        };
        let on_foot = |t: &Option<TaskKind>| {
            !matches!(
                t,
                Some(TaskKind::Sleep | TaskKind::Carried | TaskKind::Fish)
            )
        };
        for from in TASKS.into_iter().filter(on_foot) {
            for to in TASKS.into_iter().filter(on_foot) {
                for k in 0..=20 {
                    let p = pose(from, 1.3).mix(&pose(to, 2.7), k as f32 / 20.0);
                    let gap = p.hip_height() + p.low();
                    assert!(
                        gap.abs() < 0.04,
                        "{from:?} to {to:?}: {gap:.3} m off the ground"
                    );
                }
            }
        }
    }

    #[test]
    fn elbows_stay_out_of_the_body() {
        let plain = TASKS.map(|t| (t, Carrying::default()));
        let hunts = ACTS.map(|(t, act)| (Some(t), hunter(act, None)));
        let mut wrong = Vec::new();
        for (task, with) in plain.into_iter().chain(hunts) {
            let deepest = (0..600)
                .flat_map(|i| {
                    let m = motion(task, task == Some(TaskKind::Walk), i as f32 * 0.1);
                    let pose = pose_for(task, m, 1, &with);
                    let still = Motion::default();
                    let (mut torso, mut out) = (Mat4::IDENTITY, Vec::new());
                    place_parts(&pose, Mat4::IDENTITY, None, still, &with, 1.0, |part, m| {
                        if part == Part::Torso {
                            torso = m.inverse();
                        } else if part == Part::Forearm {
                            let p = torso.transform_point3(m.w_axis.truncate());
                            if (-0.05..SPINE - 0.05).contains(&p.y) {
                                out.push(Vec2::new(p.x / 0.20, p.z / 0.14).length());
                            }
                        }
                    });
                    out
                })
                .fold(9.0, f32::min);
            if deepest < 1.0 {
                wrong.push(format!("{task:?} {:?}: {deepest:.2}", with.act));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn both_hands_are_on_the_axe() {
        let task = Some(TaskKind::Cut);
        for i in 0..900 {
            let pose = pose_for(
                task,
                motion(task, false, i as f32 * 0.05),
                1,
                &Carrying::default(),
            );
            let handle = |z: f32| pose.arm(1)[2].transform_point3(Vec3::new(0.0, 0.0, z));
            let left = pose.arm(0)[2].w_axis.truncate();
            let gap = (4..8).map(|cm| left.distance(handle(cm as f32 * -0.01)));
            let gap = gap.fold(f32::INFINITY, f32::min);
            assert!(gap < 0.03, "{gap:.3} m off the handle at {i}");
        }
    }

    #[test]
    fn a_body_going_down_to_sleep_neither_floats_nor_sinks() {
        let to = goal(TaskKind::Sleep, 0.0);
        let mut a = Animator::default();
        a.step(1, &goal(TaskKind::Rest, 0.0), None, &[]);
        let (lying, over) = (lie_down(Quat::IDENTITY), Vec3::Y * 0.10);
        let mut last: Option<Vec<Vec3>> = None;
        for frame in 0..240 {
            a.step(1, &to, Some(tick(LIFE)), &[]);
            let figure = a.get(1).unwrap();
            let up = (Quat::IDENTITY, Vec3::ZERO);
            let m = half_lying(figure, up, (lying, over), Vec3::Y, Vec3::ONE, 0.0);
            let (mut low, mut ends) = (f32::INFINITY, Vec::new());
            let (with, still) = (Carrying::default(), Motion::default());
            place_parts(&figure.pose, m, None, still, &with, 1.0, |part, m| {
                let mesh = part_mesh(part);
                for v in mesh.floats.chunks(10) {
                    low = low.min(m.transform_point3(Vec3::new(v[0], v[1], v[2])).y);
                }
                ends.push(m.w_axis.truncate());
            });
            assert!((-0.05..0.05).contains(&low), "{low:.3} m at frame {frame}");
            if let Some(last) = &last {
                let far = |(a, b): (&Vec3, &Vec3)| a.distance(*b);
                let jump = last.iter().zip(&ends).map(far).fold(0.0, f32::max);
                assert!(jump < 0.06, "{jump:.2} m at frame {frame}");
            }
            last = Some(ends);
        }
        assert_eq!(a.get(1).unwrap().lying, 1.0);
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
                        assert!(y > 0.0, "{task:?} person {id}: {part:?} at {y:.2} m");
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
                let pose = pose_for(None, Motion { strides, ..m }, 1, &with);
                feet(&pose, true)[i] + Vec3::Z * strides * stride
            };
            // The left foot is down for the first half of a stride, the right for the second.
            for (i, from) in [(0, 0.0), (1, 0.5)] {
                let first = foot(from + 0.01, i);
                for n in 1..49 {
                    let now = foot(from + 0.01 + n as f32 * 0.01, i);
                    assert!((now.z - first.z).abs() < 0.01, "slid {}", now.z - first.z);
                    // Only the heel comes up at the end of a long stride.
                    let up = if n < 40 { 0.01 } else { 0.03 };
                    assert!((-0.01..up).contains(&now.y), "foot at {}", now.y);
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
        let (mut seconds, mut last) = (0.0, a.get(1).unwrap().clone());
        while last.pos.x < 7.9 {
            a.step(1, &there, Some(tick(LIFE)), &[]);
            let now = a.get(1).unwrap().clone();
            assert!(now.pos.distance(last.pos) <= STROLL_MPS * DT + 1e-4);
            assert!((now.yaw - last.yaw).abs() <= TURN_RAD_S * DT + 1e-4);
            seconds += DT;
            last = now;
            assert!(seconds < 12.0, "still at {}", last.pos);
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
        let before = a.get(1).unwrap().clone();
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
    fn a_fisher_thrusts_only_at_a_fish() {
        let task = Some(TaskKind::Fish);
        let arm = |t: f32, thrust| {
            let with = Carrying {
                spear: true,
                thrust,
                ..Carrying::default()
            };
            pose_for(task, motion(task, false, t), 1, &with).elbow[1]
        };
        let ready = arm(0.0, None);
        for second in 0..1_000 {
            let t = second as f32;
            assert!(
                (arm(t, None) - ready).abs() < 0.05,
                "a thrust at {second} s"
            );
            assert!(
                arm(t, Some(LANDS_AT)) < ready - 1.0,
                "no thrust at {second}"
            );
            assert!((arm(t, Some(0.0)) - ready).abs() < 0.05);
        }
    }

    #[test]
    fn a_picking_hand_is_at_the_fruit_when_it_comes_off() {
        for id in 0..4 {
            for up in [0.28, 0.40, 0.52] {
                // One hand after the other.
                for (cycle, hand) in [(0.0, 0), (0.5, 1), (1.0, 0)] {
                    let at = palms(&picking(cycle, id, Some(up)))[hand];
                    let off = (at.z - BERRY_M).hypot(at.y - up);
                    assert!(off < 0.05 && at.x.abs() < 0.2, "{id} {up}: {at}");
                }
            }
        }
        for up in [1.45, 1.65, 1.85] {
            let at = palms(&nutting(0.0, Some(up)))[1];
            let off = (at.z - NUT_M).hypot(at.y - up);
            assert!(off < 0.05 && at.x.abs() < 0.25, "{up}: {at}");
        }
    }

    #[test]
    fn hands_stay_down_in_the_water_until_something_is_caught() {
        for n in 0..1_000 {
            let c = n as f32 / 1_000.0;
            assert!(fishing_by_hand(c, None).lean > 1.2, "{c}");
            assert!(fishing_by_hand(c, Some(LANDS_AT)).lean < 1.0, "{c}");
        }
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

    #[test]
    fn nobody_wears_anything_yet() {
        use Part::{Forearm, Head, Shin, Thigh, Torso, UpperArm};
        for part in [Torso, Head, UpperArm, Forearm, Thigh, Shin] {
            // Clothes would be of the kind that takes the colour of the group.
            let kinds = part_mesh(part).floats;
            assert!(kinds.chunks(10).all(|v| v[9] != 3.0), "{part:?}");
        }
        for part in [Torso, UpperArm, Forearm, Thigh, Shin] {
            let skin = part_mesh(part).floats;
            assert!(skin.chunks(10).all(|v| v[6..9] == SKIN_TONE), "{part:?}");
        }
    }

    #[test]
    fn leaves_are_picked_where_hands_reach() {
        // The hands of a person of 1.70 m work between these heights.
        for i in 0..crate::flora::SHOOTS {
            let (out, up) = crate::flora::shoot(i);
            assert!((0.9..1.6).contains(&up), "shoot {i} ends at {up} m");
            assert!(out.length() < 1.1, "shoot {i}");
        }
    }
}
