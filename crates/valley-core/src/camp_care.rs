//! The ground round a fire that people live by: plants, rubbish and logs to sit on, and who sees to
//! them.
//!
//! Sources and estimates are in `docs/DELTA_SPEC_CAMP_CARE.md` and `docs/CALIBRATION.md`.

use crate::calendar::in_window;
use crate::comfort;
use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::evenings::{PLACES, sits_at};
use crate::food::{FoodKind, FoodLot, kcal_per_kg_of};
use crate::forager::{at_hearth, food_per_hour};
use crate::huts::hut_over;
use crate::nature::trait_factor;
use crate::tasks::{ActionReason, TaskKind, TaskRecord};
use crate::tidy::{Mess, mess_bearable};
use crate::ties::{Tie, put_tie, tie_of};
use crate::units::{MINUTES_PER_DAY, Minute, PointCm};

/// A circle four metres round the fire, in square decimetres.
pub const GROUND_DM2: i32 = 5_000;
/// Low plants and twigs on a square decimetre, in grams.
const PLANTS_G: i32 = 5;
/// Ground cleared in a minute, and rubbish picked up and carried aside.
const CLEARS_DM2: i32 = 100;
const CARRIES_G: i32 = 500;
/// The part of the plants left that one person's feet wear away in a day, in per mille.
const TREADS: i32 = 10;
/// Days after which people mind the mess as much as they ever will. Before that they put up with more,
/// by how short a time the camp has stood.
const SETTLES_DAYS: i64 = 14;
/// A dead limb two metres long and some 12 cm thick. Two people sit on it.
pub const LOG_KG: i32 = 12;
/// To pick it out, roll it up and knock the stubs off.
const LOG_MINUTES: i64 = 5;
/// Years a log lasts on the ground.
const LOG_YEARS: i64 = 3;
/// Logs that fit round a fire.
pub const LOGS: usize = PLACES / 2;

/// A log by the fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Log {
    /// It takes up places `2 * side` and `2 * side + 1` round the fire.
    pub side: usize,
    pub laid: Minute,
    pub by: usize,
}

/// The ground round one fire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampGround {
    /// The campfire, or the hearth of people of no camp.
    pub at: PointCm,
    /// It is the fire of a camp.
    pub shared: bool,
    pub since: Minute,
    /// Ground that plants cover.
    pub plants_dm2: i32,
    /// Shells and bones lying about.
    pub rubbish_g: i32,
    /// What was carried aside.
    pub heap_g: i32,
    pub logs: Vec<Log>,
}

impl CampGround {
    fn new(at: PointCm, shared: bool, since: Minute) -> Self {
        Self {
            at,
            shared,
            since,
            plants_dm2: GROUND_DM2,
            rubbish_g: 0,
            heap_g: 0,
            logs: Vec::new(),
        }
    }

    /// What there is to clear, in grams.
    fn mess_g(&self) -> i32 {
        self.plants_dm2 * PLANTS_G + self.rubbish_g
    }

    /// Whether whoever has `place` round the fire sits on a log.
    pub fn seats(&self, place: usize) -> bool {
        self.logs.iter().any(|log| log.side == place / 2)
    }
}

/// Somebody cleared the ground of a camp, or laid a log by its fire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CareEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub at: PointCm,
    pub cleared_dm2: i32,
    pub rubbish_g: i32,
    pub log: bool,
}

/// What someone would do for their camp, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Care {
    pub at: PointCm,
    pub reason: ActionReason,
    pub minutes: i32,
}

/// The fire that `person` lives by.
pub fn fire_of(state: &ValleyState, person: &Forager) -> PointCm {
    person
        .group_id
        .map_or(person.hearth, |gid| state.groups[gid].flag)
}

pub fn ground_at(state: &ValleyState, at: PointCm) -> Option<&CampGround> {
    state.grounds.iter().find(|g| g.at == at)
}

fn ground_mut(state: &mut ValleyState, at: PointCm, minute: Minute) -> &mut CampGround {
    let known = state.grounds.iter().position(|g| g.at == at);
    let k = known.unwrap_or_else(|| {
        let shared = state.groups.iter().any(|g| g.flag == at);
        state.grounds.push(CampGround::new(at, shared, minute));
        state.grounds.len() - 1
    });
    &mut state.grounds[k]
}

fn lives_by(state: &ValleyState, person: &Forager, at: PointCm) -> bool {
    person.alive && !person.on_the_move && fire_of(state, person) == at
}

/// Whether `id`, who sits up by a fire, has a log under them.
pub(crate) fn on_a_log(state: &ValleyState, id: usize) -> bool {
    let person = &state.foragers[id];
    let ground = ground_at(state, person.position);
    ground
        .zip(person.evening.place)
        .is_some_and(|(ground, place)| ground.seats(place))
}

/// The part of what is good for the whole camp that `id` cares about, in per mille: their own share
/// whole, and that of the others by how agreeable they are.
fn cares_for(state: &ValleyState, id: usize, at: PointCm) -> i64 {
    let person = &state.foragers[id];
    let all = state
        .foragers
        .iter()
        .filter(|o| lives_by(state, o, at))
        .count()
        .max(1) as i64;
    (1_000 + (all - 1) * for_others(&state.config, person)) / all
}

fn for_others(config: &ValleyConfig, person: &Forager) -> i64 {
    i64::from(trait_factor(
        config.agreeableness_rule,
        person.nature.traits.agreeableness,
    ))
}

/// What `id` would do for the camp now, who sees `mess` of loose sticks there.
pub(crate) fn care_seen(
    state: &ValleyState,
    id: usize,
    mess: &Mess,
    minute: Minute,
) -> Option<Care> {
    let person = &state.foragers[id];
    let at = fire_of(state, person);
    // Whoever has not made a bed there may well go on tomorrow.
    let stays =
        hut_over(state, id).is_some() || person.bed.at == person.hearth && person.bed.leaves.0 > 0;
    if person.on_the_move || !stays || !(at_hearth(person) || person.position == at) {
        return None;
    }
    let busy = |o: &Forager| {
        let care = |t: &TaskRecord| is_care(t.reason) || t.reason == ActionReason::GoingToCare;
        o.id != id && lives_by(state, o, at) && o.task.as_ref().is_some_and(care)
    };
    if state.foragers.iter().any(busy) {
        return None;
    }
    let bare = CampGround::new(at, person.group_id.is_some(), minute);
    let ground = ground_at(state, at).unwrap_or(&bare);
    if log_pays(state, id, ground, minute) {
        return Some(Care {
            at,
            reason: ActionReason::LayingALog,
            minutes: LOG_MINUTES as i32,
        });
    }
    let days = ((minute.0 - ground.since.0) / MINUTES_PER_DAY).clamp(0, SETTLES_DAYS);
    let bears = i64::from(mess_bearable(&state.config, &person.nature.traits).0) * 1_000;
    let seen = i64::from(mess.loose.0) * 1_000
        + i64::from(ground.mess_g()) * cares_for(state, id, at) / 1_000;
    let minutes = (ground.rubbish_g + CARRIES_G - 1) / CARRIES_G
        + (ground.plants_dm2 + CLEARS_DM2 - 1) / CLEARS_DM2;
    (seen * days >= bears * SETTLES_DAYS && days > 0 && minutes > 0).then_some(Care {
        at,
        reason: ActionReason::ClearingTheCamp,
        minutes,
    })
}

pub const fn is_care(reason: ActionReason) -> bool {
    matches!(
        reason,
        ActionReason::LayingALog | ActionReason::ClearingTheCamp
    )
}

/// The wood that `id` could take a log from: what lies by the campfire, or their own.
fn wood_for_a_log(state: &ValleyState, id: usize) -> i32 {
    let person = &state.foragers[id];
    match person.group_id {
        Some(gid) => state.groups[gid].fire_wood.0,
        None => {
            state.foragers[person.household].wood.0 - state.foragers[person.household].trip_wood.0
        }
    }
}

/// Whether one more log is worth its work to `id`, by the evenings people have sat on the bare
/// ground here.
fn log_pays(state: &ValleyState, id: usize, ground: &CampGround, minute: Minute) -> bool {
    if ground.logs.len() >= LOGS || wood_for_a_log(state, id) < 2 * LOG_KG {
        return false;
    }
    let config = &state.config;
    let me = &state.foragers[id];
    let food_rate = i64::from(food_per_hour(config, &me.skills, minute)).max(1);
    // In thousandths of a minute of work.
    let mut worth: Vec<i64> = state
        .foragers
        .iter()
        .filter(|o| lives_by(state, o, ground.at) && o.evening.bare_minutes > 0)
        .map(|o| {
            let sat = o.evening.bare_minutes;
            let heat = i64::from(config.bare_ground_kcal_per_hour.0) / 2 * sat * 1_000 / food_rate;
            let all = heat + comfort::of_a_seat(config, o, sat);
            let same_home = o.household == me.household;
            all * if same_home {
                1_000
            } else {
                for_others(config, me)
            } / 1_000
        })
        .collect();
    worth.sort_unstable_by_key(|w| -w);
    let ahead = trait_factor(
        config.conscientiousness_rule,
        me.nature.traits.conscientiousness,
    );
    let gain = worth.iter().take(2).sum::<i64>() * i64::from(ahead) / 1_000;
    let wood = i64::from(LOG_KG) * 60 / i64::from(me.skills.wood_rate.max(1));
    gain > (LOG_MINUTES + wood) * 1_000
}

/// `id` did what they could for the camp in `elapsed` minutes of `task`.
pub(crate) fn care_for(
    state: &mut ValleyState,
    id: usize,
    task: &TaskRecord,
    elapsed: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let at = fire_of(state, &state.foragers[id]);
    if state.foragers[id].position != at || elapsed <= 0 {
        return;
    }
    let mut done = CareEvent {
        minute,
        forager_id: id,
        at,
        cleared_dm2: 0,
        rubbish_g: 0,
        log: false,
    };
    if task.reason == ActionReason::LayingALog {
        if elapsed < LOG_MINUTES || wood_for_a_log(state, id) < LOG_KG {
            return;
        }
        let ground = ground_mut(state, at, minute);
        let Some(side) = free_side(ground) else {
            return;
        };
        ground.logs.push(Log {
            side,
            laid: minute,
            by: id,
        });
        done.log = true;
        // It is there for the two who have sat on the ground most.
        for _ in 0..2 {
            let ids = 0..state.foragers.len();
            let sat = |&o: &usize| state.foragers[o].evening.bare_minutes;
            let most = ids
                .filter(|&o| lives_by(state, &state.foragers[o], at))
                .max_by_key(sat);
            if let Some(most) = most {
                state.foragers[most].evening.bare_minutes = 0;
            }
        }
        match state.foragers[id].group_id {
            Some(gid) => state.groups[gid].fire_wood.0 -= LOG_KG,
            None => {
                let keeper = state.foragers[id].household;
                state.foragers[keeper].wood.0 -= LOG_KG;
                crate::tidy::settle_stack(&mut state.foragers[keeper]);
            }
        }
    } else {
        let ground = ground_mut(state, at, minute);
        let elapsed = elapsed as i32;
        done.rubbish_g = ground.rubbish_g.min(elapsed * CARRIES_G);
        let left = elapsed - (done.rubbish_g + CARRIES_G - 1) / CARRIES_G;
        done.cleared_dm2 = ground.plants_dm2.min(left.max(0) * CLEARS_DM2);
        ground.rubbish_g -= done.rubbish_g;
        ground.plants_dm2 -= done.cleared_dm2;
        ground.heap_g += done.rubbish_g + done.cleared_dm2 * PLANTS_G;
    }
    others_see(state, id, at, elapsed);
    events.push(ValleyEvent::Care(done));
}

/// The first side of the fire without a log: across from the last one where that is free.
fn free_side(ground: &CampGround) -> Option<usize> {
    [0, 2, 4, 1, 3]
        .into_iter()
        .find(|&side| ground.logs.iter().all(|log| log.side != side))
}

/// Those of the camp who saw `id` at work for all of them owe them their share of `minutes`.
fn others_see(state: &mut ValleyState, id: usize, at: PointCm, minutes: i64) {
    let living: Vec<usize> = (0..state.foragers.len())
        .filter(|&o| lives_by(state, &state.foragers[o], at))
        .collect();
    let share = minutes / living.len().max(1) as i64;
    let cap = state.config.ties_remembered as usize;
    let home = state.foragers[id].household;
    for other in living {
        let o = &state.foragers[other];
        let awake = o
            .task
            .as_ref()
            .is_some_and(|t| t.kind != TaskKind::Sleep && t.kind != TaskKind::Walk);
        let there = at_hearth(o) || o.position == at;
        let grown = o.nature.work_per_mille.0 >= 1_000;
        if other == id || o.household == home || !(awake && there && grown) || share == 0 {
            continue;
        }
        for (one, two, owed) in [(id, other, share), (other, id, -share)] {
            let ties = &mut state.foragers[one].ties;
            let tie = tie_of(ties, two);
            let tie = Tie {
                credit: tie.credit + owed,
                ..tie
            };
            put_tie(ties, cap, two, tie);
        }
    }
}

/// What is left of food once it is eaten, in per mille of its weight: shells, bones and peel.
const fn leavings(food: FoodKind) -> i64 {
    match food {
        FoodKind::Nuts => 550,
        FoodKind::Fish | FoodKind::CookedFish | FoodKind::DriedFish => 150,
        FoodKind::Hare | FoodKind::CookedHare | FoodKind::DriedHare => 150,
        FoodKind::Duck | FoodKind::CookedDuck | FoodKind::DriedDuck => 200,
        FoodKind::Roots | FoodKind::CookedRoots | FoodKind::DriedRoots | FoodKind::Eggs => 100,
        _ => 0,
    }
}

/// `id` ate `lots`. At home, what nobody eats of it lies about.
pub(crate) fn drop_leavings(state: &mut ValleyState, id: usize, lots: &[FoodLot], minute: Minute) {
    let person = &state.foragers[id];
    let at = fire_of(state, person);
    if person.on_the_move || !(at_hearth(person) || person.position == at) {
        return;
    }
    let config = &state.config;
    let grams: i64 = lots
        .iter()
        .map(|lot| {
            let per_kg = i64::from(kcal_per_kg_of(config, lot.food).0).max(1);
            i64::from(lot.kcal.0) * leavings(lot.food) / per_kg
        })
        .sum();
    if grams > 0 {
        ground_mut(state, at, minute).rubbish_g += grams as i32;
    }
}

/// A day of feet, weather and growth on every ground.
pub(crate) fn age_grounds(state: &mut ValleyState, minute: Minute) {
    let fires: Vec<PointCm> = state
        .foragers
        .iter()
        .filter(|p| p.alive && !p.on_the_move)
        .map(|p| fire_of(state, p))
        .collect();
    for &at in &fires {
        ground_mut(state, at, minute);
    }
    let config = &state.config;
    let year = config.days_per_year;
    let grows = in_window(config, config.leaf_season, minute);
    let mut rotten = 0;
    for ground in &mut state.grounds {
        let feet = fires.iter().filter(|&&at| at == ground.at).count() as i32;
        let worn = ground.plants_dm2 * (TREADS * feet).min(1_000) / 1_000;
        // Bare ground takes half a year to grow over.
        let grown = if grows { GROUND_DM2 * 2 / year } else { 0 };
        ground.plants_dm2 = (ground.plants_dm2 - worn + grown).min(GROUND_DM2);
        // Of what lies about and what is on the heap, a part rots that would be all of it in a year.
        for grams in [&mut ground.rubbish_g, &mut ground.heap_g] {
            *grams -= (*grams + year - 1) / year;
        }
        let logs = ground.logs.len();
        let lasts = LOG_YEARS * i64::from(year) * MINUTES_PER_DAY;
        ground.logs.retain(|log| minute.0 - log.laid.0 < lasts);
        rotten += logs - ground.logs.len();
    }
    state.totals.left_wood += rotten as i64 * i64::from(LOG_KG);
    // Nothing is left to see where nobody lives.
    state.grounds.retain(|g| {
        let traces = g.plants_dm2 < GROUND_DM2 || g.rubbish_g + g.heap_g > 0 || !g.logs.is_empty();
        traces || fires.contains(&g.at)
    });
}

/// Wood in the logs by all the fires.
pub fn log_wood(state: &ValleyState) -> i64 {
    let logs: usize = state.grounds.iter().map(|g| g.logs.len()).sum();
    logs as i64 * i64::from(LOG_KG)
}

pub(crate) fn digest(state: &ValleyState, write: &mut impl FnMut(i64)) {
    for g in &state.grounds {
        for v in [g.at.x.0, g.at.y.0, g.plants_dm2, g.rubbish_g, g.heap_g] {
            write(i64::from(v));
        }
        write(i64::from(g.shared));
        write(g.since.0);
        for log in &g.logs {
            write(log.side as i64);
            write(log.laid.0);
            write(log.by as i64);
        }
    }
    for p in &state.foragers {
        write(p.evening.place.map_or(-1, |place| place as i64));
        write(p.evening.bare_minutes);
    }
}

pub(crate) fn faults(state: &ValleyState) -> Vec<String> {
    let mut faults = Vec::new();
    for (i, g) in state.grounds.iter().enumerate() {
        let twice = state.grounds[..i].iter().any(|o| o.at == g.at);
        let sides: std::collections::BTreeSet<usize> = g.logs.iter().map(|l| l.side).collect();
        if twice
            || !(0..=GROUND_DM2).contains(&g.plants_dm2)
            || g.rubbish_g < 0
            || g.heap_g < 0
            || sides.len() != g.logs.len()
            || sides.iter().any(|&side| side >= LOGS)
        {
            faults.push(format!("the ground of a camp does not add up: {g:?}"));
        }
    }
    for (i, p) in state.foragers.iter().enumerate() {
        let Some(place) = p.evening.place.filter(|_| sits_at(state, i).is_some()) else {
            continue;
        };
        let shared = state.foragers[..i].iter().any(|o| {
            o.position == p.position
                && o.evening.place == Some(place)
                && sits_at(state, o.id).is_some()
        });
        if shared {
            faults.push(format!("person {i} sits on somebody at {:?}", p.position));
        }
    }
    faults
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{advance_valley, create_valley};
    use crate::heat::place_of;

    #[test]
    fn a_log_keeps_whoever_sits_on_it_off_the_cold_ground() {
        let config = ValleyConfig {
            weather: true,
            ..ValleyConfig::flat_land()
        };
        let mut state = create_valley(config).expect("test land");
        let mut sitting = None;
        for hour in 1..96 {
            advance_valley(&mut state, Minute(hour * 60));
            let by_fire = |p: &&Forager| sits_at(&state, p.id).is_some();
            sitting = state.foragers.iter().find(by_fire).map(|p| p.id);
            if sitting.is_some() {
                break;
            }
        }
        let id = sitting.expect("somebody sits by a fire");
        let place = state.foragers[id].evening.place.expect("a place");
        let (at, minute) = (state.foragers[id].position, state.minute);
        ground_mut(&mut state, at, minute).logs.clear();
        let bare = place_of(&state, id, minute).cover;
        ground_mut(&mut state, at, minute).logs.push(Log {
            side: place / 2,
            laid: minute,
            by: id,
        });
        assert_eq!(place_of(&state, id, minute).cover, bare + 100);
    }

    #[test]
    fn people_mind_the_mess_more_the_longer_they_stay_and_the_more_they_care() {
        let mut state = create_valley(ValleyConfig::flat_land()).expect("test land");
        let id = 0;
        let (at, minute) = (fire_of(&state, &state.foragers[id]), state.minute);
        ground_mut(&mut state, at, minute);
        let sees = |state: &ValleyState, z: i32, day: i64| {
            let mut state = state.clone();
            state.foragers[id].nature.traits.conscientiousness = z;
            state.foragers[id].position = state.foragers[id].hearth;
            state.foragers[id].bed.at = state.foragers[id].hearth;
            state.foragers[id].bed.leaves.0 = 10;
            let now = Minute(minute.0 + day * MINUTES_PER_DAY);
            care_seen(&state, id, &Mess::default(), now).is_some()
        };
        assert!(!sees(&state, 1_500, 0), "on the first day");
        assert!(sees(&state, 1_500, 1));
        assert!(!sees(&state, 0, 7));
        assert!(sees(&state, 0, 14));
        assert!(!sees(&state, -1_500, 14));
    }
}
