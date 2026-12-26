//! Animals cross the edges of the valley both ways: young deer that go far, young hares that look
//! for room, and ducks in spring. The land outside always stays full.

use std::collections::{BTreeMap, BTreeSet};

use crate::shared_land::create_valley;
use valley_core::calendar::day_of_year;
use valley_core::config::ValleyConfig;
use valley_core::deer::{Doing, GROUND_RADIUS_CM, Species};
use valley_core::engine::{ValleyState, ValleyWorkspace, advance_valley_with_cache, valley_digest};
use valley_core::geometry::distance;
use valley_core::invariants::check_valley_invariants;
use valley_core::mesh::walkable_at;
use valley_core::outside::OutsideRules;
use valley_core::units::{Cm, MINUTES_PER_DAY, Minute, PerMille, PointCm};

/// A newcomer, or one that leaves, is this close to the edge when it is first or last seen.
const AT_THE_EDGE_CM: i32 = 1_500;

/// So many young outside, all of them bound to go far, that some come in every year.
fn restless() -> OutsideRules {
    OutsideRules {
        far_stags: PerMille(1_000),
        far_hinds: PerMille(1_000),
        far_roe: PerMille(1_000),
        young_stags: 300,
        young_hinds: 300,
        young_bucks: 300,
        young_does: 300,
        ducks: 1_000,
        ..OutsideRules::default()
    }
}

/// The whole valley with nobody in it.
fn empty_valley(config: ValleyConfig) -> ValleyState {
    let mut s = create_valley(config).expect("create valley");
    for p in &mut s.foragers {
        p.alive = false;
    }
    s.record_events = false;
    s
}

fn with(outside: OutsideRules) -> ValleyState {
    empty_valley(ValleyConfig {
        outside,
        ..ValleyConfig::default()
    })
}

/// Dry flat land 2 km across with nobody in it, and as many hares outside as inside.
fn meadow() -> ValleyState {
    let mut config = ValleyConfig::flat_land().sized(Cm(200_000));
    config.outside.hares_per_km2 = config.hares_per_km2;
    empty_valley(config)
}

fn without_deer(mut s: ValleyState) -> ValleyState {
    for d in &s.deer.list {
        s.deer.died[d.species as usize] += 1;
    }
    s.deer.list.clear();
    s.deer.herds.clear();
    s
}

fn without_ducks(mut s: ValleyState) -> ValleyState {
    s.ducks.died += s.ducks.list.len() as i64;
    s.ducks.list.clear();
    s
}

fn without_hares(mut s: ValleyState) -> ValleyState {
    s.hares.died += s.hares.list.len() as i64;
    s.hares.list.clear();
    s
}

fn go_on(s: &mut ValleyState, workspace: &mut ValleyWorkspace, minutes: i64) {
    let to = Minute(s.minute.0 + minutes);
    advance_valley_with_cache(s, to, workspace);
}

fn years(s: &mut ValleyState, n: i64) {
    let days = n * i64::from(s.config.days_per_year);
    go_on(s, &mut ValleyWorkspace::new(), days * MINUTES_PER_DAY);
}

fn broken(s: &ValleyState) -> Vec<String> {
    check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .map(|v| format!("{v:?}"))
        .collect()
}

fn to_the_edge(s: &ValleyState, p: PointCm) -> i32 {
    let size = s.config.valley_size_cm.0;
    p.x.0.min(p.y.0).min(size - p.x.0).min(size - p.y.0)
}

/// Whether two counts of the same thing differ by no more than chance explains.
fn alike(a: i64, b: i64) -> bool {
    (a - b).pow(2) <= 16 * (a + b).max(1)
}

#[test]
fn what_was_counted_is_filled_in() {
    let o = OutsideRules::default();
    for (name, value) in [
        ("young_stags", o.young_stags),
        ("young_hinds", o.young_hinds),
        ("young_bucks", o.young_bucks),
        ("young_does", o.young_does),
        ("ducks", o.ducks),
    ] {
        assert!(value > 0, "outside.{name} was never counted");
    }
}

#[test]
fn the_same_seed_gives_the_same_newcomers() {
    let run = || {
        let mut s = with(restless());
        years(&mut s, 1);
        s
    };
    let (a, b) = (run(), run());
    assert!(a.deer.came.iter().all(|&n| n > 0), "{:?}", a.deer.came);
    assert_eq!(valley_digest(&a), valley_digest(&b));
    assert_eq!(a.deer.list, b.deer.list);
    assert_eq!(a.hares.list, b.hares.list);
    assert_eq!(a.ducks.list, b.ducks.list);
}

#[test]
fn as_many_deer_come_into_an_empty_valley_as_into_a_full_one() {
    let mut full = with(restless());
    let mut empty = without_deer(full.clone());
    years(&mut full, 2);
    years(&mut empty, 2);
    assert!(full.deer.came.iter().all(|&n| n > 0));
    assert_eq!(full.deer.came, empty.deer.came);
    // Whoever is not there cannot leave.
    assert!(full.deer.left[0] > empty.deer.left[0]);
    assert_eq!(broken(&full), Vec::<String>::new());
    assert_eq!(broken(&empty), Vec::<String>::new());
}

#[test]
fn deer_come_in_at_the_edge_in_season_and_walk_to_where_they_feed() {
    let mut s = without_deer(with(restless()));
    let mut workspace = ValleyWorkspace::new();
    let year = i64::from(s.config.days_per_year);
    let mut came: BTreeMap<u32, Minute> = BTreeMap::new();
    let mut last: BTreeMap<u32, PointCm> = BTreeMap::new();
    let mut fed: BTreeSet<u32> = BTreeSet::new();
    for _ in 0..year * 24 {
        let before = s.minute;
        go_on(&mut s, &mut workspace, 60);
        // Their first two days here, second by second.
        for second in before.0 * 60 + 1..=s.minute.0 * 60 {
            for (&id, &since) in &came {
                if second > (since.0 + 2 * MINUTES_PER_DAY) * 60 {
                    continue;
                }
                let Some(deer) = s.deer.get(id) else { continue };
                let pose = s.deer.pose(deer, second);
                if let Some(from) = last.insert(id, pose.point) {
                    let step = distance(from, pose.point).0;
                    assert!(step <= 1_300, "deer {id} went {step} cm in a second");
                }
                if pose.doing == Doing::Feeding {
                    fed.insert(id);
                }
            }
        }
        for deer in &s.deer.list {
            if deer.birth == s.minute || came.contains_key(&deer.id) {
                continue;
            }
            if deer.mother.is_some() {
                continue; // born here
            }
            let id = deer.id;
            let at = s.deer.pose(deer, s.minute.0 * 60).point;
            assert!(to_the_edge(&s, at) <= AT_THE_EDGE_CM, "deer {id} at {at:?}");
            assert!(walkable_at(&s.nav.mesh, at), "deer {id} came in by water");
            let part = day_of_year(&s.config, s.minute) * 1_000 / year;
            let season = match deer.species {
                Species::Red => 150..=250,
                Species::Roe => 50..=150,
            };
            assert!(
                season.contains(&part),
                "{:?} at {part} per mille",
                deer.species
            );
            let age = deer.age_per_mille(&s.config, s.minute);
            assert_eq!(age, [2_000, 900][deer.species as usize]);
            came.insert(id, s.minute);
            last.insert(id, at);
        }
    }
    assert!(came.len() > 20, "{} came", came.len());
    let stayed = came.keys().filter(|&&id| s.deer.get(id).is_some());
    for id in stayed {
        assert!(fed.contains(id), "deer {id} never fed");
        let herd = s.deer.herd_of(*id).expect("its group");
        let centre = s.deer.centre(herd, s.minute.0 * 60);
        let ground = s.deer.land.nearest_ground(centre).expect("a ground");
        let off = distance(s.deer.land.node(ground), centre).0;
        assert!(off <= 10 * GROUND_RADIUS_CM, "deer {id} is {off} cm off");
    }
}

#[test]
fn deer_that_go_far_walk_out_over_the_edge() {
    let mut s = with(restless());
    let mut workspace = ValleyWorkspace::new();
    let mut seen = 0;
    for _ in 0..i64::from(s.config.days_per_year) * 24 {
        let before = s.clone();
        go_on(&mut s, &mut workspace, 60);
        let left: i64 = (0..2).map(|i| s.deer.left[i] - before.deer.left[i]).sum();
        let out = before.deer.list.iter().filter(|d| {
            let at = before.deer.pose(d, s.minute.0 * 60).point;
            s.deer.get(d.id).is_none() && to_the_edge(&s, at) <= AT_THE_EDGE_CM
        });
        assert!(
            out.count() as i64 >= left,
            "one left from inside the valley"
        );
        seen += left;
    }
    assert!(seen > 5, "{seen} left in a year");
    assert_eq!(broken(&s), Vec::<String>::new());
}

#[test]
fn nothing_comes_from_an_empty_land() {
    let outside = OutsideRules {
        red_deer_per_10_km2: 0,
        roe_deer_per_10_km2: 0,
        hares_per_km2: 0,
        ducks: 0,
        ..restless()
    };
    let mut s = without_hares(without_ducks(without_deer(with(outside))));
    years(&mut s, 2);
    assert_eq!(s.deer.came, [0; 2]);
    assert_eq!((s.hares.came, s.ducks.came), (0, 0));
    assert!(s.deer.list.is_empty() && s.hares.list.is_empty() && s.ducks.list.is_empty());
    assert_eq!(broken(&s), Vec::<String>::new());
}

#[test]
fn the_food_of_deer_grows_back_when_none_are_left() {
    let mut outside = OutsideRules::default();
    (outside.red_deer_per_10_km2, outside.roe_deer_per_10_km2) = (0, 0);
    let mut s = without_deer(with(outside));
    let share = |s: &ValleyState| Species::ALL.map(|k| s.deer.food_share(k));
    let before = share(&s);
    years(&mut s, 1);
    let after = share(&s);
    assert!(
        before.iter().zip(after).all(|(b, a)| *b < 950 && a > 950),
        "{before:?} then {after:?}"
    );
}

#[test]
fn a_year_of_any_length_brings_as_many() {
    let came = |days_per_year: i32, n: i64| {
        let mut s = without_deer(empty_valley(ValleyConfig {
            days_per_year,
            outside: restless(),
            ..ValleyConfig::default()
        }));
        years(&mut s, n);
        s.deer.came
    };
    let (short, long) = (came(90, 2), came(365, 2));
    for (a, b) in short.into_iter().zip(long) {
        assert!(a > 20 && alike(a, b), "{short:?} in short years, {long:?}");
    }
}

#[test]
fn as_many_hares_go_as_come_where_both_sides_are_alike() {
    let mut s = meadow();
    years(&mut s, 40);
    let (came, left) = (s.hares.came, s.hares.left);
    println!("{came} hares came, {left} left");
    assert!(came > 0 && left > 0, "{came} came, {left} left");
    assert!(alike(came, left), "{came} came, {left} left");
    let n = s.hares.list.len();
    assert!((75..=125).contains(&n), "{n} hares where 100 began");
    assert_eq!(broken(&s), Vec::<String>::new());
}

#[test]
fn hares_run_in_over_the_edge_and_never_jump() {
    let mut s = without_hares(meadow());
    let mut workspace = ValleyWorkspace::new();
    let mut known: BTreeSet<u32> = BTreeSet::new();
    let mut newcomers = 0;
    for _ in 0..i64::from(s.config.days_per_year) {
        go_on(&mut s, &mut workspace, MINUTES_PER_DAY);
        let from = s.minute.0 * 60;
        for hare in &s.hares.list {
            if !known.insert(hare.id) || hare.birth == s.minute {
                continue;
            }
            newcomers += 1;
            assert!(!hare.is_grown(&s.config, s.minute));
            let mut last = s.hares.pose(&s.config, hare, from).point;
            assert!(to_the_edge(&s, last) <= AT_THE_EDGE_CM, "it began inside");
            for second in from + 1..from + 600 {
                let now = s.hares.pose(&s.config, hare, second).point;
                let step = distance(last, now).0;
                assert!(step <= 1_700, "hare {} went {step} cm in a second", hare.id);
                assert!(walkable_at(&s.nav.mesh, now));
                last = now;
            }
        }
    }
    assert!(newcomers > 5, "{newcomers} hares came into empty land");
    assert_eq!(broken(&s), Vec::<String>::new());
}

#[test]
fn ducks_without_a_stretch_leave_and_others_take_what_is_free() {
    let mut full = with(restless());
    let mut empty = without_ducks(full.clone());
    years(&mut full, 3);
    years(&mut empty, 2);
    assert!(full.ducks.left > 0, "no duck went without a stretch");
    assert!(empty.ducks.came > 0 && !empty.ducks.list.is_empty());
    for s in [&full, &empty] {
        assert_eq!(broken(s), Vec::<String>::new());
    }

    // The first spring here: one of each sex on a stretch, and no more.
    let mut s = without_ducks(with(restless()));
    let mut workspace = ValleyWorkspace::new();
    while s.ducks.list.is_empty() {
        go_on(&mut s, &mut workspace, MINUTES_PER_DAY);
        assert!(s.minute.day() <= 2 * i64::from(s.config.days_per_year));
    }
    let from = s.minute.0 * 60;
    let mut places = BTreeSet::new();
    for duck in &s.ducks.list {
        assert!(
            places.insert((duck.stretch, duck.female)),
            "two on one place"
        );
        let mut last = s.ducks.pose(&s.config, duck, from).expect("here").point;
        assert!(to_the_edge(&s, last) <= AT_THE_EDGE_CM);
        for second in from + 1..from + 1_200 {
            let now = s.ducks.pose(&s.config, duck, second).expect("here").point;
            assert!(distance(last, now).0 <= 1_700, "duck {} jumped", duck.id);
            last = now;
        }
    }
}
