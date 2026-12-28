//! Ducks live on the shores of the valley, fly from people, nest in spring, leave for the winter,
//! and can run out.

use std::collections::BTreeMap;

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::ducks::{Doing, Duck, Nest, pass_by};
use valley_core::engine::{ValleyEvent, ValleyState, advance_valley, step_valley};
use valley_core::geometry::{distance, distance_sq};
use valley_core::invariants::check_valley_invariants;
use valley_core::mesh::{GROUND_AREA, on_walkable_ground, triangle_at};
use valley_core::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};
use valley_core::view::PlaceKind;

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
        s.ducks
            .pose(&s.config, duck, noon.0 * 60 + second)
            .expect("here")
    };
    let there = at(&s, 0).point;
    let off = |m: i32| PointCm::new(Cm(there.x.0 + m), there.y);
    pass_by(
        &mut s,
        None,
        noon,
        &[(off(40_000), 0), (off(40_100), 60_000)],
    );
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
        young = young.max(
            now.ducks
                .list
                .iter()
                .filter(|d| !d.can_fly(c, now.minute))
                .count(),
        );
        let here = now
            .ducks
            .list
            .iter()
            .filter(|d| now.ducks.pose(c, d, now.minute.0 * 60).is_some());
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
fn no_nest_is_inside_a_tree() {
    let mut s = empty_valley();
    let layout = std::sync::Arc::clone(&s.layout);
    let places = &layout.places;
    let trees: Vec<PointCm> = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::WoodStand)
        .flat_map(|id| places.plants(id).map(|tree| places.plant_point(tree)))
        .collect();
    let clear = s.config.trunk_clearance_cm.0;
    let mut nests = BTreeMap::new();
    for _ in 0..s.config.days_per_year {
        s = step_valley(&s, Minute(s.minute.0 + MINUTES_PER_DAY));
        nests.extend(s.ducks.nests.iter().map(|n| (n.id, n.at)));
    }
    assert!(nests.len() > 100, "{} nests", nests.len());
    for (id, at) in nests {
        let near = |t: &&PointCm| (t.x.0 - at.x.0).abs() < clear && (t.y.0 - at.y.0).abs() < clear;
        let by = trees
            .iter()
            .filter(near)
            .find(|t| distance(**t, at).0 < clear);
        assert_eq!(by, None, "nest {id}");
    }
}

#[test]
fn ducks_hold_their_number_without_people_and_grow_back_after_a_loss() {
    let mut s = empty_valley();
    // By their own young: `outside.rs` has the tests of those that come from other valleys.
    s.config.outside.ducks = 0;
    let year = i64::from(s.config.days_per_year) * MINUTES_PER_DAY;
    let spring = |s: &ValleyState, years: i64| {
        let day = noon_of(s, Minute(s.minute.0 + (years - 1) * year), 3);
        step_valley(s, day)
    };
    let full = s.ducks.list.len();
    let later = spring(&s, 5);
    let n = later.ducks.list.len();
    assert!(
        n * 10 > full * 8 && n <= full,
        "{n} of {full} after five years"
    );
    assert_eq!(broken(&later), Vec::<String>::new());

    let mut few = s.clone();
    let lost = few.ducks.list.split_off(full / 4).len() as i64;
    few.ducks.died += lost;
    let n = spring(&few, 2).ducks.list.len();
    assert!(
        n > full / 4 && n < full,
        "{n} two years after a quarter was left"
    );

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
        now.ducks.hatched
    };
    let (left, taken) = (run(false), run(true));
    assert!(taken * 3 < left, "{taken} hatched against {left}");
}

/// Two founders by their hearth on a morning in spring, with food for weeks.
fn morning_camp() -> ValleyState {
    let start = Minute(9 * MINUTES_PER_DAY + 8 * 60);
    let mut cfg = ValleyConfig::default().skilled().sized(Cm(300_000));
    cfg.founders = 2;
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = start;
    s.queue = WakeQueue::new();
    let mut fed = 0;
    for p in &mut s.foragers {
        p.memory.own_knowledge().fill_all();
        p.last_wake_minute = start;
        p.position = p.hearth;
        fed += i64::from(p.nature.reserve_max_kcal.0 - p.energy_kcal.0);
        p.energy_kcal = p.nature.reserve_max_kcal;
        s.queue.schedule(WakeEntry::new(
            start,
            WakePhase::Person,
            p.id as u32,
            WakeKind::End,
        ));
    }
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.totals.initial_kcal += fed;
    s
}

#[test]
fn whoever_passes_a_nest_takes_its_eggs() {
    let mut s = morning_camp();
    let hearth = s.foragers[0].hearth;
    // The one from the nearest shore, along which they go for fish.
    let hens = s.ducks.list.iter().filter(|d| d.female);
    let bank = |d: &Duck| s.ducks.land.stretches[usize::from(d.stretch)].bank;
    let hen = hens
        .min_by_key(|d| distance_sq(bank(d), hearth))
        .expect("a hen")
        .clone();
    s.ducks.nests.push(Nest {
        id: 900,
        mother: hen.id,
        stretch: hen.stretch,
        at: PointCm::new(Cm(hearth.x.0 + 300), hearth.y),
        begun: Minute(s.minute.0 - 3 * MINUTES_PER_DAY),
        clutch: 9,
    });
    s.record_events = true;
    let mut taken = 0;
    for _ in 0..36 {
        let next = Minute(s.minute.0 + 60);
        advance_valley(&mut s, next);
        assert_eq!(broken(&s), Vec::<String>::new());
        taken += (s.last_interval.iter())
            .filter_map(|e| match e {
                ValleyEvent::Eggs(e) => Some(e.eggs),
                _ => None,
            })
            .sum::<i32>();
        if taken > 0 {
            break;
        }
    }
    assert_eq!(taken, 9);
    assert!(s.ducks.nests.iter().all(|n| n.id != 900));
}
