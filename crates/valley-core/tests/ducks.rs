//! Ducks live on the shores of the valley, fly from people, nest in spring, leave for the winter,
//! and can run out.

use crate::shared_land::create_valley;
use valley_core::config::ValleyConfig;
use valley_core::ducks::{Doing, pass_by};
use valley_core::engine::{ValleyState, step_valley};
use valley_core::geometry::distance;
use valley_core::invariants::check_valley_invariants;
use valley_core::mesh::{GROUND_AREA, on_walkable_ground, triangle_at};
use valley_core::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};

/// The whole valley with nobody in it, so that years go by quickly.
fn empty_valley() -> ValleyState {
    let mut s = create_valley(ValleyConfig::default().skilled()).expect("create valley");
    for p in &mut s.foragers {
        p.alive = false;
    }
    s.record_events = false;
    s
}

fn broken(s: &ValleyState) -> Vec<String> {
    check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .map(|v| format!("{v:?}"))
        .collect()
}

/// The first minute after `from` on which it is noon of day `day` of the year.
fn noon_of(s: &ValleyState, from: Minute, day: i64) -> Minute {
    let c = &s.config;
    (from.day() + 1..)
        .map(|d| Minute(d * MINUTES_PER_DAY + 720))
        .find(|&m| valley_core::calendar::day_of_year(c, m) == day)
        .expect("a year has that day")
}

#[test]
fn every_stretch_of_shore_has_one_pair() {
    let s = empty_valley();
    let land = &s.ducks.land;
    assert!(land.stretches.len() > 20, "{}", land.stretches.len());
    assert_eq!(s.ducks.list.len(), 2 * land.stretches.len());
    for (i, a) in land.stretches.iter().enumerate() {
        assert!(on_walkable_ground(&s.nav.mesh, a.bank));
        for b in &land.stretches[i + 1..] {
            assert!(distance(a.bank, b.bank).0 >= s.config.ducks.pair_apart.0);
        }
    }
}

#[test]
fn ducks_keep_to_the_water_and_never_jump() {
    let s = empty_valley();
    let from = noon_of(&s, s.minute, 40).0 * 60;
    for duck in s.ducks.list.iter().step_by(7) {
        let mut last = s.ducks.pose(&s.config, duck, from).expect("here in summer");
        for second in from + 1..from + 7_200 {
            let now = s.ducks.pose(&s.config, duck, second).expect("still here");
            let step = distance(last.point, now.point).0;
            assert!(step <= 1_700, "duck {} jumped {step} cm", duck.id);
            if matches!(now.doing, Doing::Feeding | Doing::Resting | Doing::Swimming)
                && second % 20 == 0
            {
                let t = triangle_at(&s.nav.mesh, now.point.x.0, now.point.y.0);
                assert!(
                    t.is_some_and(|t| s.nav.mesh.area[t] != GROUND_AREA),
                    "{now:?} is on land"
                );
            }
            last = now;
        }
    }
}

#[test]
fn a_duck_flies_off_from_people_and_comes_back() {
    let mut s = empty_valley();
    let noon = noon_of(&s, s.minute, 40);
    let duck = s.ducks.list[0].clone();
    let at = |s: &ValleyState, second: i64| {
        let duck = s.ducks.get(duck.id).expect("alive");
        s.ducks.pose(&s.config, duck, noon.0 * 60 + second).expect("here")
    };
    let there = at(&s, 0).point;
    let off = |m: i32| PointCm::new(Cm(there.x.0 + m), there.y);
    pass_by(&mut s, None, noon, &[(off(40_000), 0), (off(40_100), 60_000)]);
    assert_ne!(at(&s, 90).doing, Doing::Flying);
    pass_by(&mut s, None, noon, &[(off(4_000), 0), (off(500), 60_000)]);
    assert!((0..90).any(|t| at(&s, t).doing == Doing::Flying));
    assert!(distance(at(&s, 300).point, there).0 > 10_000);
    // Within the hour it is back on its own stretch.
    let own = s.ducks.land.stretches[usize::from(duck.stretch)].bank;
    assert!(distance(at(&s, 3_600).point, own).0 < 40_000);
}

#[test]
fn ducks_are_away_in_winter_and_nest_in_spring() {
    let s = empty_valley();
    let mut most = 0;
    let mut young = 0;
    let mut now = s;
    for _ in 0..now.config.days_per_year {
        now = step_valley(&now, Minute(now.minute.0 + MINUTES_PER_DAY));
        most = most.max(now.ducks.nests.len());
        let c = &now.config;
        young = young.max(now.ducks.list.iter().filter(|d| !d.can_fly(c, now.minute)).count());
        let here = now.ducks.list.iter().filter(|d| now.ducks.pose(c, d, now.minute.0 * 60).is_some());
        if valley_core::calendar::season_of(c, now.minute) == 3 && now.minute.day() % 90 > 75 {
            assert!(here.count() == 0 || valley_core::calendar::day_of_year(c, now.minute) >= 88);
        }
    }
    let pairs = now.ducks.land.stretches.len();
    assert!(most * 2 > pairs, "{most} nests for {pairs} pairs");
    assert!(young > pairs, "{young} young of {pairs} pairs");
    assert_eq!(broken(&now), Vec::<String>::new());
}

#[test]
fn ducks_hold_their_number_without_people_and_grow_back_after_a_loss() {
    let s = empty_valley();
    let year = i64::from(s.config.days_per_year) * MINUTES_PER_DAY;
    let spring = |s: &ValleyState, years: i64| {
        let day = noon_of(s, Minute(s.minute.0 + (years - 1) * year), 3);
        step_valley(s, day)
    };
    let full = s.ducks.list.len();
    let later = spring(&s, 5);
    let n = later.ducks.list.len();
    assert!(n * 10 > full * 8 && n <= full, "{n} of {full} after five years");
    assert_eq!(broken(&later), Vec::<String>::new());

    let mut few = s.clone();
    let lost = few.ducks.list.split_off(full / 4).len() as i64;
    few.ducks.died += lost;
    let n = spring(&few, 2).ducks.list.len();
    assert!(n > full / 4 && n < full, "{n} two years after a quarter was left");

    let mut none = s;
    none.ducks.died += none.ducks.list.len() as i64;
    none.ducks.list.clear();
    assert_eq!(spring(&none, 2).ducks.list.len(), 0);
}

#[test]
fn taking_the_eggs_means_fewer_young() {
    let s = empty_valley();
    let run = |takes: bool| {
        let mut now = s.clone();
        for _ in 0..40 {
            now = step_valley(&now, Minute(now.minute.0 + MINUTES_PER_DAY));
            if takes {
                let nests: Vec<u32> = now.ducks.nests.iter().map(|n| n.id).collect();
                for id in nests {
                    let minute = now.minute;
                    now.ducks.take_eggs(&now.config, id, minute);
                }
            }
        }
        now.ducks.born
    };
    let (left, taken) = (run(false), run(true));
    assert!(taken * 3 < left, "{taken} hatched against {left}");
}
