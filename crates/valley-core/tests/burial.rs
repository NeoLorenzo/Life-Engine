//! The dead lie where they died until someone who cares, or lives beside them, buries them.

use crate::common::{HOUR, books_balance, days, one_hearth, people, run, spring};
use valley_core::burial::{Dead, Offering, Way, mourns};
use valley_core::engine::{ValleyEvent, ValleyState};
use valley_core::geometry::distance;
use valley_core::ties::{NO_TIE, Tie};
use valley_core::units::{Cm, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};

/// Makes `id` die of thirst where they are.
fn dies(s: &mut ValleyState, id: usize) -> Vec<ValleyEvent> {
    let p = &mut s.foragers[id];
    p.water_lost_ml += 20_000;
    p.water_deficit_ml.0 += 20_000;
    // What they are doing counts on from what they had when they began.
    if let Some(task) = &mut p.task {
        task.start_water_ml.0 += 20_000;
    }
    let mut events = Vec::new();
    for _ in 0..12 {
        events.extend(run(s, HOUR));
        if !s.foragers[id].alive {
            return events;
        }
    }
    panic!("they live");
}

fn friends(s: &mut ValleyState, a: usize, b: usize, minutes: i64) {
    let tie = Tie {
        familiarity: minutes,
        ..NO_TIE
    };
    s.foragers[a].ties.insert(b, tie);
    s.foragers[b].ties.insert(a, tie);
}

fn buried(events: &[ValleyEvent]) -> usize {
    let is = |e: &&ValleyEvent| matches!(e, ValleyEvent::Buried(_));
    events.iter().filter(is).count()
}

/// Two at one hearth who know each other so long.
fn two(familiarity: i64) -> ValleyState {
    let mut s = people(2, spring(), true);
    one_hearth(&mut s, &[0, 1]);
    friends(&mut s, 0, 1, familiarity);
    s
}

/// Someone who died far from every hearth, and is known to `knows`.
fn lying_afar(s: &mut ValleyState, id: usize, knows: &[usize]) {
    let hearth = s.foragers[knows[0]].hearth;
    dies(s, id);
    let d: &mut Dead = s.dead.last_mut().expect("the dead");
    d.at = PointCm::new(Cm(hearth.x.0 + 12_000), hearth.y);
    d.known_to = knows.iter().map(|&k| (k, s.minute)).collect();
    s.foragers[id].position = d.at;
}

#[test]
fn a_friend_who_died_at_home_is_carried_off_and_buried() {
    let mut s = two(20_000);
    let mut events = dies(&mut s, 1);
    assert_eq!(s.dead.len(), 1);
    events.extend(days(&mut s, 3));
    assert_eq!(buried(&events), 1);
    let d = &s.dead[0];
    assert!(d.buried.is_some());
    assert_eq!(d.hands.len(), 1);
    assert_eq!(d.hands[0].0, 0);
    let away = distance(d.at, s.foragers[0].hearth).0;
    assert!(away >= s.config.grave_away_cm.0 * 9 / 10, "{away}");
    assert!(d.stood.contains(&0), "they stand there a while");
    books_balance(&s);
}

#[test]
fn digging_takes_hours_and_an_antler_halves_them() {
    let work = |antlers: i32| {
        let mut s = two(20_000);
        s.config.grave_cover_wood = Kg(200);
        s.foragers[0].hunting.kept.antlers = antlers;
        s.carcasses.had[1] += i64::from(antlers);
        s.carcasses.taken[1] += i64::from(antlers);
        s.foragers[1].nature.weight_kg = Kg(60);
        dies(&mut s, 1);
        days(&mut s, 4);
        assert_eq!(s.dead[0].way, Some(Way::Pit));
        books_balance(&s);
        s.dead[0].hands[0].1
    };
    let (bare, antler) = (work(0), work(1));
    assert!((470..=520).contains(&bare), "{bare}");
    assert!((235..=270).contains(&antler), "{antler}");
}

#[test]
fn whoever_has_the_wood_for_it_heaps_branches_over_them() {
    let mut s = two(20_000);
    s.foragers[0].wood.0 += 100;
    s.totals.initial_wood += 100;
    dies(&mut s, 1);
    days(&mut s, 3);
    assert_eq!(s.dead[0].way, Some(Way::Cover));
    assert_eq!(s.dead[0].wood, s.config.grave_cover_wood);
    assert!(s.dead[0].buried.is_some());
    books_balance(&s);
}

#[test]
fn a_stranger_far_off_is_left_and_a_friend_is_not() {
    for (familiarity, cared) in [(0, false), (20_000, true)] {
        let mut s = people(2, spring(), true);
        friends(&mut s, 0, 1, familiarity);
        lying_afar(&mut s, 1, &[0]);
        days(&mut s, 4);
        assert_eq!(s.dead[0].buried.is_some(), cared, "{familiarity}");
        books_balance(&s);
    }
}

#[test]
fn nobody_buries_whom_nobody_found() {
    let mut s = people(2, spring(), true);
    friends(&mut s, 0, 1, 20_000);
    lying_afar(&mut s, 1, &[0]);
    s.dead[0].known_to.clear();
    s.dead[0].at.x.0 += 100_000;
    days(&mut s, 3);
    assert!(s.dead[0].buried.is_none());
    assert!(!mourns(&s, 0, s.minute), "they do not know");
}

#[test]
fn a_body_by_their_own_hearth_moves_even_a_stranger() {
    let mut s = two(0);
    dies(&mut s, 1);
    days(&mut s, 3);
    assert!(s.dead[0].buried.is_some());
    s = two(0);
    s.config.body_minutes_per_day = 0;
    dies(&mut s, 1);
    days(&mut s, 3);
    assert!(s.dead[0].buried.is_none(), "it does not bother them");
}

#[test]
fn several_who_cared_dig_together() {
    let mut s = people(4, spring(), true);
    one_hearth(&mut s, &[0, 1, 2, 3]);
    for id in 0..3 {
        friends(&mut s, id, 3, 20_000);
    }
    dies(&mut s, 3);
    let started = s.minute;
    days(&mut s, 3);
    let d = &s.dead[0];
    assert!(d.hands.len() > 1, "{:?}", d.hands);
    assert!(d.buried.expect("a grave").0 - started.0 < 2 * MINUTES_PER_DAY);
    books_balance(&s);
}

#[test]
fn the_next_grave_is_dug_beside_the_first() {
    let mut s = people(3, spring(), true);
    one_hearth(&mut s, &[0, 1, 2]);
    friends(&mut s, 0, 1, 20_000);
    friends(&mut s, 0, 2, 20_000);
    dies(&mut s, 1);
    days(&mut s, 3);
    dies(&mut s, 2);
    days(&mut s, 3);
    assert!(s.dead.iter().all(|d| d.buried.is_some()));
    let apart = distance(s.dead[0].at, s.dead[1].at).0;
    assert!((150..=400).contains(&apart), "{apart}");
    books_balance(&s);
}

#[test]
fn someone_who_would_have_given_it_lays_something_in_the_grave() {
    let gifts = |familiarity: i64| {
        let mut s = two(familiarity);
        s.foragers[0].nature.give_goodwill_per_mille = PerMille(1_000);
        s.foragers[0].hunting.kept.antlers = 2;
        s.carcasses.had[1] += 2;
        s.carcasses.taken[1] += 2;
        dies(&mut s, 1);
        days(&mut s, 3);
        assert!(s.dead[0].buried.is_some());
        books_balance(&s);
        (s.dead[0].gifts.clone(), s.foragers[0].hunting.kept.antlers)
    };
    assert_eq!(gifts(30_000), (vec![(0, Offering::Antler)], 1));
    assert_eq!(gifts(0), (vec![], 2));
}

#[test]
fn whoever_lost_someone_close_keeps_to_themselves_for_some_days() {
    let mut s = two(20_000);
    dies(&mut s, 1);
    assert!(mourns(&s, 0, s.minute));
    let days_on = i64::from(s.config.mourning_days) * MINUTES_PER_DAY;
    assert!(!mourns(&s, 0, Minute(s.minute.0 + days_on)));
    let mut s = two(0);
    dies(&mut s, 1);
    assert!(!mourns(&s, 0, s.minute), "they hardly knew them");
}
