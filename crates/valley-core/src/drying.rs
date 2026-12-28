//! Fish and hare dried on racks by the fire, and what damp and mice take of a store.

use crate::config::ValleyConfig;
use crate::cooking::{Structure, burns_for};
use crate::cord::lose_ties;
use crate::damp::wet_food;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::food::{FoodKind, FoodLot, add_lots, raw_kcal, take_oldest};
use crate::forager::at_hearth;
use crate::store_tiers::{StoreTier, ground_per_mille, loss_milli};
use crate::stores::{put_into_store, store_kcal};
use crate::units::{Kcal, Minute, PerMille, PointCm};
use crate::year::{MILLION, daily_loss, in_a_day};

/// A raw fish or hare hung up, or part of one, and how far it has dried.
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
    /// What the store lies in.
    pub tier: StoreTier,
}

impl Larder {
    pub const fn none(at: PointCm) -> Self {
        Self {
            at,
            racks: 0,
            hanging: Vec::new(),
            tier: StoreTier::Heap,
        }
    }

    pub fn hanging_kcal(&self) -> i64 {
        self.hanging.iter().map(|h| i64::from(h.kcal.0)).sum()
    }

    /// Fish that still fits on the racks.
    pub fn room_kcal(&self, config: &ValleyConfig) -> i64 {
        (i64::from(self.racks) * rack_kcal(config) - self.hanging_kcal()).max(0)
    }

    /// What a store at `hearth` lies in: what they built somewhere else is no use there.
    pub fn tier_at(&self, hearth: PointCm) -> StoreTier {
        if self.at == hearth {
            self.tier
        } else {
            StoreTier::Heap
        }
    }

    /// Whether there is nothing in it at all.
    pub fn is_bare(&self) -> bool {
        self.racks == 0 && self.tier == StoreTier::Heap && self.hanging.is_empty()
    }

    /// Sticks in the racks and under and round the store.
    pub fn wood(&self, config: &ValleyConfig) -> i64 {
        let store = self.tier.parts().map(|what| i64::from(what.wood(config).0));
        i64::from(self.racks) * i64::from(config.rack_wood.0) + store.sum::<i64>()
    }

    /// Minutes of work and wood gathering to build the racks and the store again, given the minutes
    /// it takes to get the `ties` for one.
    pub fn rebuild_minutes(
        &self,
        config: &ValleyConfig,
        wood_per_hour: i32,
        ties: impl Fn(Structure) -> i64,
    ) -> i64 {
        let cost = |what| cost_milli_hours(config, what, wood_per_hour, ties(what));
        let store: i64 = self.tier.parts().map(cost).sum();
        (i64::from(self.racks) * cost(Structure::Rack) + store) * 60 / 1_000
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

/// Rain in which nothing dries, in thousandths of a mm an hour.
const WETS: i32 = 100;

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

/// Whether building a store up to `tier` saves its builder more than they would find in the time it
/// takes them, of `lots` that they have in it or mean to put by. A store used up over `days` holds
/// half of it on average.
#[allow(clippy::too_many_arguments)]
pub fn store_pays(
    config: &ValleyConfig,
    tier: (StoreTier, Structure),
    lots: &[FoodLot],
    days: i64,
    food_per_hour: i32,
    wood_per_hour: i32,
    ties: i64,
) -> bool {
    let (now, step) = tier;
    let better = StoreTier::of(step).unwrap_or(now);
    let saved = loss_milli(config, now, lots) - loss_milli(config, better, lots);
    in_a_day(config, saved * days) / 2
        > cost_milli_hours(config, step, wood_per_hour, ties) * i64::from(food_per_hour)
}

/// Dries the fish on every rack for the hour from `minute`.
pub(crate) fn dry_racks(state: &mut ValleyState, minute: Minute) {
    for id in 0..state.foragers.len() {
        if state.foragers[id].larder.hanging.is_empty() {
            continue;
        }
        let fire = burns_for(state, id, minute);
        // Racks stand out in the open.
        if !fire && state.config.weather && state.sky.now.rain(state.sky.now.air) >= WETS {
            continue;
        }
        let step = dries_in_an_hour(&state.config, minute, fire);
        for lot in &mut state.foragers[id].larder.hanging {
            lot.dried += step;
        }
    }
}

/// Stored food lost in a night to damp, rain and mice, the oldest first.
pub(crate) fn lose_to_the_ground(state: &mut ValleyState, id: usize, minute: Minute) -> i64 {
    let person = &mut state.foragers[id];
    if person.store.is_empty() {
        return 0;
    }
    let tier = person.larder.tier_at(person.hearth);
    let share = |of: PerMille| daily_loss(&state.config, minute, i64::from(of.0) * 1_000);
    let kcal = store_kcal(&person.store);
    let beside = kcal * ground_per_mille(&state.config, tier, &person.store) / 1_000;
    let lost = (kcal - beside) * share(tier.loss(&state.config)) / MILLION
        + (beside + wet_food(person)) * share(state.config.ground_loss_per_mille) / MILLION;
    if lost > 0 {
        person.store = take_oldest(&person.store, lost).rest;
    }
    lost
}

/// Puts by what `id` has at home that keeps: what they carried back, and dry fish off the racks.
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
    let mut dry = 0;
    let carried = &mut person.carried;
    person.larder.hanging.retain(|h| {
        if h.dried < enough {
            return true;
        }
        carried.push(FoodLot::new(h.food.dried(), h.kcal, minute));
        dry += i64::from(h.kcal.0);
        false
    });
    state.totals.dried_kcal += dry;
    state.today.dried_kcal += dry;
    let at = person.position;
    let (carried, store) = (&mut person.carried, &mut person.store);
    if let Some(stored) = put_into_store(id, at, carried, store, minute) {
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

/// Gives up the racks and store `id` has built wherever they stand, and returns the fish that hung
/// there. What has not dried yet is as good as fresh.
pub(crate) fn take_down(state: &mut ValleyState, id: usize, minute: Minute) -> Vec<FoodLot> {
    let person = &mut state.foragers[id];
    let old = std::mem::replace(&mut person.larder, Larder::none(person.hearth));
    state.totals.left_wood += old.wood(&state.config);
    for _ in 0..old.racks {
        lose_ties(state, Structure::Rack);
    }
    for part in old.tier.parts() {
        lose_ties(state, part);
    }
    let enough = dry_enough(&state.config);
    let mut lots: Vec<FoodLot> = Vec::new();
    for hung in old.hanging {
        let mut food = hung.food;
        if hung.dried >= enough {
            food = food.dried();
            state.totals.dried_kcal += i64::from(hung.kcal.0);
            state.today.dried_kcal += i64::from(hung.kcal.0);
        }
        lots.push(FoodLot::new(food, hung.kcal, minute));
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
/// hearth is taken down, and of two stores at one hearth the smaller falls in.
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
    let smaller = held.tier.min(more.tier);
    held.tier = held.tier.max(more.tier);
    for part in smaller.parts() {
        state.totals.left_wood += i64::from(part.wood(&state.config).0);
        lose_ties(state, part);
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
        assert!(!rack_pays(&c, 6_000, 500, 10, 11 * 60));
    }

    #[test]
    fn a_floor_pays_for_a_winter_store_only() {
        let c = ValleyConfig::flat_land();
        let laid = (StoreTier::Heap, Structure::Floor);
        let nuts = |kcal| [FoodLot::new(FoodKind::Nuts, Kcal(kcal), Minute(0))];
        assert!(!store_pays(&c, laid, &nuts(2_000), 40, 500, 10, 0));
        assert!(store_pays(&c, laid, &nuts(40_000), 40, 500, 10, 0));
    }

    #[test]
    fn as_much_of_a_winter_store_is_left_in_spring_in_a_year_of_any_length() {
        for days_per_year in [90, 180, 365] {
            let config = ValleyConfig {
                days_per_year,
                ..ValleyConfig::flat_land()
            };
            let mut state = crate::engine::create_valley(config).unwrap();
            state.foragers[0].store = vec![FoodLot {
                food: FoodKind::Nuts,
                kcal: Kcal(1_000_000),
                harvest_tick: Minute(0),
                from_store: false,
            }];
            for day in 0..i64::from(days_per_year) / 2 {
                lose_to_the_ground(&mut state, 0, Minute::from_days(day));
            }
            // 0.995 to the power of 182.
            let left = store_kcal(&state.foragers[0].store) / 1_000;
            assert!((left - 401).abs() <= 6, "{days_per_year} days: {left}");
        }
    }

    #[test]
    fn racks_and_a_floor_take_work_to_build_again() {
        let mut c = ValleyConfig::flat_land();
        c.rack_build_minutes = Minute(60);
        let mut larder = Larder::none(PointCm::new(Cm(0), Cm(0)));
        assert_eq!(larder.rebuild_minutes(&c, 10, |_| 5), 0);
        larder.racks = 2;
        // 15 kg of sticks at 10 kg an hour, and an hour of building, for each.
        assert_eq!(larder.rebuild_minutes(&c, 10, |_| 0), 2 * (90 + 60));
        assert_eq!(larder.rebuild_minutes(&c, 10, |_| 6), 2 * (90 + 60 + 6));
        larder.tier = StoreTier::Floor;
        assert!(larder.rebuild_minutes(&c, 10, |_| 0) > 2 * (90 + 60));
    }
}
