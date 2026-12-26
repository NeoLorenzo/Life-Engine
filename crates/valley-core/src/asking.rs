//! People driven by hunger go to a camp they know of and ask for help. Whoever they meet there decides
//! alone whether to take them in; those taken in stay as guests until they have recovered, and then
//! weigh going home against staying for good.

use crate::calendar::{day_of, dusk_minute, is_daylight, minute_of_day};
use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyEvent, ValleyState, ValleyWorkspace};
use crate::food::carried_kcal;
use crate::forager::in_range;
use crate::geometry::distance;
use crate::homes::{self, MovePlan};
use crate::kin::{can_walk, closeness};
use crate::mesh::{GroundMesh, mesh_height};
use crate::nature::{Personality, trait_factor};
use crate::orphans::left_alone;
use crate::stores::store_kcal;
use crate::tasks::TaskKind;
use crate::ties::{NO_TIE, Tie, put_tie, tie_of};
use crate::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PointCm};

/// Nobody leaves to ask before this time of day: by evening the others are home.
const SETS_OUT_FROM: i64 = MINUTES_PER_DAY / 2;
/// How long after dusk someone waits at a camp for its people.
const WAITS_AFTER_DUSK: i64 = 60;
/// Time they want to have there before dusk.
const BEFORE_DUSK: i64 = 60;
/// Height of a standing person's eyes, and of the flames of a camp's fire.
const EYE_CM: i64 = 160;
const FLAME_CM: i64 = 100;
/// Distance between the points at which a hill could hide a fire.
const SIGHT_STEP_CM: i64 = 5_000;

/// Whom someone goes to for help.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Host {
    Camp(usize),
    Person(usize),
}

/// On the way to ask for help, or waiting there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plea {
    pub host: Host,
    pub at: PointCm,
    pub since: Minute,
}

/// Living at someone else's camp until they have recovered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guest {
    /// Who took them in.
    pub host: usize,
    pub since: Minute,
    /// Where they lived before, and how hungry they were there.
    pub home: PointCm,
    pub hunger: i64,
}

/// What they remember of how their reserves were some days ago.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reserves {
    pub day: i64,
    pub kcal: Kcal,
    pub falling: bool,
}

/// Somewhere they could go for help, and how their ties with the people there count: minutes for
/// them, or against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpNear {
    pub host: Host,
    pub at: PointCm,
    pub liking: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PleaNews {
    SetOut,
    /// A child left alone sets out to find somebody to raise them.
    SetOutAlone,
    /// `at_once` if they live there from now on, and do not go home for others first.
    TakenIn {
        host_id: usize,
        at_once: bool,
    },
    Refused {
        host_id: usize,
    },
    /// They leave without anybody having taken them in.
    TurnedAway,
    /// A guest stays for good.
    Stays,
    /// A guest means to go home.
    GoesHome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PleaEvent {
    pub minute: Minute,
    pub forager_id: usize,
    /// The camp it is about, if it is a camp.
    pub group_id: Option<usize>,
    pub news: PleaNews,
}

/// The hunger, out of 1,000, someone puts up with before they go to others for help. The more
/// withdrawn and the more anxious they are, the longer they wait.
pub fn endures(config: &ValleyConfig, traits: &Personality) -> i64 {
    let shy = traits.neuroticism - traits.extraversion;
    i64::from(trait_factor(config.endure_rule, shy))
}

/// How hungry the worst off of those `id` provides for is, themselves included, and whether that
/// one's reserves have been falling.
fn plight(state: &ValleyState, id: usize, minute: Minute) -> (i64, bool) {
    let of = |o: usize| {
        let p = &state.foragers[o];
        (p.hunger_per_mille(&state.config), p.reserves.falling)
    };
    let children = state.provided_children(id, minute).into_iter().map(of);
    children.chain([of(id)]).max().expect("themselves at least")
}

/// Whether hunger drives `id` to others.
pub(crate) fn driven(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let p = &state.foragers[id];
    if !p.alive
        || p.on_the_move
        || p.move_to.is_some()
        || p.nature.work_per_mille.0 < 1_000
        || !homes::grown(state, id)
        || !can_walk(&state.config, p)
    {
        return false;
    }
    in_need(state, id, minute)
}

/// Whether the hunger of `id` and of those they provide for has grown past what they put up with,
/// with their reserves falling, no food in hand and less than a day's at home.
pub(crate) fn in_need(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let p = &state.foragers[id];
    if carried_kcal(&p.carried) > 0 {
        return false;
    }
    let (hunger, falling) = plight(state, id, minute);
    falling
        && hunger >= endures(&state.config, &p.nature.traits)
        && store_kcal(&p.store) + state.shared_store_kcal(id)
            < crate::household::day_need_kcal(state, id)
}

/// Compares their reserves with some days ago.
pub(crate) fn watch_reserves(config: &ValleyConfig, person: &mut Forager, minute: Minute) {
    let (today, now) = (day_of(minute), person.energy_kcal);
    if today >= person.reserves.day + i64::from(config.help_watch_days) {
        person.reserves = Reserves {
            day: today,
            kcal: now,
            falling: now < person.reserves.kcal,
        };
    }
}

/// Whether they were turned away by `host` too lately to try again.
pub(crate) fn tried(config: &ValleyConfig, person: &Forager, host: Host, today: i64) -> bool {
    person
        .turned_away
        .get(&host)
        .is_some_and(|&day| today < day + i64::from(config.help_again_days))
}

/// Whether anybody turned them away lately.
pub(crate) fn turned_away_lately(config: &ValleyConfig, person: &Forager, minute: Minute) -> bool {
    let today = day_of(minute);
    (person.turned_away.keys()).any(|&host| tried(config, person, host, today))
}

/// Where `id` could go for help now: the camps they know of, or else where they last saw somebody.
/// Someone who only just came to live with others goes nowhere. Children left alone do not wait for
/// hunger, and go no further than they may at their age.
pub(crate) fn help_near(state: &ValleyState, id: usize, minute: Minute) -> Vec<HelpNear> {
    let person = &state.foragers[id];
    let stay = i64::from(state.config.guest_days);
    let just_came = (person.guest).is_some_and(|guest| day_of(minute) < day_of(guest.since) + stay);
    if just_came
        || !is_daylight(&state.config, minute)
        || minute_of_day(minute) < SETS_OUT_FROM
        || person.plea.is_some()
        || !(driven(state, id, minute) || left_alone(state, id))
    {
        return Vec::new();
    }
    let config = &state.config;
    let today = day_of(minute);
    // Whom they hold something against they would rather not ask, until they are starving.
    let (hunger, _) = plight(state, id, minute);
    let child = person.nature.work_per_mille.0 < 1_000;
    let endured = if child {
        0
    } else {
        endures(config, &person.nature.traits)
    };
    let bears_asking = |others: &[usize]| {
        let held: i64 = others
            .iter()
            .map(|&o| tie_of(&person.ties, o).grievance)
            .sum();
        hunger >= (endured + held).min(1_000)
    };
    let liking = |others: Vec<usize>| -> i64 {
        let ties = others.into_iter().map(|o| tie_of(&person.ties, o));
        ties.map(|t| {
            t.familiarity * i64::from(config.trust_per_mille.0) / 1_000
                - t.credit.max(0)
                - t.grievance
        })
        .sum()
    };
    let camps: Vec<HelpNear> = person
        .memory
        .known_flags
        .iter()
        .filter(|&&gid| person.group_id != Some(gid))
        .filter(|&&gid| state.groups[gid].dissolved_minute.is_none())
        .filter(|&&gid| in_range(person, state.groups[gid].flag))
        .filter(|&&gid| !tried(config, person, Host::Camp(gid), today))
        .filter_map(|&gid| {
            let known = homes::known_in(state, id, gid);
            bears_asking(&known).then(|| HelpNear {
                host: Host::Camp(gid),
                at: state.groups[gid].flag,
                liking: liking(known),
            })
        })
        .collect();
    if !camps.is_empty() {
        return camps;
    }
    if person.searched_day == today {
        return camps;
    }
    let lately = minute.0 - i64::from(config.help_again_days) * MINUTES_PER_DAY;
    let seen = person.memory.seen_minute.iter().enumerate();
    seen.filter(|&(o, &m)| {
        m >= 0
            && m >= lately
            && o != id
            && person.partner_id != Some(o)
            && homes::grown(state, o)
            // Whoever lives in a camp they know of is to be found there.
            && state.foragers[o].group_id.is_none_or(|gid| {
                person.group_id != Some(gid) && !person.memory.known_flags.contains(&gid)
            })
            && !tried(config, person, Host::Person(o), today)
            && bears_asking(&[o])
    })
    .filter_map(|(o, _)| {
        Some(HelpNear {
            host: Host::Person(o),
            at: person.memory.met_position[o].filter(|&at| in_range(person, at))?,
            liking: liking(vec![o]),
        })
    })
    .collect()
}

/// Whether the light of a fire at `fire` reaches someone standing at `from`, with no hill between.
fn sees_fire(config: &ValleyConfig, mesh: &GroundMesh, from: PointCm, fire: PointCm) -> bool {
    let way = i64::from(distance(from, fire).0);
    if way > i64::from(config.fire_sight_cm.0) {
        return false;
    }
    let height = |p: PointCm| i64::from(mesh_height(mesh, p.x.0, p.y.0));
    let (eye, flame) = (height(from) + EYE_CM, height(fire) + FLAME_CM);
    let steps = way / SIGHT_STEP_CM + 1;
    (1..steps).all(|k| {
        let part = |a: i32, b: i32| Cm(a + (i64::from(b - a) * k / steps) as i32);
        let p = PointCm::new(part(from.x.0, fire.x.0), part(from.y.0, fire.y.0));
        height(p) <= eye + (flame - eye) * k / steps
    })
}

/// Someone in need who is awake in the dark looks for the fires of others.
fn look_for_fires(state: &mut ValleyState, id: usize, minute: Minute) {
    if is_daylight(&state.config, minute) {
        return;
    }
    let person = &state.foragers[id];
    let seen: Vec<usize> = state
        .groups
        .iter()
        .filter(|g| g.dissolved_minute.is_none() && g.fire_lit)
        .filter(|g| !person.memory.known_flags.contains(&g.id))
        .filter(|g| sees_fire(&state.config, &state.nav.mesh, person.position, g.flag))
        .map(|g| g.id)
        .collect();
    state.foragers[id].memory.known_flags.extend(seen);
}

/// Whoever `id` meets in need tells them of the camps they know, and the way there.
fn hear_of_camps(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    near: &[usize],
    workspace: &mut ValleyWorkspace,
) {
    for &o in near {
        let teller = &state.foragers[o];
        let asleep = (teller.task.as_ref()).is_some_and(|t| t.kind == TaskKind::Sleep);
        if !teller.alive || asleep || !homes::grown(state, o) {
            continue;
        }
        let known = &state.foragers[id].memory.known_flags;
        let news: Vec<usize> = (teller.memory.known_flags.iter().copied())
            .filter(|gid| !known.contains(gid))
            .filter(|&gid| state.groups[gid].dissolved_minute.is_none())
            .collect();
        for gid in news {
            state.foragers[id].memory.known_flags.push(gid);
            homes::show_the_way(state, o, id, state.groups[gid].flag, minute, workspace);
        }
    }
}

/// Minutes of goodwill `host` has for taking `id` in: what they feel by nature, by what they shared
/// and by blood, less what is owed them, what they hold against `id`, and their own hunger.
pub(crate) fn goodwill(state: &ValleyState, host: usize, id: usize) -> i64 {
    let config = &state.config;
    let (them, me) = (&state.foragers[host], &state.foragers[id]);
    let tie = them.ties.get(&id).copied().unwrap_or(NO_TIE);
    let kind = i64::from(them.nature.give_goodwill_per_mille.0);
    let welcome = config.welcome_minutes.0;
    let kin = i64::from(closeness(&state.foragers, them, me));
    let shared = tie.familiarity * i64::from(config.trust_per_mille.0) / 1_000;
    let good = (shared + welcome) * kind / 1_000 + config.kin_goodwill_minutes.0 * kin / 1_000;
    let strain = welcome * (500 + them.hunger_per_mille(config)) / 1_000;
    good - tie.credit.max(0) - tie.grievance - strain
}

/// `id` remembers that `host` turned them away today, and holds it against them.
pub(crate) fn turned_down(state: &mut ValleyState, id: usize, host: usize, today: i64) {
    let grievance = state.config.refusal_grievance_minutes.0;
    let cap = state.config.ties_remembered as usize;
    let person = &mut state.foragers[id];
    person.turned_away.insert(Host::Person(host), today);
    let held = tie_of(&person.ties, host);
    let tie = Tie {
        grievance: held.grievance + grievance,
        ..held
    };
    put_tie(&mut person.ties, cap, host, tie);
}

/// What came of asking.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Asked {
    /// They ask whoever is here for food too, strangers included.
    pub asks: bool,
    /// They live here from now on.
    pub rehomed: bool,
}

/// Someone driven by hunger asks everyone they meet from another camp for a place there, and gives
/// up in the evening.
pub(crate) fn ask_for_a_place(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    near: &[usize],
    workspace: &mut ValleyWorkspace,
    events: &mut Vec<ValleyEvent>,
) -> Asked {
    watch_reserves(&state.config, &mut state.foragers[id], minute);
    if state.foragers[id].move_to.is_some() || state.foragers[id].on_the_move {
        state.foragers[id].plea = None;
    }
    if state.foragers[id].plea.is_none() && !driven(state, id, minute) && !left_alone(state, id) {
        return Asked::default();
    }
    look_for_fires(state, id, minute);
    hear_of_camps(state, id, minute, near, workspace);
    let today = day_of(minute);
    let tell = |events: &mut Vec<ValleyEvent>, group_id, news| {
        events.push(ValleyEvent::Plea(PleaEvent {
            minute,
            forager_id: id,
            group_id,
            news,
        }));
    };
    let me = &state.foragers[id];
    // Children do not ask for a place as guests, but for somebody to raise them.
    let asks = me.nature.work_per_mille.0 >= 1_000;
    let mut hosts: Vec<(i64, i64, usize, usize)> = near
        .iter()
        .filter(|_| asks)
        .filter_map(|&o| {
            let p = &state.foragers[o];
            let gid = p.group_id.filter(|&gid| me.group_id != Some(gid))?;
            let awake = p.task.as_ref().is_none_or(|t| t.kind != TaskKind::Sleep);
            let settled_there = p.guest.is_none() && p.move_to.is_none() && !p.on_the_move;
            let free = p.alive && awake && settled_there && homes::grown(state, o);
            (free && !tried(&state.config, me, Host::Person(o), today)).then(|| {
                let tie = tie_of(&me.ties, o);
                let kin = i64::from(closeness(&state.foragers, me, p));
                (-kin, tie.grievance - tie.familiarity, o, gid)
            })
        })
        .collect();
    hosts.sort_unstable();
    for (_, _, host, gid) in hosts {
        if goodwill(state, host, id) >= 0 {
            let plan = MovePlan {
                proposer: id,
                day: today + 1,
                group_id: Some(gid),
                flag: state.groups[gid].flag,
                host: Some(host),
            };
            let Some(rehomed) = homes::go_as_guest(state, id, plan, minute, workspace) else {
                continue;
            };
            let news = PleaNews::TakenIn {
                host_id: host,
                at_once: rehomed,
            };
            tell(events, Some(gid), news);
            state.foragers[id].plea = None;
            return Asked {
                asks: true,
                rehomed,
            };
        }
        turned_down(state, id, host, today);
        tell(events, Some(gid), PleaNews::Refused { host_id: host });
    }

    if let Some(plea) = state.foragers[id].plea {
        let there = state.foragers[id].position == plea.at;
        let late = day_of(plea.since) != today
            || minute_of_day(minute) >= dusk_minute(&state.config, minute) + WAITS_AFTER_DUSK;
        let (group_id, gone) = match plea.host {
            Host::Camp(gid) => {
                let group = &state.groups[gid];
                let gone = group.dissolved_minute.is_some() || group.flag != plea.at;
                (Some(gid), gone)
            }
            Host::Person(_) => (None, there),
        };
        if late || gone {
            let sight = state.config.sight_radius_cm;
            let person = &mut state.foragers[id];
            person.plea = None;
            match plea.host {
                Host::Camp(_) => _ = person.turned_away.insert(plea.host, today),
                // Whoever was last seen around here and is not in sight has gone elsewhere.
                Host::Person(who) => {
                    person.searched_day = today;
                    let memory = &mut person.memory;
                    for (o, at) in memory.met_position.iter_mut().enumerate() {
                        let missed = there
                            && memory.seen_minute[o] < minute.0
                            && at.is_some_and(|at| distance(at, plea.at) <= sight);
                        if missed || o == who && !there {
                            *at = None;
                        }
                    }
                }
            }
            if there && group_id.is_some() {
                tell(events, group_id, PleaNews::TurnedAway);
            }
        }
    }
    Asked {
        asks: true,
        rehomed: false,
    }
}

/// When someone waiting at a camp to ask for help gives up.
pub(crate) fn waits_until(config: &ValleyConfig, minute: Minute) -> i64 {
    minute.0 - minute_of_day(minute) + dusk_minute(config, minute) + WAITS_AFTER_DUSK
}

/// Firewood a guest puts on the camp's fire pays off what they owe the people there, the largest
/// debt first, at the time it took them to gather it.
pub(crate) fn work_off(state: &mut ValleyState, id: usize, wood: Kg) {
    let person = &state.foragers[id];
    if person.guest.is_none() {
        return;
    }
    let rate = i64::from(person.skills.wood_rate).max(1);
    let mut minutes = i64::from(wood.0) * 60 / rate;
    let mut owed: Vec<(i64, usize)> = person
        .ties
        .iter()
        .filter(|&(&o, t)| t.credit < 0 && state.foragers[o].group_id == person.group_id)
        .map(|(&o, t)| (t.credit, o))
        .collect();
    owed.sort_unstable();
    for (credit, o) in owed {
        let paid = minutes.min(-credit);
        minutes -= paid;
        let mine = state.foragers[id]
            .ties
            .get_mut(&o)
            .expect("a tie they hold");
        mine.credit += paid;
        if let Some(theirs) = state.foragers[o].ties.get_mut(&id) {
            theirs.credit = (theirs.credit - paid).max(theirs.credit.min(0));
        }
    }
}

/// How hungry the worst off of `people` is.
pub(crate) fn hunger_of(state: &ValleyState, people: impl Iterator<Item = usize>) -> i64 {
    people
        .map(|id| state.foragers[id].hunger_per_mille(&state.config))
        .max()
        .unwrap_or(0)
}

/// Whether a walk of `go` minutes leaves them time there, with `left` minutes until dusk.
#[inline]
pub(crate) const fn in_time(go: i64, left: i64) -> bool {
    go + BEFORE_DUSK < left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_withdrawn_and_the_anxious_wait_longer_and_nobody_waits_past_starving() {
        let c = ValleyConfig::default();
        let with = |extraversion, neuroticism| {
            let traits = Personality {
                extraversion,
                neuroticism,
                ..Personality::default()
            };
            endures(&c, &traits)
        };
        assert_eq!(with(0, 0), 500);
        assert!(with(1_000, 0) < with(0, 0) && with(0, 0) < with(-1_000, 0));
        assert!(with(0, 1_000) > with(0, 0));
        assert_eq!(with(-3_000, 3_000), 1_000);
    }
}
