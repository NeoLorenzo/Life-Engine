//! The fishing spear: a straight pole with its end charred in the fire and scraped to a point. It is
//! made by the fire at home, held in the hand, and used until its point is gone.

use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyState};
use crate::units::Minute;

/// Somebody's fishing spear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spear {
    pub made: Minute,
    /// Minutes of fishing it has seen.
    pub used: i64,
}

/// Every spear ever made or lost, to check that none comes from nowhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpearTotals {
    pub made: i64,
    /// Worn out, or left lying with nobody to take it.
    pub gone: i64,
}

fn throw_away(state: &mut ValleyState) {
    state.totals.spears.gone += 1;
    state.totals.left_wood += i64::from(state.config.spear_wood.0);
}

/// Puts a new spear in the hand of `id`, in place of any old one.
pub(crate) fn finish(state: &mut ValleyState, id: usize, minute: Minute) {
    let person = &mut state.foragers[id];
    let old = person.spear.replace(Spear {
        made: minute,
        used: 0,
    });
    person.refresh_rates(&state.config);
    state.totals.spears.made += 1;
    if old.is_some() {
        throw_away(state);
    }
}

/// Fishes with the spear of `id` for `minutes`, if they have one.
pub(crate) fn wear(state: &mut ValleyState, id: usize, minutes: i64) {
    let person = &mut state.foragers[id];
    let Some(spear) = person.spear.as_mut() else {
        return;
    };
    spear.used += minutes;
    if spear.used < state.config.spear_lasts_minutes.0 {
        return;
    }
    person.spear = None;
    person.refresh_rates(&state.config);
    throw_away(state);
}

/// The spear of someone who has died goes to `heir` if they have none, or is lost.
pub(crate) fn pass_on_spear(state: &mut ValleyState, id: usize, heir: Option<usize>) {
    let Some(spear) = state.foragers[id].spear.take() else {
        return;
    };
    state.foragers[id].refresh_rates(&state.config);
    match heir.map(|h| &mut state.foragers[h]) {
        Some(heir) if heir.spear.is_none() => {
            heir.spear = Some(spear);
            heir.refresh_rates(&state.config);
        }
        _ => throw_away(state),
    }
}

/// Wood in the spears people hold.
pub fn spear_wood(config: &ValleyConfig, people: &[Forager]) -> i64 {
    held(people) * i64::from(config.spear_wood.0)
}

/// Spears people hold.
pub fn held(people: &[Forager]) -> i64 {
    people.iter().filter(|p| p.spear.is_some()).count() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ValleyRunner;

    fn valley() -> ValleyState {
        let config = ValleyConfig::default().skilled();
        let mut state = ValleyRunner::create(config).unwrap().state;
        for p in &mut state.foragers {
            p.spear = None;
            p.refresh_rates(&state.config);
        }
        state.totals.spears = SpearTotals::default();
        state
    }

    #[test]
    fn a_spear_doubles_the_catch_until_it_is_worn_out() {
        let mut state = valley();
        let by_hand = state.foragers[0].skills.fish_rate;
        finish(&mut state, 0, Minute(0));
        let with_spear = state.foragers[0].skills.fish_rate;
        assert!(
            (with_spear - 2 * by_hand).abs() <= 1,
            "{by_hand} {with_spear}"
        );
        let life = state.config.spear_lasts_minutes.0;
        wear(&mut state, 0, life - 1);
        assert_eq!(state.foragers[0].skills.fish_rate, with_spear);
        let left = state.totals.left_wood;
        wear(&mut state, 0, 1);
        assert_eq!(state.foragers[0].skills.fish_rate, by_hand);
        assert_eq!(state.totals.spears, SpearTotals { made: 1, gone: 1 });
        assert_eq!(
            state.totals.left_wood - left,
            i64::from(state.config.spear_wood.0)
        );
    }

    #[test]
    fn the_spear_of_the_dead_goes_to_an_heir_without_one() {
        let mut state = valley();
        for id in [0, 1] {
            finish(&mut state, id, Minute(id as i64));
        }
        pass_on_spear(&mut state, 0, Some(2));
        assert_eq!(state.foragers[2].spear.map(|s| s.made), Some(Minute(0)));
        pass_on_spear(&mut state, 1, Some(2));
        assert_eq!(state.foragers[2].spear.map(|s| s.made), Some(Minute(0)));
        assert_eq!((held(&state.foragers), state.totals.spears.gone), (1, 1));
    }
}
