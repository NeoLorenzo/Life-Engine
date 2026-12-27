//! Stage F wake/world/engine loop and Stage E integration tests ported from
//! `archive/ts-browser-life19:src/valley/{engine,food,stores,huts,fire,ties,social}.test.ts`.

use crate::common::{forget, give_shelter};
use crate::shared_land::create_valley;
use valley_core::calendar::{last_window_start_minute, minute_of_day};
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cord::stick_load;
use valley_core::engine::{
    DeathCause, Forager, TripGoal, ValleyEvent, ValleyState, advance_valley, clone_valley,
    release_routes, step_valley,
};
use valley_core::food::{FoodKind, FoodLot, carried_kcal};
use valley_core::forager::{Good, Work, choose_work, decide_task};
use valley_core::gathering::picked;
use valley_core::invariants::check_valley_invariants;
use valley_core::leaves::Bed;
use valley_core::lore::{SKILL_RULES, Skill, SkillRule};
use valley_core::perception::Checked;
use valley_core::places::{PlaceStocks, PlaceTable};
use valley_core::stores::store_kcal;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::trade::HeardTerms;
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, Ml, PerMille, PointCm};
use valley_core::view::PlaceKind;

/// Leaves every bush bare.
fn strip_food(s: &mut ValleyState) {
    s.stocks.food.fill(0);
    s.stocks.food_stock.fill(0);
}

/// Someone who has been to every bush and found nothing.
fn knows_bare_bushes(p: &mut Forager, places: &PlaceTable, minute: i64) {
    for patch in 0..places.patches.pow(2) {
        p.memory.learn_patch(places, patch);
    }
    for (id, &kind) in places.kind.iter().enumerate() {
        if matches!(kind, PlaceKind::BerryThicket | PlaceKind::HazelThicket) {
            let bare = Checked {
                minute,
                stock: 0,
                logs: 0,
                leaves_gone: 0,
                fibre_gone: 0,
                birch_gone: 0,
            };
            p.memory.checked[kind as usize].insert(id as u32, bare);
        }
    }
}

fn flat_at(minute: i64, founders: i32, scattered: bool) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().skilled();
    cfg.founders = founders;
    cfg.scattered = scattered;
    let mut s = create_valley(cfg).expect("create flat valley");
    s.minute = Minute(minute);
    s.queue = WakeQueue::new();
    for id in 0..s.foragers.len() {
        s.foragers[id].memory.own_knowledge().fill_all();
        s.foragers[id].last_wake_minute = Minute(minute);
        s.queue.schedule(WakeEntry::new(
            Minute(minute),
            WakePhase::Person,
            id as u32,
            WakeKind::End,
        ));
    }
    let next_hour = (minute.div_euclid(60) + 1) * 60;
    s.queue.schedule(WakeEntry::new(
        Minute(next_hour),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s
}

#[test]
fn sits_up_after_dark_until_tired_then_sleeps_once_until_rested() {
    let mut s = flat_at(1_080, 1, true);
    // Up since five in the morning.
    let rested = s.foragers[0].sleep_pressure;
    s.foragers[0].sleep_pressure =
        valley_core::sleep::pressure_after(30_000, rested, 13 * 60, false);
    let up = step_valley(&s, Minute(1_081));
    let task = up.foragers[0].task.as_ref().expect("an evening");
    // They have no wood for a fire.
    assert_eq!(task.reason, ActionReason::RestingAtHome);
    let drops_off = task.end_minute;
    assert!(drops_off.0 > 1_080 + 60, "{drops_off:?}");

    let asleep = step_valley(&up, drops_off);
    let task = asleep.foragers[0].task.as_ref().expect("sleep task");
    assert_eq!(task.kind, TaskKind::Sleep);
    let wakes = task.end_minute;
    assert!((6 * 60..10 * 60).contains(&(wakes.0 - drops_off.0)));
    let night = step_valley(&asleep, Minute(wakes.0 - 1));
    assert_eq!(night.foragers[0].task, asleep.foragers[0].task);
    let morning = step_valley(&night, wakes);
    let task = morning.foragers[0].task.as_ref().expect("a morning task");
    assert_ne!(task.kind, TaskKind::Sleep);
}

#[test]
fn someone_woken_in_the_night_goes_back_to_sleep() {
    let mut s = flat_at(1_440, 1, true);
    s.foragers[0].sleep_pressure = valley_core::sleep::FULL / 3;
    s.foragers[0].short_of_sleep = true;
    let woken = step_valley(&s, Minute(1_441));
    assert_eq!(
        woken.foragers[0].task.as_ref().unwrap().kind,
        TaskKind::Sleep
    );
    // The same tiredness does not put someone to sleep who has slept their fill.
    s.foragers[0].short_of_sleep = false;
    let rested = step_valley(&s, Minute(1_441));
    assert_eq!(
        rested.foragers[0].task.as_ref().unwrap().reason,
        ActionReason::RestingAtHome
    );
}

#[test]
fn walks_home_as_one_task_and_arrives_at_recorded_minute() {
    let mut s = flat_at(1_080, 1, true);
    let home = s.foragers[0].hearth;
    s.foragers[0].position = PointCm::new(Cm(home.x.0 - 20_000), home.y);
    let walking = step_valley(&s, Minute(1_081));
    let task = walking.foragers[0].task.as_ref().expect("walk task");
    assert_eq!(task.kind, TaskKind::Walk);
    let end = task.end_minute;
    let arrived = step_valley(&walking, end);
    assert_eq!(arrived.foragers[0].position, home);
    assert!(arrived.last_interval.iter().any(|e| matches!(
        e,
        ValleyEvent::TaskEnd(t) if t.minute == end && t.forager_id == 0
    )));
}

#[test]
fn midnight_regrowth_leaves_person_queue_entries_unchanged() {
    let s = step_valley(&flat_at(1_080, 1, true), Minute(1_439));
    let pending: Vec<WakeEntry> = s.queue.entries_of(0);
    let after = step_valley(&s, Minute(1_440));
    let pending_after: Vec<WakeEntry> = after.queue.entries_of(0);
    assert_eq!(pending_after, pending);
}

#[test]
fn interval_partitioning_matches_single_minute_steps_and_preserves_input() {
    let mut cfg = ValleyConfig::flat_land().skilled();
    cfg.founders = 2;
    cfg.scattered = false;
    let mut state = create_valley(cfg).expect("create valley");
    for p in &mut state.foragers {
        p.wood = Kg(36);
        p.stone = 1;
        p.memory.own_knowledge().fill_all();
    }
    let before = clone_valley(&state);
    let mut batch = step_valley(&state, Minute(1_440));
    let mut single = clone_valley(&state);
    for minute in 1..=1_440 {
        single = step_valley(&single, Minute(minute));
    }
    batch.last_interval.clear();
    single.last_interval.clear();
    release_routes(&mut batch);
    release_routes(&mut single);
    assert_eq!(batch.minute, single.minute);
    assert_eq!(batch.totals, single.totals);
    assert_eq!(batch.stocks.food_stock, single.stocks.food_stock);
    assert_eq!(batch.stocks.wood_stock, single.stocks.wood_stock);
    assert_eq!(batch.stocks.log_stock, single.stocks.log_stock);
    assert_eq!(batch.stocks.stone_stock, single.stocks.stone_stock);
    assert_eq!(batch.groups, single.groups);
    assert_eq!(batch.huts, single.huts);
    assert_eq!(batch.foragers, single.foragers);
    assert_eq!(batch.today, single.today);
    assert_eq!(batch.days, single.days);
    assert_eq!(state.minute, before.minute);
    assert_eq!(state.foragers, before.foragers);
}

#[test]
fn advance_valley_in_place_equals_step_valley_and_frees_old_routes() {
    let mut cfg = ValleyConfig::flat_land().skilled();
    let mut owned = create_valley(cfg).expect("create valley");
    let mut stepped = clone_valley(&owned);
    for minute in [1, 60, 61, 600, 1_440, 2_000, 2_880] {
        advance_valley(&mut owned, Minute(minute));
        stepped = step_valley(&stepped, Minute(minute));
        assert_eq!(owned.minute, stepped.minute);
        assert_eq!(owned.totals, stepped.totals);
        assert_eq!(owned.foragers, stepped.foragers);
        assert_eq!(owned.days, stepped.days);
    }
    // Second call at same minute releases routes from completed walks.
    advance_valley(&mut owned, Minute(2_880));
    let lowest = owned
        .foragers
        .iter()
        .filter_map(|p| {
            p.task.as_ref().and_then(|t| {
                matches!(t.kind, TaskKind::Walk | TaskKind::Carried)
                    .then_some(t.route_id)
                    .flatten()
            })
        })
        .min()
        .unwrap_or(owned.next_route_id);
    assert!(lowest > 0);
    for &id in owned.routes.keys() {
        assert!(id >= lowest);
    }
    cfg = owned.config.clone();
    assert_eq!(cfg.validate(), Ok(()));
    assert_eq!(check_valley_invariants(&owned), Ok(()));
}

#[test]
fn two_pickers_cannot_overdraw_a_thicket_and_full_wood_load_heads_home() {
    let mut cfg = ValleyConfig::flat_land().skilled();
    cfg.founders = 2;
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(600);
    s.queue = WakeQueue::new();
    strip_food(&mut s);
    let places = s.layout.places.clone();
    let bushes = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::BerryThicket)
        .max_by_key(|&id| places.plant_count(id))
        .expect("berries");
    let ripe = places.capacity(&s.config, bushes);
    s.stocks.set_food(&places, bushes, ripe);
    let pos0 = PointCm::new(Cm(places.x[bushes]), Cm(places.y[bushes]));
    for id in 0..2 {
        let p = &mut s.foragers[id];
        p.position = pos0;
        p.hearth = pos0;
        p.energy_kcal = Kcal(63_000);
        p.hungry = true;
        knows_bare_bushes(p, &places, 600);
        p.memory.own_knowledge().fill_all();
        s.queue.schedule(WakeEntry::new(
            Minute(600),
            WakePhase::Person,
            id as u32,
            WakeKind::End,
        ));
    }
    let next = step_valley(&s, Minute(900));
    assert_eq!(next.stocks.food_stock[bushes], 0);
    assert_eq!(next.totals.gathered_kcal, i64::from(ripe));

    let mut w = flat_at(600, 1, true);
    let home = w.foragers[0].hearth;
    w.foragers[0].position = PointCm::new(Cm(home.x.0 - 20_000), home.y);
    let cap = w.foragers[0].nature.load_capacity_kg;
    w.foragers[0].wood = cap;
    w.foragers[0].trip_wood = cap;
    w.foragers[0].hungry = false;
    let w_next = step_valley(&w, Minute(601));
    let wt = w_next.foragers[0].task.as_ref().expect("walk task");
    assert_eq!(wt.kind, TaskKind::Walk);
    assert_eq!(wt.reason, ActionReason::TakingALoadHome);

    // Stops counting trip_wood once home.
    let mut at_home = flat_at(600, 1, true);
    at_home.foragers[0].trip_wood = Kg(10);
    at_home.foragers[0].wood = Kg(10);
    assert_eq!(
        step_valley(&at_home, Minute(601)).foragers[0].trip_wood,
        Kg::ZERO
    );
}

#[test]
fn first_day_bodies_and_meals_match_at_8_and_365_days_per_year() {
    // Nor are there roots: how many there are depends on the length of the year.
    let mut wild = ValleyConfig::default().wild;
    wild.burdock_per_hectare = 0;
    wild.reedmace_per_mille = PerMille::ZERO;
    let run = |dpy: i32| {
        let cfg = ValleyConfig {
            founders: 8,
            days_per_year: dpy,
            wild: wild.clone(),
            berry_kcal_per_year: Kcal::ZERO,
            hazel_kcal_per_year: Kcal::ZERO,
            // Fallen wood and lake fish hold a year's share too; hold them equal across year lengths.
            tree_wood_kg: Kg(16 * 365 / dpy),
            fish_kg_per_hectare: 80 * 365 / dpy,
            fish_kcal_per_kg: Kcal(1_000),
            // Nor is fish worth drying: how much people store depends on the length of the winter.
            dried_fish_shelf_life_per_mille: PerMille(1),
            // Nor is the weather the same: a year of 8 days runs through its seasons at once.
            weather: false,
            // A year of 8 days starts on a slightly different date, with a slightly longer day and
            // trees that may be in leaf already.
            daylight_swing_per_mille: PerMille::ZERO,
            leaf_kg_per_year: Kg::ZERO,
            // Nor is there bracken, which has seasons too.
            bracken: valley_core::bracken::BrackenRules {
                clumps_per_hectare: 0,
                ..Default::default()
            },
            // An hour brings more ideas in a short year.
            trap_idea_per_million: 0,
            skill_rules: SKILL_RULES.map(|rule| SkillRule {
                idea_per_million: 0,
                ..rule
            }),
            ..ValleyConfig::default().skilled()
        };
        let mut start = create_valley(cfg).expect("create valley");
        for p in &mut start.foragers {
            // Shelters last a share of the year, and bark for a closed one peels only in its season.
            forget(p, Skill::LeanTo);
            forget(p, Skill::BarkHut);
            forget(p, Skill::PostHouse);
        }
        step_valley(&start, Minute(1_440))
    };
    let r8 = run(8);
    let r365 = run(365);
    assert_eq!(r8.foragers.len(), r365.foragers.len());
    for (a, b) in r8.foragers.iter().zip(r365.foragers.iter()) {
        assert_eq!(a.energy_kcal, b.energy_kcal);
        assert_eq!(a.energy_remainder, b.energy_remainder);
        assert_eq!(a.energy_time_remainder, b.energy_time_remainder);
        assert_eq!(a.water_deficit_ml, b.water_deficit_ml);
        assert_eq!(a.water_base_remainder, b.water_base_remainder);
        assert_eq!(a.water_activity_remainder, b.water_activity_remainder);
        assert_eq!(a.carried, b.carried);
    }
}

#[test]
fn eight_canonical_founders_survive_thirty_days_with_conservation_invariants() {
    let cfg = ValleyConfig {
        founders: 8,
        ..ValleyConfig::default().skilled()
    };
    let init = create_valley(cfg).expect("create canonical valley");
    assert_eq!(check_valley_invariants(&init), Ok(()));
    let state = step_valley(&init, Minute(30 * MINUTES_PER_DAY));
    let dehydrated: Vec<usize> = state
        .foragers
        .iter()
        .filter(|p| p.death_causes.contains(&DeathCause::Dehydration))
        .map(|p| p.id)
        .collect();
    assert_eq!(dehydrated, Vec::<usize>::new());
    assert!(state.foragers.iter().all(|p| p.alive));
    assert_eq!(check_valley_invariants(&state), Ok(()));
}

/// Someone who is not hungry, by a full hazel in the nut season, with a roof and enough wood.
fn beside_a_hazel() -> ValleyState {
    let mut s = flat_at(600, 1, true);
    let hazel_id = (0..s.layout.places.count)
        .find(|&id| s.layout.places.kind[id] == PlaceKind::HazelThicket)
        .expect("hazel thicket");
    let pos = PointCm::new(
        Cm(s.layout.places.x[hazel_id]),
        Cm(s.layout.places.y[hazel_id]),
    );
    let year_min = i64::from(s.config.days_per_year) * MINUTES_PER_DAY;
    let mut nut_start = last_window_start_minute(&s.config, s.config.nut_season, s.minute);
    while nut_start.0 < 0 {
        nut_start = Minute(nut_start.0 + year_min);
    }
    s.minute = Minute(nut_start.0 + 600);
    s.queue = WakeQueue::new();
    s.queue.schedule(WakeEntry::new(
        s.minute,
        WakePhase::Person,
        0,
        WakeKind::End,
    ));
    s.queue.schedule(WakeEntry::new(
        Minute(s.minute.0 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    let places = s.layout.places.clone();
    s.stocks = PlaceStocks::full(&s.config, &places);
    let p = &mut s.foragers[0];
    p.position = pos;
    p.energy_kcal = p.nature.reserve_max_kcal;
    p.hungry = false;
    p.wood = Kg(20);
    p.short_of_wood = false;
    // Picking leaves for a bed would come first.
    p.bed = Bed {
        at: p.hearth,
        leaves: s.config.bed_leaves,
        bracken: Kg(0),
    };
    p.memory
        .learn_patch(&places, places.patch[hazel_id] as usize);
    // So would a roof.
    give_shelter(&mut s, 0, 1);
    s
}

/// Kcal an hour that they pick for the store, and that they pick to eat when hungry.
fn picks_for_store_and_to_eat(s: &ValleyState) -> (i64, i64) {
    let rate = |s: &ValleyState, kind| {
        let s = step_valley(s, Minute(s.minute.0 + 1));
        let task = s.foragers[0].task.as_ref().unwrap();
        assert_eq!(task.kind, kind);
        i64::from(task.production_per_hour)
    };
    let mut hungry = s.clone();
    let p = &mut hungry.foragers[0];
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 500);
    p.hungry = true;
    (rate(s, TaskKind::Store), rate(&hungry, TaskKind::Nuts))
}

#[test]
fn whoever_eats_nuts_while_picking_for_the_store_cracks_them_first() {
    // What they pick in the ten minutes after eating `kcal` out of their hands.
    let picks_after = |kcal: i32| {
        let mut s = beside_a_hazel();
        let p = &mut s.foragers[0];
        p.store_trip = true;
        p.energy_kcal.0 -= kcal;
        p.carried = vec![FoodLot::new(FoodKind::Nuts, Kcal(1_000), s.minute)];
        let s = step_valley(&s, Minute(s.minute.0 + 1));
        let p = &s.foragers[0];
        assert_eq!(carried_kcal(&p.carried), 1_000 - i64::from(kcal));
        let task = p.task.as_ref().unwrap();
        assert_eq!(task.kind, TaskKind::Store);
        let end = Minute(s.minute.0 + 10);
        let has: i64 = (picked(&s, 0, end).iter())
            .map(|share| i64::from(share.takes))
            .sum();
        (has, i64::from(task.production_per_hour))
    };
    let (fed, rate) = picks_after(0);
    let (ate, _) = picks_after(600);
    // 600 kcal of nuts take a tenth of an hour to crack.
    assert!(
        (fed - ate - rate / 10).abs() <= 1,
        "{fed}, then {ate} at {rate} an hour"
    );
}

#[test]
fn what_is_left_to_crack_takes_as_long_whatever_they_pick_next() {
    let mut s = beside_a_hazel();
    let p = &mut s.foragers[0];
    p.store_trip = true;
    p.energy_kcal.0 -= 600;
    p.carried = vec![FoodLot::new(FoodKind::Nuts, Kcal(600), s.minute)];
    let mut s = step_valley(&s, Minute(s.minute.0 + 1));
    let p = &mut s.foragers[0];
    assert_eq!(carried_kcal(&p.carried), 0);
    // Halfway through the six minutes that those nuts take to crack they begin to pick for themselves.
    let task = p.task.as_mut().unwrap();
    assert_eq!(task.kind, TaskKind::Store);
    let (stop, fast) = (Minute(task.start_minute.0 + 3), task.production_per_hour);
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 500);
    task.start_energy_kcal = p.energy_kcal;
    p.hungry = true;
    s.queue.schedule(WakeEntry::new(
        stop,
        WakePhase::Person,
        0,
        WakeKind::Threshold,
    ));
    let s = step_valley(&s, stop);
    let task = s.foragers[0].task.as_ref().unwrap();
    assert_eq!((task.kind, task.start_minute), (TaskKind::Nuts, stop));
    let rate = i64::from(task.production_per_hour);
    assert!(rate < i64::from(fast) * 3 / 4, "{rate} after {fast}");
    let has: i64 = (picked(&s, 0, Minute(stop.0 + 10)).iter())
        .map(|share| i64::from(share.takes))
        .sum();
    assert!((has - rate * 7 / 60).abs() <= 1, "{has} at {rate} an hour");
}

#[test]
fn a_thin_bush_slows_the_picking_of_nuts_and_not_the_cracking() {
    let full = beside_a_hazel();
    let mut thin = full.clone();
    let places = thin.layout.places.clone();
    for id in (0..places.count).filter(|&id| places.kind[id] == PlaceKind::HazelThicket) {
        thin.stocks.food_stock[id] = 0;
        for plant in places.plants(id) {
            thin.stocks.food[plant] /= 5;
            thin.stocks.food_stock[id] += thin.stocks.food[plant];
        }
    }
    // Seconds that cracking adds to each Mcal.
    let cracking = |(store, eat): (i64, i64)| 3_600_000 / eat - 3_600_000 / store;
    let (full, thin) = (
        picks_for_store_and_to_eat(&full),
        picks_for_store_and_to_eat(&thin),
    );
    assert!(thin.0 < full.0 / 2, "{thin:?} against {full:?}");
    let (many, few) = (cracking(full), cracking(thin));
    assert!(
        (many - few).abs() <= 5,
        "{few} s against {many} s: {thin:?}, {full:?}"
    );
}

#[test]
fn stores_gather_eat_and_spoil_in_full_engine_loop() {
    let mut s = beside_a_hazel();
    let home = s.foragers[0].hearth;

    let gathered = step_valley(&s, Minute(s.minute.0 + 1));
    assert_eq!(
        gathered.foragers[0].task.as_ref().map(|t| t.kind),
        Some(TaskKind::Store)
    );
    // Nuts for the store are cracked when they are eaten, so picking them is quicker than picking
    // and cracking, by just the time that the cracking takes at home.
    let person = &gathered.foragers[0];
    let picks = i64::from(person.task.as_ref().unwrap().production_per_hour);
    let whole = i64::from(s.config.nut_kcal_per_hour.0);
    let cracks = i64::from(s.config.store_kcal_per_hour.0);
    let shelled = i64::from(person.skills.nut_rate);
    assert!(
        (picks * (cracks - whole) - shelled * cracks).abs() < cracks,
        "{picks} kcal an hour for the store, {shelled} to eat"
    );
    // Whoever eats them there cracks them there.
    s.foragers[0].energy_kcal = Kcal(s.foragers[0].nature.hungry_below_kcal.0 - 500);
    s.foragers[0].hungry = true;
    let hungry = step_valley(&s, Minute(s.minute.0 + 1));
    let task = hungry.foragers[0].task.as_ref().unwrap();
    assert_eq!(task.kind, TaskKind::Nuts);
    assert_eq!(i64::from(task.production_per_hour), shelled);
    // Eat from store when hungry with no fresh food worth working.
    let mut e = flat_at(600, 1, true);
    strip_food(&mut e);
    let places = e.layout.places.clone();
    knows_bare_bushes(&mut e.foragers[0], &places, 600);
    e.foragers[0].store = vec![FoodLot::new(FoodKind::Nuts, Kcal(5_000), Minute(500))];
    e.foragers[0].position = home;
    e.foragers[0].hearth = home;
    e.foragers[0].energy_kcal = Kcal(e.foragers[0].nature.hungry_below_kcal.0 - 500);
    e.foragers[0].hungry = true;
    let ate = step_valley(&e, Minute(660));
    assert!(store_kcal(&ate.foragers[0].store) < 5_000);
    // Spoil stored nuts after shelf life.
    let nut_shelf_days = valley_core::food::shelf_life_of(&e.config, FoodKind::Nuts);
    let spoils_at = Minute(500 + i64::from(nut_shelf_days) * MINUTES_PER_DAY);
    let midnight = Minute((spoils_at.0.div_euclid(MINUTES_PER_DAY) + 1) * MINUTES_PER_DAY);
    let mut sp = flat_at(midnight.0 - 60, 1, true);
    sp.foragers[0].store = vec![FoodLot::new(FoodKind::Nuts, Kcal(1_000), Minute(500))];
    let spoiled = step_valley(&sp, midnight);
    assert_eq!(store_kcal(&spoiled.foragers[0].store), 0);
    assert!(
        spoiled.today.store_spoiled_kcal > 0
            || spoiled.days.last().unwrap().store_spoiled_kcal == 1_000
    );
}

#[test]
fn fires_groups_and_swaps_integrate_cleanly_in_engine_loop() {
    // Shared campfire burns wood hourly at night and changes sleep rate without hourly person wake-ups.
    let mut s = flat_at(1_200, 2, false);
    s.groups[0].fire_wood = Kg(1);
    s.groups[0].fire_lit = false;
    for person in &mut s.foragers {
        person.sleep_pressure = valley_core::sleep::FULL;
    }
    s.queue = WakeQueue::new();
    s.queue.schedule(WakeEntry::new(
        Minute(1_200),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    for id in 0..2 {
        s.queue.schedule(WakeEntry::new(
            Minute(1_200),
            WakePhase::Person,
            id,
            WakeKind::End,
        ));
    }
    let after = step_valley(&s, Minute(1_261));
    assert_eq!(after.groups[0].fire_wood, Kg::ZERO);
    assert!(!after.groups[0].fire_lit);
    assert!(
        after
            .last_interval
            .iter()
            .any(|e| matches!(e, ValleyEvent::RateChange(_)))
    );
    assert!(minute_of_day(after.minute) == 1_261);

    // Group founding without moving either person.
    let mut g = flat_at(600, 2, true);
    let p0 = g.foragers[0].position;
    g.foragers[1].position = p0;
    g.foragers[1].hearth = p0;
    let founded = step_valley(&g, Minute(601));
    assert_eq!(founded.groups.len(), 1);
    assert!(founded.last_interval.iter().any(|e| matches!(
        e,
        ValleyEvent::GroupFounded(f) if f.founder_ids == [0, 1] && f.flag == p0
    )));
    assert!(founded.last_interval.iter().any(|e| matches!(
        e,
        ValleyEvent::TaskStart(ts) if ts.forager_id == 0 && ts.minute == Minute(600) && ts.position == p0
    )));

    // Dissolution on death returns fire wood to sole survivor.
    let mut d = flat_at(600, 2, false);
    d.groups[0].fire_wood = Kg(7);
    let survivor_wood_before = d.foragers[1].wood;
    d.foragers[0].energy_kcal = Kcal(0);
    let dissolved = step_valley(&d, Minute(601));
    assert!(!dissolved.foragers[0].alive);
    assert!(dissolved.groups[0].dissolved_minute.is_some());
    // They may also have picked up sticks of their own in that minute.
    let picked_up = (dissolved.totals.gathered_wood - d.totals.gathered_wood) as i32;
    assert_eq!(
        dissolved.foragers[1].wood.0,
        survivor_wood_before.0 + 7 + picked_up
    );

    // Swap conserves wood and timestamped food and wakes counterparty same minute.
    let mut sw = flat_at(600, 2, false);
    let shared = sw.foragers[0].position;
    sw.foragers[1].position = shared;
    sw.foragers[0].wood = Kg(20);
    sw.foragers[0].energy_kcal = Kcal(sw.foragers[0].nature.hungry_below_kcal.0 - 500);
    sw.foragers[0].hungry = true;
    sw.foragers[0].skills.forage_rate = 300;
    sw.foragers[0].skills.wood_rate = 6;
    sw.foragers[1].wood = Kg(0);
    sw.foragers[1].short_of_wood = true;
    sw.foragers[1].energy_kcal = sw.foragers[1].nature.reserve_max_kcal;
    sw.foragers[1].carried = vec![FoodLot::new(FoodKind::Berries, Kcal(2_000), Minute(550))];
    sw.foragers[1].skills.forage_rate = 800;
    sw.foragers[1].skills.wood_rate = 2;
    let total_wood = sw.foragers[0].wood.0 + sw.foragers[1].wood.0 + sw.groups[0].fire_wood.0;
    let total_carried =
        carried_kcal(&sw.foragers[0].carried) + carried_kcal(&sw.foragers[1].carried);
    let swapped = step_valley(&sw, Minute(601));
    assert_eq!(
        swapped.foragers[0].wood.0 + swapped.foragers[1].wood.0 + swapped.groups[0].fire_wood.0,
        total_wood
    );
    let after_kcal = swapped.foragers[0].energy_kcal.0
        + swapped.foragers[1].energy_kcal.0
        + carried_kcal(&swapped.foragers[0].carried) as i32
        + carried_kcal(&swapped.foragers[1].carried) as i32
        + swapped.totals.metabolized_kcal as i32;
    let before_kcal = sw.foragers[0].energy_kcal.0
        + sw.foragers[1].energy_kcal.0
        + total_carried as i32
        + sw.totals.metabolized_kcal as i32;
    assert_eq!(after_kcal, before_kcal);
    // Keep unused Ml import honest via explicit dehydration check.
    assert!(swapped.foragers[1].water_deficit_ml >= Ml::ZERO);
}

#[test]
fn hungry_person_eats_their_own_store_before_trading_wood_for_food() {
    let mut s = flat_at(600, 2, false);
    strip_food(&mut s);
    let places = s.layout.places.clone();
    let p = &mut s.foragers[0];
    knows_bare_bushes(p, &places, 600);
    p.position = p.hearth;
    p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(60_000), Minute(500))];
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 500);
    p.hungry = true;
    p.wood = p.nature.wood_stock_target;
    // Wood sells for far more food than this person could pick in the same time.
    p.heard_terms = Some(HeardTerms {
        kcal_per_wood: 1_000,
        minute: Minute(590),
    });
    assert_eq!(
        decide_task(&s.local_view_of(0, Minute(600))).kind,
        TaskKind::EatStore
    );
    // A trade trip already under way is dropped for the food at home too.
    s.foragers[0].trip = Some(TripGoal {
        goal_spare_wood: 200,
    });
    assert_eq!(
        decide_task(&s.local_view_of(0, Minute(600))).kind,
        TaskKind::EatStore
    );
    // Without a store, selling wood is still the better way to eat.
    s.foragers[0].store.clear();
    assert!(matches!(
        choose_work(
            &s.config,
            &s.foragers[0],
            0,
            s.foragers[0].nature.wood_stock_target,
            Minute(600)
        ),
        Work::Do {
            good: Good::Wood,
            for_trade: true,
            ..
        }
    ));
}

/// The spare wood of someone hungry who knows what it sells for is their way to food, so it does not
/// go on the fire of the camp each time they come home.
#[test]
fn whoever_means_to_sell_wood_for_food_keeps_it_off_the_fire() {
    let given = |hungry: bool| {
        let mut s = flat_at(600, 2, false);
        s.groups[0].fire_wood = Kg(10_000);
        let p = &mut s.foragers[0];
        let spare = p.nature.wood_stock_target.0 + 10;
        p.wood = Kg(spare);
        p.store.clear();
        if hungry {
            p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 500);
        }
        p.hungry = hungry;
        p.heard_terms = Some(HeardTerms {
            kcal_per_wood: 1_000,
            minute: Minute(590),
        });
        let after = step_valley(&s, Minute(601));
        after.foragers[0].fire_given
    };
    assert_eq!(given(true), 0);
    assert_eq!(given(false), 10);
}

/// Nobody hauls wood for sale all day: they fetch one load, and go for food until that is sold.
#[test]
fn whoever_means_to_sell_wood_fetches_one_load_of_it() {
    let mut s = flat_at(600, 2, false);
    let load = stick_load(&s.config, &s.foragers[0]).0;
    let target = s.foragers[0].nature.wood_stock_target;
    let p = &mut s.foragers[0];
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 500);
    p.hungry = true;
    p.trip = None;
    p.skills.forage_rate = 1;
    p.heard_terms = Some(HeardTerms {
        kcal_per_wood: 10,
        minute: Minute(590),
    });
    let mut work = |spare: i32| {
        s.foragers[0].wood = Kg(target.0 + spare);
        let work = choose_work(&s.config, &s.foragers[0], 0, target, Minute(600));
        if let Work::Do { trip, .. } = work {
            s.foragers[0].trip = trip;
        }
        matches!(
            work,
            Work::Do {
                good: Good::Wood,
                ..
            }
        )
    };
    assert!(work(0));
    assert!(work(load - 1));
    assert!(!work(load));
    assert!(!work(load));
}

#[test]
fn hungry_cautious_person_tries_untried_water_when_it_could_feed_them() {
    let config = ValleyConfig {
        founders: 1,
        ..ValleyConfig::default().skilled()
    };
    let mut s = create_valley(config).expect("create valley");
    let p = &mut s.foragers[0];
    p.memory.own_knowledge().fill_all();
    for &bank in &s.nav.access_banks {
        p.memory.known_banks.learn_in(&s.nav, bank);
    }
    p.nature.expected_stock_per_mille = PerMille(s.config.openness_expect_rule.low);
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 500);
    p.hungry = true;
    assert!(p.fish_memory.is_empty());
    assert!(
        p.skills.fish_rate > p.nature.rates.pick_kcal_per_hour.0,
        "full water would feed them"
    );
    let choice = decide_task(&s.local_view_of(0, Minute(600)));
    assert_eq!(choice.reason, ActionReason::Fishing);
}

#[test]
fn hungry_person_does_not_fish_in_puddles() {
    let config = ValleyConfig {
        founders: 1,
        ..ValleyConfig::default().skilled()
    };
    let mut s = create_valley(config).expect("create valley");
    let puddles: Vec<i32> = s
        .fish
        .iter()
        .filter(|f| f.capacity == 0)
        .map(|f| f.body_id)
        .collect();
    assert!(!puddles.is_empty());
    let p = &mut s.foragers[0];
    p.memory.known_banks.clear();
    p.memory.own_knowledge().fill_all();
    for &bank in &s.nav.access_banks {
        if puddles.binary_search(&bank.body_id).is_ok() {
            p.memory.known_banks.learn_in(&s.nav, bank);
        }
    }
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 500);
    p.hungry = true;
    let choice = decide_task(&s.local_view_of(0, Minute(600)));
    assert_ne!(choice.reason, ActionReason::Fishing);
}
