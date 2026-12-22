//! Fish and hare dried on racks by the fire, and the floor of sticks that keeps a store off the damp
//! ground.

use crate::config::ValleyConfig;
use crate::cooking::{Structure, burns_for};
use crate::cord::lose_ties;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::food::{FoodKind, FoodLot, add_lots, raw_kcal, take_oldest};
use crate::forager::at_hearth;
use crate::stores::{put_into_store, store_kcal};
use crate::units::{Kcal, Minute, PointCm};

/// Raw food of one kind hung up in one go, and how far it has dried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hanging {
    pub food: FoodKind,
    pub kcal: Kcal,
    pub dried: i64,
}

/// What someone has built at their hearth to keep food.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Larder {
    pub at: PointCm,
    pub racks: i32,
    /// Fish on the racks, the first hung first.
    pub hanging: Vec<Hanging>,
    /// Whether the store lies on a floor of sticks.
    pub floor: bool,
}

impl Larder {
    pub const fn none(at: PointCm) -> Self {
        Self {
            at,
            racks: 0,
            hanging: Vec::new(),
            floor: false,
        }
    }

    pub fn hanging_kcal(&self) -> i64 {
        self.hanging.iter().map(|h| i64::from(h.kcal.0)).sum()
    }

    /// Fish that still fits on the racks.
    pub fn room_kcal(&self, config: &ValleyConfig) -> i64 {
        (i64::from(self.racks) * rack_kcal(config) - self.hanging_kcal()).max(0)
    }

    /// Whether there is nothing in it at all.
    pub fn is_bare(&self) -> bool {
        self.racks == 0 && !self.floor && self.hanging.is_empty()
    }

    /// Sticks in the racks and the floor.
    pub fn wood(&self, config: &ValleyConfig) -> i64 {
        i64::from(self.racks) * i64::from(config.rack_wood.0)
            + if self.floor {
                i64::from(config.floor_wood.0)
            } else {
                0
            }
    }

    /// Minutes of work and wood gathering to build the racks and the floor again, given the minutes
    /// it takes to get the `ties` for one.
    pub fn rebuild_minutes(
        &self,
        config: &ValleyConfig,
        wood_per_hour: i32,
        ties: impl Fn(Structure) -> i64,
    ) -> i64 {
        let cost = |what| cost_milli_hours(config, what, wood_per_hour, ties(what));
        let (racks, floor) = (cost(Structure::Rack), cost(Structure::Floor));
        (i64::from(self.racks) * racks + i64::from(self.floor) * floor) * 60 / 1_000
    }
}

/// Someone hung fish up to dry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HungEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub kcal: i64,
}

/// Fresh fish one rack holds, in kcal.
#[inline]
pub const fn rack_kcal(config: &ValleyConfig) -> i64 {
    config.rack_kg.0 as i64 * config.fish_kcal_per_kg.0 as i64
}

/// Fish one person splits and hangs in an hour, in kcal.
#[inline]
pub const fn hang_per_hour(config: &ValleyConfig) -> i32 {
    config.hang_kg_per_hour.0 * config.fish_kcal_per_kg.0
}

/// How far fish has to dry before it keeps.
const fn dry_enough(config: &ValleyConfig) -> i64 {
    24 * config.dry_days_warm as i64 * config.dry_days_cold as i64 * config.dry_days_fire as i64
}

/// How far it dries in an hour: fastest in the smoke of a fire, else by the season.
fn dries_in_an_hour(config: &ValleyConfig, minute: Minute, fire: bool) -> i64 {
    let days = if fire {
        config.dry_days_fire
    } else if crate::calendar::is_warm_half(config, minute) {
        config.dry_days_warm
    } else {
        config.dry_days_cold
    };
    dry_enough(config) / (24 * i64::from(days))
}

/// Hours of work and wood gathering that go into `what`, in thousandths, with `ties` minutes spent
/// on what holds it together.
fn cost_milli_hours(config: &ValleyConfig, what: Structure, wood_per_hour: i32, ties: i64) -> i64 {
    (what.minutes(config) + ties) * 1_000 / 60
        + i64::from(what.wood(config).0) * 1_000 / i64::from(wood_per_hour.max(1))
}

/// Whether a new rack saves more food than its builder would catch in the time it takes them.
pub fn rack_pays(
    config: &ValleyConfig,
    kcal: i64,
    catch: i32,
    wood_per_hour: i32,
    ties: i64,
) -> bool {
    kcal.min(rack_kcal(config)) * 1_000
        > cost_milli_hours(config, Structure::Rack, wood_per_hour, ties) * i64::from(catch)
}

/// Whether a floor saves more of a store of `stored` kcal than its builder would find in the time it
/// takes them. A store used up over `days` holds half of it on average.
pub fn floor_pays(
    config: &ValleyConfig,
    stored: i64,
    days: i64,
    food_per_hour: i32,
    wood_per_hour: i32,
    ties: i64,
) -> bool {
    let saved = i64::from(config.ground_loss_per_mille.0 - config.floor_loss_per_mille.0);
    stored * saved * days / 2
        > cost_milli_hours(config, Structure::Floor, wood_per_hour, ties) * i64::from(food_per_hour)
}

/// Dries the fish on every rack for the hour from `minute`.
pub(crate) fn dry_racks(state: &mut ValleyState, minute: Minute) {
    for id in 0..state.foragers.len() {
        if state.foragers[id].larder.hanging.is_empty() {
            continue;
        }
        let step = dries_in_an_hour(&state.config, minute, burns_for(state, id, minute));
        for lot in &mut state.foragers[id].larder.hanging {
            lot.dried += step;
        }
    }
}

/// Stored food lost in a night to damp and mice, the oldest first.
pub(crate) fn lose_to_the_ground(state: &mut ValleyState, id: usize) -> i64 {
    let person = &mut state.foragers[id];
    let loss = if person.larder.floor && person.larder.at == person.hearth {
        state.config.floor_loss_per_mille
    } else {
        state.config.ground_loss_per_mille
    };
    let lost = store_kcal(&person.store) * i64::from(loss.0) / 1_000;
    if lost > 0 {
        person.store = take_oldest(&person.store, lost).rest;
    }
    lost
}

/// Puts by what `id` has at home that keeps: dry fish off the racks, and what they carried back.
pub(crate) fn put_by(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    if state.foragers[id].larder.at != state.foragers[id].hearth {
        let fish = take_down(state, id, minute);
        let person = &mut state.foragers[id];
        person.carried = add_lots(&person.carried, &fish);
    }
    let enough = dry_enough(&state.config);
    let person = &mut state.foragers[id];
    let done = |h: &&Hanging| h.dried >= enough;
    let mut dry = 0;
    for food in [FoodKind::Fish, FoodKind::Hare] {
        let hung = person.larder.hanging.iter().filter(done);
        let kcal: i32 = hung.filter(|h| h.food == food).map(|h| h.kcal.0).sum();
        if kcal > 0 {
            let lot = FoodLot::new(food.dried(), Kcal(kcal), minute);
            person.carried.push(lot);
            dry += i64::from(kcal);
        }
    }
    if dry > 0 {
        person.larder.hanging.retain(|h| h.dried < enough);
        state.totals.dried_kcal += dry;
        state.today.dried_kcal += dry;
    }
    let at = person.position;
    if let Some(stored) = put_into_store(id, at, &mut person.carried, &mut person.store, minute) {
        events.push(ValleyEvent::Stored(stored));
    }
}

/// Hangs up to `kcal` of the raw food `id` holds, the oldest first. Returns how much was hung.
pub(crate) fn hang_carried(state: &mut ValleyState, id: usize, kcal: i64) -> i64 {
    debug_assert!(at_hearth(&state.foragers[id]));
    let person = &mut state.foragers[id];
    let hung = kcal
        .min(raw_kcal(&person.carried))
        .min(person.larder.room_kcal(&state.config));
    if hung <= 0 {
        return 0;
    }
    for (food, kcal) in crate::food::take_raw(&mut person.carried, hung) {
        person.larder.hanging.push(Hanging {
            food,
            kcal,
            dried: 0,
        });
    }
    hung
}

/// Gives up the racks and floor `id` has wherever they stand, and returns the fish that hung there.
/// It has not dried yet, but it is as good as fresh.
pub(crate) fn take_down(state: &mut ValleyState, id: usize, minute: Minute) -> Vec<FoodLot> {
    let person = &mut state.foragers[id];
    let old = std::mem::replace(&mut person.larder, Larder::none(person.hearth));
    state.totals.left_wood += old.wood(&state.config);
    for _ in 0..old.racks {
        lose_ties(state, Structure::Rack);
    }
    if old.floor {
        lose_ties(state, Structure::Floor);
    }
    let mut lots: Vec<FoodLot> = Vec::new();
    for hung in old.hanging {
        match lots.iter_mut().find(|lot| lot.food == hung.food) {
            Some(lot) => lot.kcal.0 += hung.kcal.0,
            None => lots.push(FoodLot::new(hung.food, hung.kcal, minute)),
        }
    }
    lots
}

/// The racks and floor of someone who has died pass to `heir` at the same hearth. With nobody to
/// take them they fall in, and the fish on them rots.
pub(crate) fn pass_on(state: &mut ValleyState, id: usize, heir: Option<usize>, minute: Minute) {
    let heir = heir.filter(|_| state.foragers[id].larder.at == state.foragers[id].hearth);
    let Some(heir) = heir else {
        let lost: i64 = take_down(state, id, minute)
            .iter()
            .map(|lot| i64::from(lot.kcal.0))
            .sum();
        state.totals.spoiled_kcal += lost;
        state.today.spoiled_kcal += lost;
        return;
    };
    let hearth = state.foragers[id].hearth;
    let old = std::mem::replace(&mut state.foragers[id].larder, Larder::none(hearth));
    add_larder(state, heir, old, minute);
}

/// Puts `more` with the racks and floor `id` has. Of two that stand apart, the one away from their
/// hearth is taken down, and of two floors at one hearth the second falls in.
pub(crate) fn add_larder(state: &mut ValleyState, id: usize, more: Larder, minute: Minute) {
    if more.is_bare() {
        return;
    }
    let person = &mut state.foragers[id];
    if person.larder.is_bare() {
        person.larder = more;
        return;
    }
    let mut more = more;
    if person.larder.at != more.at {
        if person.larder.at == person.hearth {
            std::mem::swap(&mut person.larder, &mut more);
        }
        let fish = take_down(state, id, minute);
        let home = state.foragers[id].household;
        let there = |p: &&Forager| p.alive && p.household == home && at_hearth(p);
        let taker = state.foragers.iter().find(there).map_or(id, |p| p.id);
        let taker = &mut state.foragers[taker];
        taker.carried = add_lots(&taker.carried, &fish);
        state.foragers[id].larder = more;
        return;
    }
    let held = &mut person.larder;
    held.racks += more.racks;
    held.hanging.extend(more.hanging);
    let two_floors = held.floor && more.floor;
    held.floor |= more.floor;
    if two_floors {
        state.totals.left_wood += i64::from(state.config.floor_wood.0);
        lose_ties(state, Structure::Floor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::run_day_of;
    use crate::units::Cm;

    #[test]
    fn fish_dries_faster_in_the_warm_and_fastest_over_a_fire() {
        let c = ValleyConfig::default();
        let hours = |day: i64, fire: bool| {
            let day = Minute::from_days(run_day_of(&c, 1, day));
            dry_enough(&c) / dries_in_an_hour(&c, day, fire)
        };
        let year = i64::from(c.days_per_year);
        assert_eq!(hours(year / 4, false), 72);
        assert_eq!(hours(year * 3 / 4, false), 240);
        assert_eq!(hours(year * 3 / 4, true), 24);
    }

    #[test]
    fn a_rack_pays_for_a_good_catch_only() {
        let c = ValleyConfig::flat_land();
        assert!(!rack_pays(&c, 600, 500, 10, 0));
        assert!(rack_pays(&c, 6_000, 500, 10, 0));
        // Nor does it when the ties for it take a winter's day to make.
        assert!(!rack_pays(&c, 6_000, 500, 10, 10 * 60));
    }

    #[test]
    fn a_floor_pays_for_a_winter_store_only() {
        let c = ValleyConfig::flat_land();
        assert!(!floor_pays(&c, 2_000, 40, 500, 10, 0));
        assert!(floor_pays(&c, 40_000, 40, 500, 10, 0));
    }

    #[test]
    fn racks_and_a_floor_take_work_to_build_again() {
        let c = ValleyConfig::flat_land();
        let mut larder = Larder::none(PointCm::new(Cm(0), Cm(0)));
        assert_eq!(larder.rebuild_minutes(&c, 10, |_| 5), 0);
        larder.racks = 2;
        // 15 kg of sticks at 10 kg an hour, and an hour of building, for each.
        assert_eq!(larder.rebuild_minutes(&c, 10, |_| 0), 2 * (90 + 60));
        assert_eq!(larder.rebuild_minutes(&c, 10, |_| 6), 2 * (90 + 60 + 6));
        larder.floor = true;
        assert!(larder.rebuild_minutes(&c, 10, |_| 0) > 2 * (90 + 60));
    }
}
