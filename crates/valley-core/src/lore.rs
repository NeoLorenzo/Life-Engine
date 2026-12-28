//! What people know how to do. Whatever an ape does with its bare body is no skill, as everyone can:
//! gathering nuts and berries, catching fish with their hands, eating them raw, heaping up leaves
//! to lie on. Fire is assumed. Everything that takes a tool, a change to a material or something
//! built, somebody finds out, and others pick it up from them.
//!
//! To add a skill: a variant in [`Skill`], its name and what it needs, a row in [`SKILL_RULES`], a
//! call to [`wonder`] where someone's situation could give them the idea, and what watching a task
//! shows in [`shown_by`]. Whatever does the thing asks `person.knows(skill)` first.

use crate::calendar::{day_of_year, is_daylight, window_days};
use crate::clothes::{making_of, shown_in};
use crate::config::ValleyConfig;
use crate::cooking::{Structure, by_hand_per_hour};
use crate::cord::{hands_full, stick_load};
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::food::{FoodKind, FoodLot};
use crate::forager::at_hearth;
use crate::geometry::distance;
use crate::growth::age_milli;
use crate::hares::away_from_line;
use crate::hides::skin_work_of;
use crate::kin::fire_warms;
use crate::rng::{RngStream, StreamKind};
use crate::shelter_ideas::skill_of;
use crate::skills::skills_of;
use crate::tales::{Happening, live_through};
use crate::tasks::{ActionReason, TaskKind, TaskRecord};
use crate::units::{Cm, Minute, PerMille, PointCm};
use crate::view::PlaceKind;
use crate::weapons::Craft;
use crate::year::in_a_day;

/// Something people can know how to do. Each comes after what it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Skill {
    /// Making a fire, and roasting over it on a stick held in the hand.
    Fire,
    FishSpear,
    Spit,
    /// Striking sharp flakes off a stone.
    Flakes,
    /// Peeling bark and cutting nettles for their fibre.
    Bark,
    /// Rolling strips and fibre into cord.
    Cord,
    Tray,
    Strap,
    Rack,
    Floor,
    /// Walling a floor in with stacked sticks to pile more on it.
    Crib,
    FlakedAxe,
    TranchetAxe,
    GroundAxe,
    /// The kinds of shelter, each built on the one before.
    LeanTo,
    BarkHut,
    PostHouse,
    Traps,
    SoftSkins,
    /// A pole with a hardened point, to throw at animals.
    Spear,
    /// Lying in wait for deer, creeping up on them and following those they hit.
    Hunting,
    Bow,
    Arrows,
    Shooting,
    /// A stick with a hardened point, to dig with.
    DiggingStick,
    /// Pounding acorns and rinsing them until they are no longer bitter.
    Leaching,
    /// Telling the mushrooms that make people ill from the rest.
    Mushrooms,
    /// Weaving a trap for fish of hazel rods.
    Baskets,
    /// Knotting cord into a net.
    Nets,
    /// Tying nooses along the shore for ducks.
    Nooses,
    /// Tying a hide round the shoulders.
    Cape,
    /// A splinter of bone ground to a point, to bore holes with.
    Awl,
    /// Splitting the sinew of a deer and rolling it into thread.
    Sinew,
    Leggings,
    Shoes,
    /// A finer point with an eye.
    Needle,
    Tunic,
    /// A sheet of birch bark folded and tied so that it holds water.
    Bucket,
}

/// The skill of making an axe by each technique, in the order of `config.axe_techniques`.
pub const AXES: [Skill; 3] = [Skill::FlakedAxe, Skill::TranchetAxe, Skill::GroundAxe];

impl Skill {
    pub const COUNT: usize = 38;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Fire,
        Self::FishSpear,
        Self::Spit,
        Self::Flakes,
        Self::Bark,
        Self::Cord,
        Self::Tray,
        Self::Strap,
        Self::Rack,
        Self::Floor,
        Self::Crib,
        Self::FlakedAxe,
        Self::TranchetAxe,
        Self::GroundAxe,
        Self::LeanTo,
        Self::BarkHut,
        Self::PostHouse,
        Self::Traps,
        Self::SoftSkins,
        Self::Spear,
        Self::Hunting,
        Self::Bow,
        Self::Arrows,
        Self::Shooting,
        Self::DiggingStick,
        Self::Leaching,
        Self::Mushrooms,
        Self::Baskets,
        Self::Nets,
        Self::Nooses,
        Self::Cape,
        Self::Awl,
        Self::Sinew,
        Self::Leggings,
        Self::Shoes,
        Self::Needle,
        Self::Tunic,
        Self::Bucket,
    ];

    /// What someone has to know before this can occur to them, or be shown to them.
    pub const fn needs(self) -> &'static [Self] {
        match self {
            Self::Fire | Self::Flakes | Self::Leaching | Self::Mushrooms => &[],
            // The point is hardened in the fire.
            Self::FishSpear | Self::Spit | Self::DiggingStick => &[Self::Fire],
            Self::Bark
            | Self::Traps
            | Self::SoftSkins
            | Self::Baskets
            | Self::Cape
            | Self::Awl
            | Self::Sinew => &[Self::Flakes],
            Self::Needle => &[Self::Flakes, Self::Awl],
            // What goes round a limb is sewn, and has to be soft.
            Self::Leggings | Self::Shoes => &[Self::Flakes, Self::SoftSkins, Self::Cape, Self::Awl],
            Self::Tunic => &[
                Self::Flakes,
                Self::SoftSkins,
                Self::Cape,
                Self::Awl,
                Self::Needle,
            ],
            Self::Cord | Self::Rack | Self::Floor => &[Self::Flakes, Self::Bark],
            Self::Crib => &[Self::Flakes, Self::Bark, Self::Floor],
            Self::Tray | Self::Strap | Self::Nets | Self::Nooses | Self::Bucket => {
                &[Self::Flakes, Self::Bark, Self::Cord]
            }
            Self::FlakedAxe | Self::TranchetAxe | Self::GroundAxe => {
                &[Self::Flakes, Self::Bark, Self::Cord]
            }
            // Strips of bark tie the poles together.
            Self::LeanTo => &[Self::Flakes, Self::Bark],
            Self::BarkHut => &[Self::Flakes, Self::Bark, Self::LeanTo],
            // It takes logs too, but not everybody makes their own axe.
            Self::PostHouse => &[Self::Flakes, Self::Bark, Self::LeanTo, Self::BarkHut],
            // It is cut with a flake, and its point hardened in the fire.
            Self::Spear => &[Self::Fire, Self::Flakes],
            Self::Hunting => &[Self::Fire, Self::Flakes, Self::Spear],
            // The string is cord.
            Self::Bow => &[
                Self::Fire,
                Self::Flakes,
                Self::Bark,
                Self::Cord,
                Self::Spear,
                Self::Hunting,
            ],
            Self::Arrows => &[
                Self::Fire,
                Self::Flakes,
                Self::Bark,
                Self::Cord,
                Self::Spear,
                Self::Hunting,
                Self::Bow,
            ],
            Self::Shooting => &[
                Self::Fire,
                Self::Flakes,
                Self::Bark,
                Self::Cord,
                Self::Spear,
                Self::Hunting,
                Self::Bow,
                Self::Arrows,
            ],
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Fire => "making fire",
            Self::FishSpear => "fishing with a spear",
            Self::Spit => "cooking on a spit",
            Self::Flakes => "striking flakes",
            Self::Bark => "peeling bark",
            Self::Cord => "twisting cord",
            Self::Tray => "making a bark tray",
            Self::Bucket => "making a bark bucket",
            Self::Strap => "making a carrying strap",
            Self::Rack => "drying food on a rack",
            Self::Floor => "storing food off the ground",
            Self::Crib => "walling in a store",
            Self::FlakedAxe => "making a flaked axe",
            Self::TranchetAxe => "making a tranchet axe",
            Self::GroundAxe => "grinding a stone axe",
            Self::LeanTo => "building a lean-to",
            Self::BarkHut => "building a bark hut",
            Self::PostHouse => "building a house on posts",
            Self::Traps => "trapping hares",
            Self::SoftSkins => "softening skins",
            Self::Spear => "making a throwing spear",
            Self::Hunting => "hunting deer",
            Self::Bow => "making a bow",
            Self::Arrows => "making arrows",
            Self::Shooting => "shooting with a bow",
            Self::DiggingStick => "digging with a stick",
            Self::Leaching => "making acorns sweet",
            Self::Mushrooms => "telling mushrooms apart",
            Self::Baskets => "weaving fish traps",
            Self::Nets => "knotting nets",
            Self::Nooses => "snaring ducks",
            Self::Cape => "wearing a hide as a cape",
            Self::Awl => "making a bone awl",
            Self::Sinew => "making thread of sinew",
            Self::Leggings => "sewing leggings",
            Self::Shoes => "sewing shoes",
            Self::Needle => "making a bone needle",
            Self::Tunic => "sewing a tunic",
        }
    }

    /// The skill behind something built at home.
    pub const fn of(what: Structure) -> Self {
        match what {
            Structure::Spit => Self::Spit,
            Structure::Rack => Self::Rack,
            Structure::Floor => Self::Floor,
            Structure::Crib => Self::Crib,
            Structure::Hut => Self::LeanTo,
            Structure::Tray => Self::Tray,
            Structure::Bucket => Self::Bucket,
            Structure::Strap => Self::Strap,
            Structure::Spear => Self::FishSpear,
            Structure::DiggingStick => Self::DiggingStick,
        }
    }

    /// Whether the idea alone is not enough: it takes attempts that can fail until one works out.
    pub const fn takes_attempts(self) -> bool {
        matches!(self, Self::FlakedAxe | Self::TranchetAxe | Self::GroundAxe)
    }
}

/// What everybody has from the start, founder or born here, without finding it out.
pub const ASSUMED: SkillSet = SkillSet::of(&[Skill::Fire]);

/// What founders bring with them from those they grew up with: how to stay alive. Children born here
/// learn it from the people around them.
pub const BROUGHT: SkillSet = SkillSet::of(&[
    Skill::Fire,
    Skill::Spit,
    Skill::Flakes,
    Skill::Bark,
    Skill::Cord,
    Skill::DiggingStick,
    Skill::FishSpear,
    Skill::Spear,
    Skill::Hunting,
    Skill::LeanTo,
    Skill::SoftSkins,
    Skill::Cape,
    Skill::Bucket,
]);

/// A set of skills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkillSet(u64);

const _: () = assert!(Skill::COUNT <= u64::BITS as usize);

impl SkillSet {
    pub const fn of(skills: &[Skill]) -> Self {
        let mut bits = 0;
        let mut i = 0;
        while i < skills.len() {
            bits |= 1 << skills[i] as u32;
            i += 1;
        }
        Self(bits)
    }

    pub const fn has(self, skill: Skill) -> bool {
        self.0 >> skill as u32 & 1 == 1
    }

    pub const fn with(self, skill: Skill) -> Self {
        Self(self.0 | 1 << skill as u32)
    }

    pub fn iter(self) -> impl Iterator<Item = Skill> {
        Skill::ALL.into_iter().filter(move |&s| self.has(s))
    }

    /// Whether everything `skill` needs is among these.
    pub fn allows(self, skill: Skill) -> bool {
        skill.needs().iter().all(|&n| self.has(n))
    }
}

/// How readily a skill is found out and passed on, for someone of average openness in a year of 365
/// days. An hour counts for more in a shorter one: see [`crate::year`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillRule {
    /// Chance of the idea in one hour, one night or one occasion of what suggests it.
    pub idea_per_million: i32,
    /// Chance of picking it up in an hour of watching someone do it.
    pub seen_per_mille: PerMille,
    /// Chance of learning it in an hour of being shown it by the fire.
    pub shown_per_mille: PerMille,
}

const fn rule(idea_per_million: i32, seen: i32, shown: i32) -> SkillRule {
    SkillRule {
        idea_per_million,
        seen_per_mille: PerMille(seen),
        shown_per_mille: PerMille(shown),
    }
}

/// One rule for each skill, in the order of [`Skill::ALL`]. See `docs/CALIBRATION.md`, step 19.10.
/// What founders bring keeps the rates of that step. The others are new to everybody: in a year of all
/// that suggests it, a plain one occurs to one person in 40 and a harder one to one in 100. That chance
/// is spread over how often its occasion comes in a year: see `docs/DELTA_SPEC_INVENTIONS.md`.
pub const SKILL_RULES: [SkillRule; Skill::COUNT] = [
    rule(0, 0, 0),           // Fire: everybody has it from the start
    rule(20_000, 300, 200),  // FishSpear: for each hour of fishing by hand
    rule(50_000, 600, 400),  // Spit: for each hour of roasting by hand
    rule(2_000, 200, 100),   // Flakes: for each outcrop passed, and each day's nuts cracked
    rule(5_000, 300, 200),   // Bark: for each load of sticks
    rule(2_000, 200, 100),   // Cord: for each load of sticks, and each time they peel bark
    rule(75, 200, 100),      // Tray: for each time their hands were full of food
    rule(140, 300, 200),     // Strap: for each time their arms were full of wood
    rule(4_000, 300, 200),   // Rack: for each time fish of theirs went bad, and ten hours at a spit
    rule(350, 600, 300), // Floor: for each night the damp took stored food, or the heap was full
    rule(830, 600, 300), // Crib: for each night the floor was full
    rule(35, 100, 50),   // FlakedAxe: for each load of sticks
    rule(0, 100, 50),    // TranchetAxe: comes from work on axes
    rule(0, 100, 50),    // GroundAxe: comes from work on axes
    rule(200_000, 600, 400), // LeanTo: for each night in the open
    rule(14, 200, 100), // BarkHut: for each time they peel bark, and each bad night under a lean-to
    rule(100, 100, 50), // PostHouse: for each stretch of work on an axe or with one
    rule(0, 300, 100),  // Traps: comes from the runs of hares
    rule(20_000, 200, 100), // SoftSkins: for each time they brought home a raw skin
    rule(10_000, 300, 200), // Spear: for each hour of work on wood
    rule(60, 300, 200), // Hunting: for each time they came on deer
    rule(35, 100, 50),  // Bow: for each hour of work on wood or cord
    rule(200, 200, 100), // Arrows: the same, once they know of the bow
    rule(0, 300, 0),    // Shooting: comes from trying a bow, and nobody learns it from talk
    rule(20_000, 300, 200), // DiggingStick: for each hour of digging with the hands
    rule(50, 300, 200), // Leaching: for each time they come past acorns on the ground
    rule(50_000, 300, 200), // Mushrooms: for each meal of them, and five times that if it made them ill
    rule(70, 200, 100),     // Baskets: for each hour of fishing
    rule(200, 100, 50),     // Nets: for each hour of twisting cord, by those who fish
    rule(45, 300, 200),     // Nooses: for each time they come past ducks
    rule(200_000, 600, 400), // Cape: for each cold night with a hide at hand
    rule(1_500, 300, 200),  // Awl: for each hour of work on skins with bone at hand
    rule(5_700, 300, 200),  // Sinew: for each deer cut up
    rule(40, 200, 100),     // Leggings: for each cold hour out of doors
    rule(60, 200, 100),     // Shoes: for each hour of walking in the cold
    rule(1_800, 200, 100),  // Needle: for each hour of sewing
    rule(45, 200, 100),     // Tunic: for each cold hour of work out of doors
    rule(10_000, 200, 100), // Bucket: for each time they went out for nothing but water
];

/// How someone came by a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum How {
    /// They arrived with it.
    Start,
    Invented,
    /// From watching somebody do it, or from the thing itself.
    Seen,
    /// Somebody showed them by the fire.
    Shown,
    /// From a parent, while a child.
    Parent,
}

/// What someone has of one skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Learned {
    pub minute: Minute,
    pub how: How,
    /// Whoever they have it from.
    pub from: Option<usize>,
    /// Whether they can do it. Until then it is only an idea.
    pub done: bool,
}

/// One person's record of skills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lore([Option<Learned>; Skill::COUNT]);

impl Default for Lore {
    fn default() -> Self {
        Self([None; Skill::COUNT])
    }
}

impl Lore {
    /// What someone knows who arrives, or is born, knowing `skills` at `minute`.
    pub fn arriving_with(skills: SkillSet, minute: Minute) -> Self {
        let mut lore = Self::default();
        for skill in skills.iter() {
            lore.gain(skill, How::Start, None, minute, true);
        }
        lore
    }

    pub fn knows(&self, skill: Skill) -> bool {
        self.0[skill as usize].is_some_and(|l| l.done)
    }

    /// Whether the thing has occurred to them, whether or not they can do it.
    pub fn has_idea(&self, skill: Skill) -> bool {
        self.0[skill as usize].is_some()
    }

    /// How they came by a skill they have.
    pub fn learned(&self, skill: Skill) -> Option<Learned> {
        self.0[skill as usize].filter(|l| l.done)
    }

    pub fn known_set(&self) -> SkillSet {
        Skill::ALL
            .into_iter()
            .filter(|&s| self.knows(s))
            .fold(SkillSet::default(), SkillSet::with)
    }

    /// The axe techniques they have mastered, one bit for each.
    pub fn known_axes(&self) -> u32 {
        self.axe_bits(Self::knows)
    }

    /// The axe techniques among these skills, one bit for each.
    fn axe_bits(&self, has: impl Fn(&Self, Skill) -> bool) -> u32 {
        AXES.iter()
            .enumerate()
            .filter(|&(_, &s)| has(self, s))
            .fold(0, |bits, (t, _)| bits | 1 << t)
    }

    fn gain(&mut self, skill: Skill, how: How, from: Option<usize>, minute: Minute, done: bool) {
        self.0[skill as usize] = Some(Learned {
            minute,
            how,
            from,
            done,
        });
    }

    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        for learned in &self.0 {
            let Some(l) = learned else {
                write(-1);
                continue;
            };
            write(l.minute.0);
            write(l.how as i64 * 2 + i64::from(l.done));
            write(l.from.map_or(-1, |id| id as i64));
        }
    }
}

/// Someone can do something they could not do before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub skill: Skill,
    pub how: How,
    pub from: Option<usize>,
    /// Whether nobody in the valley could do it before.
    pub first: bool,
}

impl Forager {
    /// Whether they can do it. Nothing else in the engine decides this.
    pub fn knows(&self, skill: Skill) -> bool {
        self.lore.knows(skill)
    }

    /// The axe techniques they have the idea of, one bit for each.
    pub fn ideas(&self) -> u32 {
        self.lore.axe_bits(Lore::has_idea)
    }

    /// The axe techniques they have mastered, one bit for each.
    pub fn known(&self) -> u32 {
        self.lore.known_axes()
    }

    /// Whether they fish with a spear, and not with their hands.
    pub fn spears_fish(&self) -> bool {
        self.spear.is_some() && self.knows(Skill::FishSpear)
    }

    /// Works out again what an hour of their work brings, after they learned something or their
    /// spear came or went.
    pub fn refresh_rates(&mut self, config: &ValleyConfig) {
        self.skills = skills_of(
            config,
            &self.experience,
            self.ideas(),
            self.spears_fish(),
            self.nature.work_per_mille,
        );
    }
}

/// The first person who could do `skill`, as they came by it.
pub fn first_found(people: &[Forager], skill: Skill) -> Option<(usize, Learned)> {
    people
        .iter()
        .filter_map(|p| p.lore.learned(skill).map(|l| (p.id, l)))
        .min_by_key(|(id, l)| (l.minute, l.from.is_some(), *id))
}

/// The one way anybody comes to a skill. It becomes an idea to try out if it takes attempts, and
/// means nothing to someone who lacks what it needs.
pub fn learn(
    state: &mut ValleyState,
    id: usize,
    skill: Skill,
    how: How,
    from: Option<usize>,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let lore = &state.foragers[id].lore;
    if lore.has_idea(skill) || !lore.known_set().allows(skill) {
        return;
    }
    let done = !skill.takes_attempts();
    let person = &mut state.foragers[id];
    person.lore.gain(skill, how, from, minute, done);
    person.refresh_rates(&state.config);
    if done {
        announce(state, id, skill, minute, events);
    }
}

/// An attempt at something `id` had the idea of has worked out: now they can do it.
pub(crate) fn master(
    state: &mut ValleyState,
    id: usize,
    skill: Skill,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let person = &mut state.foragers[id];
    if person.knows(skill) {
        return;
    }
    let idea = person.lore.0[skill as usize];
    let (how, from) = idea.map_or((How::Invented, None), |l| (l.how, l.from));
    person.lore.gain(skill, how, from, minute, true);
    announce(state, id, skill, minute, events);
}

fn announce(
    state: &mut ValleyState,
    id: usize,
    skill: Skill,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let Some(l) = state.foragers[id].lore.learned(skill) else {
        return;
    };
    events.push(ValleyEvent::Skill(SkillEvent {
        minute,
        forager_id: id,
        skill,
        how: l.how,
        from: l.from,
        first: !state.foragers.iter().any(|p| p.id != id && p.knows(skill)),
    }));
    live_through(state, id, id, Happening::Learned { skill }, minute);
}

/// The whole of one occasion, hour or night, for [`wonder`].
pub(crate) const ONE: i64 = 1_000;

/// `id` was in a situation that could suggest `skill`, for `amount` thousandths of an hour, a night
/// or an occasion. Whether it occurs to them hangs on how plain it is and on how open they are.
pub(crate) fn wonder(
    state: &mut ValleyState,
    id: usize,
    skill: Skill,
    amount: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    if occurs_to(state, id, skill, amount, minute) {
        learn(state, id, skill, How::Invented, None, minute, events);
    }
}

/// Whether what [`wonder`] weighs occurs to `id`, by the draw of `minute`.
pub(crate) fn occurs_to(
    state: &ValleyState,
    id: usize,
    skill: Skill,
    amount: i64,
    minute: Minute,
) -> bool {
    let person = &state.foragers[id];
    let ease = state.config.skill_rules[skill as usize].idea_per_million;
    if amount <= 0
        || ease <= 0
        || person.nature.work_per_mille.0 < 1_000
        || person.lore.has_idea(skill)
        || !person.lore.known_set().allows(skill)
    {
        return false;
    }
    let chance = i64::from(ease) * i64::from(person.nature.openness_invent.0.max(0)) * amount;
    let chance = in_a_day(&state.config, chance);
    let mut rng = RngStream::for_substream(
        state.config.seed,
        StreamKind::Idea {
            minute,
            forager_id: id as u32,
            skill: skill as u32,
        },
    );
    rng.chance_in(chance as u64, 1_000_000_000_000)
}

/// How near someone walks by a bush or a stone and still sees what is on or under it.
const PASSING: Cm = Cm(300);
/// The food of about a day, to count the nuts someone cracked in days.
const A_DAY_KCAL: i64 = 2_000;

/// Whether the way passes a place of `kind` that has something to offer.
fn passes(state: &ValleyState, way: &[(PointCm, i64)], kind: PlaceKind) -> bool {
    let places = &state.layout.places;
    let offers = |id: usize| match kind {
        PlaceKind::StoneOutcrop => true,
        _ => state.stocks.food_stock[id] > 0,
    };
    way.windows(2).any(|w| {
        let (a, b) = (w[0].0, w[1].0);
        let steps = distance(a, b).0 / (2 * PASSING.0) + 1;
        let mut last = usize::MAX;
        (0..=steps).any(|i| {
            let along = |from: Cm, to: Cm| {
                let whole = i64::from(to.0 - from.0) * i64::from(i) / i64::from(steps);
                from.0 + whole as i32
            };
            let patch = places.patch_at(along(a.x, b.x), along(a.y, b.y));
            if std::mem::replace(&mut last, patch) == patch {
                return false;
            }
            places.places_of(patch, kind).any(|id| {
                offers(id)
                    && places.plants(id).any(|plant| {
                        away_from_line(places.plant_point(plant), a, b).0 <= i64::from(PASSING.0)
                    })
            })
        })
    })
}

/// What someone comes past on their way that may give them an idea.
pub(crate) fn on_the_way(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    way: &[(PointCm, i64)],
    events: &mut Vec<ValleyEvent>,
) {
    let person = &state.foragers[id];
    if person.nature.work_per_mille.0 < 1_000 {
        return;
    }
    if !state.foragers[id].knows(Skill::Flakes) && passes(state, way, PlaceKind::StoneOutcrop) {
        wonder(state, id, Skill::Flakes, ONE, minute, events);
    }
    // Those that lay in a puddle are not as bitter as the rest.
    let season = window_days(state.config.days_per_year, state.config.wild.acorn_season);
    if day_of_year(&state.config, minute) >= season.0
        && !state.foragers[id].knows(Skill::Leaching)
        && passes(state, way, PlaceKind::Oak)
    {
        wonder(state, id, Skill::Leaching, ONE, minute, events);
    }
}

/// Work that somebody does with wood and that may bring them to a pointed pole.
const fn is_woodwork(kind: TaskKind) -> bool {
    matches!(
        kind,
        TaskKind::Trap | TaskKind::Build | TaskKind::Cut | TaskKind::Make | TaskKind::Strip
    )
}

/// Whether `task` is digging in the ground, where a stick is of use.
fn digs(state: &ValleyState, task: &TaskRecord) -> bool {
    let kind = task.place_id.and_then(|p| state.layout.places.kind.get(p));
    task.kind == TaskKind::Pick && kind == Some(&PlaceKind::Burdock)
}

/// What the task `id` has just done, and how it went, may suggest to them.
pub(crate) fn after_task(
    state: &mut ValleyState,
    id: usize,
    task: &TaskRecord,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let elapsed = minute.0 - task.start_minute.0;
    if elapsed <= 0 {
        return;
    }
    let hours = elapsed * ONE / 60;
    crate::clothes::wonder_about_clothes(state, id, task, minute, events);
    let on_wood = is_woodwork(task.kind);
    if on_wood || matches!(task.kind, TaskKind::Twist | TaskKind::Shape) {
        for skill in [Skill::Arrows, Skill::Bow] {
            wonder(state, id, skill, hours, minute, events);
        }
    }
    if on_wood {
        wonder(state, id, Skill::Spear, hours, minute, events);
    }
    if task.kind == TaskKind::Fish {
        wonder(state, id, Skill::Baskets, hours, minute, events);
    }
    // Whoever knows how fish push through reeds may see what cord crossed over cord would do.
    if task.kind == TaskKind::Twist && !state.foragers[id].fish_memory.is_empty() {
        wonder(state, id, Skill::Nets, hours, minute, events);
    }
    if task.kind == TaskKind::Walk && crate::vessels::count_walk(state, id, elapsed) {
        wonder(state, id, Skill::Bucket, ONE, minute, events);
    }
    let person = &state.foragers[id];
    match task.kind {
        TaskKind::Fish if !person.spears_fish() => {
            wonder(state, id, Skill::FishSpear, hours, minute, events);
        }
        TaskKind::Pick if digs(state, task) && person.digging_stick.is_none() => {
            wonder(state, id, Skill::DiggingStick, hours, minute, events);
        }
        TaskKind::Cook if task.production_per_hour <= by_hand_per_hour(&state.config) => {
            wonder(state, id, Skill::Spit, hours, minute, events);
        }
        // What is left on a spit over the smoke dries.
        TaskKind::Cook => wonder(state, id, Skill::Rack, hours / 10, minute, events),
        TaskKind::Gather
            if task
                .place_id
                .is_some_and(|p| state.layout.places.kind[p] == PlaceKind::WoodStand) =>
        {
            let load = i64::from(stick_load(&state.config, person).0).max(1);
            let loads = i64::from(task.production_per_hour) * hours / load;
            for skill in [Skill::Bark, Skill::Cord, Skill::FlakedAxe] {
                wonder(state, id, skill, loads, minute, events);
            }
        }
        TaskKind::Strip => wonder(state, id, Skill::Cord, ONE, minute, events),
        TaskKind::Walk if at_hearth(person) => {
            let food = !person.carried.is_empty() && hands_full(&state.config, person);
            let wood = person.trip_wood >= stick_load(&state.config, person);
            let skins = !person.skins.fresh.is_empty();
            if food {
                wonder(state, id, Skill::Tray, ONE, minute, events);
            }
            if wood {
                wonder(state, id, Skill::Strap, ONE, minute, events);
            }
            if skins {
                wonder(state, id, Skill::SoftSkins, ONE, minute, events);
            }
        }
        _ => {}
    }
}

/// What someone ate, and what went bad on them, may give them an idea.
pub(crate) fn after_eating(
    state: &mut ValleyState,
    id: usize,
    eaten: &[FoodLot],
    rotted_fish: bool,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let nuts: i64 = eaten
        .iter()
        .filter(|lot| lot.food == FoodKind::Nuts)
        .map(|lot| i64::from(lot.kcal.0))
        .sum();
    // Shells are cracked between two stones, and now and then a stone breaks with a sharp edge.
    wonder(
        state,
        id,
        Skill::Flakes,
        nuts * ONE / A_DAY_KCAL,
        minute,
        events,
    );
    if rotted_fish {
        wonder(state, id, Skill::Rack, ONE, minute, events);
    }
}

/// What there is to learn from watching `person` at `task`.
pub fn shown_by(state: &ValleyState, person: &Forager, task: &TaskRecord) -> Option<Skill> {
    let skill = match task.kind {
        TaskKind::Fish if person.spears_fish() => Skill::FishSpear,
        TaskKind::Cook if task.production_per_hour > by_hand_per_hour(&state.config) => Skill::Spit,
        TaskKind::Pick if digs(state, task) && person.digging_stick.is_some() => {
            Skill::DiggingStick
        }
        TaskKind::Pick if task.reason == ActionReason::PickingMushrooms => Skill::Mushrooms,
        TaskKind::Knap => Skill::Flakes,
        TaskKind::Strip => Skill::Bark,
        TaskKind::Twist => Skill::Cord,
        TaskKind::Leach => Skill::Leaching,
        TaskKind::Hang => Skill::Rack,
        TaskKind::Make => AXES[task.technique?],
        TaskKind::Trap => Skill::Traps,
        TaskKind::Tend => match task.reason {
            ActionReason::Making(what)
            | ActionReason::Setting(what)
            | ActionReason::Emptying(what) => what.skill(),
            _ => return None,
        },
        TaskKind::Skins => making_of(task.reason)
            .map(shown_in)
            .or_else(|| skin_work_of(task.reason).map(|_| Skill::SoftSkins))?,
        TaskKind::Shape => match Craft::of(task.reason)? {
            Craft::Pole | Craft::Spear => Skill::Spear,
            Craft::Stave | Craft::Bow => Skill::Bow,
            Craft::Shafts | Craft::Arrow => Skill::Arrows,
        },
        TaskKind::Throw if task.reason == ActionReason::PractisingShooting => Skill::Shooting,
        TaskKind::Butcher if task.reason == ActionReason::CuttingUpADeer => Skill::Hunting,
        TaskKind::Build if task.hut.is_some() => skill_of(state.huts[task.hut?].becomes),
        TaskKind::Build => match task.reason {
            ActionReason::Building(what) => Skill::of(what),
            _ => return None,
        },
        _ => return None,
    };
    person.knows(skill).then_some(skill)
}

/// How near someone has to be to follow what another's hands are doing.
pub(crate) const WATCHING: Cm = Cm(2_000);

/// Whether somebody at `task` stays in one place with their eyes open.
fn in_place(task: &TaskRecord) -> bool {
    !matches!(
        task.kind,
        TaskKind::Walk | TaskKind::Carried | TaskKind::Sleep
    )
}

/// The time `id` has just spent near others: each may pick up what the other was at, and by the
/// fire they show each other what they can do. Every stretch two people share ends when one of
/// them turns to something else, so it is counted once.
pub(crate) fn beside_others(
    state: &mut ValleyState,
    id: usize,
    task: &TaskRecord,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    if !in_place(task) {
        return;
    }
    let here = state.foragers[id].position;
    let near: Vec<(usize, TaskRecord)> = state
        .foragers
        .iter()
        .filter(|o| o.alive && o.id != id && distance(o.position, here) <= WATCHING)
        .filter_map(|o| {
            let theirs = o.task.as_ref().filter(|t| in_place(t))?;
            Some((o.id, theirs.clone()))
        })
        .collect();
    for (other, theirs) in near {
        let shared = minute.0 - task.start_minute.0.max(theirs.start_minute.0);
        if shared <= 0 {
            continue;
        }
        lesson(state, other, &theirs, id, shared, minute, events);
        lesson(state, id, task, other, shared, minute, events);
    }
}

/// Whether two people near each other since `began` had the ease to show each other things: at home
/// by day, and after dark at the same fire. Whoever rests at home turns to something else at dusk.
fn idle_together(state: &ValleyState, a: &Forager, b: &Forager, began: Minute) -> bool {
    if is_daylight(&state.config, began) {
        return at_hearth(a) && at_hearth(b);
    }
    a.position == b.position && fire_warms(&state.foragers, &state.groups, a)
}

/// `pupil` spent `minutes` beside `teacher`, who was at `task`.
fn lesson(
    state: &mut ValleyState,
    teacher: usize,
    task: &TaskRecord,
    pupil: usize,
    minutes: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let config = &state.config;
    let (from, to) = (&state.foragers[teacher], &state.foragers[pupil]);
    let age = age_milli(config, to.birth_minute, minute);
    if age < config.learns_from_age_milli {
        return;
    }
    let began = Minute(minute.0 - minutes);
    let theirs = to.lore.known_set();
    let open = |skill: Skill| !to.lore.has_idea(skill) && theirs.allows(skill);
    let mut rng = RngStream::for_substream(
        config.seed,
        StreamKind::Lesson {
            minute,
            pupil_id: pupil as u32,
            teacher_id: teacher as u32,
        },
    );
    let (skill, per_mille, how) = match shown_by(state, from, task) {
        Some(skill) if open(skill) => {
            let rule = &config.skill_rules[skill as usize];
            (skill, rule.seen_per_mille, How::Seen)
        }
        Some(_) => return,
        // Someone with nothing in their hands shows one thing that the other does not know.
        None if task.kind == TaskKind::Rest && idle_together(state, from, to, began) => {
            let mut new: Vec<Skill> = from.lore.known_set().iter().filter(|&s| open(s)).collect();
            if new.is_empty() {
                return;
            }
            // They ask for what they have heard the other can do.
            if new.iter().any(|&s| to.tales.told_of_skill(teacher, s)) {
                new.retain(|&s| to.tales.told_of_skill(teacher, s));
            }
            let skill = new[rng.int(new.len() as u32) as usize];
            let rule = &config.skill_rules[skill as usize];
            (skill, rule.shown_per_mille, How::Shown)
        }
        None => return,
    };
    let chance = in_a_day(config, i64::from(per_mille.0) * minutes);
    if !rng.chance_in(chance as u64, 60_000) {
        return;
    }
    let child = to.nature.work_per_mille.0 < 1_000;
    let parent = to.mother_id == Some(teacher) || to.father_id == Some(teacher);
    let how = if child && parent { How::Parent } else { how };
    learn(state, pupil, skill, how, Some(teacher), minute, events);
}

/// What does not add up in what people know.
pub(crate) fn lore_violations(state: &ValleyState) -> Vec<String> {
    let mut errors = Vec::new();
    for p in &state.foragers {
        for (skill, l) in Skill::ALL
            .into_iter()
            .filter_map(|s| p.lore.0[s as usize].map(|l| (s, l)))
        {
            let name = skill.name();
            if l.minute > state.minute {
                errors.push(format!("person {}: {name} from a day to come", p.id));
            }
            let alone = matches!(l.how, How::Start | How::Invented);
            if alone != l.from.is_none() {
                errors.push(format!("person {}: {name} from nobody, or alone", p.id));
            }
            let taught = l
                .from
                .is_none_or(|from| state.foragers[from].knows(skill) && from != p.id);
            // Seeing an axe gives the idea of one, whoever holds it.
            let taught = taught || skill.takes_attempts();
            if !taught {
                errors.push(format!("person {}: {name} from one who cannot", p.id));
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ValleyRunner;
    use crate::units::MINUTES_PER_DAY;

    #[test]
    fn a_set_holds_what_was_put_in() {
        let set = SkillSet::of(&[Skill::Fire, Skill::SoftSkins]).with(Skill::Bark);
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            [Skill::Fire, Skill::Bark, Skill::SoftSkins]
        );
        assert!(!set.allows(Skill::Bark) && set.allows(Skill::Spit));
    }

    #[test]
    fn the_idea_of_an_axe_is_not_yet_the_axe() {
        let mut lore = Lore::default();
        lore.gain(Skill::FlakedAxe, How::Invented, None, Minute(5), false);
        assert!(lore.has_idea(Skill::FlakedAxe) && !lore.knows(Skill::FlakedAxe));
        assert_eq!(lore.learned(Skill::FlakedAxe), None);
    }

    /// A valley where every idea and every lesson catches on at once.
    fn quick() -> ValleyState {
        let mut config = ValleyConfig {
            founder_skills: ASSUMED,
            ..ValleyConfig::default()
        };
        for rule in &mut config.skill_rules {
            rule.idea_per_million = 1_000_000;
            rule.seen_per_mille = PerMille(1_000);
            rule.shown_per_mille = PerMille(1_000);
        }
        let mut run = ValleyRunner::create(config).unwrap();
        run.advance_to(Minute(1));
        let mut state = run.state;
        for p in &mut state.foragers {
            p.lore = Lore::default();
            for skill in state.config.founder_skills.iter() {
                p.lore.gain(skill, How::Start, None, Minute(0), true);
            }
            p.nature.openness_invent = PerMille(1_000);
        }
        state
    }

    fn at(state: &ValleyState, kind: TaskKind, reason: ActionReason) -> TaskRecord {
        TaskRecord {
            kind,
            reason,
            start_minute: Minute(0),
            production_per_hour: 0,
            ..state.foragers[0].task.clone().unwrap()
        }
    }

    #[test]
    fn a_situation_suggests_only_what_belongs_to_it() {
        let mut state = quick();
        let mut events = Vec::new();
        let fishing = at(&state, TaskKind::Fish, ActionReason::Satiated);
        after_task(&mut state, 0, &fishing, Minute(480), &mut events);
        assert_eq!(
            state.foragers[0].lore.known_set(),
            ASSUMED.with(Skill::FishSpear)
        );
        // Nobody peels bark without an edge to cut it.
        wonder(&mut state, 1, Skill::Bark, ONE, Minute(60), &mut events);
        assert_eq!(state.foragers[1].lore.known_set(), ASSUMED);
        for skill in [Skill::Flakes, Skill::Bark] {
            wonder(&mut state, 1, skill, ONE, Minute(60), &mut events);
            assert!(state.foragers[1].knows(skill));
        }
        assert_eq!(events.len(), 3);
        assert!(events.iter().all(|e| matches!(
            e,
            ValleyEvent::Skill(s) if s.first && s.how == How::Invented && s.from.is_none()
        )));
    }

    #[test]
    fn as_much_is_thought_of_and_learned_by_the_same_age_in_a_year_of_any_length() {
        let mut state = quick();
        state.config.skill_rules[Skill::Flakes as usize].idea_per_million = 100_000;
        state.config.skill_rules[Skill::Flakes as usize].seen_per_mille = PerMille(100);
        learn(
            &mut state,
            0,
            Skill::Flakes,
            How::Invented,
            None,
            Minute(0),
            &mut Vec::new(),
        );
        let knapping = at(&state, TaskKind::Knap, ActionReason::Satiated);
        // One occasion and one hour beside someone a day, for 40 years.
        for days_per_year in [90, 180, 365] {
            state.config.days_per_year = days_per_year;
            let (mut ideas, mut lessons) = (0, 0);
            for day in 1..=40 * i64::from(days_per_year) {
                let now = Minute::from_days(day);
                ideas += i32::from(occurs_to(&state, 1, Skill::Flakes, ONE, now));
                state.foragers[2].birth_minute = Minute(now.0 - (1 << 24));
                lesson(&mut state, 0, &knapping, 2, 60, now, &mut Vec::new());
                lessons += i32::from(state.foragers[2].knows(Skill::Flakes));
                state.foragers[2].lore = state.foragers[1].lore.clone();
            }
            for found in [ideas, lessons] {
                assert!((found - 1_460).abs() < 150, "{days_per_year}: {found}");
            }
        }
    }

    #[test]
    fn a_child_learns_from_a_parent_and_a_toddler_does_not() {
        let mut state = quick();
        let mut events = Vec::new();
        let year = MINUTES_PER_DAY * i64::from(state.config.days_per_year);
        learn(
            &mut state,
            0,
            Skill::Flakes,
            How::Invented,
            None,
            Minute(0),
            &mut events,
        );
        for (id, age) in [(1, 8), (2, 3)] {
            let p = &mut state.foragers[id];
            p.birth_minute = Minute(-age * year);
            p.nature.work_per_mille = PerMille(300);
            p.mother_id = Some(0);
        }
        let knapping = at(&state, TaskKind::Knap, ActionReason::Satiated);
        for id in [1, 2, 3] {
            lesson(&mut state, 0, &knapping, id, 60, Minute(60), &mut events);
        }
        let way = |id: usize| {
            let l = state.foragers[id].lore.learned(Skill::Flakes)?;
            Some((l.how, l.from))
        };
        assert_eq!(way(1), Some((How::Parent, Some(0))));
        assert_eq!(way(2), None);
        assert_eq!(way(3), Some((How::Seen, Some(0))));
    }

    #[test]
    fn an_afternoon_at_neighbouring_hearths_counts_though_it_ends_at_dusk() {
        let mut state = quick();
        let mut events = Vec::new();
        (state.foragers[0].lore).gain(Skill::Spit, How::Invented, None, Minute(0), true);
        let at_home = state.foragers[0].hearth;
        for (k, p) in state.foragers[..2].iter_mut().enumerate() {
            p.hearth = PointCm::new(Cm(at_home.x.0 + 1_000 * k as i32), at_home.y);
            p.position = p.hearth;
        }
        let dusk = Minute(crate::calendar::dusk_minute(&state.config, Minute(1)));
        let resting = at(&state, TaskKind::Rest, ActionReason::ByTheFire);
        // An hour later the same two sit in the dark at different fires.
        let later = Minute(dusk.0 + 60);
        lesson(&mut state, 0, &resting, 1, 60, later, &mut events);
        assert_eq!(state.foragers[1].lore.known_set(), ASSUMED);
        lesson(&mut state, 0, &resting, 1, 60, dusk, &mut events);
        let new = state.foragers[1].lore.known_set();
        assert_eq!(new, ASSUMED.with(Skill::Spit));
    }

    #[test]
    fn they_ask_to_be_shown_what_they_heard_someone_can_do() {
        let night = Minute(23 * 60);
        // Any of these three is open to someone who can only make a fire.
        let open = [Skill::FishSpear, Skill::Spit, Skill::Flakes];
        for skill in open {
            let mut state = quick();
            let mut events = Vec::new();
            for s in open {
                (state.foragers[0].lore).gain(s, How::Invented, None, Minute(0), true);
            }
            let told = crate::tales::Tale {
                minute: Minute(0),
                who: 0,
                what: Happening::Learned { skill },
            };
            state.foragers[1].tales.0.push(crate::tales::Held {
                tale: told,
                from: Some(2),
                minute: Minute(1),
                mouths: 1,
                told: None,
            });
            let at_home = state.foragers[0].hearth;
            for p in &mut state.foragers[..2] {
                (p.hearth, p.position, p.group_id, p.warm) = (at_home, at_home, None, true);
            }
            let sitting = at(&state, TaskKind::Rest, ActionReason::ByTheFire);
            lesson(&mut state, 0, &sitting, 1, 60, night, &mut events);
            let new = state.foragers[1].lore.known_set();
            assert_eq!(new, ASSUMED.with(skill));
        }
    }

    #[test]
    fn nobody_learns_from_the_far_side_of_the_valley() {
        let mut state = quick();
        let mut events = Vec::new();
        learn(
            &mut state,
            0,
            Skill::Flakes,
            How::Invented,
            None,
            Minute(0),
            &mut events,
        );
        let knapping = at(&state, TaskKind::Knap, ActionReason::Satiated);
        let resting = at(&state, TaskKind::Rest, ActionReason::Satiated);
        let here = state.foragers[0].position;
        for p in &mut state.foragers {
            p.position = PointCm::new(Cm(here.x.0 + 2_001 + p.id as i32), here.y);
            p.task = Some(resting.clone());
        }
        state.foragers[0].position = here;
        state.foragers[1].position = PointCm::new(Cm(here.x.0 + 1_999), here.y);
        beside_others(&mut state, 0, &knapping, Minute(60), &mut events);
        let know = |id: usize| state.foragers[id].knows(Skill::Flakes);
        assert!(know(1) && (2..state.foragers.len()).all(|id| !know(id)));
    }
}
