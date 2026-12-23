//! Spears, as things that people make, throw, lose and break. What a throw does is worked out in
//! `shots.rs`; this keeps count of the spears themselves and of the throws of the last day.

use crate::clock::{WakeEntry, WakeKind, WakePhase};
use crate::config::ValleyConfig;
use crate::cord::cut;
use crate::engine::ValleyState;
use crate::food::{FoodKind, FoodLot, add_lots};
use crate::forager::hunt::practice_range;
use crate::geometry::distance;
use crate::hares::Hare;
use crate::hunting::{Trail, Way, aim, by_them};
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
const BREAKS_ON_WOOD: u32 = 10;
const BREAKS_ON_BONE: u32 = 25;
const BREAKS_ON_GROUND: u32 = 1;

/// What somebody has to hunt with, and what they know of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Weapons {
    /// Whether they have hit on the idea of a spear, or seen one.
    pub knows_spears: bool,
    pub spears: i32,
    /// Hazel poles that are cut and not yet a spear.
    pub poles: i32,
    /// Minutes of work done on the spear they are making.
    pub worked: i64,
    /// Spears they have thrown in their life.
    pub thrown: i64,
    /// Throws at a tree today.
    pub practised: i32,
}

/// A spear that lies or sticks where it came down.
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
        for t in &self.tally {
            for v in [t.made, t.thrown, t.at_animals, t.hits, t.broken, t.lost] {
                write(v);
            }
        }
        write(self.poles_cut);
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
            Missile::Arrow => unreachable!("nobody has arrows yet"),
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
    let off = missile.off(person.weapons.thrown) * tired / 1_000;
    person.weapons.thrown += 1;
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

/// The animal is dead or gone before the arm comes forward, and the spear stays in the hand.
fn keep(state: &mut ValleyState, release: &Release) {
    let weapons = &mut state.foragers[release.who].weapons;
    *weapons.held(release.missile) += 1;
    weapons.thrown -= 1;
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
    let breaks = match shot.hit {
        Struck::Ground => BREAKS_ON_GROUND,
        Struck::Tree { .. } => BREAKS_ON_WOOD,
        Struck::Animal { part, .. } => match part {
            Part::Shoulder | Part::Head | Part::Leg => BREAKS_ON_BONE,
            _ => BREAKS_ON_WOOD,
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

/// Grown people at their hearth see how the spears are made that others have there.
pub(crate) fn show_weapons(state: &mut ValleyState, id: usize) {
    if state.foragers[id].weapons.spears == 0 {
        return;
    }
    for i in 0..state.foragers.len() {
        if by_them(&state.foragers[id], &state.foragers[i]) {
            state.foragers[i].weapons.knows_spears = true;
        }
    }
}

/// Minutes left of what somebody makes.
pub(crate) fn making_left(state: &ValleyState, id: usize, reason: ActionReason) -> i64 {
    let whole = if reason == ActionReason::CuttingAPole {
        state.config.pole_minutes
    } else {
        state.config.spear_minutes
    };
    (whole.0 - state.foragers[id].weapons.worked).max(1)
}

/// Works on a pole or a spear for some minutes. Returns whether a spear is done.
pub(crate) fn make_weapon(
    state: &mut ValleyState,
    id: usize,
    reason: ActionReason,
    minutes: i64,
) -> bool {
    let done = minutes >= making_left(state, id, reason);
    let cutting = reason == ActionReason::CuttingAPole;
    // Half the work on a spear is turning its point over the fire and scraping off the char.
    cut(state, id, if cutting { minutes } else { minutes / 2 });
    let weapons = &mut state.foragers[id].weapons;
    if !done {
        weapons.worked += minutes;
        return false;
    }
    weapons.worked = 0;
    if cutting {
        weapons.poles += 1;
        state.arms.poles_cut += 1;
        return false;
    }
    weapons.poles -= 1;
    weapons.spears += 1;
    state.arms.of_mut(Missile::Spear).made += 1;
    true
}

/// Somebody picks up what is theirs where they stand.
pub(crate) fn pick_up(state: &mut ValleyState, id: usize) {
    let here = state.foragers[id].position;
    let arms = &mut state.arms;
    let weapons = &mut state.foragers[id].weapons;
    arms.lying.retain(|l| {
        let theirs = l.owner == id && l.at == here;
        if theirs {
            *weapons.held(l.missile) += 1;
        }
        !theirs
    });
}

/// Somebody throws at the animal before them, or all their spears at a mark on the ground.
pub(crate) fn throw(state: &mut ValleyState, id: usize, minute: Minute, practises: bool) {
    if !practises {
        if let Some((mark, cs)) = aim(state, id, minute) {
            let_go(state, id, cs, Missile::Spear, mark);
        }
        return;
    }
    let person = &mut state.foragers[id];
    let here = person.position;
    let Some([near, far]) = practice_range(&state.nav, person) else {
        return;
    };
    let mark = if distance(here, near).0 > distance(here, far).0 {
        near
    } else {
        far
    };
    let throws = person.weapons.spears.min(4);
    person.weapons.practised += throws;
    for i in 0..i64::from(throws) {
        let cs = minute.0 * MINUTE_CS + 300 + i * 1_200;
        let_go(state, id, cs, Missile::Spear, Mark::Place(mark));
    }
}

/// Somebody has skinned the hare that they hit and that lies here.
pub(crate) fn skin_hare(state: &mut ValleyState, id: usize, minute: Minute) -> i64 {
    let here = state.foragers[id].position;
    let own = |h: &DeadHare| h.owner == id && h.at == here;
    let Some(i) = state.arms.hares.iter().position(own) else {
        return 0;
    };
    let meat = state.arms.hares.remove(i).meat(&state.config);
    state.arms.hares_skinned += 1;
    cut(state, id, state.config.skin_hare_minutes.0);
    let person = &mut state.foragers[id];
    person.carried = add_lots(&person.carried, &[meat]);
    person.skins.fresh.push(minute);
    let kcal = i64::from(meat.kcal.0);
    person.hunting.ledger(Way::Hares).kcal += kcal;
    state.totals.hare_kcal += kcal;
    state.totals.gathered_kcal += kcal;
    state.today.gathered_kcal += kcal;
    state.today.gathered_hare_kcal += kcal;
    kcal
}

/// The spears of someone who has died go to the family at their hearth, or are lost.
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
        for l in arms.lying.iter_mut().filter(|l| l.owner == id) {
            l.owner = heir;
        }
    } else {
        arms.of_mut(Missile::Spear).lost += i64::from(left.spears);
        arms.poles_cut -= i64::from(left.poles);
        for l in arms.lying.iter().filter(|l| l.owner == id) {
            arms.tally[l.missile as usize].lost += 1;
        }
        arms.lying.retain(|l| l.owner != id);
    }
    // What they knew and had learned goes with them.
}

/// What does not add up about spears.
pub(crate) fn faults(state: &ValleyState) -> Vec<String> {
    let arms = &state.arms;
    let held: i64 = state
        .foragers
        .iter()
        .map(|p| i64::from(p.weapons.spears))
        .sum();
    let flying = |m: Missile| arms.pending.iter().filter(|r| r.missile == m).count() as i64;
    let lying = |m: Missile| arms.lying.iter().filter(|l| l.missile == m).count() as i64;
    let spears = arms.of(Missile::Spear);
    let mut faults = Vec::new();
    let kept = held + flying(Missile::Spear) + lying(Missile::Spear);
    if spears.made != kept + spears.broken + spears.lost {
        faults.push(format!("{spears:?} and {kept} spears kept"));
    }
    let poles: i64 = state
        .foragers
        .iter()
        .map(|p| i64::from(p.weapons.poles))
        .sum();
    if arms.poles_cut != poles + spears.made {
        faults.push(format!("{} poles cut, {poles} left", arms.poles_cut));
    }
    let hares = arms.hares.len() as i64 + arms.hares_skinned + arms.hares_rotted;
    if arms.hares_hit != hares {
        faults.push(format!("{} hares hit, {hares} known of", arms.hares_hit));
    }
    faults
}
