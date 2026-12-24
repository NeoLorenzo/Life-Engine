//! Personal hearth nut stores, family seasonal store targets, and lot spoilage
//! ported from `archive/ts-browser-life19:src/valley/stores.ts`.

use crate::calendar::days_to_window;
use crate::config::ValleyConfig;
use crate::food::{FoodLot, carried_kcal, spoil, take_oldest};
use crate::growth::{age_milli, day_need};
use crate::nature::{Personality, trait_factor};
use crate::store_tiers::{StoreTier, room_kcal};
use crate::units::{Kcal, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};

/// Event emitted when lots that keep are deposited into a person's hearth store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub position: PointCm,
    pub lots: Vec<FoodLot>,
    pub store_kcal: i64,
}

/// Lots removed from a store, each tagged `from_store = true`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FromStoreResult {
    pub lots: Vec<FoodLot>,
    pub kcal: i64,
}

/// Minimal snapshot of a living child sharing a parent's hearth for [`family_day_kcal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DependentChild {
    pub birth_minute: Minute,
    pub weight_kg: Kg,
    pub work_per_mille: PerMille,
}

/// Food a person of `weight_kg` plans for one day from a store.
#[inline]
pub fn day_kcal(config: &ValleyConfig, weight_kg: Kg) -> i64 {
    (i64::from(config.store_kcal_per_day.0) * i64::from(weight_kg.0))
        .div_euclid(i64::from(config.reference_body_kg.0))
}

/// Total kilocalories held in a person's store.
#[inline]
pub fn store_kcal(store: &[FoodLot]) -> i64 {
    carried_kcal(store)
}

/// Nuts in their shells, in kcal, that someone who gathers and cracks `nut_rate` in an hour gathers
/// for the store. Those are cracked when they are eaten.
pub(crate) fn unshelled_per_hour(config: &ValleyConfig, nut_rate: i32) -> i32 {
    let whole = i64::from(config.nut_kcal_per_hour.0);
    let cracks = i64::from(config.store_kcal_per_hour.0);
    (i64::from(nut_rate) * cracks / (cracks - whole).max(1)) as i32
}

/// Nuts, in kcal, that the same person cracks in an hour beside a bush. That takes as long at a thin
/// bush as at a full one.
pub(crate) fn cracked_per_hour(config: &ValleyConfig, nut_rate: i32) -> i32 {
    let whole = i64::from(config.nut_kcal_per_hour.0).max(1);
    (i64::from(nut_rate) * i64::from(config.store_kcal_per_hour.0) / whole) as i32
}

/// Food a person plans to store from `minute` until the next berry season, plus a share of a year
/// kept against a bad harvest that grows with neuroticism (`reserve_days`), scaled by body weight,
/// conscientiousness, and optional family daily kcal need (`family_kcal`):
/// `floor((days_to_berries + reserve_days) * f_C * (store_kcal_per_day * weight_kg + family * reference_body_kg) / (reference_body_kg * 1_000))`.
pub fn store_target(
    config: &ValleyConfig,
    weight_kg: Kg,
    traits: &Personality,
    minute: Minute,
    family_kcal: i64,
) -> i64 {
    let plans = i128::from(trait_factor(
        config.conscientiousness_rule,
        traits.conscientiousness,
    ));
    let reserve_days = (i64::from(trait_factor(config.bad_year_rule, traits.neuroticism))
        * i64::from(config.days_per_year))
    .div_euclid(1_000);
    let days = i128::from(days_to_window(config, config.berry_season, minute) + reserve_days);
    let ref_kg = i128::from(config.reference_body_kg.0);
    let num = days
        * plans
        * (i128::from(config.store_kcal_per_day.0) * i128::from(weight_kg.0)
            + i128::from(family_kcal) * ref_kg);
    num.div_euclid(ref_kg * 1_000) as i64
}

/// Daily food a person provides for dependents (Life 19): children at home contribute
/// `floor(day_need * (1_000 - work_per_mille) / 1_000)` (excluding under-solid-food age unless
/// `babies` is true), plus `pregnancy_kcal_per_day` when `pregnancy && pregnant`.
pub fn family_day_kcal(
    config: &ValleyConfig,
    pregnant: bool,
    children_at_home: &[DependentChild],
    minute: Minute,
    babies: bool,
    pregnancy: bool,
) -> i64 {
    let mut total = if pregnancy && pregnant {
        i64::from(config.pregnancy_kcal_per_day.0)
    } else {
        0
    };
    for child in children_at_home {
        let age = age_milli(config, child.birth_minute, minute);
        if !babies && age < config.solid_food_milli_years {
            continue;
        }
        let share = (i128::from(day_need(config, child.weight_kg, age).0)
            * i128::from(1_000 - child.work_per_mille.0))
        .div_euclid(1_000) as i64;
        total += share;
    }
    total
}

/// Moves the carried nuts and dried fish that fit into `store` of `tier` (kept sorted oldest-first by
/// `harvest_tick`). Returns `None` when there is none to put in.
pub fn put_into_store(
    config: &ValleyConfig,
    tier: StoreTier,
    forager_id: usize,
    position: PointCm,
    carried: &mut Vec<FoodLot>,
    store: &mut Vec<FoodLot>,
    minute: Minute,
) -> Option<StoredEvent> {
    if !carried.iter().any(|lot| lot.food.keeps()) {
        return None;
    }
    let mut deposited = Vec::new();
    for lot in carried.iter_mut().filter(|lot| lot.food.keeps()) {
        let part = room_kcal(config, tier, store, lot.food).min(i64::from(lot.kcal.0)) as i32;
        if part > 0 {
            lot.kcal.0 -= part;
            let part = FoodLot::new(lot.food, Kcal(part), lot.harvest_tick);
            store.push(part);
            deposited.push(part);
        }
    }
    if deposited.is_empty() {
        return None;
    }
    carried.retain(|lot| lot.kcal.0 > 0);
    store.sort_by_key(|lot| lot.harvest_tick);
    let total = store_kcal(store);
    Some(StoredEvent {
        minute,
        forager_id,
        position,
        lots: deposited,
        store_kcal: total,
    })
}

/// Takes up to `kcal` from the store's oldest lots, marking each taken lot `from_store = true`.
pub fn take_from_store(store: &mut Vec<FoodLot>, kcal: i64) -> FromStoreResult {
    let taken = take_oldest(store, kcal);
    *store = taken.rest;
    let lots = taken
        .taken
        .into_iter()
        .map(|lot| FoodLot {
            from_store: true,
            ..lot
        })
        .collect();
    FromStoreResult {
        lots,
        kcal: taken.taken_kcal,
    }
}

/// Drops stored lots spoiled by `minute` and returns their total kilocalories.
pub fn spoil_store(config: &ValleyConfig, store: &mut Vec<FoodLot>, minute: Minute) -> i64 {
    let result = spoil(config, store, minute);
    if result.spoiled_kcal > 0 {
        *store = result.lots;
    }
    result.spoiled_kcal
}

/// Whole days of food a store holds for its owner at `store_kcal_per_day` scaled by weight.
#[inline]
pub fn store_days(config: &ValleyConfig, weight_kg: Kg, store: &[FoodLot]) -> i64 {
    let denom = 1i128.max(i128::from(config.store_kcal_per_day.0) * i128::from(weight_kg.0));
    let num = i128::from(store_kcal(store)) * i128::from(config.reference_body_kg.0);
    num.div_euclid(denom) as i64
}

/// The minute of the last midnight at or before `minute`.
#[inline]
pub const fn last_midnight(minute: Minute) -> Minute {
    Minute(minute.0 - minute.0.rem_euclid(MINUTES_PER_DAY))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::food::{FoodKind, shelf_life_of};
    use crate::units::{Cm, Kcal};

    const NUT_DAY: i64 = 12;
    const LEAN_DAY: i64 = 40;

    #[test]
    fn anxious_people_store_more_against_a_bad_year() {
        let c = ValleyConfig::default();
        let target = |neuroticism| {
            let traits = Personality {
                neuroticism,
                ..Personality::default()
            };
            let minute = Minute::from_days(NUT_DAY);
            store_target(&c, c.reference_body_kg, &traits, minute, 0)
        };
        assert!(target(1_000) > target(0));
        assert!(target(0) > target(-1_000));
    }

    #[test]
    fn store_target_scales_with_days_weight_and_conscientiousness() {
        let c = ValleyConfig::default();
        let ref_kg = c.reference_body_kg;
        let nut_min = Minute::from_days(NUT_DAY);
        let lean_min = Minute::from_days(LEAN_DAY);

        // Calm enough to keep nothing against a bad year, so only the season counts here.
        let calm = Personality {
            neuroticism: -1_000,
            ..Personality::default()
        };
        let careful = Personality {
            conscientiousness: 1_000,
            ..calm
        };
        let careless = Personality {
            conscientiousness: -3_000,
            ..calm
        };
        let avg_lean = store_target(&c, ref_kg, &calm, lean_min, 0);
        assert!(store_target(&c, ref_kg, &calm, nut_min, 0) > avg_lean);
        assert_eq!(avg_lean, i64::from(c.store_kcal_per_day.0) * 50);
        assert!(store_target(&c, Kg(80), &calm, lean_min, 0) > avg_lean);
        assert!(store_target(&c, ref_kg, &careful, lean_min, 0) > avg_lean);
        assert_eq!(
            store_target(&c, ref_kg, &careless, lean_min, 0),
            avg_lean / 2
        );
    }

    #[test]
    fn family_day_kcal_handles_babies_child_work_and_pregnancy() {
        let c = ValleyConfig::default();
        let minute = Minute::from_days(180 + LEAN_DAY); // lean season, 50 days to next berry season
        let infant = DependentChild {
            birth_minute: Minute(minute.0 - (200 * MINUTES_PER_DAY * 90) / 1_000),
            weight_kg: c.reference_body_kg,
            work_per_mille: PerMille(0),
        };
        let older = DependentChild {
            birth_minute: Minute(minute.0 - 5 * 90 * MINUTES_PER_DAY),
            weight_kg: c.reference_body_kg,
            work_per_mille: PerMille(200),
        };
        let children = [infant, older];

        let with_all = family_day_kcal(&c, true, &children, minute, true, true);
        let no_babies = family_day_kcal(&c, true, &children, minute, false, true);
        let no_preg = family_day_kcal(&c, true, &children, minute, false, false);
        assert!(with_all > no_babies);
        assert_eq!(no_babies - no_preg, i64::from(c.pregnancy_kcal_per_day.0));
        let target = |family| {
            store_target(
                &c,
                c.reference_body_kg,
                &Personality::default(),
                minute,
                family,
            )
        };
        assert!(target(with_all) > target(0));
    }

    #[test]
    fn put_take_spoil_and_days_preserve_fifo_and_from_store_flag() {
        let c = ValleyConfig::default();
        let pos = PointCm::new(Cm(1_000), Cm(2_000));
        let mut carried = vec![
            FoodLot::new(FoodKind::Berries, Kcal(500), Minute(10)),
            FoodLot::new(FoodKind::Nuts, Kcal(3_000), Minute(20)),
            FoodLot::from_store_lot(FoodKind::Nuts, Kcal(2_000), Minute(5)),
        ];
        let mut store = Vec::new();
        let event = put_into_store(
            &c,
            StoreTier::Heap,
            0,
            pos,
            &mut carried,
            &mut store,
            Minute(30),
        )
        .expect("stored");
        assert_eq!(event.store_kcal, 5_000);
        assert_eq!(carried.len(), 1);
        assert_eq!(carried[0].food, FoodKind::Berries);
        assert_eq!(store[0].harvest_tick, Minute(5));
        assert!(!store[0].from_store);
        assert_eq!(store_days(&c, c.reference_body_kg, &store), 2);

        let taken = take_from_store(&mut store, 2_500);
        assert_eq!(taken.kcal, 2_500);
        assert!(taken.lots.iter().all(|lot| lot.from_store));
        assert_eq!(store_kcal(&store), 2_500);

        let spoils_at = Minute(20 + i64::from(shelf_life_of(&c, FoodKind::Nuts)) * 60);
        assert_eq!(spoil_store(&c, &mut store, spoils_at), 2_500);
        assert!(store.is_empty());
        assert_eq!(last_midnight(Minute(1_445)), Minute(1_440));
        assert_eq!(last_midnight(Minute(-1)), Minute(-1_440));
    }
}
