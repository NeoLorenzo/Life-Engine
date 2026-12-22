//! Starter shelters: who fits under one, who builds one, who shares one, and who helps.

mod common;

use common::give_shelter;
use valley_core::calendar::run_day_of;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    Pregnancy, ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley,
};
use valley_core::food::{FoodKind, FoodLot, carried_kcal};
use valley_core::geometry::distance;
use valley_core::huts::{
    HelpEvent, Hut, hut_floor_dm2, hut_leaves, hut_minutes, hut_over, hut_ties, hut_wood,
    settle_places,
};
use valley_core::invariants::check_valley_invariants;
use valley_core::kin::can_walk;
use valley_core::leaves::Bed;
use valley_core::lifecycle::{deliver, nature_at, set_nature};
use valley_core::nature::{Personality, Sex};
use valley_core::shelter_ideas::{knows_lean_to, notice_shelters};
use valley_core::social::{HUT_FIRE_CLEARANCE_CM, HUT_MIN_SPACING_FALLBACK_CM};
use valley_core::ties::{NO_TIE, Tie, tie_of};
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};

const HOUR: i64 = 60;

/// A quarter into the year: the trees are in leaf and their bark peels.
fn spring() -> i64 {
    let config = ValleyConfig::flat_land();
    run_day_of(&config, 1, i64::from(config.days_per_year) / 4)
}

/// Grown people at their own hearths at seven in the morning, fed, with a bed, firewood and a store
/// for the winter, who know the land and are neither partners nor kin. In one camp, or each alone.
fn people(count: i32, day: i64, in_camp: bool) -> ValleyState {
    let start = Minute(day * MINUTES_PER_DAY + 7 * HOUR);
    let mut cfg = ValleyConfig::flat_land();
    cfg.founders = count;
    cfg.scattered = !in_camp;
    cfg.death_per_million_by_age = [0; 111];
    // There is no water on this land, so nobody gets thirsty for a day.
    cfg.thirst_body_per_mille = PerMille(80);
    cfg.urgent_thirst_body_per_mille = PerMille(90);
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = start;
    s.queue = WakeQueue::new();
    let bed = s.config.bed_leaves;
    let places = &s.layout.places;
    for p in &mut s.foragers {
        p.memory.own_knowledge().fill_all();
        for patch in 0..places.patches.pow(2) {
            p.memory.learn_patch(places, patch);
        }
        p.partner_id = None;
        p.shelter_lore.lean_to = true;
        p.nature.sex = Sex::Female;
        p.last_wake_minute = start;
        p.position = p.hearth;
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.wood = Kg(12);
        p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(500_000), start)];
        p.bed = Bed {
            at: p.hearth,
            leaves: bed,
        };
        s.queue.schedule(WakeEntry::new(
            start,
            WakePhase::Person,
            p.id as u32,
            WakeKind::End,
        ));
    }
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + HOUR),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.totals.gathered_leaves += i64::from(count * bed.0);
    s.totals.regrown_leaves += i64::from(count * bed.0);
    s.totals.initial_wood += 12 * i64::from(count);
    s.record_events = true;
    rebalance(&mut s);
    s
}

/// Lets the food placed by hand add up.
fn rebalance(s: &mut ValleyState) {
    let on_land: i64 = s.stocks.food_stock.iter().map(|&v| i64::from(v)).sum();
    let held: i64 = s
        .foragers
        .iter()
        .map(|p| i64::from(p.energy_kcal.0) + carried_kcal(&p.carried) + carried_kcal(&p.store))
        .sum();
    s.totals.initial_kcal = on_land + s.fish_kcal + held;
}

/// Everyone in `ids` gets the hearth of the first.
fn one_hearth(s: &mut ValleyState, ids: &[usize]) {
    let hearth = s.foragers[ids[0]].hearth;
    for &id in ids {
        let p = &mut s.foragers[id];
        p.hearth = hearth;
        p.position = hearth;
        p.bed.at = hearth;
    }
}

fn friends(s: &mut ValleyState, a: usize, b: usize) {
    let tie = Tie {
        familiarity: 200_000,
        ..NO_TIE
    };
    for (one, other) in [(a, b), (b, a)] {
        s.foragers[one].ties.insert(other, tie);
        s.foragers[one].memory.met_minute[other] = 0;
    }
}

/// Neither outgoing nor shy, neither careful nor careless.
fn middling(s: &mut ValleyState) {
    for p in &mut s.foragers {
        p.nature.traits = Personality::default();
    }
}

/// A child of two people here, this old.
fn child_of(s: &mut ValleyState, mother: usize, father: usize, years: i64) -> usize {
    let day = s.minute.day();
    s.foragers[mother].pregnancy = Some(Pregnancy {
        day,
        father_id: father,
    });
    let child = deliver(s, mother, s.minute).forager_id;
    let year = i64::from(s.config.days_per_year) * MINUTES_PER_DAY;
    let midnight = s.minute.0 - s.minute.0.rem_euclid(MINUTES_PER_DAY);
    s.foragers[child].birth_minute = Minute(midnight - years * year);
    let nature = nature_at(&s.config, &s.foragers[child], s.minute);
    set_nature(&mut s.foragers[child], nature, s.minute);
    s.foragers[child].energy_kcal = s.foragers[child].nature.reserve_max_kcal;
    s.foragers[child].memory.own_knowledge().fill_all();
    rebalance(s);
    child
}

fn run(s: &mut ValleyState, minutes: i64) -> Vec<ValleyEvent> {
    let mut workspace = ValleyWorkspace::for_valley(s);
    let end = Minute(s.minute.0 + minutes);
    advance_valley_with_cache(s, end, &mut workspace);
    s.last_interval.clone()
}

/// All stocks add up. (The bodies and characters [`people`] and [`middling`] give are not those
/// drawn for these founders.)
fn books_balance(s: &ValleyState) {
    let wrong: Vec<_> = check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .filter(|v| {
            [
                "adult_",
                "grown body differs",
                "Incorrect personal",
                "differs from experience",
            ]
            .iter()
            .all(|drawn| !v.message.contains(drawn))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

fn help_given(events: &[ValleyEvent]) -> Vec<HelpEvent> {
    events
        .iter()
        .filter_map(|e| match e {
            ValleyEvent::Help(help) => Some(*help),
            _ => None,
        })
        .collect()
}

#[test]
fn each_size_costs_more_than_the_one_before() {
    let c = ValleyConfig::default();
    let table: Vec<_> = (1..=4)
        .map(|n| {
            (
                hut_floor_dm2(&c, n),
                hut_wood(&c, n).0,
                hut_ties(&c, n).0,
                hut_minutes(&c, n),
                hut_leaves(&c, n).0,
            )
        })
        .collect();
    assert_eq!(
        table,
        [
            (240, 14, 480, 48, 24),
            (360, 21, 720, 72, 36),
            (480, 28, 960, 96, 48),
            (600, 36, 1_200, 120, 60),
        ]
    );
}

#[test]
fn a_shelter_covers_as_many_as_it_was_made_for() {
    for sleeps in 1..=4 {
        let mut s = people(5, spring(), true);
        one_hearth(&mut s, &[0, 1, 2, 3, 4]);
        give_shelter(&mut s, 2, sleeps);
        let under = (0..5).filter(|&id| hut_over(&s, id).is_some()).count();
        assert_eq!(under as i32, sleeps);
        assert!(hut_over(&s, 2).is_some(), "the builder has a place");
    }
}

#[test]
fn a_child_too_small_to_walk_takes_no_place() {
    let mut s = people(2, spring(), true);
    one_hearth(&mut s, &[0, 1]);
    let baby = child_of(&mut s, 0, 1, 0);
    assert!(!can_walk(&s.config, &s.foragers[baby]));
    give_shelter(&mut s, 0, 2);
    assert!([0, 1, baby].iter().all(|&id| hut_over(&s, id).is_some()));
    // A child on their own feet needs a place, and gets it before a grown person does.
    let mut s = people(2, spring(), true);
    one_hearth(&mut s, &[0, 1]);
    let child = child_of(&mut s, 0, 1, 8);
    give_shelter(&mut s, 0, 2);
    let under: Vec<bool> = [0, 1, child]
        .iter()
        .map(|&id| hut_over(&s, id).is_some())
        .collect();
    assert_eq!(under, [true, false, true]);
}

#[test]
fn someone_alone_builds_a_shelter_for_one() {
    let mut s = people(1, spring(), false);
    assert_eq!(s.foragers[0].group_id, None);
    run(&mut s, 12 * HOUR);
    assert_eq!(s.huts.len(), 1, "one shelter");
    assert_eq!(s.huts[0].sleeps, 1);
    assert!(s.huts[0].leaves.0 > 0, "with leaves on it");
    assert_eq!(hut_over(&s, 0), Some(0));
    books_balance(&s);
}

/// [`people`] who have not thought of a shelter yet, and never will of themselves.
fn unknowing(count: i32, in_camp: bool) -> ValleyState {
    let mut s = people(count, spring(), in_camp);
    s.config.idea_lean_to_per_mille = PerMille(0);
    for p in &mut s.foragers {
        p.shelter_lore.lean_to = false;
    }
    s
}

#[test]
fn founders_know_nothing_of_shelters() {
    let s = create_valley(ValleyConfig::default()).expect("create valley");
    assert!(s.foragers.iter().all(|p| !knows_lean_to(p)));
}

#[test]
fn nobody_builds_what_they_have_not_thought_of() {
    let mut s = unknowing(1, false);
    run(&mut s, 12 * HOUR);
    assert!(s.huts.is_empty());
}

#[test]
fn the_idea_of_a_shelter_comes_after_a_night_in_the_open() {
    let mut s = unknowing(1, false);
    s.config.idea_lean_to_per_mille = PerMille(1_000);
    run(&mut s, 8 * HOUR);
    assert!(!knows_lean_to(&s.foragers[0]), "not by day");
    let events = run(&mut s, 24 * HOUR);
    assert!(knows_lean_to(&s.foragers[0]));
    let thoughts = |e: &&ValleyEvent| matches!(e, ValleyEvent::ShelterIdea(_));
    assert_eq!(events.iter().filter(thoughts).count(), 1);
}

#[test]
fn whoever_passes_a_shelter_sees_how_it_is_made() {
    let mut s = unknowing(3, true);
    give_shelter(&mut s, 0, 1);
    let at = s.huts[0].position;
    let away = |cm: i32| PointCm::new(Cm(at.x.0 + cm), at.y);
    notice_shelters(&mut s, 1, &[(away(6_000), 0), (away(3_000), 60_000)]);
    assert!(!knows_lean_to(&s.foragers[1]), "too far off to see");
    notice_shelters(&mut s, 1, &[(away(6_000), 0), (away(500), 60_000)]);
    assert!(knows_lean_to(&s.foragers[1]));
    let child = child_of(&mut s, 0, 1, 6);
    notice_shelters(&mut s, child, &[(away(6_000), 0), (away(500), 60_000)]);
    assert!(
        !knows_lean_to(&s.foragers[child]),
        "a child learns it later"
    );
}

#[test]
fn whoever_works_on_a_shelter_is_shown_how() {
    let mut s = people(2, spring(), true);
    one_hearth(&mut s, &[0, 1]);
    s.config.idea_lean_to_per_mille = PerMille(0);
    s.foragers[1].shelter_lore.lean_to = false;
    run(&mut s, 12 * HOUR);
    assert_eq!(s.huts[0].builder_id, 0, "only one of them could begin it");
    assert_eq!(s.huts[0].sleeps, 2);
    assert!(knows_lean_to(&s.foragers[1]));
}

#[test]
fn someone_who_comes_to_live_in_an_empty_shelter_has_a_place_in_it() {
    let mut s = people(1, spring(), false);
    let hut = give_shelter(&mut s, 0, 1);
    s.huts[hut].abandoned_minute = Some(s.minute);
    s.foragers[0].hut_id = None;
    run(&mut s, 12 * HOUR);
    assert_eq!(hut_over(&s, 0), Some(hut));
    assert_eq!(s.huts[hut].abandoned_minute, None);
    assert_eq!(
        (s.huts.len(), s.huts[hut].planned),
        (1, 1),
        "nothing to add"
    );
    books_balance(&s);
}

#[test]
fn a_full_store_leaves_time_for_a_roof_and_an_empty_one_does_not_forbid_it() {
    for stored in [500_000, 60_000] {
        let mut s = people(1, spring(), false);
        s.foragers[0].store[0].kcal = Kcal(stored);
        rebalance(&mut s);
        run(&mut s, 12 * HOUR);
        assert!(hut_over(&s, 0).is_some(), "{stored} kcal stored");
        books_balance(&s);
    }
}

#[test]
fn nobody_puts_up_a_frame_before_there_are_leaves_to_cover_it() {
    let config = ValleyConfig::flat_land();
    let mut s = people(1, run_day_of(&config, 1, 2), false);
    run(&mut s, 12 * HOUR);
    assert!(s.huts.is_empty());
}

#[test]
fn people_who_hardly_know_each_other_build_side_by_side() {
    let mut s = people(2, spring(), true);
    middling(&mut s);
    run(&mut s, 12 * HOUR);
    assert_eq!(s.foragers[0].group_id, s.foragers[1].group_id);
    assert_ne!(s.foragers[0].hearth, s.foragers[1].hearth);
    let sizes: Vec<i32> = s.huts.iter().map(|h| h.sleeps).collect();
    assert_eq!(sizes, [1, 1]);
    assert_ne!(hut_over(&s, 0), hut_over(&s, 1));
    assert!([0, 1].iter().all(|&id| hut_over(&s, id).is_some()));
    books_balance(&s);
}

#[test]
fn good_friends_put_up_one_shelter_for_two() {
    let mut s = people(2, spring(), true);
    middling(&mut s);
    friends(&mut s, 0, 1);
    run(&mut s, 12 * HOUR);
    assert_eq!(s.foragers[0].hearth, s.foragers[1].hearth);
    let sizes: Vec<i32> = s.huts.iter().map(|h| h.sleeps).collect();
    assert_eq!(sizes, [2]);
    assert!([0, 1].iter().all(|&id| hut_over(&s, id) == Some(0)));
    books_balance(&s);
}

#[test]
fn a_shy_friend_keeps_a_roof_of_their_own() {
    let mut s = people(2, spring(), true);
    middling(&mut s);
    friends(&mut s, 0, 1);
    s.foragers[1].nature.traits.extraversion = -3_000;
    run(&mut s, 12 * HOUR);
    assert_ne!(s.foragers[0].hearth, s.foragers[1].hearth);
    let sizes: Vec<i32> = s.huts.iter().map(|h| h.sleeps).collect();
    assert_eq!(sizes, [1, 1]);
}

#[test]
fn a_growing_family_adds_to_its_shelter_and_sleeps_in_it_meanwhile() {
    let mut s = people(2, spring(), true);
    one_hearth(&mut s, &[0, 1]);
    give_shelter(&mut s, 0, 2);
    let child = child_of(&mut s, 0, 1, 8);
    let hearth = s.foragers[0].hearth;
    settle_places(&mut s, hearth);
    let mut half_built = false;
    for _ in 0..12 * HOUR {
        run(&mut s, 1);
        let hut = &s.huts[0];
        if hut.sleeps == 2 && hut.planned == 3 {
            half_built = true;
            assert!(hut_over(&s, 0).is_some() && hut_over(&s, child).is_some());
        }
    }
    assert!(half_built);
    assert_eq!((s.huts.len(), s.huts[0].sleeps), (1, 3));
    assert!([0, 1, child].iter().all(|&id| hut_over(&s, id) == Some(0)));
    // Only what a third place takes more went into it, or the ties would not add up.
    assert_eq!(s.huts[0].ties, hut_ties(&s.config, 3));
    assert_eq!(s.huts[0].wood, hut_wood(&s.config, 3));
    books_balance(&s);
}

#[test]
fn a_fifth_sleeper_gets_a_shelter_beside_the_first() {
    let mut s = people(5, spring(), true);
    one_hearth(&mut s, &[0, 1, 2, 3, 4]);
    give_shelter(&mut s, 0, 4);
    run(&mut s, 12 * HOUR);
    let sizes: Vec<i32> = s.huts.iter().map(|h| h.sleeps).collect();
    assert_eq!(sizes, [4, 1]);
    assert_eq!(s.huts[0].hearth, s.huts[1].hearth);
    let (a, b) = (s.huts[0].position, s.huts[1].position);
    let apart = valley_core::geometry::distance(a, b);
    assert!(apart >= Cm(300) && apart <= Cm(1_000), "{apart:?}");
    assert!((0..5).all(|id| hut_over(&s, id).is_some()));
    books_balance(&s);
}

/// Someone with a roof and nothing to do beside a camp mate who needs one.
fn builder_and_idler() -> ValleyState {
    let mut s = people(2, spring(), true);
    middling(&mut s);
    // A shy idler, so that they do not simply share.
    s.foragers[1].nature.traits.extraversion = -3_000;
    give_shelter(&mut s, 1, 1);
    s
}

#[test]
fn a_friend_helps_for_nothing_and_it_is_remembered() {
    let mut s = builder_and_idler();
    friends(&mut s, 0, 1);
    let events = run(&mut s, 12 * HOUR);
    let help = help_given(&events);
    assert!(!help.is_empty(), "nobody helped");
    assert!(help.iter().all(|h| (h.helper_id, h.builder_id) == (1, 0)));
    assert!(help.iter().all(|h| h.kcal_per_hour == 0));
    assert!(tie_of(&s.foragers[1].ties, 0).credit > 0);
    assert!(tie_of(&s.foragers[0].ties, 1).credit < 0);
    let hut = hut_over(&s, 0).expect("a roof");
    assert_eq!(s.huts[hut].builder_id, 0);
    books_balance(&s);
}

#[test]
fn someone_who_is_owed_already_helps_for_food() {
    let mut s = builder_and_idler();
    let owed = Tie {
        credit: 5_000,
        ..NO_TIE
    };
    s.foragers[1].ties.insert(0, owed);
    // Whose time is worth less than the builder's.
    s.foragers[1].skills.forage_rate = s.foragers[0].skills.forage_rate / 2;
    s.foragers[1].skills.fish_rate = 0;
    // The builder has wood enough not to buy any.
    s.foragers[0].wood.0 += 30;
    s.totals.initial_wood += 30;
    let events = run(&mut s, 12 * HOUR);
    let help = help_given(&events);
    assert!(!help.is_empty(), "nobody helped");
    assert!(help.iter().all(|h| h.kcal_per_hour > 0));
    let paid: i64 = events
        .iter()
        .filter_map(|e| match e {
            ValleyEvent::HelpPaid(paid) => Some(paid.kcal),
            _ => None,
        })
        .sum();
    assert!(paid > 0);
    // Paid work leaves nothing owed. (A flake from the builder takes a minute off the old debt.)
    assert!(tie_of(&s.foragers[1].ties, 0).credit <= 5_000);
    books_balance(&s);
}

#[test]
fn a_shelter_falls_down_in_the_end() {
    let mut s = people(1, spring(), false);
    let hut = give_shelter(&mut s, 0, 1);
    s.huts[hut].begun_minute =
        Minute(s.minute.0 - i64::from(s.config.hut_days) * MINUTES_PER_DAY + HOUR);
    run(&mut s, 18 * HOUR);
    assert_eq!((s.huts[hut].sleeps, s.huts[hut].wood), (0, Kg(0)));
    assert_eq!(hut_over(&s, 0), None);
    books_balance(&s);
}

#[test]
fn nobody_settles_on_top_of_a_shelter() {
    let mut s = create_valley(ValleyConfig {
        seed: 20_260_813,
        ..ValleyConfig::default()
    })
    .expect("create valley");
    let mut ws = ValleyWorkspace::for_valley(&s);
    for hour in 1..=6 * 24 {
        advance_valley_with_cache(&mut s, Minute(hour * 60), &mut ws);
        let up: Vec<&Hut> = s.huts.iter().filter(|h| h.stands()).collect();
        for (i, a) in up.iter().enumerate() {
            for b in &up[..i] {
                let apart = distance(a.position, b.position).0;
                assert!(
                    apart >= HUT_MIN_SPACING_FALLBACK_CM,
                    "hour {hour}: {apart} cm between {a:?} and {b:?}"
                );
            }
            for g in s.groups.iter().filter(|g| g.dissolved_minute.is_none()) {
                let apart = distance(a.position, g.flag).0;
                assert!(
                    apart >= HUT_FIRE_CLEARANCE_CM - 1,
                    "hour {hour}: a fire {apart} cm from {a:?}"
                );
            }
        }
    }
    assert!(s.huts.iter().any(|h| h.sleeps > 0));
}
