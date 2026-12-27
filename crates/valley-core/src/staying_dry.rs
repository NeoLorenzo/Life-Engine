//! Getting out of the rain in the evening and at night: under one's own roof, that of somebody who is
//! glad to have them, or a tree.

use crate::calendar::is_daylight;
use crate::cooking::burns_for;
use crate::engine::{Forager, ValleyState};
use crate::evenings::{company_at, welcome};
use crate::forager::{TaskChoice, at_hearth};
use crate::geometry::distance;
use crate::heat::{SKIN_ML, leaf_shelter, wetting_by_the_fire};
use crate::huts::{Hut, hut_over};
use crate::kin::{can_walk, carrier_of};
use crate::leaves::{bed_share, cover_of};
use crate::nature::trait_factor;
use crate::tasks::{ActionReason, TaskKind};
use crate::units::{Minute, PointCm};
use crate::wake::address;
use crate::warming::COVERS;

/// How many can sit where one sleeps. An estimate.
const SIT_FOR_A_SLEEPER: usize = 2;

/// Whether `hut` keeps off as much rain as the trunk of a tree in leaf does. A frame that is still bare
/// is no roof.
fn keeps_dry(state: &ValleyState, hut: &Hut) -> bool {
    cover_of(&state.config, hut).0 >= 667
}

/// The shelter that `id` has over them at home, if it keeps them dry.
pub fn dry_roof(state: &ValleyState, id: usize) -> Option<usize> {
    hut_over(state, id).filter(|&hut| keeps_dry(state, &state.huts[hut]))
}

/// Somewhere to get out of the rain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refuge {
    pub at: PointCm,
    /// The shelter of somebody else that they would go into.
    pub hut: Option<usize>,
}

/// How bad the rain is for `id` where they sit or lie, against all the company there could be, in
/// thousandths.
fn bother(state: &ValleyState, id: usize, minute: Minute) -> i64 {
    let person = &state.foragers[id];
    let nerves = i64::from(trait_factor(
        state.config.neuroticism_rule,
        person.nature.traits.neuroticism,
    ));
    let shivers = if person.heat.owed > 0 { 2 } else { 1 };
    wetting_by_the_fire(state, id, person.position, minute).max(0) * nerves * shivers / SKIN_ML
}

/// Whose shelter `id` is in without having a place there. Those too small to walk are where a parent
/// or whoever carries them is.
pub fn guest_in(state: &ValleyState, id: usize) -> Option<usize> {
    let person = &state.foragers[id];
    if can_walk(&state.config, person) {
        return person.under;
    }
    [person.mother_id, person.father_id]
        .into_iter()
        .flatten()
        .chain(carrier_of(&state.config, &state.foragers, person))
        .map(|carer| &state.foragers[carer])
        .filter(|carer| carer.alive && carer.position == person.position)
        .find_map(|carer| carer.under)
}

/// The nearest shelter whose people are in it or at its fire and glad to have `id`. Whoever shivers, or
/// would in such cold, keeps to the bed they have at home, and whoever is chilled to their fire: a roof
/// does not warm them.
fn let_in(state: &ValleyState, id: usize, minute: Minute) -> Option<usize> {
    let person = &state.foragers[id];
    if person.chilled(&state.config) && burns_for(state, id, minute) {
        return None;
    }
    let cold = person.heat.owed > 0
        || person.heat.open > i64::from(person.nature.rates.gather_kcal_per_hour.0);
    if cold && bed_share(state, id) >= COVERS {
        return None;
    }
    let near = |at| distance(at, person.position) <= state.config.earshot_cm;
    let mut huts: Vec<_> = (state.huts.iter())
        .filter(|hut| hut.sleeps > 0 && near(hut.hearth) && keeps_dry(state, hut))
        .filter(|hut| {
            let lives = |p: &&Forager| p.alive && p.hut_id == Some(hut.id);
            let there: Vec<usize> = (state.foragers.iter())
                .filter(lives)
                .filter(|p| at_hearth(p))
                .map(|p| p.id)
                .collect();
            let guests = (state.foragers.iter())
                .filter(|p| p.alive && p.id != id && p.under == Some(hut.id))
                .count();
            let parent = |&p: &usize| [person.mother_id, person.father_id].contains(&Some(p));
            there.len() + guests < hut.sleeps as usize * SIT_FOR_A_SLEEPER
                && (there.iter().any(parent) || welcome(state, id, &there))
        })
        .collect();
    // They stay where they are already.
    huts.sort_by_key(|hut| {
        (
            person.under != Some(hut.id),
            distance(hut.hearth, person.position),
            hut.id,
        )
    });
    huts.first().map(|hut| hut.id)
}

/// Where `id`, up or asleep by a fire in the dark, would go out of the rain, if it bothers them more
/// than the company there is worth.
pub(crate) fn refuge_of(state: &ValleyState, id: usize, minute: Minute) -> Option<Refuge> {
    let person = &state.foragers[id];
    if !state.config.weather
        || is_daylight(&state.config, minute)
        || state.sky.now.rain(state.sky.now.air) <= 0
        || !person.alive
    {
        return None;
    }
    // Whoever is in at somebody's would sit at home otherwise, and does not go back into the rain.
    let guest = !at_hearth(person)
        && (state.huts.iter()).any(|hut| hut.sleeps > 0 && hut.hearth == person.position);
    let settled = at_hearth(person)
        || guest
        || person.under.is_some()
        || (person.task.as_ref()).is_some_and(|t| t.reason == ActionReason::ByTheFire)
        || state.groups.iter().any(|g| g.flag == person.position);
    let bears_it = if guest {
        wetting_by_the_fire(state, id, person.hearth, minute) <= 0
    } else {
        bother(state, id, minute) <= company_at(state, id)
    };
    if !settled || bears_it {
        return None;
    }
    let here = Refuge {
        at: person.position,
        hut: guest_in(state, id),
    };
    if !can_walk(&state.config, person) {
        let roof = at_hearth(person) && dry_roof(state, id).is_some();
        return (roof || here.hut.is_some()).then_some(here);
    }
    if dry_roof(state, id).is_some() {
        return Some(Refuge {
            at: person.hearth,
            hut: None,
        });
    }
    if let Some(hut) = let_in(state, id, minute) {
        return Some(Refuge {
            at: state.huts[hut].hearth,
            hut: Some(hut),
        });
    }
    // As by day, nobody who shivers sits under a tree away from home.
    let warm = at_hearth(person) || person.heat.owed == 0;
    (warm && leaf_shelter(state, person.position, minute)).then_some(Refuge { hut: None, ..here })
}

/// The shelter of somebody else that `id` is in once they start on `choice`.
pub(crate) fn goes_under(
    state: &ValleyState,
    id: usize,
    choice: &TaskChoice,
    minute: Minute,
) -> Option<usize> {
    if choice.kind == TaskKind::Walk {
        return None;
    }
    refuge_of(state, id, minute)
        .filter(|refuge| refuge.at == state.foragers[id].position)
        .and_then(|refuge| refuge.hut)
}

/// Whether the rain, or its end, gives `id` a reason to think again in the dark.
fn thinks_again(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let person = &state.foragers[id];
    let Some(task) = person.task.as_ref().filter(|_| person.alive) else {
        return false;
    };
    let refuge = || refuge_of(state, id, minute);
    match task.reason {
        ActionReason::ByTheFire => refuge().is_some() || crate::damp::bring_in(state, id).is_some(),
        // Under a tree they notice when somebody comes home who would let them in.
        ActionReason::OutOfTheRain => {
            task.kind == TaskKind::Rest
                && refuge().is_none_or(|r| {
                    can_walk(&state.config, person)
                        && (r.at != person.position || r.hut != person.under)
                })
        }
        // Rain on the face wakes whoever has somewhere better to lie.
        _ if task.kind == TaskKind::Sleep && person.under.is_none() => {
            can_walk(&state.config, person) && refuge().is_some_and(|r| r.hut.is_some())
        }
        _ => false,
    }
}

/// Every hour of the night: those in the rain, and those who went in from it, look at the sky.
pub(crate) fn look_at_the_sky(state: &mut ValleyState, minute: Minute) {
    if !state.config.weather || is_daylight(&state.config, minute) {
        return;
    }
    for id in 0..state.foragers.len() {
        if thinks_again(state, id, minute) {
            address(state, id, minute);
        }
    }
}
