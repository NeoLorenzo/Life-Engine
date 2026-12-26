//! How far people go by what somebody else says, from the food they have seen them bring home.
//! Nobody has a rank, nobody has to follow, and no total is kept anywhere: each person has only their
//! own count of each other person, and of themselves.

use crate::engine::{Forager, ValleyState};
use crate::forager::at_hearth;
use crate::geometry::distance;
use crate::hunting::{TALK_CM, same_camp};
use crate::tasks::{TaskKind, position_at_map};
use crate::ties::{Tie, fade_value, put_tie, tie_of};
use crate::units::{Minute, PointCm};

/// Somebody asked their camp to come and live somewhere else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedEvent {
    pub minute: Minute,
    pub proposer: usize,
    pub group_id: usize,
    /// The camp they would join, or `None` for new ground.
    pub to_group: Option<usize>,
    pub to: PointCm,
    /// The households they asked, each by its first head.
    pub asked: Vec<usize>,
    /// Those of them that mean to come along in the morning. Nobody, if the proposer gave it up.
    pub came: Vec<usize>,
}

/// What somebody makes of two estimates, their own and one they are told, when they remember this
/// much food that they and the teller brought home. It lies between the two.
pub fn believed(own: i64, told: i64, mine: i64, theirs: i64) -> i64 {
    match mine + theirs {
        0 => (own + told) / 2,
        all => (own * mine + told * theirs) / all,
    }
}

/// What `id` has gathered and still has with them counts once, when they come home with it: for
/// themselves, and for each adult of their camp who is awake and near enough to see it.
pub(crate) fn come_home(state: &mut ValleyState, id: usize, minute: Minute) {
    let person = &mut state.foragers[id];
    if person.catch == 0 {
        return;
    }
    let fresh = person.carried.iter().filter(|l| !l.from_store);
    let left = fresh.map(|l| i64::from(l.kcal.0)).sum();
    person.catch = person.catch.min(left);
    if !at_hearth(person) {
        return;
    }
    let kcal = std::mem::take(&mut person.catch);
    if kcal == 0 {
        return;
    }
    person.brought += kcal;
    let me = &state.foragers[id];
    let sees = |o: &Forager| {
        let awake = o.task.as_ref().is_none_or(|t| t.kind != TaskKind::Sleep);
        let at = || position_at_map(&state.route_paths, o.position, o.task.as_ref(), minute);
        o.id != id
            && o.alive
            && o.nature.work_per_mille.0 >= 1_000
            && awake
            && same_camp(me, o)
            && distance(me.position, at()).0 <= TALK_CM
    };
    let people = state.foragers.iter();
    let near: Vec<usize> = people.filter(|o| sees(o)).map(|o| o.id).collect();
    let cap = state.config.ties_remembered as usize;
    for other in near {
        let ties = &mut state.foragers[other].ties;
        let held = tie_of(ties, id);
        let seen = held.seen + kcal;
        put_tie(ties, cap, id, Tie { seen, ..held });
    }
}

/// People forget what they brought home themselves as fast as what others did.
pub(crate) fn fade_own(state: &mut ValleyState) {
    let per_million = i64::from(state.config.tie_fade_per_million_per_day);
    for p in state.foragers.iter_mut().filter(|p| p.alive) {
        (p.brought, p.brought_remainder) = fade_value(p.brought, p.brought_remainder, per_million);
    }
}

/// What everybody remembers of who brought home what, for the fingerprint.
pub(crate) fn digest(state: &ValleyState, write: &mut impl FnMut(i64)) {
    for p in &state.foragers {
        for value in [p.catch, p.brought, p.brought_remainder] {
            write(value);
        }
        for (&other, tie) in p.ties.iter().filter(|(_, t)| t.seen > 0) {
            for value in [other as i64, tie.seen, tie.seen_remainder] {
                write(value);
            }
        }
    }
}

/// Counts that cannot be. Nobody remembers more of a person's food than that person does, except for
/// the kcal that rounding may leave, and the dead forget nothing more.
pub(crate) fn faults(state: &ValleyState) -> Vec<String> {
    let mut out = Vec::new();
    for p in &state.foragers {
        if p.catch < 0 || p.brought < 0 {
            out.push(format!("person {} brought home less than nothing", p.id));
        }
        for (&other, tie) in p.ties.iter().filter(|_| p.alive) {
            let theirs = state.foragers.get(other).map_or(0, |o| o.brought);
            if tie.seen < 0 || tie.seen > theirs + 1 {
                out.push(format!(
                    "person {} saw person {other} bring home food they never did",
                    p.id
                ));
            }
        }
    }
    out
}
