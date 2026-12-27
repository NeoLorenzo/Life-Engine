//! Rain in the evening: who goes in, where to, and what becomes of what lies about.

use crate::common::{HOUR, books_balance, forget, give_shelter, one_hearth, people, run, spring};
use valley_core::calendar::{dusk_minute, minute_of_day};
use valley_core::config::ValleyConfig;
use valley_core::engine::ValleyState;
use valley_core::lore::Skill;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::ties::{NO_TIE, Tie};
use valley_core::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};
use valley_core::weather::weather_of_hour;

/// The first day from spring on with at least `least` and at most `most` thousandths of a mm of rain in
/// each of the hours from dusk to midnight.
fn evening_with(least: i32, most: i32) -> i64 {
    let config = ValleyConfig::flat_land().skilled();
    (spring()..spring() + 200)
        .find(|day| {
            (20..24).all(|hour| {
                let minute = Minute(day * MINUTES_PER_DAY + hour * HOUR);
                let now = weather_of_hour(&config, config.seed, minute);
                (least..=most).contains(&now.rain(now.air))
            })
        })
        .expect("such an evening")
}

/// `count` people of one hearth, all fond of each other, a little before dusk of `day`, under a real sky.
fn camp(count: i32, day: i64) -> ValleyState {
    let mut s = people(count, day, count > 1);
    s.config.weather = true;
    let all: Vec<usize> = (0..count as usize).collect();
    one_hearth(&mut s, &all);
    for a in 0..count as usize {
        for b in 0..count as usize {
            if a != b {
                fond(&mut s, a, b);
            }
        }
    }
    s
}

fn fond(s: &mut ValleyState, a: usize, b: usize) {
    let tie = Tie {
        familiarity: 150_000,
        ..NO_TIE
    };
    s.foragers[a].ties.insert(b, tie);
}

fn until_dusk(s: &mut ValleyState) {
    let dusk = dusk_minute(&s.config, s.minute);
    run(s, dusk - 10 - minute_of_day(s.minute));
}

/// Minutes that each of them sat outside and out of the rain up to midnight.
fn evening(s: &mut ValleyState) -> Vec<(i64, i64)> {
    until_dusk(s);
    let mut spent = vec![(0, 0); s.foragers.len()];
    while minute_of_day(s.minute) >= 12 * HOUR {
        run(s, 10);
        books_balance(s);
        for (p, spent) in s.foragers.iter().zip(&mut spent) {
            match p.task.as_ref().map(|t| (t.kind, t.reason)) {
                Some((TaskKind::Rest, ActionReason::ByTheFire)) => spent.0 += 10,
                Some((TaskKind::Rest, ActionReason::OutOfTheRain)) => spent.1 += 10,
                _ => {}
            }
        }
    }
    spent
}

#[test]
fn people_sit_out_on_a_dry_evening_and_go_under_their_roof_on_a_wet_one() {
    let mut dry = camp(4, evening_with(0, 0));
    give_shelter(&mut dry, 0, 4);
    let spent = evening(&mut dry);
    assert!(spent.iter().any(|s| s.0 > 0), "{spent:?}");
    assert!(spent.iter().all(|s| s.1 == 0), "{spent:?}");

    let mut wet = camp(4, evening_with(900, 9_999));
    give_shelter(&mut wet, 0, 4);
    let spent = evening(&mut wet);
    assert!(spent.iter().any(|s| s.1 > 0), "{spent:?}");
    // Rain that sets in or gets worse is noticed on the hour.
    assert!(spent.iter().all(|s| s.0 <= 60), "{spent:?}");
}

#[test]
fn nobody_goes_out_of_the_rain_under_a_frame_without_leaves() {
    let mut s = camp(4, evening_with(900, 9_999));
    // No tree in leaf to sit under either.
    s.config.leaf_season.start_per_mille.0 = 0;
    s.config.leaf_season.end_per_mille.0 = 1;
    let hut = give_shelter(&mut s, 0, 4);
    // Nobody covers it during the day.
    for p in &mut s.foragers {
        forget(p, Skill::LeanTo);
    }
    until_dusk(&mut s);
    s.totals.rotted_leaves += i64::from(s.huts[hut].leaves.0);
    s.huts[hut].leaves.0 = 0;
    let mut dry = 0;
    for _ in 0..24 {
        run(&mut s, 10);
        books_balance(&s);
        dry += (s.foragers.iter().filter_map(|p| p.task.as_ref()))
            .filter(|t| t.reason == ActionReason::OutOfTheRain)
            .count();
    }
    assert_eq!((s.huts[hut].leaves.0, dry), (0, 0));
}

#[test]
fn whoever_has_no_roof_is_let_in_by_a_friend_and_not_by_one_who_bears_a_grudge() {
    let day = evening_with(900, 9_999);
    let went_in = |friends: bool| {
        let mut s = camp(2, day);
        let hut = give_shelter(&mut s, 0, 1);
        assert_eq!(
            (s.foragers[0].hut_id, s.foragers[1].hut_id),
            (Some(hut), None)
        );
        // Nobody builds more of it during the day.
        for p in &mut s.foragers {
            forget(p, Skill::LeanTo);
        }
        if !friends {
            s.foragers[0].ties.get_mut(&1).unwrap().grievance = 300_000;
        }
        until_dusk(&mut s);
        assert_eq!(s.foragers[1].hut_id, None);
        let mut in_there = false;
        for _ in 0..24 {
            run(&mut s, 10);
            books_balance(&s);
            in_there |= s.foragers[1].under == Some(hut);
        }
        in_there
    };
    assert!(went_in(true));
    assert!(!went_in(false));
}

/// Two who live some way apart, one with a shelter, on a wet evening: for each ten minutes, whether the
/// other is under that roof, and whether they are on their way.
fn neighbours(at_dusk: impl Fn(&mut ValleyState), looks: i32) -> (i32, i32) {
    let mut s = people(2, evening_with(900, 9_999), false);
    s.config.weather = true;
    let home = s.foragers[0].hearth;
    let near = PointCm::new(home.x + Cm(1_500), home.y);
    let p = &mut s.foragers[1];
    (p.hearth, p.store_at, p.position, p.bed.at) = (near, near, near, near);
    fond(&mut s, 0, 1);
    fond(&mut s, 1, 0);
    let hut = give_shelter(&mut s, 0, 1);
    for p in &mut s.foragers {
        forget(p, Skill::LeanTo);
    }
    until_dusk(&mut s);
    at_dusk(&mut s);
    let (mut under, mut walks) = (0, 0);
    for _ in 0..looks {
        run(&mut s, 10);
        let p = &s.foragers[1];
        under += i32::from(p.under == Some(hut));
        walks += i32::from(p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Walk));
    }
    (under, walks)
}

#[test]
fn a_neighbour_who_goes_in_stays_there_and_does_not_walk_to_and_fro_in_the_rain() {
    let (under, walks) = neighbours(|_| {}, 30);
    assert!(
        under >= 15 && walks <= 3,
        "{under} under it, {walks} walking"
    );
}

/// A roof keeps the rain off and does not warm anybody as their bed does.
#[test]
fn whoever_shivers_keeps_to_their_own_bed_rather_than_the_roof_of_a_neighbour() {
    let under = |shivers: i64| {
        let at_dusk = |s: &mut ValleyState| {
            s.foragers[1].bed.leaves = s.config.bed_leaves;
            s.foragers[1].heat.owed = shivers;
        };
        neighbours(at_dusk, 3).0
    };
    assert!(under(0) > 0);
    assert_eq!(under(5_000), 0);
}

#[test]
fn a_wet_night_without_a_roof_leaves_people_less_comfortable_than_one_under_it() {
    let day = evening_with(900, 9_999);
    let slept = |roof: bool| {
        let mut s = camp(1, day);
        if roof {
            give_shelter(&mut s, 0, 1);
        }
        run(&mut s, MINUTES_PER_DAY + 3 * HOUR);
        books_balance(&s);
        s.foragers[0].comfort.expect("slept")
    };
    let (dry, wet) = (slept(true), slept(false));
    assert!(wet < dry, "{wet} {dry}");
}
