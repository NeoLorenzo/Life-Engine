//! Deadfall traps: a bundle of wood propped up on sticks over a run of hares. Nobody chases hares.
//! People find the runs by the tracks and droppings on them, set traps there, and come back to see
//! what is in them.

use std::collections::BTreeMap;

use crate::calendar::{day_of, year_start_minute};
use crate::config::ValleyConfig;
use crate::cord::cut;
use crate::engine::{Produced, ValleyEvent, ValleyState};
use crate::food::{FoodKind, FoodLot, add_lots, spoiled_by};
use crate::forager::at_hearth;
use crate::geometry::{distance, distance_sq};
use crate::hares::{RunKey, Snare, away_from_line};
use crate::lore::{How, Skill, learn};
use crate::rng::{RngStream, StreamKind};
use crate::tasks::ActionReason;
use crate::trunks::by_a_trunk;
use crate::units::{Cm, Kcal, MINUTES_PER_DAY, Minute, PerMille, PointCm};
use crate::view::PlaceKind;
use crate::year::in_a_day;

/// Runs someone keeps in mind to set a trap on.
const MAX_SIGNS: usize = 8;
/// Tracks older than this are not worth a trap.
const SIGN_DAYS: i64 = 30;
/// Nobody bothers about tracks further from home than this.
const SIGN_RANGE_CM: i32 = 150_000;
/// A trap this close to somebody's way does not escape them.
const SEEN_CM: i64 = 1_500;
/// A pinned hare lives about this long.
const PINNED_MINUTES: i64 = MINUTES_PER_DAY;
/// Wood for a trap is picked up from under trees this close to it.
pub const TRAP_WOOD_CM: i32 = 10_000;
/// Nights after which people trust what their traps have brought more than older nights.
const NIGHTS_REMEMBERED: i64 = 40;

/// A hare lying in a trap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caught {
    /// The second of the run at which it went under.
    pub second: i64,
    pub grams: i32,
    /// Killed at once, or only pinned.
    pub killed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trap {
    pub id: u32,
    pub owner: usize,
    pub at: PointCm,
    pub run: RunKey,
    /// When its owner last stood by it.
    pub checked: Minute,
    /// Propped up, and not fallen.
    pub set: bool,
    pub holds: Option<Caught>,
}

/// All traps of the valley, in order of id.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Traps {
    pub list: Vec<Trap>,
    pub next_id: u32,
    /// Hares caught so far, and what became of those no longer in a trap.
    pub trapped: i64,
    pub skinned: i64,
    pub rotted: i64,
    /// Skins that rotted before anybody scraped them.
    pub skins_rotted: i64,
    /// Nights that traps have stood set.
    pub nights: i64,
}

impl Traps {
    /// Feeds everything that can differ between two runs to a digest.
    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        for v in [
            self.trapped,
            self.skinned,
            self.rotted,
            self.skins_rotted,
            self.nights,
        ] {
            write(v);
        }
        for t in &self.list {
            write(i64::from(t.id));
            write(t.owner as i64);
            write(i64::from(t.set));
            write(t.holds.map_or(-1, |c| c.second));
        }
    }
}

/// Tracks and droppings somebody saw where they crossed a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sign {
    pub run: RunKey,
    pub at: PointCm,
    pub minute: Minute,
}

/// What a person knows of the hares about them and of their luck with traps.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Trapping {
    pub signs: Vec<Sign>,
    /// Nights their traps stood and hares they found in them, in hundredths. Old nights fade.
    pub nights: i64,
    pub caught: i64,
    /// How often what they knew has faded to half, their first guess with it.
    pub faded: u32,
    /// The start of the year in which they learned this.
    pub year: Minute,
    /// Minutes of work done at a trap that is not finished yet.
    pub work: Option<(PointCm, i64)>,
}

impl Trapping {
    /// How many hares they expect in 1,000 nights of one trap. Before they have tried it is a
    /// guess of one in ten nights, more for the open, which counts as ten nights of trapping.
    /// Hares come and go, so in a new `year` they guess again.
    pub fn expected_per_mille(&self, expected_stock: PerMille, year: Minute) -> i64 {
        let (nights, caught, faded) = if self.year == year {
            (self.nights, self.caught, self.faded)
        } else {
            (0, 0, 0)
        };
        let guessed = 1_000 >> faded.min(10);
        (guessed * i64::from(expected_stock.0) / 10 + 1_000 * caught) / (guessed + nights)
    }

    /// They look at a trap that stood for `nights` since they last did.
    fn learn(&mut self, nights: i64, caught: bool, year: Minute) {
        if self.year != year {
            (self.nights, self.caught, self.faded) = (0, 0, 0);
            self.year = year;
        }
        self.nights += 100 * nights;
        self.caught += if caught { 100 } else { 0 };
        while self.nights > 100 * NIGHTS_REMEMBERED {
            self.nights /= 2;
            self.caught /= 2;
            self.faded += 1;
        }
    }
}

/// One of their own traps, as its owner knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnTrap {
    pub at: PointCm,
    /// Nights since they last looked.
    pub nights: i64,
    /// What it needs, known only to someone standing by it.
    pub needs: Option<TrapNeed>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrapNeed {
    /// It holds a hare to skin.
    Skinning,
    /// It has fallen and wants setting again.
    Setting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrapNews {
    Built,
    SetAgain,
    Skinned { kcal: i64, killed: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrapEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub news: TrapNews,
}

impl Caught {
    /// Whether it still lives, pinned under the wood.
    pub const fn alive(&self, minute: Minute) -> bool {
        !self.killed && minute.0 < self.second.div_euclid(60) + PINNED_MINUTES
    }

    /// Its meat, fresh from the minute it died.
    fn meat(&self, config: &ValleyConfig, minute: Minute) -> FoodLot {
        let caught = self.second.div_euclid(60);
        let died = if self.killed {
            caught
        } else {
            minute.0.min(caught + PINNED_MINUTES)
        };
        let kcal =
            i64::from(config.hare_kcal.0) * i64::from(self.grams) / i64::from(config.hare_grams);
        FoodLot::new(FoodKind::Hare, Kcal(kcal as i32), Minute(died))
    }
}

/// `id`'s traps as they know them.
pub(crate) fn own_traps(state: &ValleyState, id: usize, minute: Minute) -> Vec<OwnTrap> {
    let here = state.foragers[id].position;
    if !state.foragers[id].knows(Skill::Traps) {
        return Vec::new();
    }
    state
        .traps
        .list
        .iter()
        .filter(|t| t.owner == id)
        .map(|t| OwnTrap {
            at: t.at,
            nights: day_of(minute) - day_of(t.checked),
            needs: if t.at != here || t.set {
                None
            } else if t.holds.is_some() {
                Some(TrapNeed::Skinning)
            } else {
                Some(TrapNeed::Setting)
            },
        })
        .collect()
}

/// Hares whose moment has come lie in their traps.
pub(crate) fn settle_catches(state: &mut ValleyState, minute: Minute) {
    let config = &state.config;
    let traps = &mut state.traps;
    let before = state.hares.list.len();
    state.hares.list.retain_mut(|hare| {
        let Some(snare) = hare.snare.filter(|s| s.second < minute.0 * 60) else {
            return true;
        };
        let trap = traps.list.iter_mut().find(|t| t.id == snare.trap);
        let trap = trap.expect("a trap stands until its catch is settled");
        trap.set = false;
        trap.holds = Some(Caught {
            second: snare.second,
            grams: hare.grams(config, minute),
            killed: snare.killed,
        });
        traps.trapped += 1;
        false
    });
    if state.hares.list.len() != before {
        state.hares.reindex();
    }
}

/// Every hour: catches fall due and rot, and traps nobody tends fall apart.
pub(crate) fn age_traps(state: &mut ValleyState, minute: Minute) {
    if state.traps.list.is_empty() {
        return;
    }
    settle_catches(state, minute);
    let config = &state.config;
    let traps = &mut state.traps;
    for trap in &mut traps.list {
        if trap.holds.is_some_and(|c| {
            !c.alive(minute) && spoiled_by(config, &c.meat(config, minute), minute)
        }) {
            trap.holds = None;
            traps.rotted += 1;
        }
    }
    if minute.0.rem_euclid(MINUTES_PER_DAY) == 0 {
        traps.nights += traps.list.iter().filter(|t| t.set).count() as i64;
        let stands = i64::from(config.trap_stands_days) * MINUTES_PER_DAY;
        let before = traps.list.len();
        traps
            .list
            .retain(|t| t.holds.is_some() || minute.0 - t.checked.0 <= stands);
        let fell = (before - traps.list.len()) as i64;
        state.totals.left_wood += fell * i64::from(config.trap_wood.0);
    }
}

/// Which of the hares that come by set traps in the next hour go under them.
pub(crate) fn catch_ahead(state: &mut ValleyState, minute: Minute) {
    let mut on_run: BTreeMap<RunKey, Vec<(usize, PointCm)>> = BTreeMap::new();
    for (i, trap) in state.traps.list.iter().enumerate() {
        if trap.set {
            on_run.entry(trap.run).or_default().push((i, trap.at));
        }
    }
    if on_run.is_empty() {
        return;
    }
    let config = &state.config;
    let from = minute.0 * 60;
    let mut passing = state.hares.passing(config, &on_run, from, from + 3_600);
    passing.sort_unstable();
    let mut rng = RngStream::for_substream(config.seed, StreamKind::Traps { minute });
    let mut sprung = vec![false; state.traps.list.len()];
    for (second, hare, trap) in passing {
        let hare = &mut state.hares.list[hare];
        // Where it stands on the run and how lightly it goes off is the work of whoever set it.
        let skill = i64::from(
            state.foragers[state.traps.list[trap].owner]
                .skills
                .trap_skill,
        );
        let catches = (i64::from(config.trap_catch_per_mille.0) * skill / 100).clamp(0, 1_000);
        let trips = rng.chance_in(catches as u64, 1_000);
        let killed = rng.chance_in(config.trap_kill_per_mille.0 as u64, 1_000);
        if trips && !sprung[trap] && hare.snare.is_none() {
            sprung[trap] = true;
            hare.snare = Some(Snare {
                second,
                trap: state.traps.list[trap].id,
                at: state.traps.list[trap].at,
                killed,
            });
        }
    }
}

/// What a walker sees of hares and traps along their way: runs in use that they cross, and other
/// people's traps. `way` holds the corners of the walk and the milliseconds after `minute` at which
/// they get to each. Either may teach them to set traps.
pub fn notice_signs(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    way: &[(PointCm, i64)],
    events: &mut Vec<ValleyEvent>,
) {
    if state.foragers[id].nature.work_per_mille.0 < 1_000 {
        return;
    }
    let near = i64::from(SIGN_RANGE_CM).pow(2) as u64;
    let person = &mut state.foragers[id];
    let hearth = person.hearth;
    let trapping = &mut person.trapping;
    trapping.signs.retain(|s| {
        minute.0 - s.minute.0 < SIGN_DAYS * MINUTES_PER_DAY && distance_sq(s.at, hearth) <= near
    });
    if !person.lore.knows(Skill::Traps) {
        let xs = || way.iter().map(|w| i64::from(w.0.x.0));
        let ys = || way.iter().map(|w| i64::from(w.0.y.0));
        let bounds = |low: Option<i64>, high: Option<i64>| {
            low.unwrap_or(0) - SEEN_CM..=high.unwrap_or(0) + SEEN_CM
        };
        let (across, along) = (
            bounds(xs().min(), xs().max()),
            bounds(ys().min(), ys().max()),
        );
        let seen = state.traps.list.iter().find(|t| {
            across.contains(&i64::from(t.at.x.0))
                && along.contains(&i64::from(t.at.y.0))
                && way
                    .windows(2)
                    .any(|w| away_from_line(t.at, w[0].0, w[1].0).0 <= SEEN_CM)
        });
        if let Some(owner) = seen.map(|t| t.owner).filter(|&owner| owner != id) {
            learn(
                state,
                id,
                Skill::Traps,
                How::Seen,
                Some(owner),
                minute,
                events,
            );
        }
    }
    if state.foragers[id].trapping.signs.len() >= MAX_SIGNS {
        return;
    }
    for pair in way.windows(2) {
        if state.foragers[id].trapping.signs.len() >= MAX_SIGNS {
            break;
        }
        let ((a, start), (b, end)) = (pair[0], pair[1]);
        for (run, at) in state.hares.land.runs_crossed(a, b) {
            let trapping = &state.foragers[id].trapping;
            if trapping.signs.len() >= MAX_SIGNS
                || distance_sq(at, hearth) > near
                || trapping.signs.iter().any(|s| s.run == run)
                || state.traps.list.iter().any(|t| t.run == run)
                || !state.hares.use_run(run)
                // The line goes straight past the trees that people step round.
                || by_a_trunk(&state.config, &state.layout.places, &state.stocks, at)
            {
                continue;
            }
            let along = i64::from(distance(a, at).0);
            let whole = i64::from(distance(a, b).0).max(1);
            let seen = minute.0 + (start + (end - start) * along / whole) / 60_000;
            let trapping = &mut state.foragers[id].trapping;
            trapping.signs.push(Sign {
                run,
                at,
                minute: Minute(seen),
            });
            if !state.foragers[id].knows(Skill::Traps) {
                let nature = &state.foragers[id].nature;
                let chance = i64::from(state.config.trap_idea_per_million)
                    * i64::from(nature.openness_invent.0);
                let chance = in_a_day(&state.config, chance);
                let mut rng = RngStream::for_substream(
                    state.config.seed,
                    StreamKind::TrapIdea {
                        minute: Minute(seen),
                        forager_id: id as u32,
                    },
                );
                if rng.chance_in(chance.max(0) as u64, 1_000_000_000) {
                    learn(state, id, Skill::Traps, How::Invented, None, minute, events);
                }
            }
        }
    }
}

/// Someone who brings home a hare shows the others there how it was caught.
pub(crate) fn show_catch(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let person = &state.foragers[id];
    if !person.knows(Skill::Traps) || !person.carried.iter().any(|l| l.food == FoodKind::Hare) {
        return;
    }
    let hearth = person.hearth;
    let there: Vec<usize> = state
        .foragers
        .iter()
        .filter(|o| {
            o.alive
                && o.id != id
                && o.hearth == hearth
                && o.nature.work_per_mille.0 >= 1_000
                && at_hearth(o)
        })
        .map(|o| o.id)
        .collect();
    for other in there {
        learn(
            state,
            other,
            Skill::Traps,
            How::Shown,
            Some(id),
            minute,
            events,
        );
    }
}

/// Someone standing by their trap, or by a run they had in mind, sees how it is.
pub(crate) fn look_at_traps(state: &mut ValleyState, id: usize, minute: Minute) {
    let here = state.foragers[id].position;
    let own = state
        .traps
        .list
        .iter()
        .position(|t| t.owner == id && t.at == here);
    if let Some(i) = own {
        settle_catches(state, minute);
        let trap = &mut state.traps.list[i];
        let nights = day_of(minute) - day_of(trap.checked);
        trap.checked = minute;
        if nights > 0 {
            let trapping = &mut state.foragers[id].trapping;
            let year = year_start_minute(&state.config, minute);
            trapping.learn(nights, !trap.set, year);
        }
        return;
    }
    let (hares, traps) = (&state.hares, &state.traps.list);
    state.foragers[id]
        .trapping
        .signs
        .retain(|s| s.at != here || (hares.use_run(s.run) && traps.iter().all(|t| t.run != s.run)));
}

/// All the work at the trap, or the place for one, where `id` stands.
fn work_minutes(state: &ValleyState, id: usize) -> i64 {
    let config = &state.config;
    let person = &state.foragers[id];
    let own = |t: &&Trap| t.owner == id && t.at == person.position;
    match state.traps.list.iter().find(own) {
        Some(trap) if trap.holds.is_some() => {
            config.skin_hare_minutes.0 + config.trap_reset_minutes.0
        }
        Some(_) => config.trap_reset_minutes.0,
        None => build_minutes(config, person.skills.wood_rate),
    }
}

/// Minutes to pick up the wood for a trap, make it and set it.
pub(crate) fn build_minutes(config: &ValleyConfig, wood_rate: i32) -> i64 {
    let rate = i64::from(wood_rate.max(1));
    let wood = (i64::from(config.trap_wood.0) * 60 + rate - 1) / rate;
    wood + config.trap_build_minutes.0 + config.trap_reset_minutes.0
}

/// A trap somebody has begun to build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HalfBuilt {
    pub at: PointCm,
    pub run: RunKey,
    /// How much of the work is done.
    pub per_mille: i64,
}

/// The traps being built, for showing them.
pub fn half_built(state: &ValleyState) -> impl Iterator<Item = HalfBuilt> {
    state.foragers.iter().filter(|p| p.alive).filter_map(|p| {
        let since = p
            .task
            .as_ref()
            .filter(|t| t.reason == ActionReason::BuildingATrap)
            .map(|t| (state.minute.0 - t.start_minute.0).max(0));
        let begun = p
            .trapping
            .work
            .filter(|w| since.is_none() || w.0 == p.position);
        let at = begun.map(|w| w.0).or(since.map(|_| p.position))?;
        let sign = p.trapping.signs.iter().find(|s| s.at == at)?;
        let done = begun.map_or(0, |w| w.1) + since.unwrap_or(0);
        let all = build_minutes(&state.config, p.skills.wood_rate);
        Some(HalfBuilt {
            at,
            run: sign.run,
            per_mille: (done * 1_000 / all).min(1_000),
        })
    })
}

/// Minutes of work left at the trap where `id` stands.
pub(crate) fn work_left(state: &ValleyState, id: usize) -> i64 {
    let person = &state.foragers[id];
    let done = person
        .trapping
        .work
        .filter(|w| w.0 == person.position)
        .map_or(0, |w| w.1);
    (work_minutes(state, id) - done).max(1)
}

/// `minutes` of work at the trap where `id` stands: building it, or skinning what is in it and
/// setting it again.
pub(crate) fn work_on_trap(
    state: &mut ValleyState,
    id: usize,
    minutes: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> Produced {
    let mut produced = Produced::default();
    let here = state.foragers[id].position;
    let left = work_left(state, id) - minutes;
    if left > 0 {
        let done = work_minutes(state, id) - left;
        state.foragers[id].trapping.work = Some((here, done));
        return produced;
    }
    state.foragers[id].trapping.work = None;
    let mut news = |news: TrapNews| {
        events.push(ValleyEvent::Trap(TrapEvent {
            minute,
            forager_id: id,
            news,
        }));
    };
    let own = state
        .traps
        .list
        .iter()
        .position(|t| t.owner == id && t.at == here);
    let Some(i) = own else {
        if build_trap(state, id, minute) {
            news(TrapNews::Built);
        }
        return produced;
    };
    let trap = &mut state.traps.list[i];
    trap.set = true;
    trap.checked = minute;
    let Some(caught) = trap.holds.take() else {
        news(TrapNews::SetAgain);
        return produced;
    };
    let meat = caught.meat(&state.config, minute);
    if spoiled_by(&state.config, &meat, minute) {
        state.traps.rotted += 1;
        news(TrapNews::SetAgain);
        return produced;
    }
    state.traps.skinned += 1;
    cut(state, id, state.config.skin_hare_minutes.0);
    produced.kcal = i64::from(meat.kcal.0);
    let person = &mut state.foragers[id];
    person.carried = add_lots(&person.carried, &[meat]);
    person.skins.fresh.push(minute);
    state.totals.hare_kcal += produced.kcal;
    state.totals.gathered_kcal += produced.kcal;
    state.today.gathered_kcal += produced.kcal;
    state.today.gathered_hare_kcal += produced.kcal;
    news(TrapNews::Skinned {
        kcal: produced.kcal,
        killed: caught.killed,
    });
    produced
}

/// Builds a trap where `id` stands, of wood from under the trees around, if there is still enough.
fn build_trap(state: &mut ValleyState, id: usize, minute: Minute) -> bool {
    let at = state.foragers[id].position;
    let signs = &mut state.foragers[id].trapping.signs;
    let Some(i) = signs.iter().position(|s| s.at == at) else {
        return false;
    };
    let run = signs.remove(i).run;
    signs.retain(|s| s.at != at);
    let wanted = state.config.trap_wood.0;
    let places = &state.layout.places;
    let mut stands = Vec::new();
    places.for_each_patch_within(at.x.0, at.y.0, TRAP_WOOD_CM, |patch| {
        stands.extend(places.places_of(patch, PlaceKind::WoodStand));
    });
    let lying: i32 = stands.iter().map(|&s| state.stocks.wood_stock[s]).sum();
    if lying < wanted {
        return false;
    }
    stands.sort_by_key(|&s| {
        let stand = PointCm::new(Cm(places.x[s]), Cm(places.y[s]));
        (distance_sq(stand, at), s)
    });
    let mut taken = 0;
    for stand in stands {
        taken += state
            .stocks
            .take_wood(&state.config, places, stand, wanted - taken, at)
            .amount;
    }
    debug_assert_eq!(taken, wanted);
    state.totals.gathered_wood += i64::from(taken);
    state.today.gathered_wood += i64::from(taken);
    state.today.gathered_wood_by_id[id] += i64::from(taken);
    let traps = &mut state.traps;
    traps.list.push(Trap {
        id: traps.next_id,
        owner: id,
        at,
        run,
        checked: minute,
        set: true,
        holds: None,
    });
    traps.next_id += 1;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(nights: i64, one_in: i64) -> i64 {
        let mut trapping = Trapping::default();
        for night in 1..=nights {
            trapping.learn(1, night % one_in == 0, Minute(0));
        }
        trapping.expected_per_mille(PerMille(1_000), Minute(0))
    }

    #[test]
    fn people_learn_what_their_traps_really_catch() {
        assert_eq!(after(0, 1), 100, "a guess before they have tried");
        assert!((60..=150).contains(&after(400, 10)), "{}", after(400, 10));
        // Traps that never catch bring nothing, whatever they first hoped for.
        assert!(after(400, 1_000) < 5, "{}", after(400, 1_000));
    }

    #[test]
    fn people_try_traps_again_the_year_after_they_caught_nothing() {
        let (mut trapping, last, this) = (Trapping::default(), Minute(0), Minute(90));
        for _ in 0..400 {
            trapping.learn(1, false, last);
        }
        let expected = |t: &Trapping| t.expected_per_mille(PerMille(1_000), this);
        assert_eq!(expected(&trapping), 100);
        // And learn from this year alone.
        trapping.learn(10, false, this);
        assert_eq!(expected(&trapping), 50);
    }
}
