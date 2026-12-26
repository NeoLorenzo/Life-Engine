//! Children whose parents have both died ask the grown-ups around them to take them in. Each of
//! those decides for themselves, and whoever says yes raises the child from then on.

use crate::asking::{self, Host, PleaEvent, PleaNews};
use crate::burial::knows_dead;
use crate::calendar::day_of;
use crate::cooking::inherit_spits;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::forager::food_per_hour;
use crate::geometry::distance_sq;
use crate::growth::{age_milli, day_need};
use crate::homes::enter;
use crate::household::members;
use crate::huts::settle_places;
use crate::kin::{can_walk, closeness, needs_raising, siblings};
use crate::nursing::{gives_milk, milk_only, nursling};
use crate::social::dissolve_if_alone;
use crate::tasks::{TaskKind, position_at_map};
use crate::ties::tie_of;
use crate::units::{Kg, Minute, PointCm};
use crate::wake::address;

/// Somebody took in a child whose parents have died.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TookInEvent {
    pub minute: Minute,
    pub child: usize,
    pub by: usize,
    /// The camp the child lives in from now on.
    pub group_id: Option<usize>,
}

/// Whether `id` knows that the parents of `child` have died: they saw them lie there, or were told.
fn knows_of_loss(state: &ValleyState, id: usize, child: &Forager) -> bool {
    let parents = child.family().parents();
    (parents.into_iter().flatten()).all(|parent| knows_dead(state, id, parent))
}

/// Whether anybody near `child` can tell that nobody looks after them: too small to walk, they have
/// cried for water so long that whoever went away and left them is not coming back.
fn cries(state: &ValleyState, child: &Forager) -> bool {
    !can_walk(&state.config, child)
        && child.water_deficit_ml >= child.nature.thirst_thresholds.urgent
}

/// Whether `a` and `b` are within talking distance now.
fn within_talk(state: &ValleyState, a: &Forager, b: &Forager, minute: Minute) -> bool {
    let at = |p: &Forager| position_at_map(&state.route_paths, p.position, p.task.as_ref(), minute);
    let talk = i64::from(state.config.talk_radius_cm.0);
    distance_sq(at(a), at(b)) <= (talk * talk) as u64
}

/// The order in which `child` turns to people: the closest relative first, then whoever they know
/// best.
pub(crate) fn turns_to(state: &ValleyState, child: &Forager, other: usize) -> (i32, i64, usize) {
    let tie = tie_of(&child.ties, other);
    let kin = closeness(&state.foragers, child, &state.foragers[other]);
    (-kin, tie.grievance - tie.familiarity, other)
}

/// `id` and their partner, who share a store and answer together.
fn couple(state: &ValleyState, id: usize) -> impl Iterator<Item = usize> + Clone {
    let person = &state.foragers[id];
    let partner = person.partner_id.filter(|&pid| {
        let partner = &state.foragers[pid];
        partner.alive && partner.hearth == person.hearth
    });
    std::iter::once(id).chain(partner)
}

/// Whether `host` and their partner would raise all of `children`: their goodwill must outweigh the
/// minutes a day it takes to find what the children cannot find for themselves, which weigh the
/// more the hungrier their household is. Whoever is in need themselves says no, and so does whoever
/// has no milk for a baby that lives on it.
pub(crate) fn would_raise(
    state: &ValleyState,
    host: usize,
    children: &[usize],
    minute: Minute,
) -> bool {
    let config = &state.config;
    let couple = couple(state, host);
    if couple.clone().any(|o| asking::in_need(state, o, minute)) {
        return false;
    }
    let on_milk = |&c: &usize| milk_only(config, &state.foragers[c], minute);
    if children.iter().any(on_milk) && !couple.clone().any(|o| gives_milk(state, o, minute)) {
        return false;
    }
    let goodwill: i64 = couple
        .flat_map(|o| children.iter().map(move |&c| (o, c)))
        .map(|(o, c)| asking::goodwill(state, o, c))
        .sum();
    let lacking: i64 = children
        .iter()
        .map(|&c| {
            let child = &state.foragers[c];
            let age = age_milli(config, child.birth_minute, minute);
            let need = i64::from(day_need(config, child.nature.weight_kg, age).0);
            need * i64::from(1_000 - child.nature.work_per_mille.0) / 1_000
        })
        .sum();
    let rate = food_per_hour(config, &state.foragers[host].skills, minute);
    let toil = lacking * 60 / i64::from(rate.max(1));
    let hunger = asking::hunger_of(state, members(state, host).map(|p| p.id));
    goodwill >= toil * (1_000 + hunger) / 1_000
}

/// Whether `id` should fetch `child`, who cannot walk and has nobody: of the campmates who know of
/// the death and would take them in, the one the child is closest to goes. They look where the
/// parents lie and at the child's home.
pub(crate) fn fetches(state: &ValleyState, id: usize, child: &Forager, minute: Minute) -> bool {
    if !needs_raising(&state.foragers, child)
        || child.group_id.is_none()
        || within_talk(state, &state.foragers[id], child, minute)
    {
        return false;
    }
    let talk = i64::from(state.config.talk_radius_cm.0);
    let beside = |at: PointCm| distance_sq(at, child.position) <= (talk * talk) as u64;
    let parents = child.family().parents();
    let lies_by = |d: &crate::burial::Dead| parents.contains(&Some(d.person)) && beside(d.at);
    if !beside(child.hearth) && !state.dead.iter().any(lies_by) {
        return false;
    }
    let today = day_of(minute);
    let would = |o: usize| {
        let person = &state.foragers[o];
        person.alive
            && person.group_id == child.group_id
            && person.nature.work_per_mille.0 >= 1_000
            && person.nature.load_capacity_kg >= child.nature.weight_kg
            && knows_of_loss(state, o, child)
            && !asking::tried(&state.config, child, Host::Person(o), today)
            && would_raise(state, o, &[child.id], minute)
    };
    let mine = turns_to(state, child, id);
    would(id) && (0..state.foragers.len()).all(|o| turns_to(state, child, o) >= mine || !would(o))
}

/// `child` lives with `by` from now on, as a child of that house.
fn moves_in(
    state: &mut ValleyState,
    child: usize,
    by: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let (hearth, group_id) = (state.foragers[by].hearth, state.foragers[by].group_id);
    let person = &mut state.foragers[child];
    let from = person.group_id;
    person.raised_by = Some(by);
    person.plea = None;
    if person.hearth != hearth {
        person.hearth = hearth;
        person.on_the_move = person.position != hearth;
        person.settled = false;
        person.visiting = None;
        person.trip = None;
        person.store_trip = false;
        person.fire_seen = Kg::ZERO;
        settle_places(state, hearth);
    }
    events.push(ValleyEvent::TookIn(TookInEvent {
        minute,
        child,
        by,
        group_id,
    }));
    if from == group_id {
        return;
    }
    enter(state, child, group_id, minute);
    let Some(left) = from else { return };
    let mut members = state.social_members();
    let dissolved = dissolve_if_alone(&mut state.groups, &mut members, left, minute);
    state.apply_social_members(members);
    if let Some(d) = dissolved {
        inherit_spits(state, left, d.survivor_id);
        state.today.dissolutions += 1;
        events.push(ValleyEvent::GroupDissolved(d));
    }
}

/// A child whom nobody raises asks the grown-ups within talking distance, one by one, with the
/// brothers and sisters who are there and then for themselves. One too small to walk asks by being
/// there, and only whoever knows of the death understands, or hears them cry. Returns whether
/// somebody said yes.
pub(crate) fn ask_to_be_raised(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    near: &[usize],
    events: &mut Vec<ValleyEvent>,
) -> bool {
    let me = &state.foragers[id];
    if !needs_raising(&state.foragers, me) {
        return false;
    }
    let today = day_of(minute);
    let awake = |p: &Forager| p.task.as_ref().is_none_or(|t| t.kind != TaskKind::Sleep);
    let here = |&o: &usize| within_talk(state, me, &state.foragers[o], minute);
    let mut together = vec![id];
    together.extend(near.iter().copied().filter(|&o| {
        let other = &state.foragers[o];
        needs_raising(&state.foragers, other)
            && siblings(me.family(), other.family()) > 0
            && here(&o)
    }));
    // Those who can walk tell of it.
    let told = |child: usize| {
        together.iter().any(|&o| {
            let teller = &state.foragers[o];
            can_walk(&state.config, teller)
                && awake(teller)
                && knows_of_loss(state, o, &state.foragers[child])
        })
    };
    let told: Vec<bool> = together.iter().map(|&c| told(c)).collect();
    let knows = |host: usize, i: usize| {
        let child = &state.foragers[together[i]];
        told[i] || cries(state, child) || knows_of_loss(state, host, child)
    };
    let mut hosts: Vec<usize> = near
        .iter()
        .copied()
        .filter(|&o| {
            let other = &state.foragers[o];
            other.alive
                && other.nature.work_per_mille.0 >= 1_000
                && awake(other)
                && !asking::tried(&state.config, me, Host::Person(o), today)
                && here(&o)
                && knows(o, 0)
        })
        .collect();
    hosts.sort_by_key(|&o| turns_to(state, me, o));

    let takes_all = |&&host: &&usize| {
        (0..together.len()).all(|i| knows(host, i)) && would_raise(state, host, &together, minute)
    };
    let all = (together.len() > 1).then(|| hosts.iter().find(takes_all));
    let (taken, by) = if let Some(&host) = all.flatten() {
        (together, host)
    } else {
        let mut found = None;
        for host in hosts {
            if asking::tried(
                &state.config,
                &state.foragers[id],
                Host::Person(host),
                today,
            ) {
                continue;
            }
            if would_raise(state, host, &[id], minute) {
                found = Some(host);
                break;
            }
            let answered: Vec<usize> = couple(state, host).collect();
            for o in answered {
                asking::turned_down(state, id, o, today);
            }
            events.push(ValleyEvent::Plea(PleaEvent {
                minute,
                forager_id: id,
                group_id: state.foragers[host].group_id,
                news: PleaNews::Refused { host_id: host },
            }));
        }
        let Some(host) = found else { return false };
        (vec![id], host)
    };
    for &child in &taken {
        // A baby is with the one of the two who has milk.
        let nurse = nursling(&state.config, &state.foragers[child], minute)
            .then(|| couple(state, by).find(|&o| gives_milk(state, o, minute)));
        moves_in(state, child, nurse.flatten().unwrap_or(by), minute, events);
    }
    for other in taken.into_iter().chain([by]).filter(|&o| o != id) {
        address(state, other, minute);
    }
    true
}

/// Whether `id` is a child on their own feet whom nobody raises, with no grown-up in their camp.
pub(crate) fn left_alone(state: &ValleyState, id: usize) -> bool {
    let child = &state.foragers[id];
    needs_raising(&state.foragers, child)
        && can_walk(&state.config, child)
        && !state.foragers.iter().any(|o| {
            o.alive
                && o.nature.work_per_mille.0 >= 1_000
                && (o.hearth == child.hearth
                    || (child.group_id.is_some() && o.group_id == child.group_id))
        })
}
