//! The bucket of birch bark a household keeps at its hearth: who makes one, fills it and drinks from
//! it, and what becomes of the water.

use crate::common::{books_balance, forget, one_hearth, people, rebalance, run, spring, teach};
use crate::shared_land::create_valley;
use valley_core::calendar::day_of;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cooking::Structure;
use valley_core::cord::{Job, tied_cm};
use valley_core::engine::{Pregnancy, ValleyEvent, ValleyState, valley_digest};
use valley_core::geometry::distance;
use valley_core::invariants::check_valley_invariants;
use valley_core::kin::can_walk;
use valley_core::lifecycle::{deliver, nature_at, set_nature};
use valley_core::lore::Skill;
use valley_core::nature::Sex;
use valley_core::places::TreeKind;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, Ml, PointCm};
use valley_core::vessels::{Bucket, VesselNews, WaterWalks, bucket_pays, room_in, water_faults};

/// What a thirsty grown person lacks here. On this land they are not thirsty before they lack litres.
const LACKS: i32 = 700;

/// A bucket with `ml` of water at the hearth of `id`, all of it in the books.
fn bucket(s: &mut ValleyState, id: usize, ml: i32) {
    let mut bucket = Bucket::new(s.minute, s.foragers[id].hearth);
    bucket.water = Ml(ml);
    s.foragers[id].bucket = Some(bucket);
    s.totals.water.poured += i64::from(ml);
    *s.water_withdrawals.entry(0).or_insert(0) += i64::from(ml);
    let tied = i64::from(Job::Build(Structure::Bucket).needs(&s.config).tied().0);
    s.totals.cord.bark_cut += tied;
    s.totals.cord.bark_regrown += tied;
    s.totals.cord.strips_tied += tied;
}

/// `id` lacks `ml` of water, and knows it.
fn thirst(s: &mut ValleyState, id: usize, ml: i32) {
    let p = &mut s.foragers[id];
    p.water_lost_ml += i64::from(ml - p.water_deficit_ml.0);
    p.water_deficit_ml = Ml(ml);
    p.thirsty = true;
}

fn wake(s: &mut ValleyState, id: usize) {
    s.queue.schedule(WakeEntry::new(
        s.minute,
        WakePhase::Person,
        id as u32,
        WakeKind::End,
    ));
}

/// A child of `mother` of `milli` thousandths of a year at her hearth, awake.
fn child_of(s: &mut ValleyState, mother: usize, milli: i64) -> usize {
    s.foragers[mother].pregnancy = Some(Pregnancy {
        day: day_of(s.minute),
        father_id: mother,
    });
    let id = deliver(s, mother, s.minute).forager_id;
    let year = i64::from(s.config.days_per_year) * MINUTES_PER_DAY;
    let midnight = s.minute.0 - s.minute.0 % MINUTES_PER_DAY;
    s.foragers[id].birth_minute = Minute(midnight - (milli * year + 999) / 1_000);
    let nature = nature_at(&s.config, &s.foragers[id], s.minute);
    set_nature(&mut s.foragers[id], nature, s.minute);
    let p = &mut s.foragers[id];
    p.energy_kcal = p.nature.reserve_max_kcal;
    p.hungry = false;
    p.last_fed_minute = -1;
    s.queue.cancel_person(id as u32, None);
    rebalance(s);
    id
}

/// Everybody at one hearth on land without water, with a bucket that holds `ml`.
fn camp(count: i32, ml: i32) -> ValleyState {
    let mut s = people(count, spring(), count > 1);
    bucket(&mut s, 0, ml);
    s
}

fn drinks(events: &[ValleyEvent]) -> Vec<(usize, i32, Option<usize>)> {
    let of = |e: &ValleyEvent| match e {
        ValleyEvent::Vessel(v) => match v.news {
            VesselNews::Drank { ml, giver, .. } => Some((v.forager_id, ml.0, giver)),
            VesselNews::Filled { .. } => None,
        },
        _ => None,
    };
    events.iter().filter_map(of).collect()
}

fn water_adds_up(s: &ValleyState) {
    let faults = water_faults(s);
    assert!(faults.is_empty(), "{faults:?}");
    books_balance(s);
}

fn water_in(s: &ValleyState, id: usize) -> i32 {
    let home = s.foragers[id].household;
    s.foragers[home].bucket.map_or(-1, |b| b.water.0)
}

/// The land with lakes, and one grown woman of it by day who knows it all, `metres` from a shore.
fn by_a_lake(metres: i32) -> ValleyState {
    let config = ValleyConfig {
        founders: 1,
        weather: false,
        death_per_million_by_age: [0; 111],
        ..ValleyConfig::default().skilled()
    };
    let mut s = create_valley(config).expect("valley");
    s.minute = Minute(spring() * MINUTES_PER_DAY + 9 * 60);
    s.queue = WakeQueue::new();
    let banks = s.nav.access_banks.clone();
    let home = s.foragers[0].hearth;
    let near = banks.iter().min_by_key(|b| distance(b.point, home).0);
    let shore = near.expect("a shore").point;
    // On from the shore towards where they lived, which is ground to walk on.
    let way = distance(shore, home).0.max(1);
    let part = |from: i32, to: i32| {
        from + ((to - from) as i64 * i64::from(metres * 100) / i64::from(way)) as i32
    };
    let hearth = PointCm::new(Cm(part(shore.x.0, home.x.0)), Cm(part(shore.y.0, home.y.0)));
    let places = &s.layout.places;
    let start = s.minute;
    let p = &mut s.foragers[0];
    p.memory.own_knowledge().fill_all();
    for patch in 0..places.patches.pow(2) {
        p.memory.learn_patch(places, patch);
    }
    for bank in banks {
        p.memory.known_banks.learn_in(&s.nav, bank);
    }
    p.nature.sex = Sex::Female;
    p.last_wake_minute = start;
    (p.hearth, p.position, p.store_at) = (hearth, hearth, hearth);
    p.energy_kcal = p.nature.reserve_max_kcal;
    p.water_lost_ml -= i64::from(p.water_deficit_ml.0);
    p.water_deficit_ml = Ml(0);
    p.wood = Kg(40);
    p.stacked = Kg(40);
    p.store = vec![valley_core::food::FoodLot::new(
        valley_core::food::FoodKind::Nuts,
        Kcal(300_000),
        start,
    )];
    s.totals.initial_wood += 40;
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.record_events = true;
    rebalance(&mut s);
    s
}

/// What `id` sets about in the next `minutes`.
fn does(s: &mut ValleyState, id: usize, minutes: i64) -> (Vec<ActionReason>, Vec<ValleyEvent>) {
    let events = run(s, minutes);
    (starts(&events, id), events)
}

fn starts(events: &[ValleyEvent], id: usize) -> Vec<ActionReason> {
    let of = |e: &ValleyEvent| match e {
        ValleyEvent::TaskStart(e) if e.forager_id == id => Some(e.task.reason),
        _ => None,
    };
    let mut reasons: Vec<ActionReason> = events.iter().filter_map(of).collect();
    reasons.dedup();
    reasons
}

#[test]
fn a_small_child_at_home_drinks_from_the_bucket_with_no_shore_in_reach() {
    let mut s = camp(1, 2_000);
    let child = child_of(&mut s, 0, 1_500);
    assert!(!can_walk(&s.config, &s.foragers[child]));
    thirst(&mut s, child, 500);
    // The mother is up by the fire and has no milk.
    s.foragers[0].nature.sex = Sex::Male;
    wake(&mut s, 0);
    let mut events = run(&mut s, 1);
    wake(&mut s, child);
    events.extend(run(&mut s, 5));
    let (who, ml, giver) = drinks(&events)[0];
    assert_eq!((who, giver), (child, Some(0)));
    assert_eq!(water_in(&s, 0), 2_000 - ml);
    assert!(ml > 300 && s.foragers[child].water_deficit_ml.0 < 500 - ml + 20);
    assert!(!s.foragers[child].thirsty);
    water_adds_up(&s);
}

#[test]
fn the_ill_and_those_awake_at_night_drink_at_the_hearth() {
    for ill in [false, true] {
        let mut s = camp(1, 3_000);
        if ill {
            s.foragers[0].ill_until = Some(Minute(s.minute.0 + 600));
        } else {
            // Ten in the evening.
            s.minute.0 += 15 * 60;
            s.foragers[0].last_wake_minute = s.minute;
            s.queue = WakeQueue::new();
        }
        thirst(&mut s, 0, LACKS);
        wake(&mut s, 0);
        let (reasons, events) = does(&mut s, 0, 10);
        assert_eq!(reasons[0], ActionReason::DrinkingFromABucket, "ill {ill}");
        assert_eq!(drinks(&events).len(), 1);
        assert_eq!(s.foragers[0].position, s.foragers[0].hearth);
        assert!(!s.foragers[0].thirsty);
        assert_eq!(water_in(&s, 0), 3_000 - drinks(&events)[0].1);
        water_adds_up(&s);
    }
}

#[test]
fn nobody_drinks_from_an_empty_or_a_frozen_bucket() {
    for (ml, frozen, drank) in [
        (0, false, false),
        (3_000, true, false),
        (3_000, false, true),
    ] {
        let mut s = camp(1, ml);
        s.foragers[0].bucket.as_mut().unwrap().frozen = frozen;
        // The ice lasts as long as nobody lights a fire by it.
        thirst(&mut s, 0, LACKS);
        wake(&mut s, 0);
        let events = run(&mut s, 5);
        assert_eq!(!drinks(&events).is_empty(), drank, "{ml} ml, ice {frozen}");
        water_adds_up(&s);
    }
}

#[test]
fn a_baby_that_lives_on_milk_gets_none() {
    let mut s = camp(1, 3_000);
    let baby = child_of(&mut s, 0, 200);
    s.foragers[0].nature.sex = Sex::Male;
    thirst(&mut s, baby, 300);
    wake(&mut s, baby);
    let events = run(&mut s, 5);
    assert!(drinks(&events).is_empty());
    water_adds_up(&s);
}

#[test]
fn others_in_camp_drink_as_long_as_the_small_children_keep_enough() {
    for (ml, child, drank) in [
        (3_000, false, true),
        (900, true, false),
        (4_000, true, true),
    ] {
        let mut s = camp(2, ml);
        s.foragers[1].position = s.foragers[1].hearth;
        if child {
            child_of(&mut s, 0, 1_500);
        }
        thirst(&mut s, 1, LACKS);
        wake(&mut s, 1);
        let events = run(&mut s, 5);
        let did = starts(&events, 1);
        assert_eq!(
            !drinks(&events).is_empty(),
            drank,
            "{ml} ml, child {child}: {did:?}"
        );
        water_adds_up(&s);
    }
}

#[test]
fn nobody_far_from_home_acts_on_a_bucket_they_cannot_see() {
    let mut s = camp(1, 3_000);
    s.foragers[0].position.x.0 += 5_000;
    thirst(&mut s, 0, LACKS);
    wake(&mut s, 0);
    let (reasons, _) = does(&mut s, 0, 1);
    assert_ne!(reasons[0], ActionReason::DrinkingFromABucket);
}

#[test]
fn whoever_is_thirsty_at_home_takes_the_empty_bucket_and_brings_it_back_full() {
    let mut s = by_a_lake(60);
    bucket(&mut s, 0, 0);
    thirst(&mut s, 0, LACKS);
    wake(&mut s, 0);
    let (reasons, _) = does(&mut s, 0, 20);
    let way = [
        ActionReason::FetchingWater,
        ActionReason::Drinking,
        ActionReason::FillingABucket,
        ActionReason::TakingWaterHome,
    ];
    assert_eq!(reasons[..4], way, "{reasons:?}");
    assert_eq!(water_in(&s, 0), s.config.bucket_ml.0);
    assert!(s.foragers[0].in_hand.is_none());
    assert!(s.foragers[0].water_walks.today > 0);
    water_adds_up(&s);
}

#[test]
fn without_a_bucket_they_go_as_they_always_did() {
    let mut s = by_a_lake(60);
    thirst(&mut s, 0, LACKS);
    wake(&mut s, 0);
    let (reasons, _) = does(&mut s, 0, 5);
    assert_eq!(reasons[0], ActionReason::SeekingWater);
    water_adds_up(&s);
}

#[test]
fn a_carer_fetches_water_for_a_thirsty_child_who_stays_by_the_fire() {
    let mut s = by_a_lake(60);
    let child = child_of(&mut s, 0, 1_500);
    s.foragers[0].nature.sex = Sex::Male;
    bucket(&mut s, 0, 0);
    thirst(&mut s, child, 500);
    wake(&mut s, child);
    wake(&mut s, 0);
    let (reasons, events) = does(&mut s, child, 20);
    // Later they may well go along for something else.
    let mut until_they_drink = reasons.iter();
    assert!(until_they_drink.any(|&r| r == ActionReason::DrinkingFromABucket));
    let went = reasons.len() - until_they_drink.len();
    assert!(
        !reasons[..went].contains(&ActionReason::Carried),
        "{reasons:?}"
    );
    assert_eq!(drinks(&events)[0].0, child);
    assert!(!s.foragers[child].thirsty);
    water_adds_up(&s);
}

#[test]
fn a_full_load_leaves_room_for_only_as_much_water_as_they_can_lift() {
    let mut s = by_a_lake(60);
    let empty = Bucket::new(s.minute, s.foragers[0].hearth);
    let lifts = s.foragers[0].nature.load_capacity_kg;
    assert_eq!(
        room_in(&s.config, &s.foragers[0], &empty),
        s.config.bucket_ml
    );
    s.foragers[0].child_kg = Kg(lifts.0 - 2);
    assert_eq!(room_in(&s.config, &s.foragers[0], &empty), Ml(2_000));
    s.foragers[0].child_kg = lifts;
    assert_eq!(room_in(&s.config, &s.foragers[0], &empty), Ml(0));
}

#[test]
fn a_bucket_pays_by_the_minutes_walked_for_water_alone() {
    let mut s = by_a_lake(60);
    let pays = |s: &ValleyState| bucket_pays(&s.config, &s.foragers[0], s.minute);
    assert!(!pays(&s), "nobody walked");
    s.foragers[0].water_walks.last_day = 1;
    assert!(!pays(&s), "a minute a day");
    s.foragers[0].water_walks.last_day = 40;
    assert!(pays(&s));
    // In winter no bark comes off for one.
    s.minute.0 += i64::from(s.config.days_per_year) / 2 * MINUTES_PER_DAY;
    assert!(!pays(&s));
}

#[test]
fn a_bucket_is_folded_from_the_bark_of_a_birch_and_nothing_else() {
    for knows in [true, false] {
        let mut s = by_a_lake(60);
        if knows {
            teach(&mut s.foragers[0], Skill::Bucket);
        } else {
            forget(&mut s.foragers[0], Skill::Bucket);
        }
        // Yesterday they walked an hour for water.
        s.foragers[0].water_walks = WaterWalks {
            last_day: 60,
            ..WaterWalks::default()
        };
        for shelter in [Skill::LeanTo, Skill::BarkHut, Skill::PostHouse] {
            forget(&mut s.foragers[0], shelter);
        }
        wake(&mut s, 0);
        let mut peeled = Vec::new();
        for _ in 0..12 {
            for e in run(&mut s, 60) {
                if let ValleyEvent::TaskEnd(e) = e
                    && e.task.kind == TaskKind::Strip
                {
                    peeled.push(e.task.reason);
                }
            }
        }
        let has = s.foragers[0].bucket.is_some() || s.foragers[0].in_hand.is_some();
        assert_eq!(has, knows, "{peeled:?}");
        assert_eq!(peeled.contains(&ActionReason::PeelingBirch), knows);
        let places = &s.layout.places;
        let birch: i32 = (s.stocks.trees.iter())
            .filter(|&(&tree, _)| places.tree_kind(tree as usize) == TreeKind::Birch)
            .map(|(_, t)| t.bark_taken)
            .sum();
        let wanted = s.config.bucket_bark_cm.0;
        assert_eq!(birch, if knows { wanted } else { 0 });
        assert_eq!(s.foragers[0].gear.birch.0, 0);
        water_adds_up(&s);
    }
}

#[test]
fn water_in_the_frost_with_no_fire_by_it_turns_to_ice_until_it_thaws() {
    let mut s = camp(1, 3_000);
    s.config.weather = true;
    s.foragers[0].group_id = None;
    s.foragers[0].warm = false;
    let hours = |s: &mut ValleyState, air: i32, fire: bool, n: i32| {
        for _ in 0..n {
            s.sky.now.air = air;
            s.foragers[0].warm = fire;
            valley_core::vessels::stand_in_the_cold(s);
        }
        s.foragers[0].bucket.unwrap().frozen
    };
    assert!(!hours(&mut s, -500, true, 48), "by a fire");
    assert!(!hours(&mut s, -500, false, 23));
    assert!(hours(&mut s, -500, false, 1));
    assert!(hours(&mut s, -500, false, 5));
    assert!(!hours(&mut s, -500, true, 1), "a fire melts it");
    hours(&mut s, -500, false, 24);
    assert!(!hours(&mut s, 300, false, 1), "a thaw melts it");
}

#[test]
fn an_old_bucket_gives_out_and_its_water_is_lost() {
    let mut s = camp(1, 3_000);
    let days = i64::from(s.config.bucket_days);
    s.foragers[0].bucket.as_mut().unwrap().made.0 -= days * MINUTES_PER_DAY;
    // Midnight is 17 hours off.
    run(&mut s, 17 * 60 + 1);
    assert!(s.foragers[0].bucket.is_none());
    assert_eq!(s.totals.water.spilled + s.totals.water.drunk, 3_000);
    // Its bark and cord too.
    water_adds_up(&s);
}

#[test]
fn moving_takes_the_bucket_along_and_leaves_the_water() {
    let mut s = camp(1, 3_000);
    s.foragers[0].hearth.x.0 += 3_000;
    s.foragers[0].position = s.foragers[0].hearth;
    thirst(&mut s, 0, LACKS);
    wake(&mut s, 0);
    let events = run(&mut s, 61);
    assert!(drinks(&events).is_empty(), "the water is where they were");
    let bucket = s.foragers[0].bucket.expect("it came along");
    assert_eq!(bucket.water, Ml(0));
    assert_eq!(s.totals.water.spilled, 3_000);
    assert!(water_faults(&s).is_empty());
}

#[test]
fn a_bucket_stays_with_the_household_when_somebody_dies_and_two_make_one() {
    // Two who live together, each with a bucket, then the death of either.
    for dies in [0, 1] {
        let mut s = camp(2, 1_000);
        one_hearth(&mut s, &[0, 1]);
        bucket(&mut s, 1, 2_000);
        s.foragers[0].partner_id = Some(1);
        s.foragers[1].partner_id = Some(0);
        s.foragers[1].bucket.as_mut().unwrap().made.0 += 1;
        wake(&mut s, 0);
        wake(&mut s, 1);
        run(&mut s, 60);
        let buckets = |s: &ValleyState| s.foragers.iter().filter(|p| p.bucket.is_some()).count();
        assert_eq!(buckets(&s), 1);
        assert_eq!(water_in(&s, 0), 2_000);
        assert_eq!(s.totals.water.spilled, 1_000);
        let p = &mut s.foragers[dies];
        p.energy_kcal = Kcal(1);
        if let Some(task) = &mut p.task {
            task.start_energy_kcal = Kcal(1);
        }
        for food in [&mut p.carried, &mut p.store] {
            food.clear();
        }
        let lives = 1 - dies;
        s.foragers[lives].store.clear();
        rebalance(&mut s);
        run(&mut s, 120);
        assert!(!s.foragers[dies].alive, "{dies} is alive");
        assert!(s.foragers[lives].alive);
        assert!(s.foragers[lives].bucket.is_some());
        assert_eq!(buckets(&s), 1);
        assert!(water_faults(&s).is_empty());
    }
}

#[test]
fn a_carer_fills_a_bucket_that_holds_too_little_before_they_leave_a_child() {
    for (ml, first) in [(0, true), (4_000, false)] {
        let mut s = by_a_lake(60);
        let child = child_of(&mut s, 0, 1_500);
        s.foragers[0].nature.sex = Sex::Male;
        bucket(&mut s, 0, ml);
        // Too heavy a child to carry about, and nothing to eat at home.
        s.foragers[0].nature.load_capacity_kg = Kg(s.foragers[child].nature.weight_kg.0 - 1);
        s.foragers[0].store.clear();
        s.foragers[0].energy_kcal = Kcal(s.foragers[0].nature.hungry_below_kcal.0 - 100);
        s.foragers[0].hungry = true;
        rebalance(&mut s);
        wake(&mut s, 0);
        let (reasons, _) = does(&mut s, 0, 30);
        let fetches = reasons.contains(&ActionReason::FetchingWater);
        assert_eq!(fetches, first, "{ml} ml: {reasons:?}");
        water_adds_up(&s);
    }
}

#[test]
fn the_fingerprint_tells_a_full_bucket_from_an_empty_one() {
    let mut s = camp(1, 1_000);
    let before = valley_digest(&s).combined;
    s.foragers[0].bucket.as_mut().unwrap().water = Ml(900);
    assert_ne!(before, valley_digest(&s).combined);
    assert!(tied_cm(&s) > 0);
    assert!(check_valley_invariants(&s).is_err(), "100 ml are gone");
}
