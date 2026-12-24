//! Fish someone does not need today dries on a rack and joins their store, which keeps better on a
//! floor of sticks.

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cord::tied_cm;
use valley_core::engine::{
    ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache, step_valley,
};
use valley_core::food::{FoodKind, FoodLot, carried_by_food, carried_kcal};
use valley_core::invariants::check_valley_invariants;
use valley_core::store_tiers::StoreTier;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::{Kcal, Kg, Minute};

const NOON: i64 = 1_440 + 720;

/// Someone well fed at home at noon, with a rack, plenty of firewood and `lots` in hand.
fn at_home(lots: Vec<FoodLot>) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().skilled();
    cfg.founders = 1;
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(NOON);
    s.stocks.food.fill(0);
    s.stocks.food_stock.fill(0);
    s.queue = WakeQueue::new();
    let flakes = s.config.flakes_per_stone;
    let p = &mut s.foragers[0];
    p.memory.own_knowledge().fill_all();
    p.last_wake_minute = Minute(NOON);
    p.position = p.hearth;
    p.energy_kcal = p.nature.reserve_max_kcal;
    p.wood = Kg(40);
    p.larder.racks = 1;
    p.gear.flakes = flakes;
    p.carried = lots;
    s.queue.schedule(WakeEntry::new(
        Minute(NOON),
        WakePhase::Person,
        0,
        WakeKind::End,
    ));
    // Each hourly wake-up schedules the next one.
    s.queue.schedule(WakeEntry::new(
        Minute(NOON + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    let p = &s.foragers[0];
    s.totals.initial_kcal = i64::from(p.energy_kcal.0) + carried_kcal(&p.carried) + s.fish_kcal;
    s.totals.initial_wood += 40 + p.larder.wood(&s.config);
    s.totals.initial_stones += 1;
    s.totals.cord.stones_flaked = 1;
    count_ties(&mut s);
    s
}

/// Puts the bark that ties what they start with together into the books.
fn count_ties(s: &mut ValleyState) {
    let tied = tied_cm(s);
    s.totals.cord.bark_cut = tied;
    s.totals.cord.bark_regrown = tied;
    s.totals.cord.strips_tied = tied;
}

fn books_balance(s: &ValleyState) {
    let wrong: Vec<_> = check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

fn raw_fish(kcal: i32) -> Vec<FoodLot> {
    vec![FoodLot::new(FoodKind::Fish, Kcal(kcal), Minute(NOON))]
}

#[test]
fn a_fed_person_hangs_their_catch_up_to_dry() {
    let end = step_valley(&at_home(raw_fish(6_000)), Minute(NOON + 120));
    let p = &end.foragers[0];
    assert_eq!(carried_by_food(&p.carried).fish, 0);
    assert!(p.larder.hanging_kcal() > 5_000, "{:?}", p.larder);
    assert!(
        end.last_interval
            .iter()
            .any(|e| matches!(e, ValleyEvent::Hung(_)))
    );
    books_balance(&end);
}

#[test]
fn a_rack_holds_only_so_much() {
    let end = step_valley(&at_home(raw_fish(20_000)), Minute(NOON + 180));
    let p = &end.foragers[0];
    assert_eq!(p.larder.hanging_kcal(), 12_000);
    books_balance(&end);
}

#[test]
fn dry_fish_goes_into_the_store() {
    let end = step_valley(&at_home(raw_fish(6_000)), Minute(NOON + 100 * 60));
    let p = &end.foragers[0];
    assert!(end.totals.dried_kcal > 5_000);
    assert!(
        p.store.iter().any(|l| l.food == FoodKind::DriedFish),
        "{:?}",
        p.store
    );
    books_balance(&end);
}

/// A hungry person at home with a catch of 6,000 kcal and 20,000 kcal of dried fish `age_days` old.
fn hungry_with_dried_fish(age_days: i64) -> ValleyState {
    let mut s = at_home(raw_fish(6_000));
    // The fish fits on the ground.
    s.config.heap_litres = 100;
    let hunger = 4_000;
    let p = &mut s.foragers[0];
    p.energy_kcal = Kcal(p.nature.reserve_max_kcal.0 - hunger);
    p.hungry = true;
    let dried_at = Minute(NOON - age_days * 1_440);
    p.store = vec![FoodLot::new(FoodKind::DriedFish, Kcal(20_000), dried_at)];
    s.totals.initial_kcal += 20_000 - i64::from(hunger);
    let end = step_valley(&s, Minute(NOON + 150));
    books_balance(&end);
    end
}

#[test]
fn dried_fish_about_to_go_off_is_eaten_before_the_new_catch() {
    let end = hungry_with_dried_fish(40);
    let p = &end.foragers[0];
    assert_eq!(end.totals.cooked_kcal, 0);
    assert!(p.larder.hanging_kcal() > 5_000, "{:?}", p.larder);
    let stored = carried_by_food(&p.store).dried_fish;
    assert!((12_000..17_500).contains(&stored), "{stored}");
}

#[test]
fn a_fresh_catch_is_cooked_while_the_dried_fish_still_keeps() {
    let end = hungry_with_dried_fish(5);
    assert!(end.totals.cooked_kcal > 2_000);
    let stored = carried_by_food(&end.foragers[0].store).dried_fish;
    assert!(stored > 19_000, "{stored}");
}

#[test]
fn a_store_loses_less_on_a_floor() {
    // Laying a floor would take its owner all day, so they do without.
    let lost = |floor: bool| {
        let mut s = at_home(vec![FoodLot::new(
            FoodKind::Nuts,
            Kcal(8_000),
            Minute(NOON),
        )]);
        s.config.floor_build_minutes = Minute(1_440);
        s.foragers[0].larder.tier = [StoreTier::Heap, StoreTier::Floor][usize::from(floor)];
        if floor {
            s.totals.initial_wood += i64::from(s.config.floor_wood.0);
            count_ties(&mut s);
        }
        let end = step_valley(&s, Minute(NOON + 13 * 60));
        books_balance(&end);
        end.totals.spoiled_kcal
    };
    let (ground, floor) = (lost(false), lost(true));
    // About four days of a real year go by in one of the valley.
    assert_eq!((ground, floor), (158, 31));
}

#[test]
fn people_by_a_lake_put_up_racks_and_dry_fish() {
    let s = create_valley(ValleyConfig::default().skilled()).expect("create valley");
    let end = step_valley(&s, Minute(6 * 1_440));
    assert!(end.foragers.iter().any(|p| p.larder.racks > 0));
    assert!(end.totals.dried_kcal > 0);
    books_balance(&end);
}

#[test]
fn nobody_goes_to_and_fro_with_the_same_fish() {
    let mut s = create_valley(ValleyConfig::default().skilled()).expect("create valley");
    // Since they last set out for home with fish, whether they went back to the water and fished.
    let mut out = vec![false; s.foragers.len()];
    let mut fished = vec![false; s.foragers.len()];
    let mut workspace = ValleyWorkspace::new();
    for day in 0..6 {
        let mut idle_trips = vec![0; s.foragers.len()];
        for hour in 1..=24 {
            advance_valley_with_cache(&mut s, Minute((day * 24 + hour) * 60), &mut workspace);
            for e in &s.last_interval {
                let ValleyEvent::TaskStart(t) = e else {
                    continue;
                };
                let id = t.forager_id;
                if t.task.kind == TaskKind::Fish {
                    fished[id] = true;
                } else if t.task.reason == ActionReason::FishingToDry {
                    out[id] = true;
                } else if t.task.reason == ActionReason::TakingFishHomeToCook {
                    idle_trips[id] += i32::from(out[id] && !fished[id]);
                    (out[id], fished[id]) = (false, false);
                }
            }
        }
        let most = idle_trips.iter().max();
        assert!(
            most <= Some(&3),
            "day {day}: {most:?} trips to the water and back by one person with nothing caught"
        );
    }
}
