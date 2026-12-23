//! People cook their catch over a wood fire, and eat it raw where that costs a hungry person less.

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cooking::Structure;
use valley_core::engine::{ValleyEvent, ValleyState, step_valley};
use valley_core::food::{FoodKind, FoodLot, carried_by_food, carried_kcal};
use valley_core::invariants::check_valley_invariants;
use valley_core::tasks::TaskKind;
use valley_core::units::{Cm, Kcal, Kg, Minute, PointCm};

const NOON: i64 = 1_440 + 720;

/// One person at home at noon with `raw` kcal of fresh fish and `wood` kg of firewood, in a valley
/// with nothing else to eat.
fn cook_at_home(raw: i32, wood: i32) -> ValleyState {
    cook_in(ValleyConfig::flat_land(), raw, wood)
}

fn cook_in(land: ValleyConfig, raw: i32, wood: i32) -> ValleyState {
    let mut cfg = land.skilled();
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
    assert_eq!(end.totals.undigested_kcal, 0, "none of it raw");
    assert!(
        end.last_interval
            .iter()
            .any(|e| matches!(e, ValleyEvent::Cooked(_)))
    );
    books_balance(&end);
}

#[test]
fn the_hungry_eat_raw_fish_where_there_is_no_fire_and_get_less_from_it() {
    let s = cook_at_home(600, 0);
    let end = step_valley(&s, Minute(NOON + 1));
    let p = &end.foragers[0];
    assert_eq!(carried_by_food(&p.carried).fish, 0);
    let gained = p.energy_kcal.0 - s.foragers[0].energy_kcal.0;
    assert!((490..=510).contains(&gained), "{gained}");
    assert_eq!(end.totals.undigested_kcal, 90);
    books_balance(&end);
}

/// Whoever comes to the end of their strength eats what they have with them.
#[test]
fn nobody_starves_with_food_in_their_hands() {
    let alive_with = |raw: i32| {
        let mut s = cook_at_home(raw, 10);
        s.totals.initial_kcal -= i64::from(p_energy(&s));
        s.foragers[0].energy_kcal = Kcal(0);
        let end = step_valley(&s, Minute(NOON + 1));
        books_balance(&end);
        end.foragers[0].alive
    };
    assert!(!alive_with(0));
    assert!(alive_with(600));
}

#[test]
fn whoever_is_not_hungry_keeps_raw_fish_for_the_fire() {
    let mut s = cook_at_home(600, 0);
    let full = s.foragers[0].nature.satiation_kcal;
    s.totals.initial_kcal += i64::from(full.0 - s.foragers[0].energy_kcal.0);
    s.foragers[0].energy_kcal = full;
    let end = step_valley(&s, Minute(NOON + 1));
    assert_eq!(carried_by_food(&end.foragers[0].carried).fish, 600);
}

/// A small catch is not worth a long way home to the fire, and a large one is taken there.
#[test]
fn the_way_to_the_fire_decides_whether_a_catch_is_eaten_raw() {
    let raw_eaten = |raw: i32, away: i32| {
        let land = ValleyConfig::flat_land().sized(Cm(600_000));
        let mut s = cook_in(land, raw, 10);
        let p = &mut s.foragers[0];
        let to_middle = if p.hearth.x.0 > s.config.valley_size_cm.0 / 2 {
            -away
        } else {
            away
        };
        p.position = PointCm::new(Cm(p.hearth.x.0 + to_middle), p.hearth.y);
        p.fire_seen = Kg(10);
        let end = step_valley(&s, Minute(NOON + 1));
        books_balance(&end);
        end.totals.undigested_kcal > 0
    };
    assert!(raw_eaten(600, 250_000));
    assert!(!raw_eaten(600, 20_000));
    assert!(!raw_eaten(6_000, 250_000));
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
