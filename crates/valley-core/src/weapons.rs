//! Spears, bows and arrows, as things that people make, throw or shoot, lose and break. What a throw
//! does is worked out in `shots.rs`; this keeps count of the things themselves and of the throws and
//! shots of the last day.
//!
//! What people have to know, and what each needs first: making a spear (`think_of_spears`, nothing);
//! hunting deer (`hunting::think_of_hunting`, spears); making a bow and making arrows for it
//! (`think_of_bows`, hunting, then bows); and shooting (`learn_to_shoot`, a bow and an arrow in the
//! hand). Whoever sees any of it at home knows it too (`show_weapons`).

use crate::clock::{WakeEntry, WakeKind, WakePhase};
use crate::config::ValleyConfig;
use crate::cord::{Job, cut, tie_up};
use crate::engine::ValleyState;
use crate::food::{FoodKind, FoodLot, add_lots};
use crate::forager::hunt::practice_range;
use crate::geometry::distance;
use crate::hares::Hare;
use crate::hunting::{HuntNews, Trail, Way, aim, by_them};
use crate::rng::{RngStream, StreamKind};
use crate::shots::{Mark, Missile, Part, Release, Shot, Struck, is_there, settle};
use crate::tasks::{ActionReason, TaskKind};
use crate::units::{Kcal, MINUTES_PER_DAY, Minute, PointCm};
use crate::wounds::wound;

const MINUTE_CS: i64 = 6_000;
/// Records are kept this long for looking at again.
const LOG_CS: i64 = MINUTES_PER_DAY * MINUTE_CS;
/// Nobody looks for a spear any more that has lain about for so long.
const LIES_MINUTES: i64 = 5 * MINUTES_PER_DAY;
/// The share of throws in percent that break a wooden spear, by what it hits. Estimates.
const SPEAR_BREAKS: Breaks = Breaks {
    on_wood: 10,
    on_bone: 25,
    on_ground: 1,
};
/// The same for an arrow without a stone tip, as thick as a little finger.
const ARROW_BREAKS: Breaks = Breaks {
    on_wood: 20,
    on_bone: 40,
    on_ground: 3,
};
/// The share of arrows that miss an animal and that nobody finds again in the undergrowth, in
/// percent. Young Ache lose several on a hunt; the share is an estimate.
const ARROWS_HIDE: u32 = 20;

struct Breaks {
    on_wood: u32,
    on_bone: u32,
    on_ground: u32,
}

/// What somebody has to hunt with, and what they know of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Weapons {
    /// Whether they have hit on the idea of a spear, or seen one.
    pub knows_spears: bool,
    pub spears: i32,
    /// Hazel poles that are cut and not yet a spear.
    pub poles: i32,
    /// Minutes of work done on what they are making, for each `Craft`.
    pub worked: [i64; 6],
    /// Spears they have thrown in their life.
    pub thrown: i64,
    /// Throws and shots at a mark today.
    pub practised: i32,
    /// Whether they know of a bow, of arrows for it, and how to shoot.
    pub knows_bows: bool,
    pub knows_arrows: bool,
    pub knows_shooting: bool,
    pub bows: i32,
    /// Hazel stems that are cut and not yet a bow.
    pub staves: i32,
    pub arrows: i32,
    /// Straight shoots that are cut and not yet an arrow.
    pub shafts: i32,
    /// Arrows they have shot in their life.
    pub shot: i64,
}

/// What people shape out of hazel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Craft {
    Pole,
    Spear,
    Stave,
    Bow,
    Shafts,
    Arrow,
}

/// Shoots that somebody cuts at once.
const BUNDLE: i32 = 6;

impl Craft {
    pub const fn of(reason: ActionReason) -> Option<Self> {
        Some(match reason {
            ActionReason::CuttingAPole => Self::Pole,
            ActionReason::MakingASpear => Self::Spear,
            ActionReason::CuttingAStave => Self::Stave,
            ActionReason::MakingABow => Self::Bow,
            ActionReason::CuttingShafts => Self::Shafts,
            ActionReason::MakingAnArrow => Self::Arrow,
            _ => return None,
        })
    }

    /// The work in one.
    pub const fn minutes(self, config: &ValleyConfig) -> i64 {
        match self {
            Self::Pole => config.pole_minutes.0,
            Self::Spear => config.spear_minutes.0,
            Self::Stave => config.stave_minutes.0,
            Self::Bow => config.bow_minutes.0,
            Self::Shafts => config.shaft_minutes.0 * BUNDLE as i64,
            Self::Arrow => config.arrow_minutes.0,
        }
    }

    /// Whether the wood is turned over the fire, to harden the point or to straighten the shaft.
    pub(crate) const fn takes_fire(self) -> bool {
        matches!(self, Self::Spear | Self::Arrow)
    }

    /// One in how many minutes of work wears a flake down. The rest go on turning a point over the
    /// fire and scraping off the char, or on bending a bow to see where it is still too stiff.
    const fn cuts_one_in(self) -> i64 {
        match self {
            Self::Pole | Self::Stave | Self::Shafts => 1,
            Self::Spear | Self::Arrow => 2,
            Self::Bow => 3,
        }
    }
}

/// A spear or an arrow that lies or sticks where it came down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lying {
    pub id: u32,
    pub owner: usize,
    pub missile: Missile,
    pub at: PointCm,
    /// Where it was thrown from, and how high it sticks in a tree.
    pub from: PointCm,
    pub up: i64,
    pub since: Minute,
    /// It lies under leaves or grass, and its owner does not see it.
    pub hidden: bool,
}

/// What became of all the spears or arrows there have been.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tally {
    pub made: i64,
    pub thrown: i64,
    /// Throws at animals, and those that hit one.
    pub at_animals: i64,
    pub hits: i64,
    pub broken: i64,
    pub lost: i64,
}

/// A hare that was hit and lies where it fell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadHare {
    /// The hare as it lived.
    pub hare: Hare,
    pub at: PointCm,
    pub grams: i32,
    pub died: Minute,
    pub owner: usize,
    /// What it was hit with.
    pub missile: Missile,
}

impl DeadHare {
    pub fn meat(&self, config: &ValleyConfig) -> FoodLot {
        let kcal = config.hare_kcal.0 * self.grams / config.hare_grams;
        FoodLot::new(FoodKind::Hare, Kcal(kcal), self.died)
    }
}

/// All that has been thrown or lies about in the valley.
#[derive(Debug, Clone, Default)]
pub struct Arms {
    /// Let go in this minute, and not yet worked out.
    pub pending: Vec<Release>,
    /// The throws of the last day, in the order in which they were made.
    pub log: Vec<Shot>,
    pub lying: Vec<Lying>,
    pub next_id: u32,
    pub tally: [Tally; 2],
    pub poles_cut: i64,
    /// Bows made, broken and lost.
    pub bows: Tally,
    pub staves_cut: i64,
    pub shafts_cut: i64,
    pub hares: Vec<DeadHare>,
    /// Hares hit so far, and those that rotted or were left.
    pub hares_hit: i64,
    pub hares_skinned: i64,
    pub hares_rotted: i64,
}

impl Arms {
    pub fn of(&self, missile: Missile) -> &Tally {
        &self.tally[missile as usize]
    }

    pub fn of_mut(&mut self, missile: Missile) -> &mut Tally {
        &mut self.tally[missile as usize]
    }

    /// Feeds everything that can differ between two runs to a digest.
    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        for t in self.tally.iter().chain([&self.bows]) {
            for v in [t.made, t.thrown, t.at_animals, t.hits, t.broken, t.lost] {
                write(v);
            }
        }
        write(self.poles_cut);
        write(self.staves_cut);
        write(self.shafts_cut);
        write(self.hares_hit);
        write(self.hares_skinned);
        for l in &self.lying {
            write(i64::from(l.id));
            write(i64::from(l.at.x.0));
            write(i64::from(l.at.y.0));
        }
    }
}

impl Weapons {
    pub(crate) fn held(&mut self, missile: Missile) -> &mut i32 {
        match missile {
            Missile::Spear => &mut self.spears,
            Missile::Arrow => &mut self.arrows,
        }
    }

    /// How many they have let go of in their life.
    fn practice(&mut self, missile: Missile) -> &mut i64 {
        match missile {
            Missile::Spear => &mut self.thrown,
            Missile::Arrow => &mut self.shot,
        }
    }

    /// What they hunt with. Whoever has shot all their arrows looks for those, unless they have a
    /// spear.
    pub const fn hunts_with(&self) -> Missile {
        if self.knows_shooting && self.bows > 0 && (self.arrows > 0 || self.spears == 0) {
            Missile::Arrow
        } else {
            Missile::Spear
        }
    }

    /// Whether they have something in their hands to hunt with.
    pub const fn is_armed(&self) -> bool {
        match self.hunts_with() {
            Missile::Spear => self.spears > 0,
            Missile::Arrow => self.arrows > 0,
        }
    }
}

/// Somebody lets go of a spear at a hundredth of a second of the minute that has begun.
pub fn let_go(state: &mut ValleyState, id: usize, cs: i64, missile: Missile, mark: Mark) {
    let config = &state.config;
    let person = &mut state.foragers[id];
    let held = person.weapons.held(missile);
    assert!(*held > 0, "nobody throws what they do not have");
    *held -= 1;
    // Hunger and lack of sleep make a hand less sure.
    let tired =
        1_000 + person.hunger_per_mille(config) / 2 + if person.short_of_sleep { 200 } else { 0 };
    let practice = person.weapons.practice(missile);
    let off = missile.off(*practice) * tired / 1_000;
    *practice += 1;
    let from = person.position;
    let minute = Minute(cs.div_euclid(MINUTE_CS));
    let arms = &mut state.arms;
    arms.of_mut(missile).thrown += 1;
    arms.of_mut(missile).at_animals += i64::from(!matches!(mark, Mark::Place(_)));
    let first = arms
        .pending
        .iter()
        .all(|r| r.cs.div_euclid(MINUTE_CS) != minute.0);
    arms.pending.push(Release {
        who: id,
        cs,
        missile,
        from,
        mark,
        off,
    });
    if first {
        state
            .queue
            .schedule(WakeEntry::new(minute, WakePhase::Shots, 0, WakeKind::Shots));
    }
}

/// Works out all throws of a minute, in the order in which they were let go.
pub(crate) fn settle_shots(state: &mut ValleyState, minute: Minute) {
    let due = |r: &Release| r.cs.div_euclid(MINUTE_CS) <= minute.0;
    let (mut now, later) = std::mem::take(&mut state.arms.pending)
        .into_iter()
        .partition::<Vec<_>, _>(due);
    state.arms.pending = later;
    now.sort_by_key(|r| (r.cs, r.who));
    for release in &now {
        if !is_there(state, release.mark, release.cs) {
            keep(state, release);
            continue;
        }
        let mut shot = settle(state, release);
        shot.broke = land(state, &shot);
        state.arms.log.push(shot);
    }
}

/// The animal is dead or gone before the arm comes forward, and what was to fly stays in the hand.
fn keep(state: &mut ValleyState, release: &Release) {
    let weapons = &mut state.foragers[release.who].weapons;
    *weapons.held(release.missile) += 1;
    *weapons.practice(release.missile) -= 1;
    let tally = state.arms.of_mut(release.missile);
    tally.thrown -= 1;
    tally.at_animals -= 1;
}

/// What a throw leaves behind: a hit animal, and the spear itself. Returns whether that broke.
fn land(state: &mut ValleyState, shot: &Shot) -> bool {
    let minute = Minute(shot.lands.div_euclid(MINUTE_CS));
    let mut rng = RngStream::for_substream(
        state.config.seed,
        StreamKind::Breaks {
            cs: shot.cs,
            forager_id: shot.who as u32,
        },
    );
    let of = match shot.missile {
        Missile::Spear => SPEAR_BREAKS,
        Missile::Arrow => ARROW_BREAKS,
    };
    let breaks = match shot.hit {
        Struck::Ground => of.on_ground,
        Struck::Tree { .. } => of.on_wood,
        Struck::Animal { part, .. } => match part {
            Part::Shoulder | Part::Head | Part::Leg => of.on_bone,
            _ => of.on_wood,
        },
    };
    if let Struck::Animal { mark, part } = shot.hit {
        state.arms.of_mut(shot.missile).hits += 1;
        match mark {
            Mark::Deer(deer) => {
                wound(
                    state,
                    deer,
                    shot.lands,
                    part,
                    shot.who,
                    shot.missile,
                    shot.from,
                );
                let hunting = &mut state.foragers[shot.who].hunting;
                hunting.hit_with = hunting.with;
                let trail = &mut hunting.trail;
                if trail.as_ref().is_none_or(|t| t.deer != deer) {
                    *trail = Some(Trail::new(deer, part, shot.lands, shot.to));
                }
            }
            Mark::Hare(id) => {
                let i = state.hares.list.iter().position(|h| h.id == id);
                let hare = state.hares.list.remove(i.expect("the hare that was hit"));
                state.arms.hares_hit += 1;
                state.arms.hares.push(DeadHare {
                    at: shot.to,
                    grams: hare.grams(&state.config, minute),
                    hare,
                    died: minute,
                    owner: shot.who,
                    missile: shot.missile,
                });
            }
            Mark::Place(_) => {}
        }
    }
    let arms = &mut state.arms;
    if rng.int(100) < breaks {
        arms.of_mut(shot.missile).broken += 1;
        return true;
    }
    arms.lying.push(Lying {
        id: arms.next_id,
        owner: shot.who,
        missile: shot.missile,
        at: shot.to,
        from: shot.from,
        // It drops out of an animal.
        up: match shot.hit {
            Struck::Tree { .. } => shot.end_up.max(1),
            _ => 0,
        },
        since: minute,
        // At home the ground is trodden bare.
        hidden: shot.missile == Missile::Arrow
            && shot.hit == Struck::Ground
            && !matches!(shot.mark, Mark::Place(_))
            && rng.int(100) < ARROWS_HIDE,
    });
    arms.next_id += 1;
    false
}

/// Every hour: old records and what nobody looks for any more are dropped, and dead hares rot.
pub(crate) fn age_arms(state: &mut ValleyState, minute: Minute) {
    let config = &state.config;
    let arms = &mut state.arms;
    arms.log.retain(|s| s.cs > minute.0 * MINUTE_CS - LOG_CS);
    let gone = |l: &Lying| minute.0 - l.since.0 > LIES_MINUTES;
    for l in arms.lying.iter().filter(|l| gone(l)) {
        arms.tally[l.missile as usize].lost += 1;
    }
    arms.lying.retain(|l| !gone(l));
    let before = arms.hares.len();
    arms.hares
        .retain(|h| !crate::food::spoiled_by(config, &h.meat(config), minute));
    arms.hares_rotted += (before - arms.hares.len()) as i64;
    if minute.0.rem_euclid(MINUTES_PER_DAY) == 0 {
        for p in &mut state.foragers {
            p.weapons.practised = 0;
        }
    }
}

/// Work that somebody does with wood and that may bring them to a pointed pole.
const fn is_woodwork(kind: TaskKind) -> bool {
    matches!(
        kind,
        TaskKind::Trap | TaskKind::Build | TaskKind::Cut | TaskKind::Make | TaskKind::Strip
    )
}

/// Whether somebody hits on the idea of a spear after `minutes` of some work.
pub(crate) fn think_of_spears(
    state: &mut ValleyState,
    id: usize,
    kind: TaskKind,
    minutes: i64,
    minute: Minute,
) -> bool {
    let person = &mut state.foragers[id];
    if person.weapons.knows_spears || !is_woodwork(kind) || person.nature.work_per_mille.0 < 1_000 {
        return false;
    }
    let mut rng = RngStream::for_substream(
        state.config.seed,
        StreamKind::HuntIdea {
            minute,
            forager_id: id as u32,
        },
    );
    let often = i64::from(state.config.spear_idea_per_mille.0)
        * i64::from(person.nature.openness_invent.0)
        * minutes;
    person.weapons.knows_spears = rng.chance_in(often.max(0) as u64, 60_000_000);
    person.weapons.knows_spears
}

/// Whether somebody who hunts hits on the idea of a bow after `minutes` with springy wood or cord in
/// their hands, or somebody who knows of bows on that of arrows for them.
pub(crate) fn think_of_bows(
    state: &mut ValleyState,
    id: usize,
    kind: TaskKind,
    minutes: i64,
    minute: Minute,
) -> Option<HuntNews> {
    let person = &mut state.foragers[id];
    let weapons = &mut person.weapons;
    let at_it = is_woodwork(kind) || matches!(kind, TaskKind::Twist | TaskKind::Shape);
    let hunts = weapons.knows_spears && person.hunting.knows;
    if !at_it || !hunts || weapons.knows_arrows || person.nature.work_per_mille.0 < 1_000 {
        return None;
    }
    let (often, knows, news) = if weapons.knows_bows {
        let often = state.config.arrow_idea_per_mille;
        (often, &mut weapons.knows_arrows, HuntNews::ThoughtOfArrows)
    } else {
        let often = state.config.bow_idea_per_mille;
        (often, &mut weapons.knows_bows, HuntNews::ThoughtOfABow)
    };
    let mut rng = RngStream::for_substream(
        state.config.seed,
        StreamKind::BowIdea {
            minute,
            forager_id: id as u32,
        },
    );
    let often = i64::from(often.0) * i64::from(person.nature.openness_invent.0) * minutes;
    *knows = rng.chance_in(often.max(0) as u64, 60_000_000);
    knows.then_some(news)
}

/// Grown people at their hearth see how the things are made that others have there, and how somebody
/// shoots who can.
pub(crate) fn show_weapons(state: &mut ValleyState, id: usize) {
    let has = &state.foragers[id].weapons;
    let (spears, bows, arrows) = (has.spears > 0, has.bows > 0, has.arrows > 0);
    let shoots = bows && arrows && has.knows_shooting;
    if !spears && !bows && !arrows {
        return;
    }
    for i in 0..state.foragers.len() {
        if by_them(&state.foragers[id], &state.foragers[i]) {
            let sees = &mut state.foragers[i].weapons;
            sees.knows_spears |= spears;
            sees.knows_bows |= bows;
            sees.knows_arrows |= arrows;
            sees.knows_shooting |= shoots;
        }
    }
}

/// Minutes left of what somebody makes.
pub(crate) fn making_left(state: &ValleyState, id: usize, craft: Craft) -> i64 {
    (craft.minutes(&state.config) - state.foragers[id].weapons.worked[craft as usize]).max(1)
}

/// Minutes of work on something until the flakes that somebody has are blunt.
pub(crate) fn edge_lasts(state: &ValleyState, id: usize, craft: Craft) -> i64 {
    let person = &state.foragers[id];
    let worked = person.weapons.worked[craft as usize];
    let n = craft.cuts_one_in();
    person.gear.edge_minutes(&state.config) * n - worked % n
}

/// Works on something for some minutes. Returns what there is to tell when it is done.
pub(crate) fn make_weapon(
    state: &mut ValleyState,
    id: usize,
    craft: Craft,
    minutes: i64,
) -> Option<HuntNews> {
    let done = minutes >= making_left(state, id, craft);
    let (n, worked) = (
        craft.cuts_one_in(),
        state.foragers[id].weapons.worked[craft as usize],
    );
    cut(state, id, (worked + minutes) / n - worked / n);
    let weapons = &mut state.foragers[id].weapons;
    let worked = &mut weapons.worked[craft as usize];
    if !done {
        *worked += minutes;
        return None;
    }
    *worked = 0;
    let arms = &mut state.arms;
    match craft {
        Craft::Pole => {
            weapons.poles += 1;
            arms.poles_cut += 1;
            None
        }
        Craft::Stave => {
            weapons.staves += 1;
            arms.staves_cut += 1;
            None
        }
        Craft::Shafts => {
            weapons.shafts += BUNDLE;
            arms.shafts_cut += i64::from(BUNDLE);
            None
        }
        Craft::Spear => {
            weapons.poles -= 1;
            weapons.spears += 1;
            arms.of_mut(Missile::Spear).made += 1;
            Some(HuntNews::MadeASpear)
        }
        Craft::Arrow => {
            weapons.shafts -= 1;
            weapons.arrows += 1;
            arms.of_mut(Missile::Arrow).made += 1;
            Some(HuntNews::MadeAnArrow)
        }
        Craft::Bow => {
            weapons.staves -= 1;
            weapons.bows += 1;
            arms.bows.made += 1;
            tie_up(state, id, Job::Bow);
            // As with an axe, the string stays with the bow wherever that ends up.
            state.totals.cord.ties_gone += i64::from(state.config.bow_cord_cm.0);
            Some(HuntNews::MadeABow)
        }
    }
}

/// Somebody picks up what is theirs where they stand.
pub(crate) fn pick_up(state: &mut ValleyState, id: usize) {
    let here = state.foragers[id].position;
    let arms = &mut state.arms;
    let weapons = &mut state.foragers[id].weapons;
    arms.lying.retain(|l| {
        let theirs = l.owner == id && l.at == here && !l.hidden;
        if theirs {
            *weapons.held(l.missile) += 1;
        }
        !theirs
    });
}

/// Whether the bow breaks as somebody draws it for some shots.
fn bow_breaks(state: &mut ValleyState, id: usize, minute: Minute, shots: i32) -> bool {
    let mut rng = RngStream::for_substream(
        state.config.seed,
        StreamKind::Breaks {
            cs: minute.0 * MINUTE_CS,
            forager_id: id as u32,
        },
    );
    let breaks = rng.chance_in(shots as u64, state.config.bow_lasts_shots as u64);
    if breaks {
        state.foragers[id].weapons.bows -= 1;
        state.arms.bows.broken += 1;
    }
    breaks
}

/// Somebody throws or shoots at the animal before them, or some of what they have at a mark on the
/// ground. Returns what there is to tell.
pub(crate) fn throw(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    reason: ActionReason,
) -> Option<HuntNews> {
    let shoots = matches!(
        reason,
        ActionReason::ShootingAnArrow | ActionReason::PractisingShooting
    );
    let missile = if shoots {
        Missile::Arrow
    } else {
        Missile::Spear
    };
    if reason.is_hunting() {
        let (mark, cs) = aim(state, id, minute)?;
        if shoots && bow_breaks(state, id, minute, 1) {
            return Some(HuntNews::BrokeABow);
        }
        let_go(state, id, cs, missile, mark);
        return None;
    }
    let person = &mut state.foragers[id];
    let here = person.position;
    let [near, far] = practice_range(&state.nav, person)?;
    let mark = if distance(here, near).0 > distance(here, far).0 {
        near
    } else {
        far
    };
    let throws = (*person.weapons.held(missile)).min(4);
    if shoots && bow_breaks(state, id, minute, throws) {
        return Some(HuntNews::BrokeABow);
    }
    let weapons = &mut state.foragers[id].weapons;
    weapons.practised += throws;
    let learns = shoots && learn_to_shoot(weapons);
    for i in 0..i64::from(throws) {
        let cs = minute.0 * MINUTE_CS + 300 + i * 1_200;
        let_go(state, id, cs, missile, Mark::Place(mark));
    }
    learns.then_some(HuntNews::LearnedToShoot)
}

/// Somebody with a bow and arrows tries them at a mark. Returns whether that is new to them.
fn learn_to_shoot(weapons: &mut Weapons) -> bool {
    !std::mem::replace(&mut weapons.knows_shooting, true)
}

/// Somebody has skinned the hare that they hit and that lies here.
pub(crate) fn skin_hare(state: &mut ValleyState, id: usize, minute: Minute) -> i64 {
    let here = state.foragers[id].position;
    let own = |h: &DeadHare| h.owner == id && h.at == here;
    let Some(i) = state.arms.hares.iter().position(own) else {
        return 0;
    };
    let hare = state.arms.hares.remove(i);
    let meat = hare.meat(&state.config);
    state.arms.hares_skinned += 1;
    cut(state, id, state.config.skin_hare_minutes.0);
    let person = &mut state.foragers[id];
    person.carried = add_lots(&person.carried, &[meat]);
    person.skins.fresh.push(minute);
    let kcal = i64::from(meat.kcal.0);
    person.hunting.ledger(hare.missile, Way::Hares).kcal += kcal;
    state.totals.hare_kcal += kcal;
    state.totals.gathered_kcal += kcal;
    state.today.gathered_kcal += kcal;
    state.today.gathered_hare_kcal += kcal;
    kcal
}

/// The weapons of someone who has died go to the family at their hearth, or are lost.
pub(crate) fn pass_on_weapons(state: &mut ValleyState, id: usize, heir: Option<usize>) {
    let left = std::mem::take(&mut state.foragers[id].weapons);
    let arms = &mut state.arms;
    if let Some(heir) = heir {
        let of_deer = std::mem::take(&mut state.foragers[id].hunting);
        let kept = &mut state.foragers[heir].hunting.kept;
        *kept = kept.plus(of_deer.kept).plus(of_deer.bag);
        let weapons = &mut state.foragers[heir].weapons;
        weapons.spears += left.spears;
        weapons.poles += left.poles;
        weapons.bows += left.bows;
        weapons.staves += left.staves;
        weapons.arrows += left.arrows;
        weapons.shafts += left.shafts;
        for l in arms.lying.iter_mut().filter(|l| l.owner == id) {
            l.owner = heir;
        }
    } else {
        arms.of_mut(Missile::Spear).lost += i64::from(left.spears);
        arms.poles_cut -= i64::from(left.poles);
        arms.bows.lost += i64::from(left.bows);
        arms.staves_cut -= i64::from(left.staves);
        arms.of_mut(Missile::Arrow).lost += i64::from(left.arrows);
        arms.shafts_cut -= i64::from(left.shafts);
        for l in arms.lying.iter().filter(|l| l.owner == id) {
            arms.tally[l.missile as usize].lost += 1;
        }
        arms.lying.retain(|l| l.owner != id);
    }
    // What they knew and had learned goes with them.
}

/// What does not add up about weapons.
pub(crate) fn faults(state: &ValleyState) -> Vec<String> {
    let arms = &state.arms;
    let all = |of: fn(&Weapons) -> i32| -> i64 {
        let people = state.foragers.iter();
        people.map(|p| i64::from(of(&p.weapons))).sum()
    };
    let flying = |m: Missile| arms.pending.iter().filter(|r| r.missile == m).count() as i64;
    let lying = |m: Missile| arms.lying.iter().filter(|l| l.missile == m).count() as i64;
    let about = |m: Missile| flying(m) + lying(m);
    let mut faults = Vec::new();
    let spears = all(|w| w.spears) + about(Missile::Spear);
    let arrows = all(|w| w.arrows) + about(Missile::Arrow);
    let bows = all(|w| w.bows);
    // What there is of each, and the wood cut and left for it.
    for (what, tally, kept, cut, left) in [
        (
            "spears",
            arms.of(Missile::Spear),
            spears,
            arms.poles_cut,
            all(|w| w.poles),
        ),
        (
            "arrows",
            arms.of(Missile::Arrow),
            arrows,
            arms.shafts_cut,
            all(|w| w.shafts),
        ),
        ("bows", &arms.bows, bows, arms.staves_cut, all(|w| w.staves)),
    ] {
        if tally.made != kept + tally.broken + tally.lost {
            faults.push(format!("{tally:?} and {kept} {what} kept"));
        }
        if cut != left + tally.made {
            faults.push(format!("wood cut for {cut} {what}, {left} left"));
        }
    }
    let hares = arms.hares.len() as i64 + arms.hares_skinned + arms.hares_rotted;
    if arms.hares_hit != hares {
        faults.push(format!("{} hares hit, {hares} known of", arms.hares_hit));
    }
    faults
}
