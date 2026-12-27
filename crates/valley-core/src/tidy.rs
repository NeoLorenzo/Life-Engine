//! Firewood lies where it was dropped until somebody is bothered enough to stack it.

use crate::camp_care::fire_of;
use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyState};
use crate::geometry::distance_sq;
use crate::nature::{Personality, trait_factor};
use crate::tasks::TaskKind;
use crate::units::{Kg, PointCm};

/// Sticks of `person` lying about at their hearth. What they are carrying is not there yet.
pub fn loose_wood(person: &Forager) -> Kg {
    Kg((person.wood.0 - person.trip_wood.0 - person.stacked.0).max(0))
}

/// What someone in camp sees lying about there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mess {
    /// All the loose sticks nobody is stacking yet.
    pub loose: Kg,
    /// Where they would start, and what lies there: at their own hearth, or else at the nearest one
    /// with any.
    pub next: Option<(PointCm, Kg)>,
}

/// Loose sticks someone puts up with before they clear them away.
pub fn mess_bearable(config: &ValleyConfig, traits: &Personality) -> Kg {
    let factor = trait_factor(config.mess_rule, traits.conscientiousness);
    Kg((config.mess_kg.0 * factor / 1_000).max(1))
}

fn shares_camp(person: &Forager, other: &Forager) -> bool {
    other.hearth == person.hearth
        || (person.group_id.is_some() && other.group_id == person.group_id)
}

/// The mess `id` sees. Away from camp they see none of it.
pub(crate) fn mess_seen(state: &ValleyState, id: usize) -> Mess {
    let person = &state.foragers[id];
    if person.on_the_move {
        return Mess::default();
    }
    // From the fire of the camp they see it as well as from the hearths.
    let mut in_camp = fire_of(state, person) == person.position;
    let mut any_tidy = false;
    for o in &state.foragers {
        if !o.alive || !shares_camp(person, o) {
            continue;
        }
        if o.hearth == person.position {
            in_camp = true;
        }
        if o.id != id && o.task.as_ref().is_some_and(|t| t.kind == TaskKind::Tidy) {
            any_tidy = true;
        }
    }
    if !in_camp {
        return Mess::default();
    }
    let mut mess = Mess::default();
    let mut nearest = u64::MAX;
    for other in &state.foragers {
        if !other.alive || !shares_camp(person, other) {
            continue;
        }
        let loose = loose_wood(other);
        if loose.0 == 0 {
            continue;
        }
        if any_tidy
            && state.foragers.iter().any(|o| {
                o.alive
                    && shares_camp(person, o)
                    && o.id != id
                    && o.position == other.hearth
                    && o.task.as_ref().is_some_and(|t| t.kind == TaskKind::Tidy)
            })
        {
            continue;
        }
        mess.loose.0 += loose.0;
        let away = if other.hearth == person.hearth {
            0
        } else {
            1 + distance_sq(person.position, other.hearth)
        };
        match &mut mess.next {
            Some((at, here)) if *at == other.hearth => here.0 += loose.0,
            _ if away < nearest => {
                nearest = away;
                mess.next = Some((other.hearth, loose));
            }
            _ => {}
        }
    }
    mess
}

/// Stacks up to `kg` of the loose sticks where `id` stands, their own first. Returns how much.
pub(crate) fn stack_wood(state: &mut ValleyState, id: usize, kg: i32) -> i32 {
    let mut left = kg;
    let at = state.foragers[id].position;
    let owners = std::iter::once(id).chain((0..state.foragers.len()).filter(|&o| o != id));
    for owner in owners {
        let owner = &mut state.foragers[owner];
        if owner.hearth == at && owner.alive {
            let some = left.min(loose_wood(owner).0);
            owner.stacked.0 += some;
            left -= some;
        }
    }
    kg - left
}

/// Loose sticks on the damp ground rot, and a stack is never larger than the wood there is.
pub(crate) fn lose_damp_wood(state: &mut ValleyState) {
    for person in &mut state.foragers {
        settle_stack(person);
        let share = i64::from(loose_wood(person).0) * i64::from(state.config.damp_loss_per_mille.0);
        let lost = ((share + 500) / 1_000) as i32;
        person.wood.0 -= lost;
        state.totals.left_wood += i64::from(lost);
    }
}

/// People burn and use the sticks lying about before those in the stack, and the part of it under their
/// roof last.
pub(crate) fn settle_stack(person: &mut Forager) {
    let here = Kg((person.wood.0 - person.trip_wood.0).max(0));
    person.stacked = person.stacked.min(here);
    person.kept.wood_inside = person.kept.wood_inside.min(person.stacked);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cooking::cooks_later;

    fn with(conscientiousness: i32, extraversion: i32) -> Personality {
        Personality {
            conscientiousness,
            extraversion,
            ..Personality::default()
        }
    }

    /// What is burned of the stack inside is not there any more when the next wood is stacked outside.
    #[test]
    fn wood_burned_under_the_roof_does_not_count_as_inside() {
        let mut s = crate::engine::create_valley(ValleyConfig::default()).unwrap();
        let p = &mut s.foragers[0];
        (p.wood, p.trip_wood, p.stacked) = (Kg(4), Kg::ZERO, Kg(20));
        p.kept.wood_inside = Kg(20);
        settle_stack(p);
        assert_eq!((p.stacked, p.kept.wood_inside), (Kg(4), Kg(4)));
    }

    #[test]
    fn the_careful_put_up_with_less_mess() {
        let c = ValleyConfig::default().skilled();
        let bears = |z: i32| mess_bearable(&c, &with(z, 0)).0;
        assert_eq!([bears(1_500), bears(0), bears(-1_500)], [1, 25, 51]);
    }

    #[test]
    fn the_outgoing_wait_for_company_and_the_quiet_for_the_crowd_to_go() {
        let c = ValleyConfig::default().skilled();
        let later = |z: i32| {
            [None, Some(0), Some(1), Some(4)].map(|company| cooks_later(&c, &with(0, z), company))
        };
        assert_eq!(later(1_500), [true, true, false, false]);
        assert_eq!(later(0), [false, false, false, false]);
        assert_eq!(later(-1_500), [true, false, false, true]);
    }
}
