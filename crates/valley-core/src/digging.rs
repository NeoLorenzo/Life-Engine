//! The digging stick: a stout stick with its end charred and scraped to a point. It is made by the
//! fire at home and used until its point is gone, as a fishing spear is (see `spear.rs`).

use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyState};
use crate::units::Minute;

/// Somebody's digging stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiggingStick {
    pub made: Minute,
    /// Minutes of digging it has seen.
    pub used: i64,
}

/// Every digging stick ever made or lost, to check that none comes from nowhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StickTotals {
    pub made: i64,
    /// Worn out, or left lying with nobody to take it.
    pub gone: i64,
}

fn throw_away(state: &mut ValleyState) {
    state.totals.digging_sticks.gone += 1;
    state.totals.left_wood += i64::from(state.config.wild.stick_wood.0);
}

/// Puts a new stick in the hand of `id`, in place of any old one.
pub(crate) fn finish(state: &mut ValleyState, id: usize, minute: Minute) {
    let old = state.foragers[id].digging_stick.replace(DiggingStick {
        made: minute,
        used: 0,
    });
    state.totals.digging_sticks.made += 1;
    if old.is_some() {
        throw_away(state);
    }
}

/// Digs with the stick of `id` for `minutes`, if they have one.
pub(crate) fn wear(state: &mut ValleyState, id: usize, minutes: i64) {
    let Some(stick) = state.foragers[id].digging_stick.as_mut() else {
        return;
    };
    stick.used += minutes;
    if stick.used >= state.config.wild.stick_lasts_minutes.0 {
        state.foragers[id].digging_stick = None;
        throw_away(state);
    }
}

/// The stick of someone who has died goes to `heir` if they have none, or is lost.
pub(crate) fn pass_on(state: &mut ValleyState, id: usize, heir: Option<usize>) {
    let Some(stick) = state.foragers[id].digging_stick.take() else {
        return;
    };
    match heir.map(|h| &mut state.foragers[h].digging_stick) {
        Some(place) if place.is_none() => *place = Some(stick),
        _ => throw_away(state),
    }
}

/// Digging sticks people hold.
pub fn held(people: &[Forager]) -> i64 {
    people.iter().filter(|p| p.digging_stick.is_some()).count() as i64
}

/// Wood in the digging sticks people hold.
pub fn stick_wood(config: &ValleyConfig, people: &[Forager]) -> i64 {
    held(people) * i64::from(config.wild.stick_wood.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ValleyRunner;

    fn valley() -> ValleyState {
        let mut state = ValleyRunner::create(ValleyConfig::flat_land())
            .unwrap()
            .state;
        for p in &mut state.foragers {
            p.digging_stick = None;
        }
        state.totals.digging_sticks = StickTotals::default();
        state
    }

    #[test]
    fn a_stick_lasts_its_hours_and_leaves_its_wood_behind() {
        let mut state = valley();
        finish(&mut state, 0, Minute(0));
        let life = state.config.wild.stick_lasts_minutes.0;
        wear(&mut state, 0, life - 1);
        assert_eq!(held(&state.foragers), 1);
        let left = state.totals.left_wood;
        wear(&mut state, 0, 1);
        assert_eq!(held(&state.foragers), 0);
        assert_eq!(
            state.totals.digging_sticks,
            StickTotals { made: 1, gone: 1 }
        );
        assert_eq!(
            state.totals.left_wood - left,
            i64::from(state.config.wild.stick_wood.0)
        );
    }

    #[test]
    fn the_stick_of_the_dead_goes_to_an_heir_without_one() {
        let mut state = valley();
        for id in [0, 1] {
            finish(&mut state, id, Minute(id as i64));
        }
        pass_on(&mut state, 0, Some(2));
        pass_on(&mut state, 1, Some(2));
        let theirs = state.foragers[2].digging_stick.map(|s| s.made);
        assert_eq!(theirs, Some(Minute(0)));
        let gone = state.totals.digging_sticks.gone;
        assert_eq!((held(&state.foragers), gone), (1, 1));
    }
}
