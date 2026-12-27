//! People pick leaves for the beds and shelters that keep them warm at night.

use crate::common::give_shelter;
use crate::shared_land::create_valley;
use valley_core::calendar::{dusk_minute, run_day_of};
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, step_valley};
use valley_core::fire::night_hours_left;
use valley_core::forager::decide_task;
use valley_core::heat::Nights;
use valley_core::invariants::check_valley_invariants;
use valley_core::leaves::Bed;
use valley_core::tasks::ActionReason;
use valley_core::units::{Kcal, Kg, MINUTES_PER_DAY, Minute};
use valley_core::view::PlaceKind;
use valley_core::warming::feel_of;

/// Founders with full stomachs at their hearths on `day`, with plenty of wood.
fn camp(founders: i32, day: i64, hour: i64) -> ValleyState {
    let start = Minute(day * MINUTES_PER_DAY + hour * 60);
    let mut cfg = ValleyConfig::flat_land().skilled();
    cfg.founders = founders;
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = start;
    s.queue = WakeQueue::new();
    let mut fed = 0;
    let places = &s.layout.places;
    for p in &mut s.foragers {
        p.memory.own_knowledge().fill_all();
        for patch in 0..places.patches.pow(2) {
            p.memory.learn_patch(places, patch);
        }
        p.last_wake_minute = start;
        p.position = p.hearth;
        fed += i64::from(p.nature.reserve_max_kcal.0 - p.energy_kcal.0);
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.wood = Kg(40);
        s.queue.schedule(WakeEntry::new(
            start,
            WakePhase::Person,
            p.id as u32,
            WakeKind::End,
        ));
    }
    // Each hourly wake-up schedules the next one.
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.totals.initial_kcal += fed;
    s.totals.initial_wood += 40 * i64::from(founders);
    s
}

/// A day before the trees come into leaf, when nobody can mend a bed.
fn early_spring() -> i64 {
    run_day_of(&ValleyConfig::flat_land().skilled(), 1, 2)
}

fn give_bed(s: &mut ValleyState, id: usize) {
    let leaves = s.config.bed_leaves;
    s.foragers[id].bed = Bed {
        at: s.foragers[id].hearth,
        leaves,
        bracken: Kg(0),
    };
}

fn broken(s: &ValleyState) -> Vec<String> {
    check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .map(|v| format!("{v:?}"))
        .collect()
}

#[test]
fn people_make_beds_once_the_trees_are_in_leaf() {
    let end = step_valley(&camp(2, 30, 6), Minute(33 * MINUTES_PER_DAY));
    let beds: Vec<_> = end.foragers.iter().map(|p| p.bed.leaves.0).collect();
    assert!(beds.iter().all(|&kg| kg > 0), "{beds:?}");
    assert!(end.stocks.trees.values().any(|t| t.leaves_taken > 0));
    assert_eq!(broken(&end), Vec::<String>::new());
}

#[test]
fn the_hungry_see_to_their_bed_first_only_when_they_would_freeze_without_one() {
    let leaves_in_an_hour = |air| {
        let mut s = camp(1, 30, 10);
        s.config.weather = true;
        s.nights = Nights { air, wind: 500 };
        let p = &mut s.foragers[0];
        let hungry = Kcal(p.nature.hungry_below_kcal.0 - 1);
        s.totals.initial_kcal -= i64::from(p.energy_kcal.0 - hungry.0);
        (p.energy_kcal, p.hungry) = (hungry, true);
        let end = step_valley(&s, Minute(s.minute.0 + 60));
        end.totals.gathered_leaves
    };
    assert!(leaves_in_an_hour(0) > 0, "frost");
    assert_eq!(leaves_in_an_hour(2_000), 0, "mild");
}

/// Wood fetched in an hour by the first of so many hungry people, on a morning after such nights. There
/// are no roots to be had: the hungry fetch wood to roast those, whatever the night is like.
fn wood_in_an_hour(founders: i32, mut change: impl FnMut(&mut ValleyState)) -> i64 {
    let mut s = camp(founders, 30, 10);
    s.config.weather = true;
    s.nights = Nights { air: 0, wind: 500 };
    for p in &mut s.foragers {
        let hungry = Kcal(p.nature.hungry_below_kcal.0 - 1);
        s.totals.initial_kcal -= i64::from(p.energy_kcal.0 - hungry.0);
        (p.energy_kcal, p.hungry) = (hungry, true);
        s.totals.initial_wood -= i64::from(p.wood.0);
        p.wood = Kg(0);
    }
    let places = std::sync::Arc::clone(&s.layout.places);
    for id in 0..places.count {
        if matches!(places.kind[id], PlaceKind::Burdock | PlaceKind::Reedmace) {
            s.totals.initial_kcal -= i64::from(s.stocks.food_stock[id]);
            s.stocks.set_food(&places, id, 0);
        }
    }
    change(&mut s);
    let end = step_valley(&s, Minute(s.minute.0 + 60));
    end.totals.gathered_wood
}

#[test]
fn the_hungry_fetch_a_nights_wood_before_food_unless_they_have_enough() {
    let stocked = |kg| wood_in_an_hour(1, move |s| s.foragers[0].wood = Kg(kg));
    assert!(stocked(0) > 0, "frost and no wood");
    assert!(stocked(4) > 0, "the fire would go out before dawn");
    assert_eq!(stocked(40), 0, "enough till morning");
    // A night of shivering would take more of what they have left than they could find meanwhile.
    let thin = wood_in_an_hour(1, |s| {
        let p = &mut s.foragers[0];
        p.energy_kcal = Kcal(p.nature.reserve_max_kcal.0 / 5);
    });
    assert!(thin > 0, "thin, and frost");
}

#[test]
fn the_hungry_fetch_a_nights_wood_first_when_shivering_would_cost_them_more_than_they_could_find() {
    // What they set out for from their bed, hungry and with nothing to burn.
    let sets_out = |air| {
        let mut first = None;
        wood_in_an_hour(1, |s| {
            give_bed(s, 0);
            s.nights = Nights { air, wind: 200 };
            (s.sky.now.air, s.sky.now.wind) = (air, 200);
            assert!(!feel_of(s, 0, s.minute).freezing_nights, "they would live");
            first.replace(decide_task(&s.local_view_of(0, s.minute)).reason);
        });
        first
    };
    assert_eq!(sets_out(300), Some(ActionReason::Gathering), "a cold night");
    assert_ne!(sets_out(2_600), Some(ActionReason::Gathering), "a warm one");
}

#[test]
fn the_hungry_take_the_nights_wood_home_before_they_look_for_food() {
    let next = |at_home: i32| {
        let mut first = None;
        wood_in_an_hour(1, |s| {
            let p = &mut s.foragers[0];
            p.position.x.0 += 3_000;
            p.trip_wood = Kg(14);
            p.wood = Kg(at_home + 14);
            first.replace(decide_task(&s.local_view_of(0, s.minute)).reason);
        });
        first
    };
    assert_eq!(next(14), Some(ActionReason::TakingALoadHome));
    assert_ne!(
        next(40),
        Some(ActionReason::TakingALoadHome),
        "enough there"
    );
}

#[test]
fn wood_that_covers_the_night_only_if_the_fire_burns_none_before_dark_is_not_enough() {
    let gathered = |hours: fn(&ValleyConfig, Minute) -> i64| {
        wood_in_an_hour(1, |s| {
            s.foragers[0].nature.traits = Default::default();
            let kg = hours(&s.config, s.minute) * i64::from(s.config.fire_wood_per_hour.0);
            s.foragers[0].wood = Kg(kg as i32);
        })
    };
    assert!(gathered(night_hours_left) > 0, "the night alone");
    let both = |config: &ValleyConfig, now: Minute| {
        night_hours_left(config, now) + dusk_minute(config, now) / 60 - now.0 / 60 % 24
    };
    assert_eq!(gathered(both), 0, "the rest of the day and the night");
}

#[test]
fn the_chilled_with_nothing_to_burn_fetch_wood_instead_of_lying_down_whether_they_have_a_bed_or_not()
 {
    let chilled = |bed: bool, change: fn(&mut ValleyState)| {
        wood_in_an_hour(1, |s| {
            // The last nights did not make them afraid of the next one.
            s.nights.air = 2_000;
            if bed {
                give_bed(s, 0);
            }
            s.foragers[0].heat.owed = 9_000;
            assert!(s.foragers[0].chilled(&s.config));
            change(s);
        })
    };
    assert!(chilled(true, |_| ()) > 0, "a bed and no wood");
    assert!(chilled(false, |_| ()) > 0, "no bed and no wood");
    let stocked = chilled(true, |s| s.foragers[0].wood = Kg(40));
    assert_eq!(stocked, 0, "a fire to sit by");
    let starving = chilled(true, |s| {
        let p = &mut s.foragers[0];
        p.energy_kcal = Kcal(p.nature.reserve_max_kcal.0 / 5);
    });
    assert_eq!(starving, 0, "no strength for it");
}

#[test]
fn nobody_goes_for_leaves_before_there_are_any() {
    let day = early_spring();
    let end = step_valley(&camp(2, day, 6), Minute((day + 2) * MINUTES_PER_DAY));
    // Last year's bracken is all there is to lie on.
    assert_eq!(end.totals.gathered_leaves, end.totals.gathered_bracken);
}

/// Food one person has left the morning after a night in early spring, with nothing to mend a bed.
fn left_in_the_morning(change: impl Fn(&mut ValleyState)) -> i32 {
    let day = early_spring();
    let mut s = camp(1, day, 6);
    s.config.bracken.clump_kg = Kg(0);
    // They have what an axe is bound with: there is no water here, and a morning out for nettles
    // would leave them thirsty enough to wake in the night.
    s.foragers[0].gear.flakes = 1;
    s.foragers[0].gear.cord = s.config.axe_cord_cm;
    change(&mut s);
    let end = step_valley(&s, Minute((day + 1) * MINUTES_PER_DAY + 6 * 60));
    end.foragers[0].energy_kcal.0
}

#[test]
fn a_bed_saves_food_at_night() {
    let saved = left_in_the_morning(|s| give_bed(s, 0)) - left_in_the_morning(|_| ());
    // Seven to nine hours of about 10 kcal.
    assert!((65..=95).contains(&saved), "{saved}");
}

#[test]
fn a_shelter_keeps_nobody_warm_until_it_is_covered() {
    let hut = |leaves: i32| {
        left_in_the_morning(|s| {
            give_bed(s, 0);
            let hut = give_shelter(s, 0, 1);
            s.huts[hut].leaves = Kg(leaves);
            // No fire, so that all the warmth is the shelter's.
            s.foragers[0].wood = Kg(0);
        })
    };
    let (bare, half, whole) = (hut(0), hut(12), hut(24));
    assert!(bare < half && half < whole, "{bare} {half} {whole}");
    assert_eq!(
        bare,
        left_in_the_morning(|s| {
            give_bed(s, 0);
            s.foragers[0].wood = Kg(0);
        })
    );
}
