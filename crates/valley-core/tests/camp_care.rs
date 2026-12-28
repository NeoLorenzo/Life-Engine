//! People sit round a fire that burns, and look after the ground around it.

use crate::common::{
    books_balance, days, give_shelter, one_hearth, people, rebalance, run, spring,
};
use valley_core::calendar::{dusk_minute, minute_of_day};
use valley_core::camp_care::{CareEvent, GROUND_DM2, LOG_KG, Log, ground_at};
use valley_core::engine::{ValleyEvent, ValleyState};
use valley_core::nature::derive_nature;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::ties::{NO_TIE, Tie};
use valley_core::units::{Cm, Kg, PointCm};

/// `count` friends of one camp with a stocked fire.
fn camp(count: i32) -> ValleyState {
    let mut s = people(count, spring(), true);
    s.groups[0].fire_wood = Kg(200);
    s.totals.initial_wood += 200;
    let count = count as usize;
    for (a, b) in (0..count).flat_map(|a| (0..count).map(move |b| (a, b))) {
        if a != b {
            let tie = Tie {
                familiarity: 150_000,
                ..NO_TIE
            };
            s.foragers[a].ties.insert(b, tie);
        }
    }
    s
}

fn with_character(s: &mut ValleyState, id: usize, conscientious: i32, agreeable: i32) {
    let p = &mut s.foragers[id];
    let mut body = p.nature.body_draw();
    body.traits.conscientiousness = conscientious;
    body.traits.agreeableness = agreeable;
    p.nature = derive_nature(&s.config, &body);
    p.energy_kcal = p.energy_kcal.min(p.nature.reserve_max_kcal);
}

fn until_dusk(s: &mut ValleyState) {
    let dusk = dusk_minute(&s.config, s.minute);
    run(s, dusk - 10 - minute_of_day(s.minute));
}

fn care_of(events: &[ValleyEvent]) -> Vec<CareEvent> {
    let care = |e: &ValleyEvent| match e {
        ValleyEvent::Care(care) => Some(*care),
        _ => None,
    };
    events.iter().filter_map(care).collect()
}

fn reason(s: &ValleyState, id: usize) -> Option<ActionReason> {
    s.foragers[id].task.as_ref().map(|t| t.reason)
}

#[test]
fn whoever_sits_by_the_fire_is_at_a_fire_and_whoever_stays_by_their_bed_rests_at_home() {
    let mut s = camp(6);
    until_dusk(&mut s);
    let fire = s.groups[0].flag;
    let (mut by_fire, mut at_home) = (0, 0);
    for _ in 0..30 {
        run(&mut s, 10);
        for p in &s.foragers {
            match reason(&s, p.id) {
                Some(ActionReason::ByTheFire) => {
                    assert_eq!(p.position, fire);
                    by_fire += 1;
                }
                Some(ActionReason::RestingAtHome) => {
                    assert_eq!(p.position, p.hearth);
                    at_home += 1;
                }
                _ => {}
            }
        }
    }
    assert!(by_fire > 0 && at_home > 0, "{by_fire} {at_home}");
}

#[test]
fn everyone_at_a_fire_has_a_place_of_their_own() {
    let mut s = camp(8);
    until_dusk(&mut s);
    let fire = s.groups[0].flag;
    let mut most = 0;
    for _ in 0..30 {
        run(&mut s, 10);
        books_balance(&s);
        let sitting = valley_core::evenings::sitting_at(&s, fire);
        let places: std::collections::BTreeSet<_> = sitting
            .iter()
            .map(|&id| s.foragers[id].evening.place.expect("a place"))
            .collect();
        assert_eq!(places.len(), sitting.len());
        most = most.max(sitting.len());
    }
    assert!(most >= 3, "{most}");
}

/// The ground of a camp of `count` after `for_days`, and what was done for it.
fn lived_in(conscientious: i32, for_days: i64) -> (ValleyState, Vec<CareEvent>) {
    let mut s = camp(4);
    for id in 0..4 {
        with_character(&mut s, id, conscientious, 0);
        give_shelter(&mut s, id, 1);
    }
    let events = days(&mut s, for_days);
    books_balance(&s);
    (s, care_of(&events))
}

#[test]
fn the_conscientious_clear_their_camp_and_the_careless_leave_it() {
    let cleared = |z| -> i64 {
        let (_, care) = lived_in(z, 6);
        care.iter().map(|c| i64::from(c.cleared_dm2)).sum()
    };
    let (tidy, careless) = (cleared(1_500), cleared(-1_500));
    assert!(tidy > i64::from(GROUND_DM2) / 2, "{tidy}");
    assert!(tidy > careless, "{tidy} {careless}");
}

#[test]
fn shells_lie_about_where_people_ate_until_somebody_carries_them_aside() {
    let mut s = camp(3);
    for id in 0..3 {
        with_character(&mut s, id, -1_500, 0);
        s.foragers[id].energy_kcal.0 /= 2;
    }
    rebalance(&mut s);
    run(&mut s, 36 * 60);
    let at = s.groups[0].flag;
    let lying = ground_at(&s, at).expect("a ground").rubbish_g;
    assert!(lying > 0);
    for id in 0..3 {
        with_character(&mut s, id, 2_000, 0);
    }
    let care = care_of(&run(&mut s, 24 * 60));
    // A little of it rotted overnight.
    let carried: i32 = care.iter().map(|c| c.rubbish_g).sum();
    assert!(carried * 10 >= lying * 9, "{care:?} {lying}");
    books_balance(&s);
}

#[test]
fn people_who_keep_sitting_on_the_bare_ground_lay_a_log() {
    let mut s = camp(6);
    for id in 0..6 {
        with_character(&mut s, id, 1_000, 1_000);
    }
    let events = days(&mut s, 12);
    books_balance(&s);
    let logs = care_of(&events).iter().filter(|c| c.log).count();
    assert!(logs > 0);
    assert!(logs <= 5, "{logs}");
}

#[test]
fn nobody_alone_lays_more_logs_than_they_can_sit_on() {
    let mut s = people(1, spring(), false);
    with_character(&mut s, 0, 1_500, 0);
    let events = days(&mut s, 15);
    let logs = care_of(&events).iter().filter(|c| c.log).count();
    assert!(logs <= 1, "{logs}");
}

#[test]
fn a_camp_left_behind_grows_over_and_its_logs_stay() {
    let (mut s, _) = lived_in(1_500, 6);
    let at = s.groups[0].flag;
    let bare = ground_at(&s, at).expect("a ground").plants_dm2;
    let far = PointCm::new(Cm(at.x.0 + 90_000), at.y);
    let minute = s.minute;
    let k = s.grounds.iter().position(|g| g.at == at).unwrap();
    s.grounds[k].at = far;
    let had = s.grounds[k].logs.len() as i64;
    s.grounds[k].logs = vec![Log {
        side: 0,
        laid: minute,
        by: 0,
    }];
    s.totals.initial_wood += (1 - had) * i64::from(LOG_KG);
    days(&mut s, 10);
    let left = ground_at(&s, far).expect("it is still to be seen");
    assert!(left.plants_dm2 > bare, "{} {bare}", left.plants_dm2);
    assert_eq!(left.logs.len(), 1);
    books_balance(&s);
}

#[test]
fn those_of_the_camp_who_see_it_owe_the_one_who_did_it() {
    let mut s = camp(4);
    let events = {
        for id in 0..4 {
            with_character(&mut s, id, 1_500, 0);
        }
        days(&mut s, 6)
    };
    assert!(!care_of(&events).is_empty());
    let credit: i64 = s
        .foragers
        .iter()
        .flat_map(|p| p.ties.values())
        .map(|t| t.credit.abs())
        .sum();
    assert!(credit > 0);
}

#[test]
fn someone_alone_sits_at_their_own_fire() {
    let mut s = people(1, spring(), false);
    one_hearth(&mut s, &[0]);
    s.foragers[0].wood = Kg(60);
    rebalance(&mut s);
    until_dusk(&mut s);
    let mut sat = false;
    for _ in 0..24 {
        run(&mut s, 10);
        let p = &s.foragers[0];
        if p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Rest) {
            sat |= reason(&s, 0) == Some(ActionReason::ByTheFire) && p.position == p.hearth;
        }
    }
    assert!(sat);
}
