//! Mushrooms. Anybody can pick one, but some sorts make people ill, and only those who have learned
//! them can tell which. Everyone else goes by how it went the last times they ate any.

use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::food::{FoodKind, FoodLot};
use crate::lore::{Skill, wonder};
use crate::places::PlaceTable;
use crate::rng::{RngStream, StreamKind};
use crate::units::Minute;

/// What someone remembers of eating mushrooms, and whether the last ones will kill them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MushroomPast {
    pub meals: i32,
    /// Meals of them that made them ill.
    pub ills: i32,
    pub deadly: bool,
}

/// Somebody fell ill from what they ate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FellIllEvent {
    pub minute: Minute,
    pub forager_id: usize,
}

/// Meals that went well which people count on before they have eaten any, so that one bad meal does
/// not say everything.
const TRUST: i32 = 20;

/// How much more a meal that made someone ill teaches them than one that did not.
const LESSON: i64 = 5;

/// Whether `person` would pick what grows at `place`. Those who know mushrooms leave the bad ones.
#[inline]
pub fn picks_here(places: &PlaceTable, person: &Forager, place: usize) -> bool {
    !(places.is_harmful(place) && person.knows(Skill::Mushrooms))
}

/// What the risk of falling ill takes off an hour of picking for `person`, in kcal.
pub fn risk_per_hour(config: &ValleyConfig, person: &Forager) -> i32 {
    if person.knows(Skill::Mushrooms) {
        return 0;
    }
    let past = person.mushrooms;
    let lost = i64::from(config.wild.lost_day_kcal.0) * i64::from(past.ills + 1);
    (lost / i64::from(past.meals + TRUST)) as i32
}

/// Mushrooms that `person` picks in an hour where they stand thickest. Whoever is quick at berries
/// is quick at this.
pub(crate) fn mushroom_rate(config: &ValleyConfig, person: &Forager) -> i32 {
    let bare = i64::from(config.wild.mushroom_kcal_per_hour.0)
        * i64::from(person.skills.forage_rate)
        / i64::from(config.berry_kcal_per_hour.0.max(1));
    person.finds_fallen(bare as i32)
}

/// Whether `person` is down with what they ate.
#[inline]
pub fn is_ill(person: &Forager, minute: Minute) -> bool {
    person.ill_until.is_some_and(|until| minute < until)
}

/// Whether what `person` ate kills them now.
pub(crate) fn dies_of_it(person: &Forager, minute: Minute) -> bool {
    person.mushrooms.deadly && !is_ill(person, minute)
}

/// What the mushrooms among `eaten`, which `id` has just eaten, do to them. Returns whether they
/// will die of them.
pub fn eat_mushrooms(
    state: &mut ValleyState,
    id: usize,
    eaten: &[FoodLot],
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> bool {
    let of = |food: FoodKind| -> i64 {
        let lots = eaten.iter().filter(|lot| lot.food == food);
        lots.map(|lot| i64::from(lot.kcal.0)).sum()
    };
    let bad = of(FoodKind::BadMushrooms);
    if bad + of(FoodKind::Mushrooms) == 0 {
        return false;
    }
    let wild = &state.config.wild;
    let (hours, deaths) = (wild.mushroom_ill_hours, wild.mushroom_deaths_per_mille);
    let person = &mut state.foragers[id];
    person.mushrooms.meals += 1;
    if bad == 0 {
        wonder(state, id, Skill::Mushrooms, 1_000, minute, events);
        return false;
    }
    // They bring it all up again.
    let lost = bad.min(i64::from(person.energy_kcal.0) - 1).max(0);
    person.energy_kcal.0 -= lost as i32;
    person.mushrooms.ills += 1;
    person.ill_until = Some(Minute(minute.0 + i64::from(hours) * 60));
    state.totals.undigested_kcal += lost;
    events.push(ValleyEvent::FellIll(FellIllEvent {
        minute,
        forager_id: id,
    }));
    let mut rng = RngStream::for_substream(
        state.config.seed,
        StreamKind::Poison {
            minute,
            forager_id: id as u32,
        },
    );
    let deadly = rng.chance_in(deaths.0 as u64, 1_000);
    state.foragers[id].mushrooms.deadly |= deadly;
    wonder(state, id, Skill::Mushrooms, LESSON * 1_000, minute, events);
    deadly
}
