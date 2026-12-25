//! Hares live by the feeding spots of the valley, rest by day, run from people, breed and die.

use crate::shared_land::create_valley;
use std::collections::BTreeSet;
use std::sync::Arc;
use valley_core::calendar::{dawn_minute, dusk_minute};
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, advance_valley, step_valley};
use valley_core::geometry::distance;
use valley_core::hares::{Doing, HEARTH_CLEARANCE_CM, Hare, SPOT_RADIUS_CM, pass_through};
use valley_core::invariants::check_valley_invariants;
use valley_core::mesh::on_walkable_ground;
use valley_core::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};

/// Dry flat land 2 km across, with one couple of founders.
fn meadow() -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().skilled().sized(Cm(200_000));
    cfg.founders = 2;
    create_valley(cfg).expect("create valley")
}

/// The same land with nobody in it, so that nights and years go by quickly, and `outside` hares per
/// km² on the land outside.
fn empty_meadow_beside(outside: i32) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().skilled().sized(Cm(200_000));
    cfg.founders = 2;
    cfg.outside.hares_per_km2 = outside;
    let mut s = create_valley(cfg).expect("create valley");
    for p in &mut s.foragers {
        p.alive = false;
    }
    s.record_events = false; // nobody reads what happens in years
    s
}

/// With as many hares outside as inside.
fn empty_meadow() -> ValleyState {
    empty_meadow_beside(ValleyConfig::default().hares_per_km2)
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
fn the_land_holds_as_many_hares_as_it_can_feed() {
    let s = meadow();
    // 25 per km² on 4 km².
    assert_eq!(s.hares.list.len(), 100);
    let whole = create_valley(ValleyConfig::default().skilled()).expect("create valley");
    let hares = whole.hares.list.len();
    assert!((600..=1_225).contains(&hares), "{hares} hares in 49 km²");
}

#[test]
fn hares_rest_by_day_and_go_round_at_night() {
    let s = meadow();
    let day = 3 * MINUTES_PER_DAY;
    let (dawn, dusk) = (
        day + dawn_minute(&s.config, Minute(day)),
        day + dusk_minute(&s.config, Minute(day)),
    );
    for hare in &s.hares.list {
        let morning = s.hares.pose(&s.config, hare, dawn * 60);
        let evening = s.hares.pose(&s.config, hare, dusk * 60 - 1);
        assert_eq!(morning.point, evening.point);
        assert_eq!(evening.doing, Doing::Resting);

        let mut walked = 0;
        let mut spots = BTreeSet::new();
        let mut last = evening.point;
        for minute in dusk..dusk + 12 * 60 {
            let now = s.hares.pose(&s.config, hare, minute * 60);
            walked += distance(last, now.point).0;
            last = now.point;
            if now.doing == Doing::Feeding {
                spots.insert(s.hares.land.nearest_spot(now.point));
            }
        }
        assert!(walked > 100_000, "hare {} went {walked} cm", hare.id);
        assert!(spots.len() >= 4, "hare {} fed at {spots:?}", hare.id);
    }
}

#[test]
fn hares_keep_to_dry_ground_and_never_jump() {
    let mut cfg = ValleyConfig::default().skilled().sized(Cm(300_000));
    cfg.founders = 2;
    let s = create_valley(cfg).expect("create valley");
    assert!(s.hares.list.len() > 50);
    let from = 5 * MINUTES_PER_DAY * 60;
    for hare in s.hares.list.iter().step_by(9) {
        let mut last = s.hares.pose(&s.config, hare, from).point;
        for second in from + 1..from + 86_400 {
            let now = s.hares.pose(&s.config, hare, second).point;
            let step = distance(last, now).0;
            assert!(step <= 400, "hare {} jumped {step} cm", hare.id);
            if second % 20 == 0 {
                assert!(on_walkable_ground(&s.nav.mesh, now), "{now:?} is wet");
            }
            last = now;
        }
    }
}

#[test]
fn a_hare_runs_from_someone_who_walks_up_to_it() {
    let mut s = meadow();
    let noon = Minute(MINUTES_PER_DAY + 12 * 60);
    let hare = s.hares.list[0].clone();
    let lying = s.hares.pose(&s.config, &hare, noon.0 * 60).point;
    let away = |m: i32| PointCm::new(Cm(lying.x.0 + m), lying.y);

    // Someone passing 40 m off does not wake it.
    let far = [(away(4_000), 0), (away(4_100), 60_000)];
    pass_through(&mut s, noon, &far);
    let quiet = s.hares.pose(&s.config, &s.hares.list[0], noon.0 * 60 + 90);
    assert_eq!((quiet.point, quiet.doing), (lying, Doing::Resting));

    let close = [(away(1_800), 0), (away(500), 60_000)];
    pass_through(&mut s, noon, &close);
    let fled = &s.hares.list[0];
    let running =
        (0..90).any(|t| s.hares.pose(&s.config, fled, noon.0 * 60 + t).doing == Doing::Running);
    assert!(running);
    let after = s.hares.pose(&s.config, fled, (noon.0 + 5) * 60);
    assert_eq!(after.doing, Doing::Resting);
    assert!(distance(lying, after.point).0 > 5_000);
    let mut last = lying;
    for t in 1..300 {
        let now = s.hares.pose(&s.config, fled, noon.0 * 60 + t).point;
        assert!(distance(last, now).0 <= 1_700, "it jumped");
        last = now;
    }
}

#[test]
fn hares_leave_the_ground_round_a_hearth() {
    let mut s = meadow();
    let camp = s.hares.land.spots[s.hares.list[0].round[0] as usize];
    for p in &mut s.foragers {
        p.hearth = camp;
        p.position = camp;
    }
    advance_valley(&mut s, Minute(3 * MINUTES_PER_DAY + 720));
    for hare in &s.hares.list {
        let lies = s.hares.pose(&s.config, hare, s.minute.0 * 60).point;
        let hearth = s.foragers[0].hearth;
        let off = distance(lies, hearth).0;
        assert!(off >= HEARTH_CLEARANCE_CM - SPOT_RADIUS_CM, "{off} cm off");
    }
}

#[test]
fn hares_hold_their_number_without_people_and_grow_back_after_a_loss() {
    let s = empty_meadow();
    let years = |s: &ValleyState, n: i64| step_valley(s, Minute(s.minute.0 + n * 365 * 1_440));
    let later = years(&s, 6);
    let n = later.hares.list.len();
    assert!((85..=120).contains(&n), "{n} hares after six years");
    assert!(later.hares.born > 100, "{} born", later.hares.born);
    assert_eq!(broken(&later), Vec::<String>::new());

    let mut few = s.clone();
    let lost = few.hares.list.split_off(25).len() as i64;
    few.hares.died += lost;
    let n = years(&few, 2).hares.list.len();
    assert!(
        (40..=110).contains(&n),
        "{n} hares two years after 25 were left"
    );

    // None come from an empty land.
    let mut none = empty_meadow_beside(0);
    none.hares.died += none.hares.list.len() as i64;
    none.hares.list.clear();
    assert_eq!(years(&none, 1).hares.list.len(), 0);
}

#[test]
fn young_hares_move_into_land_that_was_emptied() {
    let mut s = empty_meadow();
    let half = |s: &ValleyState| {
        let west = |h: &&Hare| s.hares.land.spot(h.round[0]).x.0 < 100_000;
        s.hares.list.iter().filter(west).count()
    };
    let before = s.hares.list.len();
    let land = Arc::clone(&s.hares.land);
    s.hares
        .list
        .retain(|h| h.round.iter().all(|&r| land.spot(r).x.0 >= 100_000));
    s.hares.died += (before - s.hares.list.len()) as i64;
    assert_eq!(half(&s), 0);
    let later = step_valley(&s, Minute(3 * 365 * 1_440));
    let (west, all) = (half(&later), later.hares.list.len());
    assert!(west * 3 > all, "{west} of {all} hares in the emptied half");
    assert_eq!(broken(&later), Vec::<String>::new());
}

#[test]
fn young_hares_grow() {
    let s = meadow();
    let mut hare = s.hares.list[0].clone();
    hare.birth = Minute(0);
    let year = i64::from(s.config.days_per_year);
    // By days of a real year.
    let grams = |day: i64| hare.grams(&s.config, Minute(day * year * MINUTES_PER_DAY / 365));
    assert!(grams(0) >= 80 && grams(0) <= 200);
    assert!(grams(90) > 1_000 && grams(90) < 2_500);
    assert_eq!(grams(400), s.config.hare_grams);
}
