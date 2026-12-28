//! Shelters for one to four sleepers: a lean-to of poles and leaves, the same closed with bark, and
//! a house on posts. Who has a place under which, how one goes up or gets better, and what becomes
//! of it.

use crate::comfort::{of_a_better_roof, of_a_first_roof};
use crate::config::ValleyConfig;
use crate::cooking::{BuiltEvent, QUIET, Structure, at_pace, done_at};
use crate::cord::{Gear, Job, gear_minutes, tie_up};
use crate::couples::wait_for_a_place;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::food::{add_lots, ready_kcal, take_oldest};
use crate::forager::{at_hearth, ceil_div};
use crate::geometry::distance_sq;
use crate::growth::age_milli;
use crate::kin::{can_walk, carrier_of, closeness};
use crate::leaves::for_body;
use crate::mesh::circle_walkable;
use crate::nature::trait_factor;
use crate::shelter_ideas::{knows, work_teaches};
use crate::social::{HUT_MIN_SPACING_CM, HUT_PLACE_CLEARANCE_CM, HUT_SHORE_CLEARANCE_CM};
use crate::tasks::{ActionReason, TaskKind, position_at_map};
use crate::ties::{Tie, goodwill_covers, put_tie, tie_of};
use crate::trade::{NIGHT_HOURS, night_wood};
use crate::units::{Cm, Kcal, Kg, Minute, PointCm};
use crate::wear::{
    Fallen, MendedEvent, Mending, Stuff, begin_mending, clear_site, days_left, days_with, mend_of,
    poles_at, weather,
};
use crate::year::days_by_year;

/// Sleepers the largest starter shelter covers.
pub const MOST_SLEEPERS: i32 = 4;

/// The kinds of shelter people make, each better than the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Tier {
    /// A roof of poles and leaves with one side open to the fire.
    #[default]
    LeanTo,
    /// The same closed in front and at both ends, with sheets of bark over the leaves.
    BarkHut,
    /// Posts dug into the ground with beams across them, walls to stand up in and a roof of bark.
    PostHouse,
}

impl Tier {
    /// The kind that is built on this one.
    pub const fn better(self) -> Option<Self> {
        match self {
            Self::LeanTo => Some(Self::BarkHut),
            Self::BarkHut => Some(Self::PostHouse),
            Self::PostHouse => None,
        }
    }

    /// The kind it is built on.
    pub const fn plainer(self) -> Option<Self> {
        match self {
            Self::LeanTo => None,
            Self::BarkHut => Some(Self::LeanTo),
            Self::PostHouse => Some(Self::BarkHut),
        }
    }

    /// Whether it keeps the wind out on every side.
    pub const fn closed(self) -> bool {
        !matches!(self, Self::LeanTo)
    }
}

/// All that goes into a whole shelter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Parts {
    /// Ground it covers, in square decimetres.
    pub floor_dm2: i32,
    pub wood: Kg,
    pub ties: Cm,
    /// Bark in sheets, as the length of strip it would have made.
    pub bark: Cm,
    pub logs: i32,
    /// Work to put it together, from the bare ground up.
    pub minutes: i64,
}

/// A shelter, or the frame of one that is going up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hut {
    pub id: usize,
    /// Who began it.
    pub builder_id: usize,
    /// The hearth whose people it is for.
    pub hearth: PointCm,
    pub position: PointCm,
    pub tier: Tier,
    /// What it will be once the work they are at is done.
    pub becomes: Tier,
    /// Sleepers it covers now: none until the first frame is up.
    pub sleeps: i32,
    /// Sleepers it will cover once the frame they are at is up.
    pub planned: i32,
    /// Poles in it.
    pub wood: Kg,
    /// Strips and cord in it.
    pub ties: Cm,
    /// Sheets of bark in it, as the length of strip they would have made.
    pub bark: Cm,
    /// Logs in it, or lying beside it for a house of posts.
    pub logs: i32,
    /// Work done towards the places it does not have yet.
    pub worked_minutes: i64,
    /// Leaves laid over it.
    pub leaves: Kg,
    /// How much of them is bracken.
    pub bracken: Kg,
    pub begun_minute: Minute,
    /// When the last of its people moved away or died.
    pub abandoned_minute: Option<Minute>,
    /// What of it has gone bad, and is still in it.
    pub worn: Stuff,
    pub mending: Option<Mending>,
    /// All the new parts that were ever put in for bad ones.
    pub renewed: Stuff,
    /// Set once it came down: what is left of it lies in a heap.
    pub fallen: Option<Fallen>,
}

/// A promise to work on somebody's shelter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Help {
    pub hut: usize,
    /// Who asked, and pays.
    pub owner: usize,
    /// Food they get for an hour of it, or none for goodwill.
    pub kcal_per_hour: i32,
}

/// The last of a shelter's people left it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbandonEvent {
    pub minute: Minute,
    pub hut_id: usize,
    pub forager_id: usize,
    pub sleeps: i32,
}

/// The poles of a shelter have rotted through and it came down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FallEvent {
    pub minute: Minute,
    pub hut_id: usize,
    pub builder_id: usize,
    pub sleeps: i32,
    pub abandoned: bool,
}

/// Someone put the last hand to making a shelter a better one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BetterEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub hut_id: usize,
    pub tier: Tier,
    pub sleeps: i32,
}

/// Someone agreed to work on another's shelter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpEvent {
    pub minute: Minute,
    pub helper_id: usize,
    pub builder_id: usize,
    pub hut_id: usize,
    pub kcal_per_hour: i32,
}

/// A helper got the food they were promised for their work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpPaidEvent {
    pub minute: Minute,
    pub helper_id: usize,
    pub builder_id: usize,
    pub kcal: i64,
    pub minutes: i64,
}

/// What someone knows of the roof over their household, and of the frame they could work on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Roof {
    /// The shelter to work on, if it stands already or is begun.
    pub hut: Option<usize>,
    /// Places the shelter has, and will have. Equal when nobody lacks one.
    pub from: i32,
    pub to: i32,
    /// Everyone has a place, but this could become a better shelter.
    pub better: bool,
    /// Something in it has gone bad, and this is what mending it takes.
    pub mends: bool,
    /// The kind it will be.
    pub tier: Tier,
    pub begun: bool,
    /// Poles it still takes.
    pub poles: Kg,
    /// Ties that mending takes.
    pub ties: Cm,
    /// Bark and logs it still takes, besides what others are bringing.
    pub bark: Cm,
    pub logs: i32,
    /// Work it still takes.
    pub minutes: i64,
    /// Work they could do with the poles that are in it.
    pub ready: i64,
    /// Leaves for the new places.
    pub leaves: Kg,
    /// Food those without a place burn in a night for want of one.
    pub night_kcal: i64,
    /// What the comfort of it is worth to those it is for, in thousandths of a minute a day.
    pub comfort: i64,
    /// Nights it will stand.
    pub nights: i64,
    /// Work on the next shelter that they put off by making this one last longer.
    pub spares: i64,
    /// Someone else at the hearth is getting what ties it together.
    pub others_at_it: bool,
    /// Where they have promised to help, while there is work to do.
    pub help_at: Option<PointCm>,
}

/// Floor of a shelter for `sleepers`, in square decimetres.
pub const fn hut_floor_dm2(config: &ValleyConfig, sleepers: i32) -> i32 {
    if sleepers <= 0 {
        0
    } else {
        config.hut_base_dm2 + config.hut_place_dm2 * sleepers
    }
}

/// Poles in the whole frame.
pub const fn hut_wood(config: &ValleyConfig, sleepers: i32) -> Kg {
    Kg(hut_floor_dm2(config, sleepers) * config.hut_wood_per_10_m2.0 / 1_000)
}

/// Strips or cord that hold the whole frame together.
pub const fn hut_ties(config: &ValleyConfig, sleepers: i32) -> Cm {
    Cm(hut_floor_dm2(config, sleepers) * config.hut_ties_per_m2.0 / 100)
}

/// Work to put the whole frame up.
pub const fn hut_minutes(config: &ValleyConfig, sleepers: i32) -> i64 {
    hut_floor_dm2(config, sleepers) as i64 * config.hut_minutes_per_m2.0 / 100
}

/// Leaves that cover all of it.
pub const fn hut_leaves(config: &ValleyConfig, sleepers: i32) -> Kg {
    Kg(hut_floor_dm2(config, sleepers) * config.hut_leaves_per_m2.0 / 100)
}

/// What a whole shelter of this kind for `sleepers` is made of.
pub const fn parts(config: &ValleyConfig, tier: Tier, sleepers: i32) -> Parts {
    if sleepers <= 0 {
        return Parts {
            floor_dm2: 0,
            wood: Kg::ZERO,
            ties: Cm(0),
            bark: Cm(0),
            logs: 0,
            minutes: 0,
        };
    }
    let low = hut_floor_dm2(config, sleepers);
    // The roof of a house is as large as the slopes and ends of a hut.
    let bark = Cm(config.bark_hut_ends_cm.0 + low * config.bark_hut_bark_cm_per_m2.0 / 100);
    match tier {
        Tier::LeanTo => Parts {
            floor_dm2: low,
            wood: hut_wood(config, sleepers),
            ties: hut_ties(config, sleepers),
            bark: Cm(0),
            logs: 0,
            minutes: hut_minutes(config, sleepers),
        },
        Tier::BarkHut => Parts {
            floor_dm2: low,
            wood: Kg(low * config.bark_hut_wood_per_10_m2.0 / 1_000),
            ties: Cm(low * config.bark_hut_ties_per_m2.0 / 100),
            bark,
            logs: 0,
            minutes: low as i64 * config.bark_hut_minutes_per_m2.0 / 100,
        },
        Tier::PostHouse => {
            let floor = config.hut_base_dm2 + config.post_house_place_dm2 * sleepers;
            Parts {
                floor_dm2: floor,
                wood: Kg(floor * config.post_house_wood_per_10_m2.0 / 1_000),
                ties: Cm(floor * config.post_house_ties_per_m2.0 / 100),
                bark,
                logs: config.post_house_logs + config.post_house_place_logs * sleepers,
                minutes: floor as i64 * config.post_house_minutes_per_m2.0 / 100,
            }
        }
    }
}

/// Strips or cord to make one of this kind of the kind before it. A house is tied anew.
pub(crate) const fn added_ties(config: &ValleyConfig, tier: Tier, sleepers: i32) -> Cm {
    let all = parts(config, tier, sleepers).ties;
    match tier {
        Tier::BarkHut => Cm(all.0 - parts(config, Tier::LeanTo, sleepers).ties.0),
        Tier::LeanTo | Tier::PostHouse => all,
    }
}

/// Days a shelter of this kind stands: as many winters in a year of any length.
pub const fn stand_days(config: &ValleyConfig, tier: Tier) -> i32 {
    let real = match tier {
        Tier::LeanTo => config.hut_days,
        Tier::BarkHut => config.bark_hut_days,
        Tier::PostHouse => config.post_house_days,
    };
    days_by_year(config.days_per_year, real as i64) as i32
}

impl Hut {
    /// Whether anything of it stands.
    pub const fn stands(&self) -> bool {
        self.fallen.is_none() && (self.wood.0 > 0 || self.ties.0 > 0)
    }

    /// Whether a frame is going up here, or one is being mended.
    pub const fn unfinished(&self) -> bool {
        self.planned > self.sleeps || self.improving() || self.mending.is_some()
    }

    /// Whether they are making it a better one.
    pub const fn improving(&self) -> bool {
        self.becomes as i32 > self.tier as i32
    }

    /// What it is made of as it stands.
    pub const fn parts(&self, config: &ValleyConfig) -> Parts {
        parts(config, self.tier, self.sleeps)
    }

    /// What it will be made of.
    const fn planned_parts(&self, config: &ValleyConfig) -> Parts {
        parts(config, self.becomes, self.planned)
    }

    /// Leaves that cover the places it has.
    pub const fn full_cover(&self, config: &ValleyConfig) -> Kg {
        hut_leaves(config, self.sleeps)
    }

    /// Leaves missing from its cover. Bark keeps the rain off as well without them.
    pub const fn leaves_missing(&self, config: &ValleyConfig) -> i32 {
        let missing = self.full_cover(config).0 - self.leaves.0;
        if self.tier.closed() || missing < 0 {
            0
        } else {
            missing
        }
    }

    /// Poles the frame going up still takes.
    pub const fn poles_missing(&self, config: &ValleyConfig) -> Kg {
        Kg(self.planned_parts(config).wood.0 - self.wood.0)
    }

    pub const fn bark_missing(&self, config: &ValleyConfig) -> Cm {
        Cm(self.planned_parts(config).bark.0 - self.bark.0)
    }

    pub const fn logs_missing(&self, config: &ValleyConfig) -> i32 {
        self.planned_parts(config).logs - self.logs
    }

    /// Work the frame going up takes from beginning to end. A house of posts is a new one, whatever
    /// of the hut goes into it.
    pub const fn frame_minutes(&self, config: &ValleyConfig) -> i64 {
        if let Some(work) = self.mending {
            return work.minutes;
        }
        let whole = self.planned_parts(config).minutes;
        if matches!(self.becomes, Tier::PostHouse) {
            whole
        } else {
            whole - self.parts(config).minutes
        }
    }

    /// Work left that the poles, bark and logs in it allow: nobody ties what has not been brought.
    pub fn workable(&self, config: &ValleyConfig) -> i64 {
        if !self.unfinished() {
            return 0;
        }
        if let Some(work) = self.mending {
            return work.ready(config, self) - self.worked_minutes;
        }
        let (old, new) = (self.parts(config), self.planned_parts(config));
        let all = self.frame_minutes(config);
        let ready = [
            (old.wood.0, new.wood.0, self.wood.0),
            (old.bark.0, new.bark.0, self.bark.0),
            (old.logs, new.logs, self.logs),
        ]
        .into_iter()
        .filter(|(old, new, _)| new > old)
        .map(|(old, new, here)| all * i64::from(here - old) / i64::from(new - old))
        .min();
        ready.unwrap_or(all) - self.worked_minutes
    }

    /// Food burnt in a night by someone of this body in the wind that a whole cover keeps out.
    fn wind_kcal(config: &ValleyConfig, person: &Forager) -> i64 {
        for_body(config, &person.nature, wind_kcal_per_hour(config, person))
            * i64::from(NIGHT_HOURS)
    }
}

/// What an hour of the night in the wind costs a grown body: less by a camp's fire than in the dark.
pub(crate) const fn wind_kcal_per_hour(config: &ValleyConfig, person: &Forager) -> Kcal {
    Kcal(if person.group_id.is_some() {
        config.fire_sleep_kcal_per_hour.0 - config.sleep_kcal_per_hour.0
    } else {
        config.cold_sleep_kcal_per_hour.0 - config.hut_sleep_kcal_per_hour.0
    })
}

/// The shelter `id` has a place in at their hearth. Those too small to walk lie against a parent,
/// or whoever carries them.
pub fn hut_over(state: &ValleyState, id: usize) -> Option<usize> {
    let person = &state.foragers[id];
    let place_of = |who: usize| {
        let other = &state.foragers[who];
        other.hut_id.filter(|&hut| {
            other.hearth == person.hearth
                && state.huts[hut].hearth == person.hearth
                && state.huts[hut].sleeps > 0
        })
    };
    if can_walk(&state.config, person) {
        return place_of(id);
    }
    [person.mother_id, person.father_id]
        .into_iter()
        .flatten()
        .filter(|&pid| {
            let parent = &state.foragers[pid];
            parent.alive && parent.hearth == person.hearth
        })
        .find_map(place_of)
        .or_else(|| carrier_of(&state.config, &state.foragers, person).and_then(place_of))
}

/// Gives out the places in the shelters at `hearth`: whoever built one sleeps in it, then come the
/// youngest who are on their own feet.
pub fn settle_places(state: &mut ValleyState, hearth: PointCm) {
    let mut people: Vec<usize> = state
        .foragers
        .iter()
        .filter(|p| p.alive && p.hearth == hearth && can_walk(&state.config, p))
        .map(|p| p.id)
        .collect();
    people.sort_by_key(|&id| (std::cmp::Reverse(state.foragers[id].birth_minute), id));
    for &id in &people {
        state.foragers[id].hut_id = None;
    }
    let anyone = state.foragers.iter().any(|p| p.alive && p.hearth == hearth);
    for hut in 0..state.huts.len() {
        if state.huts[hut].hearth != hearth || !state.huts[hut].stands() {
            continue;
        }
        if anyone {
            state.huts[hut].abandoned_minute = None;
        }
        let builder = state.huts[hut].builder_id;
        let mut places = state.huts[hut].sleeps;
        if let Some(at) = people.iter().position(|&id| id == builder && places > 0) {
            state.foragers[people.remove(at)].hut_id = Some(hut);
            places -= 1;
        }
        let rest = people.split_off((places as usize).min(people.len()));
        for id in std::mem::replace(&mut people, rest) {
            state.foragers[id].hut_id = Some(hut);
        }
    }
}

/// Marks the shelters at `hearth` as left behind if nobody lives there any more. `who` left last.
fn leave_if_empty(
    state: &mut ValleyState,
    hearth: PointCm,
    who: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    if state.foragers.iter().any(|p| p.alive && p.hearth == hearth) {
        return;
    }
    for hut in &mut state.huts {
        if hut.hearth == hearth && hut.stands() && hut.abandoned_minute.is_none() {
            hut.abandoned_minute = Some(minute);
            events.push(ValleyEvent::Abandon(AbandonEvent {
                minute,
                hut_id: hut.id,
                forager_id: who,
                sleeps: hut.sleeps,
            }));
        }
    }
}

/// Gives the places of people who died or moved to another hearth to those who stayed or came.
pub(crate) fn leave_places(state: &mut ValleyState, minute: Minute, events: &mut Vec<ValleyEvent>) {
    let gone = |p: &Forager| {
        p.hut_id
            .filter(|&hut| !p.alive || state.huts[hut].hearth != p.hearth)
            .map(|hut| (p.id, hut))
    };
    let left: Vec<(usize, usize)> = state.foragers.iter().filter_map(gone).collect();
    for (id, hut) in left {
        state.foragers[id].hut_id = None;
        let (old, new) = (state.huts[hut].hearth, state.foragers[id].hearth);
        settle_places(state, old);
        if state.foragers[id].alive {
            settle_places(state, new);
        }
        leave_if_empty(state, old, id, minute, events);
    }
    // Nobody had a place yet in one that was going up.
    let begun = |hut: &&Hut| hut.stands() && hut.sleeps <= 0 && hut.abandoned_minute.is_none();
    let begun: Vec<(PointCm, usize)> = (state.huts.iter().filter(begun))
        .map(|hut| (hut.hearth, hut.builder_id))
        .collect();
    for (hearth, builder) in begun {
        leave_if_empty(state, hearth, builder, minute, events);
    }
    // Whoever came to live at an empty shelter gets a place in it.
    let empty = |hearth: PointCm| {
        let mut huts = state.huts.iter();
        huts.any(|hut| hut.abandoned_minute.is_some() && hut.hearth == hearth && hut.stands())
    };
    if state.huts.iter().all(|hut| hut.abandoned_minute.is_none()) {
        return;
    }
    let without = state
        .foragers
        .iter()
        .filter(|p| p.alive && p.hut_id.is_none());
    let come: Vec<PointCm> = without.map(|p| p.hearth).filter(|&h| empty(h)).collect();
    for hearth in come {
        settle_places(state, hearth);
    }
}

/// People at work on the frame of `hut`, other than `id`, and since when.
fn others_at_work(
    state: &ValleyState,
    hut: usize,
    id: usize,
) -> impl Iterator<Item = (usize, Minute)> {
    state
        .foragers
        .iter()
        .filter(move |p| p.alive && p.id != id)
        .filter_map(move |p| {
            let task = p.task.as_ref().filter(|t| t.hut == Some(hut))?;
            Some((p.id, task.start_minute))
        })
}

/// Work left for `id` on the frame of `hut` with the poles in it, once what the others have done
/// since they began is counted.
pub(crate) fn ready_minutes(state: &ValleyState, hut: usize, id: usize, minute: Minute) -> i64 {
    let done: i64 = others_at_work(state, hut, id)
        .map(|(o, since)| done_at(since, minute, state.foragers[o].skills.build_pace))
        .sum();
    (state.huts[hut].workable(&state.config) - done).max(0)
}

/// The frame going up at a hearth for those who have no roof yet.
fn frame_at(huts: &[Hut], hearth: PointCm) -> Option<&Hut> {
    huts.iter()
        .find(|hut| hut.planned > hut.sleeps && hut.hearth == hearth)
}

/// Where the next shelter of a household goes: at its hearth, or beside the one that is there.
fn free_site(state: &ValleyState, hearth: PointCm) -> Option<PointCm> {
    let standing = |hut: &&Hut| hut.stands();
    let huts = || state.huts.iter().filter(standing);
    if !huts().any(|hut| hut.position == hearth) {
        return Some(hearth);
    }
    let spacing = i64::from(HUT_MIN_SPACING_CM) - 20;
    let clear = |p: PointCm, at: PointCm| distance_sq(p, at) as i64 >= spacing * spacing;
    let limit = state.config.valley_size_cm.0 - HUT_SHORE_CLEARANCE_CM;
    // Slantwise, seven tenths of the way along both axes.
    [HUT_MIN_SPACING_CM, 560, 700].into_iter().find_map(|away| {
        let slant = away * 71 / 100;
        [
            (away, 0),
            (0, away),
            (-away, 0),
            (0, -away),
            (slant, slant),
            (-slant, slant),
            (-slant, -slant),
            (slant, -slant),
        ]
        .into_iter()
        .map(|(x, y)| PointCm::new(Cm(hearth.x.0 + x), Cm(hearth.y.0 + y)))
        .find(|&p| {
            p.x.0.min(p.y.0) >= HUT_SHORE_CLEARANCE_CM
                && p.x.0.max(p.y.0) <= limit
                && huts().all(|hut| clear(p, hut.position))
                && state
                    .foragers
                    .iter()
                    .all(|o| !o.alive || clear(p, o.hearth))
                && circle_walkable(&state.nav.mesh, p, Cm(HUT_SHORE_CLEARANCE_CM))
                && state.layout.places.is_clear(p, HUT_PLACE_CLEARANCE_CM)
        })
    })
}

/// Whether `id` would make their bark hut a house on posts, but cannot make the axe that takes.
pub(crate) fn looks_for_an_axe(state: &ValleyState, id: usize) -> bool {
    let person = &state.foragers[id];
    knows(person, Tier::PostHouse)
        && person.known() == 0
        && hut_over(state, id).is_some_and(|hut| state.huts[hut].tier == Tier::BarkHut)
}

/// What `id` knows of the roof over their household, and the work they have promised elsewhere.
pub(crate) fn roof_of(state: &ValleyState, id: usize, minute: Minute) -> Roof {
    let config = &state.config;
    let person = &state.foragers[id];
    let mut roof = Roof::default();
    if person.nature.work_per_mille.0 < 1_000 {
        return roof;
    }
    roof.help_at = person
        .helps
        .filter(|help| ready_minutes(state, help.hut, id, minute) > 0)
        .map(|help| state.huts[help.hut].hearth);
    let at_home = || {
        state
            .foragers
            .iter()
            .filter(|p| p.alive && p.hearth == person.hearth)
    };
    let roofless = |p: &&Forager| can_walk(config, p) && p.hut_id.is_none();
    // A partner who waits for a place here, and their children, need one as well.
    let coming = wait_for_a_place(state, id);
    let coming = || {
        let people = coming.iter().map(|&mover| &state.foragers[mover]);
        people.filter(|p| can_walk(config, p))
    };
    let lacking = (at_home().filter(roofless).count() + coming().count()) as i32;
    // Whoever cannot make one can still lend a hand with one that is going up.
    let knows = knows(person, Tier::LeanTo) || frame_at(&state.huts, person.hearth).is_some();
    if lacking == 0 {
        return better_of(state, id, minute, roof);
    }
    if !knows {
        return roof;
    }
    let days = i64::from(stand_days(config, Tier::LeanTo));
    let widened = || {
        state
            .huts
            .iter()
            .filter(|hut| hut.hearth == person.hearth && hut.sleeps > 0)
            // One closed at both ends has no side to widen.
            .find(|hut| hut.sleeps < MOST_SLEEPERS && hut.becomes == Tier::LeanTo)
    };
    let (mut covered, mut lying) = (Kg::ZERO, Kg::ZERO);
    if let Some(hut) = frame_at(&state.huts, person.hearth) {
        roof.begun = true;
        roof.hut = Some(hut.id);
        (roof.from, roof.to) = (hut.sleeps, hut.planned);
        roof.poles = hut.poles_missing(config);
        roof.minutes = hut.frame_minutes(config) - hut.worked_minutes;
        roof.ready = ready_minutes(state, hut.id, id, minute);
        roof.nights = days_left(config, hut);
        covered = hut_leaves(config, hut.sleeps);
    } else if let Some(hut) = widened() {
        roof.hut = Some(hut.id);
        (roof.from, roof.to) = (hut.sleeps, MOST_SLEEPERS.min(hut.sleeps + lacking));
        roof.nights = days_left(config, hut);
        covered = hut_leaves(config, hut.sleeps);
    } else if let Some(site) = free_site(state, person.hearth) {
        lying = poles_at(&state.huts, site);
        roof.to = MOST_SLEEPERS.min(lacking);
        roof.nights = days;
    }
    if !roof.begun {
        let poles = hut_wood(config, roof.to).0 - hut_wood(config, roof.from).0;
        roof.poles = Kg((poles - lying.0).max(0));
        roof.minutes = hut_minutes(config, roof.to) - hut_minutes(config, roof.from);
        roof.others_at_it =
            at_home().any(|p| p.id != id && matches!(p.job, Some(Job::Shelter { .. })));
    }
    roof.leaves = Kg(hut_leaves(config, roof.to).0 - covered.0);
    // The first it would cover, and the little ones who lie against them.
    roof.night_kcal = at_home()
        .filter(roofless)
        .chain(coming())
        .take((roof.to - roof.from) as usize)
        .chain(at_home().filter(|p| !can_walk(config, p) && hut_over(state, p.id).is_none()))
        .map(|p| Hut::wind_kcal(&state.felt, p))
        .sum();
    roof.comfort = at_home()
        .filter(roofless)
        .chain(coming())
        .take((roof.to - roof.from) as usize)
        .map(|p| of_a_first_roof(config, p, roof.to, wind_kcal_per_hour(&state.felt, p)))
        .sum();
    roof
}

/// Days an old hut has to stand yet for someone to begin a house in its place.
const DAYS_TO_BUILD: i64 = 20;

/// What `id` knows of the better shelter that the one over them could become.
fn better_of(state: &ValleyState, id: usize, minute: Minute, mut roof: Roof) -> Roof {
    let config = &state.config;
    let person = &state.foragers[id];
    let Some(hut) = hut_over(state, id).map(|hut| &state.huts[hut]) else {
        return roof;
    };
    let old = hut.tier;
    let Some(new) = old.better().filter(|_| hut.planned == hut.sleeps) else {
        return roof;
    };
    roof.begun = hut.improving();
    let still = days_left(config, hut);
    // Whoever cannot make one can still lend a hand with one that is begun.
    if !roof.begun && (!knows(person, new) || (new == Tier::PostHouse && still < DAYS_TO_BUILD)) {
        return roof;
    }
    let at_home = || {
        state
            .foragers
            .iter()
            .filter(|p| p.alive && p.hearth == person.hearth)
    };
    let mut whole = *hut;
    whole.becomes = new;
    roof.better = true;
    roof.hut = Some(hut.id);
    roof.tier = new;
    (roof.from, roof.to) = (hut.sleeps, hut.sleeps);
    roof.poles = whole.poles_missing(config);
    whole.mending = None;
    let worked = if roof.begun { hut.worked_minutes } else { 0 };
    roof.minutes = whole.frame_minutes(config) - worked;
    roof.ready = ready_minutes(state, hut.id, id, minute);
    let others = || at_home().filter(|p| p.id != id);
    let coming: i32 = others().map(|p| p.bark.0).sum();
    roof.bark = Cm((whole.bark_missing(config).0 - coming).max(0));
    let cutting = |p: &Forager| p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Cut);
    let coming: i32 = others().map(|p| p.log.max(i32::from(cutting(p)))).sum();
    roof.logs = (whole.logs_missing(config) - coming).max(0);
    roof.others_at_it = !roof.begun
        && others().any(|p| matches!(p.job, Some(Job::Shelter { .. } | Job::Better { .. })));
    // The hut grows old on its poles, and a house on posts is new.
    let worn = if new == Tier::PostHouse {
        Stuff::default()
    } else {
        hut.worn
    };
    roof.nights = days_with(config, new, hut.sleeps, worn);
    roof.spares = (roof.nights - still).max(0) * whole_minutes(config, old, hut.sleeps)
        / i64::from(stand_days(config, old));
    if !old.closed() && person.group_id.is_none() {
        let felt = &state.felt;
        let warmer = felt.hut_sleep_kcal_per_hour.0 - felt.closed_sleep_kcal_per_hour.0;
        roof.night_kcal = at_home()
            .filter(|p| hut_over(state, p.id) == Some(hut.id))
            .map(|p| for_body(config, &p.nature, Kcal(warmer)) * i64::from(NIGHT_HOURS))
            .sum();
    }
    roof.comfort = of_a_better_roof(state, id, new);
    roof
}

/// Wood that must stay by the fire of `person` tonight.
pub(crate) fn wood_for_tonight(config: &ValleyConfig, person: &Forager) -> Kg {
    let own = night_wood(config).0;
    Kg(if person.group_id.is_some() {
        own * config.campfire_wood_per_hour.0 / config.fire_wood_per_hour.0.max(1)
    } else {
        own
    })
}

/// Begins the next shelter of `id`'s household, or the places it adds to one, with all its ties.
fn begin_frame(state: &mut ValleyState, id: usize, minute: Minute) -> Option<usize> {
    let roof = roof_of(state, id, minute);
    let (from, to, tier) = (roof.from, roof.to, roof.tier);
    if roof.better {
        let hut = roof.hut?;
        tie_up(state, id, Job::Better { tier, sleeps: to });
        let frame = &mut state.huts[hut];
        frame.becomes = tier;
        // They work what they had to mend into it.
        (frame.mending, frame.worked_minutes) = (None, 0);
        frame.ties.0 += added_ties(&state.config, tier, to).0;
        return Some(hut);
    }
    if to <= from {
        return None;
    }
    let hearth = state.foragers[id].hearth;
    let hut = if from > 0 {
        roof.hut?
    } else {
        let position = free_site(state, hearth)?;
        let (wood, bark) = clear_site(state, position, hut_wood(&state.config, to));
        let hut = state.huts.len();
        state.huts.push(Hut {
            id: hut,
            builder_id: id,
            hearth,
            position,
            tier: Tier::LeanTo,
            becomes: Tier::LeanTo,
            sleeps: 0,
            planned: 0,
            wood,
            ties: Cm(0),
            bark,
            logs: 0,
            worked_minutes: 0,
            leaves: Kg::ZERO,
            bracken: Kg::ZERO,
            begun_minute: minute,
            abandoned_minute: None,
            worn: Stuff::default(),
            mending: None,
            renewed: Stuff::default(),
            fallen: None,
        });
        hut
    };
    tie_up(state, id, Job::Shelter { from, to });
    let frame = &mut state.huts[hut];
    frame.planned = to;
    frame.ties.0 += hut_ties(&state.config, to).0 - hut_ties(&state.config, from).0;
    if frame.mending.take().is_some() {
        frame.worked_minutes = 0;
    }
    Some(hut)
}

/// Puts the bark and log `id` carries by the frame, as far as it takes them.
pub(crate) fn lay_parts(state: &mut ValleyState, id: usize, hut: usize) {
    let (bark, logs) = (
        state.huts[hut].bark_missing(&state.config).0,
        state.huts[hut].logs_missing(&state.config),
    );
    let person = &mut state.foragers[id];
    let (bark, logs) = (person.bark.0.min(bark), person.log.min(logs));
    person.bark.0 -= bark;
    person.log -= logs;
    state.huts[hut].bark.0 += bark;
    state.huts[hut].logs += logs;
}

/// Puts the poles `id` can spare, from their own wood and the pile by the fire, into the frame, and
/// the bark and log they carry.
fn bring_parts(state: &mut ValleyState, id: usize, hut: usize) {
    lay_parts(state, id, hut);
    let missing = state.huts[hut].poles_missing(&state.config).0;
    let person = &state.foragers[id];
    let tonight = wood_for_tonight(&state.config, person).0;
    let pile = person
        .group_id
        .map_or(0, |gid| state.groups[gid].fire_wood.0);
    let poles = (person.wood.0 + pile - tonight).clamp(0, missing);
    let own = person.wood.0.min(poles);
    if let Some(gid) = person.group_id {
        state.groups[gid].fire_wood.0 -= poles - own;
    }
    state.foragers[id].wood.0 -= own;
    state.huts[hut].wood.0 += poles;
}

/// `id` sets to work on a shelter where they stand: one they promised to help with, or their own,
/// which they put up, make better or mend.
/// Returns which, and for how many minutes there is work, shared with whoever is at it already.
pub(crate) fn begin_work(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    mends: bool,
) -> Option<(usize, i64)> {
    let promised = roof_of(state, id, minute)
        .help_at
        .is_some_and(|at| at == state.foragers[id].position);
    let hut = if promised {
        state.foragers[id].helps?.hut
    } else {
        let roof = if mends {
            mend_of(state, id, minute)
        } else {
            roof_of(state, id, minute)
        };
        let hut = match roof.hut {
            Some(hut) if roof.begun => hut,
            _ if mends => begin_mending(state, id, minute)?,
            _ => begin_frame(state, id, minute)?,
        };
        bring_parts(state, id, hut);
        hut
    };
    let pace = |p: usize| state.foragers[p].skills.build_pace;
    let together = pace(id)
        + others_at_work(state, hut, id)
            .map(|(o, _)| pace(o))
            .sum::<i32>();
    let ready = ready_minutes(state, hut, id, minute);
    Some((hut, at_pace(ready, together)))
}

/// Credits what `id` did in `minutes` at the frame of `hut`, and pays them if they were promised
/// food for it. Returns who else should look up, as there is no more for them to do.
pub(crate) fn work_on_frame(
    state: &mut ValleyState,
    id: usize,
    hut: usize,
    minutes: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> Vec<usize> {
    let help = state.foragers[id].helps.filter(|help| help.hut == hut);
    if let Some(help) = help {
        thank(state, id, help, minutes, minute, events);
    }
    work_teaches(state, id, hut, minute, events);
    let since = Minute(minute.0 - minutes);
    let done = done_at(since, minute, state.foragers[id].skills.build_pace);
    let left = state.huts[hut].workable(&state.config).max(0);
    let frame = &mut state.huts[hut];
    frame.worked_minutes += done.min(left);
    if frame.unfinished() && frame.worked_minutes >= frame.frame_minutes(&state.config) {
        frame.sleeps = frame.planned;
        frame.worked_minutes = 0;
        if let Some(work) = frame.mending.take() {
            frame.renewed.add(work.lacked);
            events.push(ValleyEvent::Mended(MendedEvent {
                minute,
                forager_id: id,
                hut_id: hut,
            }));
        } else if frame.improving() {
            frame.tier = frame.becomes;
            if frame.tier == Tier::PostHouse {
                frame.begun_minute = minute;
                // The poles and bark of the hut are in it now, but not its old ties and leaves.
                let ties = frame.parts(&state.config).ties;
                state.totals.cord.ties_gone += i64::from(frame.ties.0 - ties.0);
                state.totals.rotted_leaves += i64::from(frame.leaves.0);
                state.totals.rotted_bracken += i64::from(frame.bracken.0);
                frame.ties = ties;
                frame.worn.ties = Cm(0);
                (frame.leaves, frame.bracken) = (Kg::ZERO, Kg::ZERO);
            }
            events.push(ValleyEvent::Better(BetterEvent {
                minute,
                forager_id: id,
                hut_id: hut,
                tier: frame.tier,
                sleeps: frame.sleeps,
            }));
        } else {
            let (hearth, position) = (frame.hearth, frame.position);
            settle_places(state, hearth);
            events.push(ValleyEvent::Built(BuiltEvent {
                minute,
                forager_id: id,
                what: Structure::Hut,
                position,
            }));
        }
    }
    if ready_minutes(state, hut, id, minute) > 0 {
        return Vec::new();
    }
    if help.is_some() {
        state.foragers[id].helps = None;
    }
    others_at_work(state, hut, id).map(|(o, _)| o).collect()
}

/// Settles `minutes` of help: in food from the store of the builder's household and their hands, or in goodwill. What the
/// builder cannot pay they owe.
fn thank(
    state: &mut ValleyState,
    helper: usize,
    help: Help,
    minutes: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let due = minutes * i64::from(help.kcal_per_hour) / 60;
    let mut paid = 0;
    if due > 0 && state.foragers[help.owner].alive {
        let keeper = state.foragers[help.owner].household;
        let store = &mut state.foragers[keeper].store;
        let from_store = take_oldest(store, due);
        *store = from_store.rest;
        let owner = &mut state.foragers[help.owner];
        paid = from_store.taken_kcal;
        let mut lots = from_store.taken;
        if paid < due && at_hearth(owner) {
            let from_hand = take_oldest(&owner.carried, due - paid);
            owner.carried = from_hand.rest;
            paid += from_hand.taken_kcal;
            lots.extend(from_hand.taken);
        }
        let person = &mut state.foragers[helper];
        person.carried = add_lots(&person.carried, &lots);
        if paid > 0 {
            events.push(ValleyEvent::HelpPaid(HelpPaidEvent {
                minute,
                helper_id: helper,
                builder_id: help.owner,
                kcal: paid,
                minutes,
            }));
        }
    }
    let owed = if due > 0 {
        minutes * (due - paid) / due
    } else if help.kcal_per_hour == 0 {
        minutes
    } else {
        0
    };
    if owed == 0 {
        return;
    }
    let cap = state.config.ties_remembered as usize;
    for (one, other, credit) in [(helper, help.owner, owed), (help.owner, helper, -owed)] {
        let ties = &mut state.foragers[one].ties;
        let held = tie_of(ties, other);
        let credit = held.credit + credit;
        put_tie(ties, cap, other, Tie { credit, ..held });
    }
}

/// Work that can wait while a neighbour gets a roof over their head.
const fn can_wait(kind: TaskKind, reason: ActionReason) -> bool {
    matches!(
        reason,
        ActionReason::Satiated
            | ActionReason::OutForAWalk
            | ActionReason::Visiting
            | ActionReason::Exploring
            | ActionReason::GoingHomeToRest
            | ActionReason::GoingToSwim
            | ActionReason::Swimming
            | ActionReason::Practising
            | ActionReason::GoingHomeToPractise
            | ActionReason::FetchingAStoneToPractise
            | ActionReason::GoingToBuildATrap
            | ActionReason::GoingToSet(_)
            | ActionReason::Making(_)
            | ActionReason::GatheringNutsForTheStore
            | ActionReason::GatheringAcorns
            | ActionReason::FishingToDry
            | ActionReason::ScrapingASkin
            | ActionReason::SofteningASkin
            | ActionReason::MakingClothes(_)
    ) || matches!(kind, TaskKind::Store)
}

/// `owner`, at work on their shelter, asks `other` to lend a hand. They do it for nothing for those
/// they owe or trust, and else for the food they would have found in that time, which the builder
/// gives as long as their own time is worth more. Returns whether they agreed.
pub(crate) fn ask_for_help(
    state: &mut ValleyState,
    owner: usize,
    other: usize,
    hut: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> bool {
    let config = &state.config;
    let (from, to) = (&state.foragers[other], &state.foragers[owner]);
    let free = from.alive
        && from.hearth != to.hearth
        && from.helps.is_none()
        && from.nature.work_per_mille.0 >= 1_000
        && from.hut_id.is_some()
        && from.move_to.is_none()
        && !(from.hungry || from.thirsty || from.short_of_wood)
        && from
            .task
            .as_ref()
            .is_none_or(|t| can_wait(t.kind, t.reason));
    let work = ceil_div(i128::from(ready_minutes(state, hut, other, minute)), 2);
    if !free || work == 0 {
        return false;
    }
    let kin = closeness(&state.foragers, from, to);
    let tie = tie_of(&from.ties, owner);
    // They can see what it will take of them.
    let after = Tie {
        credit: tie.credit + work,
        ..tie
    };
    let kcal_per_hour = if goodwill_covers(config, from.nature.give_goodwill_per_mille, after, kin)
    {
        0
    } else {
        let price = from.skills.forage_rate;
        let due = work * i64::from(price) / 60;
        if price <= 0
            || to.hungry
            || price >= to.skills.forage_rate
            || ready_kcal(&state.foragers[to.household].store) + ready_kcal(&to.carried) < due
        {
            return false;
        }
        price
    };
    state.foragers[other].helps = Some(Help {
        hut,
        owner,
        kcal_per_hour,
    });
    events.push(ValleyEvent::Help(HelpEvent {
        minute,
        helper_id: other,
        builder_id: owner,
        hut_id: hut,
        kcal_per_hour,
    }));
    true
}

/// Forgets a promise once there is nothing left to do for it.
pub(crate) fn drop_help(state: &mut ValleyState, id: usize) {
    if let Some(help) = state.foragers[id].helps
        && state.huts[help.hut].workable(&state.config) <= 0
    {
        state.foragers[id].helps = None;
    }
}

/// Two households of a camp who both do without a roof put up one between them, or one moves in
/// under a roof with places to spare, when that is less work than another shelter and all of the
/// grown ones would do that much for each other. Returns who moved to another hearth.
pub(crate) fn share_a_roof(state: &mut ValleyState, id: usize, minute: Minute) -> Vec<usize> {
    let person = &state.foragers[id];
    let hearth = person.hearth;
    let walks = |p: &Forager| can_walk(&state.config, p);
    if person.group_id.is_none() || person.hut_id.is_some() || !walks(person) {
        return Vec::new();
    }
    let talk_sq = i64::from(state.config.talk_radius_cm.0).pow(2);
    let near = |p: &&Forager| {
        let at = position_at_map(&state.route_paths, p.position, p.task.as_ref(), minute);
        distance_sq(at, person.position) as i64 <= talk_sq
    };
    let mut others: Vec<PointCm> = Vec::new();
    for o in state.foragers.iter().filter(|o| {
        o.alive && o.group_id == person.group_id && o.hearth != hearth && grown(state, o, minute)
    }) {
        if !others.contains(&o.hearth) && near(&o) {
            others.push(o.hearth);
        }
    }
    let Some((other, moves)) = others
        .into_iter()
        .find_map(|other| Some((other, which_moves(state, hearth, other, minute)?)))
    else {
        return Vec::new();
    };
    let to = if moves == hearth { other } else { hearth };
    let mut movers = Vec::new();
    for p in state
        .foragers
        .iter_mut()
        .filter(|p| p.alive && p.hearth == moves)
    {
        p.hearth = to;
        movers.push(p.id);
    }
    settle_places(state, to);
    movers
}

/// Whether someone has a say in where they live.
fn grown(state: &ValleyState, person: &Forager, minute: Minute) -> bool {
    age_milli(&state.config, person.birth_minute, minute) >= state.config.pair_from_years * 1_000
}

/// Which of two hearths would move to the other to sleep under one roof, if either would.
fn which_moves(
    state: &ValleyState,
    mine: PointCm,
    other: PointCm,
    minute: Minute,
) -> Option<PointCm> {
    let config = &state.config;
    let home = |hearth: PointCm| {
        state
            .foragers
            .iter()
            .filter(move |p| p.alive && p.hearth == hearth)
    };
    let sleepers = |hearth: PointCm| home(hearth).filter(|p| can_walk(config, p)).count() as i32;
    let bare = |hearth: PointCm| {
        !state
            .huts
            .iter()
            .any(|hut| hut.hearth == hearth && hut.stands())
    };
    let (guests, hosts) = (sleepers(mine), sleepers(other));
    let moving = |p: &Forager| p.move_to.is_some() || p.on_the_move;
    if guests + hosts > MOST_SLEEPERS || !bare(mine) || home(mine).chain(home(other)).any(moving) {
        return None;
    }
    let knows = || {
        home(mine)
            .chain(home(other))
            .any(|p| knows(p, Tier::LeanTo))
    };
    let work = |sleepers: i32| shelter_minutes(config, sleepers);
    let rebuild = |hearth: PointCm| -> i64 {
        home(hearth)
            .map(|p| {
                p.larder
                    .rebuild_minutes(config, p.skills.wood_rate, |what| {
                        gear_minutes(config, &Gear::default(), Job::Build(what), minute)
                    })
            })
            .sum()
    };
    let places: i32 = state
        .huts
        .iter()
        .filter(|hut| hut.hearth == other)
        .map(|hut| hut.sleeps)
        .sum();
    // Whoever would have the least to build again goes to live with the other.
    let (moves, saves) = if places >= guests + hosts {
        (mine, work(guests))
    } else if bare(other) && knows() {
        let saves = work(guests) + work(hosts) - work(guests + hosts);
        if rebuild(mine) <= rebuild(other) {
            (mine, saves)
        } else {
            (other, saves)
        }
    } else {
        return None;
    };
    if saves <= rebuild(moves) {
        return None;
    }
    let share = work(guests + hosts) / 2;
    let would = |from: &Forager, to: &Forager| {
        let held = tie_of(&from.ties, to.id);
        let after = Tie {
            credit: held.credit + share,
            ..held
        };
        let kin = closeness(&state.foragers, from, to);
        goodwill_covers(config, from.nature.give_goodwill_per_mille, after, kin)
            && (from.partner_id == Some(to.id) || !keeps_apart(config, from))
    };
    home(mine)
        .filter(|p| grown(state, p, minute))
        .all(|a| {
            home(other)
                .filter(|p| grown(state, p, minute))
                .all(|b| would(a, b) && would(b, a))
        })
        .then_some(moves)
}

/// Whether someone would rather sleep on their own, as they keep away from a busy fire.
fn keeps_apart(config: &ValleyConfig, person: &Forager) -> bool {
    trait_factor(config.extraversion_rule, person.nature.traits.extraversion) <= QUIET
}

/// Work in a whole shelter for someone who gathers at the usual pace.
pub(crate) fn shelter_minutes(config: &ValleyConfig, sleepers: i32) -> i64 {
    let hours = |amount: i32, rate: i32| i64::from(amount) * 60 / i64::from(rate.max(1));
    let leaves = hut_leaves(config, sleepers).0;
    hut_minutes(config, sleepers)
        + hours(hut_wood(config, sleepers).0, config.wood_per_hour.0)
        + i64::from(hut_ties(config, sleepers).0 / config.strip_cm_per_minute.0)
        + hours(leaves, config.leaf_kg_per_hour.0)
        + hours(leaves, config.leaf_lay_kg_per_hour.0)
}

/// Work in a whole shelter of this kind for someone who gathers at the usual pace.
pub(crate) fn whole_minutes(config: &ValleyConfig, tier: Tier, sleepers: i32) -> i64 {
    let (first, all) = (
        parts(config, Tier::LeanTo, sleepers),
        parts(config, tier, sleepers),
    );
    shelter_minutes(config, sleepers) + all.minutes - first.minutes
        + i64::from(all.wood.0 - first.wood.0) * 60 / i64::from(config.wood_per_hour.0.max(1))
        + i64::from((all.bark.0 + all.ties.0 - first.ties.0) / config.strip_cm_per_minute.0)
        + i64::from(all.logs) * config.log_chop_minutes.0
}

/// Lays down what `id` carries for a shelter that takes no more of it.
pub(crate) fn drop_parts(state: &mut ValleyState, id: usize) {
    let person = &mut state.foragers[id];
    state.totals.cord.strips_lost += i64::from(person.bark.0);
    state.totals.rotted_logs += i64::from(person.log);
    person.bark = Cm(0);
    person.log = 0;
}

/// Midnight pass: shelters wear, those whose frame has rotted through come down, shelters nobody lives at are
/// given up, and the places in the others go to whoever needs them now.
pub(crate) fn weather_huts(state: &mut ValleyState, minute: Minute, events: &mut Vec<ValleyEvent>) {
    let mut hearths = Vec::new();
    for hut in 0..state.huts.len() {
        let old = &state.huts[hut];
        if old.stands() && !hearths.contains(&old.hearth) {
            hearths.push(old.hearth);
        }
        if old.stands() || old.fallen.is_some() {
            weather(state, hut, minute, events);
        }
    }
    for hearth in hearths {
        let builder = |hut: &&Hut| hut.hearth == hearth;
        let who = state.huts.iter().find(builder).map_or(0, |h| h.builder_id);
        settle_places(state, hearth);
        leave_if_empty(state, hearth, who, minute, events);
    }
}
