//! Evenings by the fire: who goes to sit with whom, and who tells what.

use crate::calendar::{dusk_minute, is_daylight, minute_of_day};
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::forager::at_hearth;
use crate::geometry::distance;
use crate::growth::age_milli;
use crate::kin::{closeness, fire_warms};
use crate::nature::trait_factor;
use crate::rng::{RngStream, StreamKind};
use crate::tales::{Held, Tale, regard_for};
use crate::tasks::{ActionReason, TaskKind};
use crate::ties::{Tie, goodwill_covers, tie_of};
use crate::units::{MINUTES_PER_DAY, Minute, PointCm};
use crate::wake::address;

/// Somebody telling something at a fire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Talk {
    pub fire: PointCm,
    pub teller: usize,
    pub tale: Tale,
    /// Who told the teller. `None` if they were there themselves.
    pub from: Option<usize>,
    pub started: Minute,
    pub until: Minute,
    /// Those who have sat there since it began.
    pub listeners: Vec<usize>,
}

/// A tale told to its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToldEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub fire: PointCm,
    pub tale: Tale,
    pub from: Option<usize>,
    pub started: Minute,
    pub listeners: Vec<usize>,
    /// The listeners to whom it was new.
    pub new_to: Vec<usize>,
}

/// How someone's evening has gone so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EveningSoFar {
    /// Since when they have sat alone at a fire away from home.
    pub alone: Option<Minute>,
    /// The fire they last went home from, and on what day.
    pub left: Option<(PointCm, i64)>,
}

/// What someone feels about going to sit with others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Evening {
    /// The fire they would rather be at than at home.
    pub go: Option<PointCm>,
    /// Whether they would rather stay where they sit than go home.
    pub stay: bool,
}

/// How long someone waits at a fire for others to come.
const WAITS_MINUTES: i64 = 20;

/// The fire `id` sits up at, if it burns.
pub fn sits_at(state: &ValleyState, id: usize) -> Option<PointCm> {
    let p = &state.foragers[id];
    let awake = (p.task.as_ref()).is_some_and(|t| t.reason == ActionReason::ByTheFire);
    (p.alive && awake && fire_warms(&state.foragers, &state.groups, p)).then_some(p.position)
}

/// Everybody who sits up at `fire`.
pub fn sitting_at(state: &ValleyState, fire: PointCm) -> Vec<usize> {
    (0..state.foragers.len())
        .filter(|&id| state.foragers[id].position == fire && sits_at(state, id).is_some())
        .collect()
}

/// Whether the fire at `at` away from the hearth of `person` burns, or `None` if there is none.
pub(crate) fn fire_away_burns(
    foragers: &[Forager],
    groups: &[crate::social::Group],
    person: &Forager,
) -> Option<bool> {
    let at = person.position;
    if let Some(camp) = groups
        .iter()
        .find(|g| g.dissolved_minute.is_none() && g.flag == at)
    {
        return Some(camp.fire_lit);
    }
    foragers
        .iter()
        .find(|o| o.alive && o.group_id.is_none() && o.hearth == at && at_hearth(o))
        .map(|o| o.warm)
}

/// What the company of `other` is worth to `me`, in thousandths of all the company they could want:
/// by how closely they are related or how much of their days they share, and by what they were told
/// of them. Nothing if they do not know them.
fn worth_of(state: &ValleyState, me: &Forager, other: &Forager) -> i64 {
    let config = &state.config;
    let tie = me.ties.get(&other.id).copied();
    let kin = i64::from(closeness(&state.foragers, me, other));
    let regard = regard_for(config, me, other.id);
    if tie.is_none_or(|t| t.familiarity <= 0) && kin == 0 && regard <= 0 {
        return 0;
    }
    let together = tie.map_or(0, |t| {
        t.familiarity * i64::from(config.tie_fade_per_million_per_day) / 1_000_000
    });
    let grievance = tie.map_or(0, |t| t.grievance);
    ((together * 1_000 / MINUTES_PER_DAY).max(kin).max(50)
        + (regard - grievance) * 1_000 / MINUTES_PER_DAY)
        .clamp(0, 900)
}

/// Whether somebody who sits at the fire where `id` came to sit is glad to have them there.
pub(crate) fn welcome(state: &ValleyState, id: usize, there: &[usize]) -> bool {
    let guest = &state.foragers[id];
    there.iter().any(|&host| {
        let host = &state.foragers[host];
        let tie = tie_of(&host.ties, id);
        let kin = closeness(&state.foragers, host, guest);
        let tie = Tie {
            familiarity: tie.familiarity + regard_for(&state.config, host, id),
            ..tie
        };
        worth_of(state, host, guest) > 0
            && goodwill_covers(&state.config, host.nature.give_goodwill_per_mille, tie, kin)
    })
}

/// What the company of those who sit up where `id` is means to them, in thousandths of all the company
/// they could want.
pub(crate) fn company_at(state: &ValleyState, id: usize) -> i64 {
    let me = &state.foragers[id];
    let outgoing = i64::from(trait_factor(
        state.config.extraversion_rule,
        me.nature.traits.extraversion,
    ));
    let there = sitting_at(state, me.position);
    let lonely = (there.iter())
        .filter(|&&o| o != id)
        .fold(1_000, |lonely, &o| {
            lonely * (1_000 - worth_of(state, me, &state.foragers[o])) / 1_000
        });
    (1_000 - lonely) * outgoing / 1_000
}

/// What `id` makes of the evening, from who is awake around them.
pub(crate) fn evening_of(state: &ValleyState, id: usize, minute: Minute) -> Evening {
    let config = &state.config;
    let me = &state.foragers[id];
    if is_daylight(config, minute) || minute_of_day(minute) < dusk_minute(config, minute) {
        return Evening::default();
    }
    let today = minute.day();
    let burns = |p: &Forager| fire_warms(&state.foragers, &state.groups, p);
    let mut fires: Vec<(PointCm, Option<usize>)> = state
        .groups
        .iter()
        .filter(|g| {
            let known = me.group_id == Some(g.id) || me.memory.known_flags.contains(&g.id);
            g.dissolved_minute.is_none() && g.fire_lit && known
        })
        .map(|g| (g.flag, Some(g.id)))
        .collect();
    for o in &state.foragers {
        let alone = o.alive && o.group_id.is_none() && at_hearth(o) && burns(o);
        if alone && !fires.iter().any(|f| f.0 == o.hearth) {
            fires.push((o.hearth, None));
        }
    }
    fires.retain(|&(fire, _)| fire != me.hearth && distance(fire, me.hearth) <= config.earshot_cm);
    if fires.is_empty() {
        return Evening::default();
    }

    let up: Vec<&Forager> = state
        .foragers
        .iter()
        .filter(|o| {
            let sits = |r| matches!(r, ActionReason::ByTheFire | ActionReason::GoingToTheFire);
            o.alive && o.id != id && o.task.as_ref().is_some_and(|t| sits(t.reason))
        })
        .collect();
    let share = |lonely: i64, worth: i64| lonely * (1_000 - worth) / 1_000;
    let resting = |o: &Forager| o.task.as_ref().is_some_and(|t| t.kind == TaskKind::Rest);
    let home = up
        .iter()
        .filter(|o| o.position == me.hearth && resting(o))
        .fold(1_000, |lonely, o| share(lonely, worth_of(state, me, o)));
    let home = 1_000 - home;
    let company = |fire: PointCm, camp: Option<usize>| {
        1_000
            - up.iter().fold(1_000, |lonely, o| {
                let worth = if o.position == fire && resting(o) {
                    worth_of(state, me, o)
                } else if camp.is_some() && camp == me.group_id && o.group_id == camp {
                    // They may come too, unless they are at home with them.
                    let apart = o.hearth != me.hearth;
                    i64::from(apart) * worth_of(state, me, o) / 2
                } else {
                    0
                };
                share(lonely, worth)
            })
    };
    let outgoing = i64::from(trait_factor(
        config.extraversion_rule,
        me.nature.traits.extraversion,
    ));
    let mut rng = RngStream::for_substream(
        config.seed,
        StreamKind::Evening {
            day: today as u32,
            forager_id: id as u32,
        },
    );
    let mood = 500 + i64::from(rng.int(1_001));
    // Whoever shivers with no fire at home goes for the warmth, whoever sits there.
    let cold =
        config.weather && me.heat.owed > 0 && !crate::cooking::home_fire(state, id, minute).ready;
    let warmth = if cold { WARMTH } else { 0 };
    let pull = |fire, camp| company(fire, camp) * outgoing / 1_000 * mood / 1_000 + warmth;

    if let Some(&(fire, camp)) = fires
        .iter()
        .find(|f| f.0 == me.position)
        .filter(|_| !at_hearth(me))
    {
        let there = sitting_at(state, fire);
        let waited = (me.evening.alone).is_some_and(|since| minute.0 - since.0 >= WAITS_MINUTES);
        let own = camp.is_some() && camp == me.group_id;
        return Evening {
            go: None,
            // While everybody there sleeps, nobody minds someone who warms up.
            stay: (cold || !waited)
                && (own || welcome(state, id, &there) || cold && there.is_empty())
                && pull(fire, camp) > home,
        };
    }
    let child = me.nature.work_per_mille.0 < 1_000;
    let with_parent = |fire: PointCm| {
        [me.mother_id, me.father_id, me.raised_by]
            .into_iter()
            .flatten()
            .any(|p| state.foragers[p].position == fire && state.foragers[p].alive)
    };
    let go = fires
        .iter()
        .filter(|&&(fire, camp)| {
            me.evening.left != Some((fire, today))
                && (camp.is_some() && camp == me.group_id || !child || with_parent(fire))
        })
        .map(|&(fire, camp)| {
            let walk = i64::from(distance(fire, me.position).0) * WALK_PER_KM / 100_000;
            (pull(fire, camp) - walk - STANDING_UP, fire)
        })
        .filter(|&(gain, _)| gain > home)
        .max_by_key(|&(gain, fire)| (gain, -fire.x.0, -fire.y.0))
        .map(|(_, fire)| fire);
    Evening { go, stay: false }
}

/// What a fire is worth to somebody who shivers without one: as much as all the company there could be.
const WARMTH: i64 = 1_000;

/// What a kilometre in the dark takes away from the pleasure of company, in its thousandths, and
/// what it takes to get up at all.
const WALK_PER_KM: i64 = 1_000;
const STANDING_UP: i64 = 100;

/// `id` was at a fire until now. If they were telling something and came to its end, those who
/// heard all of it now know it too.
pub(crate) fn finish_tale(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let Some(i) = (state.talks.iter()).position(|t| t.teller == id && t.until <= minute) else {
        return;
    };
    let talk = state.talks.remove(i);
    let limit = state.config.tales_remembered as usize;
    let Some(told) = state.foragers[id].tales.get(&talk.tale).copied() else {
        return;
    };
    let mut new_to = Vec::new();
    for &listener in &talk.listeners {
        let tales = &mut state.foragers[listener].tales;
        let known = tales.get(&talk.tale).is_some();
        tales.hear(id, &told, minute, limit);
        if !known && tales.get(&talk.tale).is_some() {
            new_to.push(listener);
        }
    }
    if talk.listeners.is_empty() {
        return;
    }
    state.foragers[id].tales.mark_told(&talk.tale, minute);
    events.push(ValleyEvent::Told(ToldEvent {
        minute,
        forager_id: id,
        fire: talk.fire,
        tale: talk.tale,
        from: talk.from,
        started: talk.started,
        listeners: talk.listeners,
        new_to,
    }));
}

/// `id` tells and hears nothing more anywhere but at the fire `now`.
pub(crate) fn leave_talks(state: &mut ValleyState, id: usize, now: Option<PointCm>) {
    state
        .talks
        .retain(|t| t.teller != id || now == Some(t.fire));
    for talk in &mut state.talks {
        if now != Some(talk.fire) {
            talk.listeners.retain(|&l| l != id);
        }
    }
}

/// `id` has turned to something else, or sat down again, having sat at the fire `was` before.
pub(crate) fn settle_evening(
    state: &mut ValleyState,
    id: usize,
    was: Option<PointCm>,
    minute: Minute,
) {
    let now = sits_at(state, id);
    leave_talks(state, id, now);
    if was.is_none() && now.is_none() {
        return;
    }

    let home = state.foragers[id].hearth;
    if now != was {
        if let Some(fire) = was {
            if fire != home {
                state.foragers[id].evening.left = Some((fire, minute.day()));
            }
            // Whoever is left behind alone thinks again.
            if let [last] = sitting_at(state, fire)[..]
                && state.foragers[last].hearth != fire
            {
                address(state, last, minute);
            }
        }
        // Someone who lives alone calls to their own fire as well.
        let me = &state.foragers[id];
        let own = me.group_id.is_none() && fire_warms(&state.foragers, &state.groups, me);
        if let Some(fire) = now.filter(|&fire| fire != home || own) {
            call_to(state, id, fire, minute);
        }
    }
    let alone = now.filter(|&fire| fire != home && sitting_at(state, fire).len() == 1);
    let so_far = &mut state.foragers[id].evening;
    so_far.alone = alone.and(so_far.alone.or(Some(minute)));
    if let Some(since) = so_far.alone {
        address(
            state,
            id,
            Minute(since.0 + WAITS_MINUTES).max(Minute(minute.0 + 1)),
        );
    }

    if let Some(talk) = state.talks.iter().find(|t| t.teller == id) {
        let until = talk.until;
        address(state, id, until);
    }
    for fire in [was, now.filter(|_| now != was)].into_iter().flatten() {
        speak_up(state, fire, minute);
    }
}

/// `id` came to sit at `fire`: those who sit up at their own hearths around it see it and may
/// think again, and nobody there is alone any more.
fn call_to(state: &mut ValleyState, id: usize, fire: PointCm, minute: Minute) {
    let camp = state.foragers[id].group_id;
    for other in 0..state.foragers.len() {
        if other == id || sits_at(state, other).is_none() {
            continue;
        }
        let o = &mut state.foragers[other];
        if o.position == fire {
            o.evening.alone = None;
            continue;
        }
        let near = distance(o.position, fire) <= state.config.earshot_cm;
        let theirs = (o.group_id == camp && camp.is_some()) || o.group_id.is_none();
        let gone_home = o.evening.left == Some((fire, minute.day()));
        if near && theirs && at_hearth(o) && !gone_home {
            // Who only just sat down looks round a minute later.
            let next = minute.max(Minute(o.last_wake_minute.0 + 1));
            address(state, other, next);
        }
    }
}

/// If nobody is talking at `fire`, whoever there most wants to tell something begins.
fn speak_up(state: &mut ValleyState, fire: PointCm, minute: Minute) {
    if state.talks.iter().any(|t| t.fire == fire) {
        return;
    }
    let config = &state.config;
    let there: Vec<usize> = sitting_at(state, fire)
        .into_iter()
        .filter(|&id| {
            let born = state.foragers[id].birth_minute;
            age_milli(config, born, minute) >= config.learns_from_age_milli
        })
        .collect();
    if there.len() < 2 {
        return;
    }
    let mut most: Option<(i64, usize, Held, i64)> = None;
    for &id in &there {
        let p = &state.foragers[id];
        let mut rng = RngStream::for_substream(
            config.seed,
            StreamKind::Talk {
                minute,
                forager_id: id as u32,
            },
        );
        // Between half and once and a half as long, or as keen, as usual.
        let mut about = || 500 + i64::from(rng.int(1_001));
        let (keen, takes) = (about(), about());
        let outgoing = i64::from(trait_factor(
            config.extraversion_rule,
            p.nature.traits.extraversion,
        ));
        let best = p
            .tales
            .0
            .iter()
            .map(|h| (h.urge(minute) * about() / 1_000, *h))
            .reduce(|a, b| if b.0 > a.0 { b } else { a });
        let Some((urge, held)) = best else {
            continue;
        };
        let wish = urge * outgoing / 1_000 * keen / 1_000;
        if wish > 0 && most.is_none_or(|m| wish > m.0) {
            most = Some((wish, id, held, takes));
        }
    }
    let Some((_, teller, held, takes)) = most else {
        return;
    };
    let until = Minute(minute.0 + (config.tale_minutes.0 * takes / 1_000).max(1));
    state.talks.push(Talk {
        fire,
        teller,
        tale: held.tale,
        from: held.from,
        started: minute,
        until,
        listeners: there.into_iter().filter(|&id| id != teller).collect(),
    });
    address(state, teller, until);
}

/// What does not add up in the talk of the evening.
pub(crate) fn talk_violations(state: &ValleyState) -> Vec<String> {
    let mut errors = Vec::new();
    for (i, t) in state.talks.iter().enumerate() {
        if state.talks[..i].iter().any(|o| o.fire == t.fire) {
            errors.push(format!("two people talk at once at {:?}", t.fire));
        }
        let teller = &state.foragers[t.teller];
        if !teller.alive || teller.position != t.fire {
            errors.push(format!("person {} talks at a fire they left", t.teller));
        }
        if teller.tales.get(&t.tale).is_none() {
            errors.push(format!("person {} tells what they do not know", t.teller));
        }
        for &l in &t.listeners {
            if l == t.teller || state.foragers[l].position != t.fire {
                errors.push(format!("person {l} listens from elsewhere"));
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ValleyConfig;
    use crate::engine::{advance_valley, create_valley};
    use crate::heat::place_of;
    use crate::units::Kg;

    #[test]
    fn whoever_shivers_without_wood_goes_to_a_fire_nearby_and_is_warmed_there() {
        let config = ValleyConfig {
            weather: true,
            ..ValleyConfig::flat_land()
        };
        let mut state = create_valley(config).expect("test land");
        advance_valley(&mut state, Minute(3 * 60));
        let night = Minute(22 * 60);
        let home = state.foragers[0].position;
        // The others sleep out of reach, but for one 60 m away with a fire.
        for (id, p) in state.foragers.iter_mut().enumerate() {
            p.group_id = None;
            p.position = home;
            p.position.x.0 += match id {
                0 => 0,
                1 => 6_000,
                _ => 60_000,
            };
            p.hearth = p.position;
            (p.wood, p.warm, p.heat.owed) = (Kg(0), id == 1, 0);
            p.nature.work_per_mille = crate::units::PerMille(1_000);
            p.task = None;
        }
        state.groups.clear();
        let fire = state.foragers[1].hearth;
        assert_eq!(
            evening_of(&state, 0, night).go,
            None,
            "warm, and nobody is up"
        );
        state.foragers[0].heat.owed = 60;
        assert_eq!(evening_of(&state, 0, night).go, Some(fire));
        state.foragers[0].wood = Kg(500);
        assert_eq!(
            evening_of(&state, 0, night).go,
            None,
            "wood for a fire at home"
        );

        state.foragers[0].wood = Kg(0);
        let cold = place_of(&state, 0, night).fire;
        state.foragers[0].position = fire;
        assert!(place_of(&state, 0, night).fire > cold);
        assert!(evening_of(&state, 0, night).stay);
        state.foragers[0].heat.owed = 0;
        assert!(!evening_of(&state, 0, night).stay, "warm again");
    }
}
