//! Roots: burdock and its like in the glades, reedmace at the water's edge. Digging thins a clump.

use crate::common::forget;
use crate::shared_land::create_valley;
use valley_core::calendar::run_day_of;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cooking::by_hand_per_hour;
use valley_core::digging::DiggingStick;
use valley_core::engine::{FishMemory, ValleyState, step_valley};
use valley_core::food::{
    FoodKind, FoodLot, carried_by_food, carried_kcal, count_eaten, keeps_hours, raw_kcal,
};
use valley_core::forager::load_of_forager;
use valley_core::geometry::distance;
use valley_core::invariants::check_valley_invariants;
use valley_core::layout::generate_layout;
use valley_core::lore::{Skill, SkillSet};
use valley_core::perception::Checked;
use valley_core::places::{PlaceStocks, PlaceTable, regrow_places};
use valley_core::store_tiers::store_ml;
use valley_core::tasks::{ActionReason, TaskKind, load_kg};
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};
use valley_core::view::PlaceKind;
use valley_core::wild_foods::dig_rate;

const ROOTS: [PlaceKind; 2] = [PlaceKind::Burdock, PlaceKind::Reedmace];

fn moraine() -> ValleyConfig {
    ValleyConfig::default().sized(Cm(200_000))
}

fn points_of(places: &PlaceTable, kind: PlaceKind) -> Vec<PointCm> {
    (0..places.count)
        .filter(|&id| places.kind[id] == kind)
        .flat_map(|id| places.plants(id))
        .map(|plant| places.plant_point(plant))
        .collect()
}

fn water_within(layout: &valley_core::layout::ValleyLayout, p: PointCm, cm: i32) -> bool {
    let water = &layout.terrain.water;
    let cell = |v: i32| (v / water.cell_cm.0).clamp(0, water.cells as i32 - 1) as usize;
    let near = || (-cm..=cm).step_by(100);
    near().any(|dx| {
        near().any(|dy| water.body[cell(p.y.0 + dy) * water.cells + cell(p.x.0 + dx)] >= 0)
    })
}

#[test]
fn burdock_grows_over_the_land_and_reedmace_only_beside_water() {
    let config = moraine();
    let layout = generate_layout(&config).expect("layout");
    let burdock = points_of(&layout.places, PlaceKind::Burdock);
    let hectares = i64::from(config.valley_size_cm.0 / 10_000).pow(2);
    let wanted = hectares * i64::from(config.wild.burdock_per_hectare);
    let grown = burdock.len() as i64;
    assert!(
        (grown - wanted).abs() * 100 <= wanted * 15,
        "{grown} of {wanted}"
    );
    let reedmace = points_of(&layout.places, PlaceKind::Reedmace);
    assert!(!reedmace.is_empty());
    assert!(reedmace.iter().all(|&p| water_within(&layout, p, 1_000)));
}

/// Adding a food must not move the trees and bushes there were.
#[test]
fn everything_that_grew_before_stays_where_it_was() {
    let config = moraine();
    let mut without = config.clone();
    without.wild.burdock_per_hectare = 0;
    without.wild.reedmace_per_mille = PerMille(0);
    let with = generate_layout(&config).expect("layout").places;
    let without = generate_layout(&without).expect("layout").places;
    for kind in ROOTS {
        assert!(points_of(&without, kind).is_empty());
    }
    for kind in [
        PlaceKind::BerryThicket,
        PlaceKind::HazelThicket,
        PlaceKind::WoodStand,
        PlaceKind::StoneOutcrop,
    ] {
        assert_eq!(
            points_of(&with, kind),
            points_of(&without, kind),
            "{kind:?}"
        );
    }
}

/// The fullest place of `kind` in a small valley, and the valley's stocks.
fn place(kind: PlaceKind) -> (ValleyConfig, std::sync::Arc<PlaceTable>, PlaceStocks, usize) {
    let config = moraine();
    let places = generate_layout(&config).expect("layout").places;
    let stocks = PlaceStocks::untouched(&config, &places);
    let id = (0..places.count)
        .filter(|&id| places.kind[id] == kind)
        .max_by_key(|&id| places.plant_count(id))
        .expect("one grows here");
    (config, places, stocks, id)
}

/// Food in a place after each of `days` nights.
fn grown(
    config: &ValleyConfig,
    places: &PlaceTable,
    stocks: &mut PlaceStocks,
    id: usize,
    days: i64,
) -> i32 {
    for day in 1..=days {
        regrow_places(config, places, stocks, Minute(day * MINUTES_PER_DAY), None);
    }
    assert!(stocks.mismatches(config, places).is_empty());
    stocks.food_stock[id]
}

#[test]
fn roots_stand_in_the_ground_all_year_and_do_not_grow_beyond_what_there_is_room_for() {
    for kind in ROOTS {
        let (config, places, mut stocks, id) = place(kind);
        let full = places.capacity(&config, id);
        assert!(full > 0);
        assert_eq!(
            stocks.food_stock[id], full,
            "{kind:?} is there from the start"
        );
        let year = i64::from(config.days_per_year);
        assert_eq!(grown(&config, &places, &mut stocks, id, year), full);
    }
}

#[test]
fn a_thinned_clump_grows_on_in_a_year_and_an_emptied_one_takes_many() {
    for kind in ROOTS {
        let (config, places, stocks, id) = place(kind);
        let full = places.capacity(&config, id);
        let year = i64::from(config.days_per_year);
        let after = |left: i32, years: i64| {
            let mut stocks = stocks.clone();
            stocks.set_food(&places, id, left);
            grown(&config, &places, &mut stocks, id, years * year) * 100 / full
        };
        let (thinned, dead) = (after(full / 2, 1), after(0, 1));
        assert!(
            (70..=90).contains(&thinned),
            "{kind:?}: {thinned}% after a year"
        );
        assert!((3..=8).contains(&dead), "{kind:?}: {dead}% after a year");
        let later = after(0, 4);
        assert!(
            (25..=60).contains(&later),
            "{kind:?}: {later}% after four years"
        );
    }
}

/// One person at six in the morning at their hearth on the moraine, with nothing to eat, who knows
/// the whole land. All that grows but roots is bare and the lakes are empty.
pub(crate) fn digger(per_mille: i64, skills: &[Skill]) -> ValleyState {
    let mut config = moraine().skilled();
    config.founders = 1;
    let day = run_day_of(
        &config,
        1,
        i64::from(config.days_per_year) * per_mille / 1_000,
    );
    let start = Minute(day * MINUTES_PER_DAY + 360);
    let mut s = create_valley(config).expect("create valley");
    s.minute = start;
    s.queue = WakeQueue::new();
    let places = std::sync::Arc::clone(&s.layout.places);
    for id in 0..places.count {
        if matches!(
            places.kind[id],
            PlaceKind::BerryThicket | PlaceKind::HazelThicket
        ) {
            s.stocks.set_food(&places, id, 0);
        }
    }
    for fish in &mut s.fish {
        fish.stock = 0;
    }
    s.fish_kcal = 0;
    let p = &mut s.foragers[0];
    p.memory.own_knowledge().fill_all();
    for patch in 0..places.patches.pow(2) {
        p.memory.learn_patch(&places, patch);
    }
    for skill in Skill::ALL {
        if skill != Skill::Fire && !skills.contains(&skill) {
            forget(p, skill);
        }
    }
    if !skills.contains(&Skill::DiggingStick) && p.digging_stick.take().is_some() {
        s.totals.digging_sticks.gone += 1;
    }
    p.refresh_rates(&s.config);
    p.last_wake_minute = start;
    p.position = p.hearth;
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 2_000);
    p.hungry = true;
    p.wood = Kg(20);
    s.queue
        .schedule(WakeEntry::new(start, WakePhase::Person, 0, WakeKind::End));
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    balance(&mut s);
    s
}

/// Counts what there is now as what there was at the start.
pub(crate) fn balance(s: &mut ValleyState) {
    let food: i64 = s.stocks.food_stock.iter().map(|&v| i64::from(v)).sum();
    let p = &s.foragers[0];
    s.totals.initial_kcal =
        food + s.fish_kcal + i64::from(p.energy_kcal.0) + carried_kcal(&p.store);
    s.totals.initial_wood = s
        .stocks
        .wood_stock
        .iter()
        .map(|&v| i64::from(v))
        .sum::<i64>()
        + i64::from(p.wood.0)
        + valley_core::cooking::built_wood(s);
}

pub(crate) fn hours(
    mut s: ValleyState,
    hours: i64,
    mut look: impl FnMut(&ValleyState),
) -> ValleyState {
    for _ in 0..hours * 6 {
        s = step_valley(&s, Minute(s.minute.0 + 10));
        look(&s);
        assert_eq!(check_valley_invariants(&s), Ok(()));
    }
    s
}

/// With nothing else to be had late in winter, the hungry dig roots and roast them.
#[test]
fn the_hungry_dig_roots_in_winter_and_roast_them() {
    let start = digger(950, &[]);
    let before: i64 = start.stocks.food_stock.iter().map(|&v| i64::from(v)).sum();
    let (mut digging, mut cooking) = (0, 0);
    let end = hours(start, 14, |s| {
        let p = &s.foragers[0];
        if let Some(task) = &p.task {
            let at_roots = task.kind == TaskKind::Pick
                && task
                    .place_id
                    .is_some_and(|id| ROOTS.contains(&s.layout.places.kind[id]));
            digging += i32::from(at_roots);
            cooking += i32::from(task.kind == TaskKind::Cook);
            if task.kind == TaskKind::Pick {
                assert_eq!(task.reason, ActionReason::DiggingRoots);
            }
        }
    });
    let after: i64 = end.stocks.food_stock.iter().map(|&v| i64::from(v)).sum();
    assert!(
        digging > 0 && cooking > 0,
        "dug {digging}, cooked {cooking}"
    );
    assert!(after < before);
    assert!(end.today.eaten.eaten_roots_kcal > 0);
}

/// Where others have dug everything out, whoever finds one place after another empty expects less of
/// the next, as with berries and nuts, and does not walk from place to place all day.
#[test]
fn whoever_finds_place_after_place_dug_out_stops_looking_for_roots() {
    let mut start = digger(950, &[]);
    let places = std::sync::Arc::clone(&start.layout.places);
    for id in 0..places.count {
        if ROOTS.contains(&places.kind[id]) {
            start.stocks.set_food(&places, id, 0);
        }
    }
    balance(&mut start);
    let mut walks = std::collections::BTreeSet::new();
    let end = hours(start, 10, |s| {
        if let Some(task) = &s.foragers[0].task
            && task.kind == TaskKind::Walk
            && task.reason == ActionReason::DiggingRoots
        {
            walks.insert(task.start_minute.0);
        }
    });
    let found = ROOTS.map(|kind| end.foragers[0].memory.crops[kind as usize]);
    assert!(found.iter().any(|crop| crop.places > 0 && crop.seen == 0));
    assert!(walks.len() <= 12, "set out for roots {} times", walks.len());
}

/// Roasting takes as long whatever a clump holds, so a thin one is worth more of the hour than its
/// share of a full one.
#[test]
fn the_hungry_dig_thin_clumps_that_still_pay() {
    let mut start = digger(950, &[Skill::DiggingStick]);
    let stick = DiggingStick {
        made: start.minute,
        used: 0,
    };
    if start.foragers[0].digging_stick.replace(stick).is_none() {
        start.totals.digging_sticks.made += 1;
    }
    let person = &start.foragers[0];
    let cooks = i64::from(by_hand_per_hour(&start.config));
    let digs = i64::from(dig_rate(&start.config, person, PlaceKind::Burdock));
    // Dug and roasted, an hour there brings a fifth more than it takes out of them.
    let pays = i64::from(person.nature.rates.effort_kcal_per_hour()) * 6 / 5;
    let thin = pays * cooks / (cooks - pays);
    let places = std::sync::Arc::clone(&start.layout.places);
    for id in 0..places.count {
        let kind = places.kind[id];
        if !ROOTS.contains(&kind) {
            continue;
        }
        let holds = match kind {
            PlaceKind::Burdock => {
                (i64::from(places.capacity(&start.config, id)) * thin / digs + 1) as i32
            }
            _ => 0,
        };
        start.stocks.set_food(&places, id, holds);
        let seen = Checked {
            minute: start.minute.0,
            stock: start.stocks.food_stock[id],
            logs: 0,
            leaves_gone: 0,
            fibre_gone: 0,
            birch_gone: 0,
        };
        start.foragers[0].memory.checked[kind as usize].insert(id as u32, seen);
    }
    // They have fished every lake empty.
    for fish in &start.fish {
        let bare = FishMemory {
            stock: 0,
            capacity: fish.capacity as i32,
            minute: start.minute,
        };
        start.foragers[0].fish_memory.insert(fish.body_id, bare);
    }
    balance(&mut start);
    let mut dug = false;
    hours(start, 6, |s| {
        let task = s.foragers[0].task.as_ref();
        dug |= task.is_some_and(|t| t.reason == ActionReason::DiggingRoots);
    });
    assert!(
        dug,
        "a clump that gives {thin} kcal an hour stays in the ground"
    );
}

/// Whether somebody hungry digs at place `id` in a morning of early spring, the only one with roots left
/// as far as they know, while ice lies on the lakes for which `iced` says so.
fn digs_at(mut s: ValleyState, id: usize, iced: impl Fn(i32) -> bool) -> bool {
    for lake in &mut s.sky.lakes {
        if iced(lake.body_id) {
            lake.ice_squared = 1_000 * 1_000;
        }
    }
    let places = std::sync::Arc::clone(&s.layout.places);
    for other in 0..places.count {
        if ROOTS.contains(&places.kind[other]) {
            let stock = if other == id {
                places.capacity(&s.config, id)
            } else {
                0
            };
            s.stocks.set_food(&places, other, stock);
            let seen = Checked {
                minute: s.minute.0,
                stock,
                logs: 0,
                leaves_gone: 0,
                fibre_gone: 0,
                birch_gone: 0,
            };
            s.foragers[0].memory.checked[places.kind[other] as usize].insert(other as u32, seen);
        }
    }
    balance(&mut s);
    let whole = s.stocks.food_stock[id];
    let mut dug = false;
    hours(s, 8, |s| dug |= s.stocks.food_stock[id] < whole);
    dug
}

/// The nearest place of `kind` to their home with a clump or more for which `fits` says so.
fn near_home(s: &ValleyState, kind: PlaceKind, fits: impl Fn(PointCm) -> bool) -> usize {
    let places = &s.layout.places;
    let at = |id: usize| PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
    (0..places.count)
        .filter(|&id| places.kind[id] == kind && places.plant_count(id) >= 2 && fits(at(id)))
        .min_by_key(|&id| distance(at(id), s.foragers[0].hearth))
        .expect("one grows here")
}

#[test]
fn nobody_digs_roots_out_of_frozen_ground() {
    let s = digger(10, &[Skill::DiggingStick]);
    let id = near_home(&s, PlaceKind::Burdock, |_| true);
    assert!(digs_at(s.clone(), id, |_| false), "soft ground");
    assert!(!digs_at(s, id, |_| true), "ground frozen hard");
}

#[test]
fn nobody_pulls_reedmace_from_under_the_ice() {
    let mut s = digger(10, &[]);
    // Quick hands, for whom reedmace is worth the trouble, and lakes that they have fished empty.
    let person = &mut s.foragers[0];
    person.experience[0] = 500_000_000;
    person.refresh_rates(&s.config);
    for fish in &s.fish {
        let bare = FishMemory {
            stock: 0,
            capacity: fish.capacity as i32,
            minute: s.minute,
        };
        person.fish_memory.insert(fish.body_id, bare);
    }
    let water = |p: PointCm| {
        let banks = s.nav.access_banks.iter();
        let bank = banks.min_by_key(|b| distance(b.point, p)).expect("a bank");
        (bank.body_id, distance(bank.point, p).0)
    };
    let lakes: Vec<i32> = s.sky.lakes.iter().map(|lake| lake.body_id).collect();
    let id = near_home(&s, PlaceKind::Reedmace, |p| {
        let (body, far) = water(p);
        far < 600 && lakes.contains(&body)
    });
    let places = &s.layout.places;
    let (body, _) = water(PointCm::new(Cm(places.x[id]), Cm(places.y[id])));
    assert!(digs_at(s.clone(), id, |_| false), "open water");
    assert!(digs_at(s.clone(), id, |lake| lake != body), "ice elsewhere");
    assert!(!digs_at(s.clone(), id, |lake| lake == body), "under ice");
}

#[test]
fn a_stick_digs_burdock_four_times_as_fast_as_the_hands_until_it_is_worn_out() {
    let mut s = digger(950, &[Skill::DiggingStick]);
    let config = s.config.clone();
    let rate = |s: &ValleyState, kind| dig_rate(&config, &s.foragers[0], kind);
    s.foragers[0].digging_stick = None;
    let by_hand = rate(&s, PlaceKind::Burdock);
    let in_mud = rate(&s, PlaceKind::Reedmace);
    s.foragers[0].digging_stick = Some(DiggingStick {
        made: s.minute,
        used: 0,
    });
    assert!((rate(&s, PlaceKind::Burdock) - 4 * by_hand).abs() <= 4);
    assert_eq!(rate(&s, PlaceKind::Reedmace), in_mud);
}

/// Digging with the hands is known from birth, the stick is not.
#[test]
fn nobody_is_born_with_the_digging_stick_and_who_digs_by_hand_may_think_of_it() {
    assert!(!SkillSet::of(&[Skill::Fire]).has(Skill::DiggingStick));
    assert_eq!(Skill::DiggingStick.needs(), [Skill::Fire]);
    let mut start = digger(950, &[]);
    start.config.skill_rules[Skill::DiggingStick as usize].idea_per_million = 1_000_000;
    let end = hours(start, 14, |_| {});
    assert!(end.foragers[0].knows(Skill::DiggingStick));
}

/// Whoever knows of it and lives on roots makes one, and digs with it until it is gone.
#[test]
fn someone_who_digs_makes_a_stick_for_it() {
    let start = digger(950, &[Skill::DiggingStick]);
    let made = start.totals.digging_sticks.made;
    let mut start = start;
    if start.foragers[0].digging_stick.take().is_some() {
        start.totals.digging_sticks.gone += 1;
        balance(&mut start);
    }
    let end = hours(start, 38, |_| {});
    assert!(end.totals.digging_sticks.made > made);
}

#[test]
fn roots_are_raw_until_roasted_or_dried_and_keep_two_weeks() {
    let config = ValleyConfig::default();
    let lot = |food| FoodLot::new(food, Kcal(1_440), Minute(0));
    assert!(!FoodKind::Roots.is_ready());
    assert_eq!(FoodKind::Roots.cooked(), FoodKind::CookedRoots);
    assert_eq!(FoodKind::Roots.dried(), FoodKind::DriedRoots);
    assert!(FoodKind::DriedRoots.keeps() && !FoodKind::Roots.keeps());
    assert_eq!(keeps_hours(&config, &lot(FoodKind::Roots)), 14 * 24);
    let lots = [
        lot(FoodKind::Roots),
        lot(FoodKind::CookedRoots),
        lot(FoodKind::DriedRoots),
    ];
    assert_eq!(raw_kcal(&lots), 1_440);
    let by = carried_by_food(&lots);
    assert_eq!(
        (by.roots, by.cooked_roots, by.dried_roots),
        (1_440, 1_440, 1_440)
    );
    let mut eaten = Default::default();
    count_eaten(&mut eaten, &lots[1..]);
    assert_eq!(eaten.eaten_roots_kcal, 2_880);
}

/// Everything put by takes up room, or a store could hold any amount of it.
#[test]
fn all_that_is_put_by_takes_up_room_in_the_store() {
    let config = ValleyConfig::default();
    for food in FoodKind::ALL.into_iter().filter(|food| food.keeps()) {
        let lot = FoodLot::new(food, Kcal(1_000), Minute(0));
        assert!(store_ml(&config, &[lot]) > 0, "{food:?}");
    }
}

/// A kilogram of burdock weighs a kilogram.
#[test]
fn roots_weigh_what_they_weigh() {
    let mut s = digger(950, &[]);
    let p = &mut s.foragers[0];
    p.trip_wood = Kg(0);
    p.carried = vec![FoodLot::new(
        FoodKind::Roots,
        Kcal(3 * s.config.wild.root_kcal_per_kg.0),
        s.minute,
    )];
    assert_eq!(load_kg(&s.config, &load_of_forager(p)), Kg(3));
}
