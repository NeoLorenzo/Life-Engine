//! What people know how to do. Founders know how to gather nuts and make a fire. Everything else
//! somebody finds out, and others pick it up from them.
//!
//! To add a skill: a variant in [`Skill`], its name and what it needs, a row in [`SKILL_RULES`], a
//! call to [`wonder`] where someone's situation could give them the idea, and what watching a task
//! shows in [`shown_by`]. Whatever does the thing asks `person.knows(skill)` first.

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
use crate::rng::{RngStream, StreamKind};
use crate::skills::{Foods, Way, skills_of};
use crate::tasks::{ActionReason, TaskKind, TaskRecord};
use crate::units::{Cm, Minute, PerMille, PointCm};
use crate::view::PlaceKind;

/// Something people can know how to do. Each comes after what it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Skill {
    /// Gathering, cracking and storing hazelnuts.
    Nuts,
    /// Making a fire, and roasting over it on a stick held in the hand.
    Fire,
    Berries,
    HandFishing,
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
    LeafBed,
    FlakedAxe,
    TranchetAxe,
    GroundAxe,
    Hut,
    Traps,
    SoftSkins,
}

/// The skill of making an axe by each technique, in the order of `config.axe_techniques`.
pub const AXES: [Skill; 3] = [Skill::FlakedAxe, Skill::TranchetAxe, Skill::GroundAxe];

impl Skill {
    pub const COUNT: usize = 20;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Nuts,
        Self::Fire,
        Self::Berries,
        Self::HandFishing,
        Self::FishSpear,
        Self::Spit,
        Self::Flakes,
        Self::Bark,
        Self::Cord,
        Self::Tray,
        Self::Strap,
        Self::Rack,
        Self::Floor,
        Self::LeafBed,
        Self::FlakedAxe,
        Self::TranchetAxe,
        Self::GroundAxe,
        Self::Hut,
        Self::Traps,
        Self::SoftSkins,
    ];

    /// What someone has to know before this can occur to them, or be shown to them.
    pub const fn needs(self) -> &'static [Self] {
        match self {
            Self::Nuts | Self::Fire | Self::Berries | Self::HandFishing => &[],
            Self::Flakes | Self::LeafBed => &[],
            Self::FishSpear => &[Self::Fire, Self::HandFishing],
            Self::Spit => &[Self::Fire],
            Self::Bark | Self::Traps | Self::SoftSkins => &[Self::Flakes],
            Self::Cord | Self::Rack | Self::Floor => &[Self::Flakes, Self::Bark],
            Self::Tray | Self::Strap => &[Self::Flakes, Self::Bark, Self::Cord],
            Self::FlakedAxe | Self::TranchetAxe | Self::GroundAxe => {
                &[Self::Flakes, Self::Bark, Self::Cord]
            }
            // It takes logs too, but not everybody makes their own axe.
            Self::Hut => &[Self::Flakes, Self::Bark],
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Nuts => "gathering nuts",
            Self::Fire => "making fire",
            Self::Berries => "picking berries",
            Self::HandFishing => "fishing by hand",
            Self::FishSpear => "fishing with a spear",
            Self::Spit => "cooking on a spit",
            Self::Flakes => "striking flakes",
            Self::Bark => "peeling bark",
            Self::Cord => "twisting cord",
            Self::Tray => "making a bark tray",
            Self::Strap => "making a carrying strap",
            Self::Rack => "drying food on a rack",
            Self::Floor => "storing food off the ground",
            Self::LeafBed => "making a bed of leaves",
            Self::FlakedAxe => "making a flaked axe",
            Self::TranchetAxe => "making a tranchet axe",
            Self::GroundAxe => "grinding a stone axe",
            Self::Hut => "building a hut",
            Self::Traps => "trapping hares",
            Self::SoftSkins => "softening skins",
        }
    }

    /// The skill behind something built at home.
    pub const fn of(what: Structure) -> Self {
        match what {
            Structure::Spit => Self::Spit,
            Structure::Rack => Self::Rack,
            Structure::Floor => Self::Floor,
            Structure::Hut => Self::Hut,
            Structure::Tray => Self::Tray,
            Structure::Strap => Self::Strap,
            Structure::Spear => Self::FishSpear,
        }
    }

    /// Whether the idea alone is not enough: it takes attempts that can fail until one works out.
    pub const fn takes_attempts(self) -> bool {
        matches!(self, Self::FlakedAxe | Self::TranchetAxe | Self::GroundAxe)
    }
}

/// A set of skills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkillSet(u32);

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

/// How readily a skill is found out and passed on, for someone of average openness.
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

/// One rule for each skill, in the order of [`Skill::ALL`]. See `docs/CALIBRATION.md`, step 19.7.
pub const SKILL_RULES: [SkillRule; Skill::COUNT] = [
    rule(500_000, 900, 600), // Nuts
    rule(20_000, 300, 200),  // Fire
    rule(500_000, 900, 600), // Berries: for each time they pass some, when starving
    rule(300_000, 600, 300), // HandFishing: for each time at the water, when starving
    rule(20_000, 300, 200),  // FishSpear: for each hour of fishing by hand
    rule(50_000, 600, 400),  // Spit: for each hour of roasting by hand
    rule(2_000, 200, 100),   // Flakes: for each outcrop passed, and each day's nuts cracked
    rule(5_000, 300, 200),   // Bark: for each load of sticks
    rule(2_000, 200, 100),   // Cord: for each load of sticks, and each time they peel bark
    rule(10_000, 200, 100),  // Tray: for each time their hands were full of food
    rule(10_000, 300, 200),  // Strap: for each time their arms were full of wood
    rule(20_000, 300, 200),  // Rack: for each time fish of theirs went bad, and ten hours at a spit
    rule(20_000, 600, 300),  // Floor: for each time their stored food went bad
    rule(50_000, 900, 600),  // LeafBed: for each night on bare ground
    rule(1_000, 100, 50),    // FlakedAxe: for each load of sticks
    rule(0, 100, 50),        // TranchetAxe: comes from work on axes
    rule(0, 100, 50),        // GroundAxe: comes from work on axes
    rule(10_000, 100, 50),   // Hut: for each night in the open, with an axe or the making of one
    rule(0, 300, 100),       // Traps: comes from the runs of hares
    rule(20_000, 200, 100),  // SoftSkins: for each time they brought home a raw skin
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
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lore([Option<Learned>; Skill::COUNT]);

impl Lore {
    /// What someone knows who arrives knowing `skills`.
    pub fn arriving_with(skills: SkillSet) -> Self {
        let mut lore = Self::default();
        for skill in skills.iter() {
            lore.gain(skill, How::Start, None, Minute(0), true);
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

    /// The foods someone knows how to get, with or without a spear in their hand.
    pub fn foods(&self, spear: bool) -> Foods {
        Foods {
            nuts: self.knows(Skill::Nuts),
            berries: self.knows(Skill::Berries),
            fish: if self.knows(Skill::FishSpear) && spear {
                Way::Spear
            } else if self.knows(Skill::HandFishing) {
                Way::ByHand
            } else {
                Way::Unknown
            },
        }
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

    /// The foods they know how to get.
    pub fn foods(&self) -> Foods {
        self.lore.foods(self.spear.is_some())
    }

    /// Works out again what an hour of their work brings, after they learned something or their
    /// spear came or went.
    pub fn refresh_rates(&mut self, config: &ValleyConfig) {
        self.skills = skills_of(
            config,
            &self.experience,
            self.ideas(),
            self.foods(),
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
    state: &ValleyState,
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
}

/// The whole of one occasion, hour or night, for [`wonder`].
const ONE: i64 = 1_000;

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
    let person = &state.foragers[id];
    let ease = state.config.skill_rules[skill as usize].idea_per_million;
    if amount <= 0
        || ease <= 0
        || person.nature.work_per_mille.0 < 1_000
        || person.lore.has_idea(skill)
        || !person.lore.known_set().allows(skill)
    {
        return;
    }
    let chance = i64::from(ease) * i64::from(person.nature.openness_invent.0.max(0)) * amount;
    let mut rng = RngStream::for_substream(
        state.config.seed,
        StreamKind::Idea {
            minute,
            forager_id: id as u32,
            skill: skill as u32,
        },
    );
    if rng.chance_in(chance as u64, 1_000_000_000_000) {
        learn(state, id, skill, How::Invented, None, minute, events);
    }
}

/// How much food `person`'s body is short of, in thousandths of all it can hold.
fn hunger(person: &Forager) -> i64 {
    let full = i64::from(person.nature.reserve_max_kcal.0).max(1);
    ((full - i64::from(person.energy_kcal.0)) * ONE / full).clamp(0, ONE)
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
    let hungry = hunger(person);
    if !person.knows(Skill::Berries) && passes(state, way, PlaceKind::BerryThicket) {
        wonder(state, id, Skill::Berries, hungry, minute, events);
    }
    if !state.foragers[id].knows(Skill::Flakes) && passes(state, way, PlaceKind::StoneOutcrop) {
        wonder(state, id, Skill::Flakes, ONE, minute, events);
    }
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
    let person = &state.foragers[id];
    match task.kind {
        TaskKind::Drink => {
            let body = task
                .place_id
                .and_then(|pid| person.memory.known_banks.get_in(&state.nav, pid))
                .map(|bank| bank.body_id);
            let hungry = hunger(person);
            if state
                .fish
                .iter()
                .any(|f| Some(f.body_id) == body && f.stock > 0)
            {
                wonder(state, id, Skill::HandFishing, hungry, minute, events);
            }
        }
        // Sitting hungry by the bushes or the water, looking for something to eat.
        TaskKind::Rest if task.reason == ActionReason::SeekingFood => {
            let hungry = hunger(person) * hours / ONE;
            let here = person.position;
            let places = &state.layout.places;
            let patch = places.patch_at(here.x.0, here.y.0);
            let berries = places
                .places_of(patch, PlaceKind::BerryThicket)
                .any(|id| state.stocks.food_stock[id] > 0 && places.is_at(here, id));
            let mut fish = false;
            person.memory.known_banks.for_each_in(&state.nav, |bank| {
                fish |= distance(bank.point, here) <= state.config.reach_cm
                    && state
                        .fish
                        .iter()
                        .any(|f| f.body_id == bank.body_id && f.stock > 0);
            });
            if berries {
                wonder(state, id, Skill::Berries, hungry, minute, events);
            }
            if fish {
                wonder(state, id, Skill::HandFishing, hungry, minute, events);
            }
        }
        TaskKind::Fish if person.foods().fish == Way::ByHand => {
            wonder(state, id, Skill::FishSpear, hours, minute, events);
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
        TaskKind::Sleep => {
            let night = elapsed * ONE / 480;
            let bare = person.bed.leaves.0 == 0;
            let axe = person.axe.is_some() || person.known() != 0;
            let open = axe && state.untied_hut(id).is_none() && !state.hut_whole(id);
            if bare {
                wonder(state, id, Skill::LeafBed, night, minute, events);
            }
            if open {
                wonder(state, id, Skill::Hut, night, minute, events);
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

/// Some of the food `id` had stored on the ground went bad.
pub(crate) fn after_spoiling(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    wonder(state, id, Skill::Floor, ONE, minute, events);
}

/// What there is to learn from watching `person` at `task`.
fn shown_by(config: &ValleyConfig, person: &Forager, task: &TaskRecord) -> Option<Skill> {
    let skill = match task.kind {
        TaskKind::Nuts | TaskKind::Store => Skill::Nuts,
        TaskKind::Pick => Skill::Berries,
        TaskKind::Fish => match person.foods().fish {
            Way::Spear => Skill::FishSpear,
            _ => Skill::HandFishing,
        },
        TaskKind::Cook if task.production_per_hour > by_hand_per_hour(config) => Skill::Spit,
        TaskKind::Knap => Skill::Flakes,
        TaskKind::Strip => Skill::Bark,
        TaskKind::Twist => Skill::Cord,
        TaskKind::Hang => Skill::Rack,
        TaskKind::Leaves | TaskKind::Lay => Skill::LeafBed,
        TaskKind::Make => AXES[task.technique?],
        TaskKind::Trap => Skill::Traps,
        TaskKind::Skins => skin_work_of(task.reason).map(|_| Skill::SoftSkins)?,
        TaskKind::Build => match task.reason {
            ActionReason::Building(what) => Skill::of(what),
            _ => return None,
        },
        _ => return None,
    };
    person.knows(skill).then_some(skill)
}

/// How near someone has to be to follow what another's hands are doing.
const WATCHING: Cm = Cm(2_000);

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
    let (skill, per_mille, how) = match shown_by(config, from, task) {
        Some(skill) if open(skill) => {
            let rule = &config.skill_rules[skill as usize];
            (skill, rule.seen_per_mille, How::Seen)
        }
        Some(_) => return,
        // Someone with nothing in their hands shows one thing that the other does not know.
        None if task.kind == TaskKind::Rest && at_hearth(from) && at_hearth(to) => {
            let new: Vec<Skill> = from.lore.known_set().iter().filter(|&s| open(s)).collect();
            if new.is_empty() {
                return;
            }
            let skill = new[rng.int(new.len() as u32) as usize];
            let rule = &config.skill_rules[skill as usize];
            (skill, rule.shown_per_mille, How::Shown)
        }
        None => return,
    };
    if !rng.chance_in((i64::from(per_mille.0) * minutes) as u64, 60_000) {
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
        if p.foods().fish == Way::Spear && !p.knows(Skill::HandFishing) {
            errors.push(format!("person {}: a spear but no idea of fish", p.id));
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
        assert!(!set.allows(Skill::Bark) && set.allows(Skill::Berries));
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
        let mut config = ValleyConfig::default();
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
        let sleep = at(&state, TaskKind::Sleep, ActionReason::Satiated);
        after_task(&mut state, 0, &sleep, Minute(480), &mut events);
        let start = SkillSet::of(&[Skill::Nuts, Skill::Fire]);
        assert_eq!(
            state.foragers[0].lore.known_set(),
            start.with(Skill::LeafBed)
        );
        // A spear is no use to someone who does not know fish as food.
        wonder(
            &mut state,
            1,
            Skill::FishSpear,
            ONE,
            Minute(60),
            &mut events,
        );
        assert_eq!(state.foragers[1].lore.known_set(), start);
        for skill in [Skill::HandFishing, Skill::FishSpear] {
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
    fn a_child_learns_from_a_parent_and_a_toddler_does_not() {
        let mut state = quick();
        let mut events = Vec::new();
        let year = MINUTES_PER_DAY * i64::from(state.config.days_per_year);
        learn(
            &mut state,
            0,
            Skill::LeafBed,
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
        let laying = at(&state, TaskKind::Lay, ActionReason::Satiated);
        for id in [1, 2, 3] {
            lesson(&mut state, 0, &laying, id, 60, Minute(60), &mut events);
        }
        let way = |id: usize| {
            let l = state.foragers[id].lore.learned(Skill::LeafBed)?;
            Some((l.how, l.from))
        };
        assert_eq!(way(1), Some((How::Parent, Some(0))));
        assert_eq!(way(2), None);
        assert_eq!(way(3), Some((How::Seen, Some(0))));
    }

    #[test]
    fn nobody_learns_from_the_far_side_of_the_valley() {
        let mut state = quick();
        let mut events = Vec::new();
        learn(
            &mut state,
            0,
            Skill::LeafBed,
            How::Invented,
            None,
            Minute(0),
            &mut events,
        );
        let laying = at(&state, TaskKind::Lay, ActionReason::Satiated);
        let resting = at(&state, TaskKind::Rest, ActionReason::Satiated);
        let here = state.foragers[0].position;
        for p in &mut state.foragers {
            p.position = PointCm::new(Cm(here.x.0 + 2_001 + p.id as i32), here.y);
            p.task = Some(resting.clone());
        }
        state.foragers[0].position = here;
        state.foragers[1].position = PointCm::new(Cm(here.x.0 + 1_999), here.y);
        beside_others(&mut state, 0, &laying, Minute(60), &mut events);
        let know = |id: usize| state.foragers[id].knows(Skill::LeafBed);
        assert!(know(1) && (2..state.foragers.len()).all(|id| !know(id)));
    }
}
