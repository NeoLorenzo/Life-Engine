//! What people do about the weather they feel: they sit out a downpour, go home when they are chilled
//! through, and keep a fire by day when it is cold.
//!
//! They go by their own skin and by what they know of home. Nobody knows what the weather will do.

use crate::config::ValleyConfig;
use crate::cooking::home_fire;
use crate::engine::{Forager, ValleyState};
use crate::fire::{campfire_burn, night_hours_left};
use crate::forager::{TaskChoice, at_hearth};
use crate::heat::leaf_shelter;
use crate::huts::hut_over;
use crate::nature::trait_factor;
use crate::tasks::{ActionReason, TaskKind};
use crate::units::{Kg, Minute};

/// Rain, in thousandths of a mm an hour, that people of middling nerves would rather sit out.
const DOWNPOUR: i64 = 1_000;
/// Rain that drowns an open fire.
const DROWNS: i32 = 3_000;

/// What someone feels of the weather, and what they have at home against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Feel {
    /// Cold to the core.
    pub chilled: bool,
    /// They would go on cooling out of doors, however they moved.
    pub bitter: bool,
    /// More rain than they like to be out in.
    pub pouring: bool,
    /// The tree they stand by keeps off most of it.
    pub tree: bool,
    /// Their place at home is under a roof, and has a fire or the wood for one.
    pub roof: bool,
    pub fire: bool,
}

/// Whether it rains too hard for a fire in the open.
fn pours(state: &ValleyState) -> bool {
    state.config.weather && state.sky.now.rain(state.sky.now.air) >= DROWNS
}

/// Whether rain keeps `id` from having a fire at home: it pours, and nobody who shares the fire has a
/// roof to light it under.
pub(crate) fn fire_drowns(state: &ValleyState, id: usize) -> bool {
    pours(state)
        && match state.foragers[id].group_id {
            Some(gid) => group_drowns(state, gid),
            None => hut_over(state, id).is_none(),
        }
}

fn group_drowns(state: &ValleyState, gid: usize) -> bool {
    !state
        .foragers
        .iter()
        .any(|p| p.alive && p.group_id == Some(gid) && hut_over(state, p.id).is_some())
}

/// The groups whose fire the rain has put out.
pub(crate) fn drowned_groups(state: &ValleyState) -> Vec<usize> {
    if !pours(state) {
        return Vec::new();
    }
    let groups = 0..state.groups.len();
    groups.filter(|&gid| group_drowns(state, gid)).collect()
}

/// What `id` feels at `minute`.
pub(crate) fn feel_of(state: &ValleyState, id: usize, minute: Minute) -> Feel {
    let config = &state.config;
    if !config.weather {
        return Feel::default();
    }
    let person = &state.foragers[id];
    let air = state.sky.now.air;
    let nerves = trait_factor(config.neuroticism_rule, person.nature.traits.neuroticism);
    let rain = i64::from(state.sky.now.rain(air)) * i64::from(nerves) / 1_000;
    Feel {
        chilled: person.chilled(config),
        bitter: person.heat.open > i64::from(person.nature.rates.gather_kcal_per_hour.0),
        pouring: rain >= DOWNPOUR,
        tree: leaf_shelter(state, person.position, minute),
        roof: hut_over(state, id).is_some(),
        fire: home_fire(state, id, minute).ready,
    }
}

/// What the weather makes someone do by day before anything else, if it makes them do anything.
/// Hunger and thirst drive people out in the rain, but nobody can go on once they are chilled.
pub fn away_from_the_weather(person: &Forager, feel: &Feel) -> Option<TaskChoice> {
    let home = at_hearth(person);
    let driven = person.hungry || person.thirsty;
    if feel.chilled && (feel.roof || feel.fire) {
        return Some(if home {
            TaskChoice::rest(ActionReason::WarmingUp)
        } else {
            TaskChoice::walk_to(person.hearth, ActionReason::GoingHomeToWarmUp)
        });
    }
    if driven {
        return None;
    }
    if feel.pouring {
        if home && feel.roof {
            return Some(TaskChoice::rest(ActionReason::OutOfTheRain));
        }
        if !home && feel.tree {
            return Some(TaskChoice::rest(ActionReason::OutOfTheRain));
        }
    }
    // Wood is worth going out for in any cold.
    (feel.bitter && home && feel.fire && !person.short_of_wood)
        .then(|| TaskChoice::rest(ActionReason::WarmingUp))
}

/// Whether the weather gives `id` a reason to stop what they are at and think again.
pub(crate) fn driven_in(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let person = &state.foragers[id];
    let Some(task) = person.task.as_ref() else {
        return false;
    };
    if task.kind == TaskKind::Carried || task.feels_the_cold() || is_shelter(task.reason) {
        return false;
    }
    let choice = away_from_the_weather(person, &feel_of(state, id, minute));
    choice.is_some()
}

/// Whether they are at it because of the weather already.
const fn is_shelter(reason: ActionReason) -> bool {
    matches!(
        reason,
        ActionReason::WarmingUp | ActionReason::GoingHomeToWarmUp | ActionReason::OutOfTheRain
    )
}

/// Whether `id`, at home by day, is cold enough to have a fire and has the wood: more than the coming
/// night takes, unless they are chilled through.
pub(crate) fn wants_a_day_fire(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let config = &state.config;
    let person = &state.foragers[id];
    let still = |kind| !matches!(kind, TaskKind::Walk | TaskKind::Carried);
    if !config.weather
        || !person.alive
        || !at_hearth(person)
        || person.task.as_ref().is_none_or(|task| !still(task.kind))
    {
        return false;
    }
    let work = person.task.as_ref().map_or(0, |t| t.energy_per_hour.0);
    if person.heat.unwarmed <= i64::from(work) && person.heat.wet == 0 && person.heat.owed == 0 {
        return false;
    }
    let burn = match person.group_id {
        Some(_) => campfire_burn(config).0,
        None => config.fire_wood_per_hour.0,
    };
    let tonight = i64::from(burn) * night_hours_left(config, minute);
    let wood = i64::from(home_fire(state, id, minute).wood.0);
    person.chilled(config) || wood > tonight
}

/// `target` for people who have been cold lately: up to twice the wood, by what the last nights in the
/// open would have cost them against a night of the usual cold.
pub(crate) fn more_wood_for_the_cold(state: &ValleyState, target: Kg) -> Kg {
    let cold = |config: &ValleyConfig| {
        i64::from(config.cold_sleep_kcal_per_hour.0 - config.sleep_kcal_per_hour.0)
    };
    let usual = cold(&state.config).max(1);
    let share = (cold(&state.felt) * 1_000 / usual).clamp(1_000, 2_000);
    Kg((i64::from(target.0) * share / 1_000) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{advance_valley, create_valley};
    use crate::heat::Nights;

    /// A camp sitting at home before its first dawn, with so much wood for each.
    fn camp(wood: i32) -> ValleyState {
        let config = ValleyConfig {
            weather: true,
            ..ValleyConfig::flat_land()
        };
        let mut state = create_valley(config).expect("test land");
        advance_valley(&mut state, Minute(3 * 60));
        for person in &mut state.foragers {
            person.wood = Kg(wood);
            (person.heat.owed, person.heat.wet, person.heat.unwarmed) = (0, 0, 0);
        }
        state
    }

    #[test]
    fn people_keep_a_fire_by_day_only_when_they_are_cold_and_have_wood_to_spare() {
        let noon = Minute(12 * 60);
        let mut state = camp(1_000);
        assert!(!wants_a_day_fire(&state, 0, noon), "warm");
        state.foragers[0].heat.unwarmed = 300;
        assert!(wants_a_day_fire(&state, 0, noon), "cold");
        let mut state = camp(1);
        state.foragers[0].heat.unwarmed = 300;
        assert!(!wants_a_day_fire(&state, 0, noon), "wood for the night");
    }

    #[test]
    fn cold_nights_make_people_want_more_wood_and_mild_ones_do_not() {
        let mut state = camp(0);
        let after_nights_of = |state: &mut ValleyState, air| {
            let nights = Nights { air, wind: 500 };
            state.felt = nights.prices(&state.config);
            more_wood_for_the_cold(state, Kg(100)).0
        };
        assert_eq!(after_nights_of(&mut state, 2_000), 100);
        assert!(after_nights_of(&mut state, -500) > 120);
    }
}
