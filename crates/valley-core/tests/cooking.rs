//! Raw fish has to be cooked over a wood fire before anyone eats it.

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cooking::Structure;
use valley_core::engine::{ValleyEvent, ValleyState, step_valley};
use valley_core::food::{FoodKind, FoodLot, carried_by_food, carried_kcal};
use valley_core::invariants::check_valley_invariants;
use valley_core::tasks::TaskKind;
use valley_core::units::{Kcal, Kg, Minute};

const NOON: i64 = 1_440 + 720;

/// One person at home at noon with `raw` kcal of fresh fish and `wood` kg of firewood, in a valley
/// with nothing else to eat.
fn cook_at_home(raw: i32, wood: i32) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land();
    cfg.founders = 1;
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(NOON);
    s.stocks.food.fill(0);
    s.stocks.food_stock.fill(0);
    s.queue = WakeQueue::new();
    let p = &mut s.foragers[0];
    p.memory.own_knowledge().fill_all();
    p.last_wake_minute = Minute(NOON);
    p.position = p.hearth;
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 200);
    p.wood = Kg(wood);
    p.carried = vec![FoodLot::new(FoodKind::Fish, Kcal(raw), Minute(NOON))];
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
    s.totals.initial_kcal = i64::from(p_energy(&s)) + carried_kcal(&s.foragers[0].carried);
    s.totals.initial_kcal += s.fish_kcal;
    s.totals.initial_wood += i64::from(wood);
    s
}

fn p_energy(s: &ValleyState) -> i32 {
    s.foragers[0].energy_kcal.0
}

fn books_balance(s: &ValleyState) {
    let wrong: Vec<_> = check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_hungry_person_cooks_their_catch_over_burning_wood_and_then_eats_it() {
    let s = cook_at_home(600, 10);
    let end = step_valley(&s, Minute(NOON + 60));
    let p = &end.foragers[0];
    assert_eq!(carried_by_food(&p.carried).fish, 0, "all of it is cooked");
    assert!(p.energy_kcal > s.foragers[0].energy_kcal, "and eaten");
    assert!(p.wood.0 < 10, "the fire burned wood");
    assert!(
        end.last_interval
            .iter()
            .any(|e| matches!(e, ValleyEvent::Cooked(_)))
    );
    books_balance(&end);
}

#[test]
fn nobody_eats_raw_fish_however_hungry() {
    let mut s = cook_at_home(600, 0);
    s.stocks.wood_stock.fill(0);
    let end = step_valley(&s, Minute(NOON + 120));
    let p = &end.foragers[0];
    assert!(p.energy_kcal < s.foragers[0].energy_kcal);
    assert_eq!(carried_by_food(&p.carried).fish, 600);
}

#[test]
fn a_big_catch_is_worth_building_a_spit_for() {
    let s = cook_at_home(6_000, 20);
    let end = step_valley(&s, Minute(NOON + 180));
    let built = end
        .last_interval
        .iter()
        .any(|e| matches!(e, ValleyEvent::Built(b) if b.what == Structure::Spit));
    assert!(built, "they put up a spit");
    assert_eq!(end.foragers[0].spits, 1);
    assert_eq!(carried_by_food(&end.foragers[0].carried).fish, 0);
    books_balance(&end);
}

#[test]
fn the_fire_goes_out_by_day_once_nobody_cooks() {
    let s = cook_at_home(600, 10);
    let lit = step_valley(&s, Minute(NOON + 10));
    assert!(lit.foragers[0].warm);
    let later = step_valley(&s, Minute(NOON + 180));
    assert!(!later.foragers[0].warm);
    assert!(
        later.foragers[0]
            .task
            .as_ref()
            .is_none_or(|t| t.kind != TaskKind::Cook)
    );
}
