//! Snow and ice underfoot: slower walking, sticks and nuts under the snow, and lakes frozen over.

use crate::bank_search::body_distance_bound;
use crate::engine::{Forager, ValleyState};
use crate::units::{Minute, PerMille};

/// Snow of this depth, in mm, doubles the time it takes to find what lies on the ground.
const HALF_HIDDEN: i32 = 50;
/// Share of the loose wood that no snow hides: dead branches still on the trees.
const ABOVE_SNOW: i32 = 250;
/// How far off someone sees whether a lake is frozen.
const SEES_ICE_CM: i32 = 30_000;
/// How long people take it that a lake they saw frozen still is, before they go and look again.
const ICE_LASTS: i64 = 5 * 1_440;
/// Snow in which an animal's tracks cannot be missed, in mm.
const SHOWS_TRACKS: i32 = 10;

/// How fast people walk through `snow_mm` of snow for the same effort, in per mille.
///
/// Walking costs `1.3 + 0.082 * depth in cm` times as much on snow as on a hard path (Pandolf,
/// Haisman and Goldman 1976), and that cost grows with the square of the speed.
pub fn pace_in_snow(snow_mm: i32) -> PerMille {
    if snow_mm < 10 {
        return PerMille(1_000);
    }
    let cost = 1_300 + 82 * i64::from(snow_mm) / 10;
    PerMille((1_000_000_000 / cost).isqrt() as i32)
}

impl Forager {
    /// `rate` at which they find loose sticks, with the snow where they stand.
    pub(crate) const fn finds_sticks(&self, rate: i32) -> i32 {
        rate * (ABOVE_SNOW + (1_000 - ABOVE_SNOW) * HALF_HIDDEN / (HALF_HIDDEN + self.snow_mm))
            / 1_000
    }

    /// `rate` at which they find what only lies on the ground, with the snow where they stand.
    pub(crate) const fn finds_fallen(&self, rate: i32) -> i32 {
        rate * HALF_HIDDEN / (HALF_HIDDEN + self.snow_mm)
    }

    /// Whether the animal they are after leaves tracks nobody can miss.
    pub(crate) const fn tracks_show(&self) -> bool {
        self.snow_mm >= SHOWS_TRACKS
    }

    /// Whether they take it that the lake `body_id` is frozen over.
    pub(crate) fn thinks_frozen(&self, body_id: i32, minute: Minute) -> bool {
        self.frozen_lakes
            .get(&body_id)
            .is_some_and(|seen| minute.0 - seen.0 < ICE_LASTS)
    }
}

/// `id` looks at the lakes around them.
pub(crate) fn see_the_ice(state: &mut ValleyState, id: usize, minute: Minute) {
    if !state.config.weather {
        return;
    }
    let person = &mut state.foragers[id];
    if person.frozen_lakes.is_empty() && !state.sky.lakes.iter().any(|lake| lake.frozen()) {
        return;
    }
    for lake in &state.sky.lakes {
        let known = person.frozen_lakes.contains_key(&lake.body_id);
        if !known && !lake.frozen() {
            continue;
        }
        let far = body_distance_bound(&state.nav, person.position, lake.body_id);
        if far.is_none_or(|far| far.0 > SEES_ICE_CM) {
            continue;
        }
        if lake.frozen() {
            person.frozen_lakes.insert(lake.body_id, minute);
        } else {
            person.frozen_lakes.remove(&lake.body_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acorns::acorn_rate;
    use crate::config::ValleyConfig;
    use crate::engine::create_valley;
    use crate::lore::{Lore, Skill, SkillSet};
    use crate::mushrooms::mushroom_rate;

    #[test]
    fn snow_hides_acorns_and_mushrooms_as_it_hides_nuts() {
        let config = ValleyConfig::flat_land();
        let mut state = create_valley(config.clone()).expect("test land");
        let person = &mut state.foragers[0];
        person.lore = Lore::arriving_with(SkillSet::of(&[Skill::Fire, Skill::Leaching]), Minute(0));
        let mut rates = |snow_mm| {
            person.snow_mm = snow_mm;
            let rates = (acorn_rate(&config, person), mushroom_rate(&config, person));
            (rates.0, rates.1, person.finds_fallen(1_000))
        };
        let (bare, deep) = (rates(0), rates(HALF_HIDDEN));
        assert_eq!((bare.2, deep.2), (1_000, 500));
        assert_eq!((deep.0, deep.1), (bare.0 / 2, bare.1 / 2));
        assert!(deep.0 > 0 && deep.1 > 0);
    }
}
