//! What people tie and cut with: nobody puts up anything that needs ties without making them first.

use crate::common::forget;
use crate::shared_land::create_valley;
use valley_core::calendar::run_day_of;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cooking::Structure;
use valley_core::engine::{
    TaskEndEvent, ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache,
};
use valley_core::food::{FoodKind, FoodLot, carried_by_food, carried_kcal};
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::Skill;
use valley_core::places::TreeKind;
use valley_core::store_tiers::StoreTier;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::{Kcal, Kg, Minute, PerMille};
use valley_core::view::PlaceKind;

/// One person well fed at their hearth at six in the morning, `per_mille` through a year, who knows
/// the whole valley and has `nuts` kcal in store and plenty of wood.
fn someone(per_mille: i64, nuts: i32) -> ValleyState {
    someone_in(ValleyConfig::flat_land().skilled(), per_mille, nuts)
}

fn someone_in(mut cfg: ValleyConfig, per_mille: i64, nuts: i32) -> ValleyState {
    cfg.founders = 1;
    // Whatever they have fits, on the ground as well.
    (cfg.heap_litres, cfg.floor_litres, cfg.crib_litres) = (1_000, 1_000, 1_000);
    // There is no water on this land, so nobody gets thirsty for a day.
    cfg.thirst_body_per_mille = PerMille(80);
    cfg.urgent_thirst_body_per_mille = PerMille(90);
    let day = run_day_of(&cfg, 1, i64::from(cfg.days_per_year) * per_mille / 1_000);
    let start = Minute(day * 1_440 + 360);
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = start;
    s.queue = WakeQueue::new();
    let places = &s.layout.places;
    let p = &mut s.foragers[0];
    p.memory.own_knowledge().fill_all();
    for patch in 0..places.patches.pow(2) {
        p.memory.learn_patch(places, patch);
    }
    // A shelter would take bark and time as well.
    for shelter in [Skill::LeanTo, Skill::BarkHut, Skill::PostHouse] {
        forget(p, shelter);
    }
    p.last_wake_minute = start;
    p.position = p.hearth;
    p.energy_kcal = p.nature.reserve_max_kcal;
    p.wood = Kg(40);
    p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(nuts), start)];
    s.queue
        .schedule(WakeEntry::new(start, WakePhase::Person, 0, WakeKind::End));
    // Each hourly wake-up schedules the next one.
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    let food: i64 = s.stocks.food_stock.iter().map(|&v| i64::from(v)).sum();
    let p = &s.foragers[0];
    s.totals.initial_kcal =
        food + s.fish_kcal + i64::from(p.energy_kcal.0) + carried_kcal(&p.store);
    s.totals.initial_wood += 40;
    s
}

/// The state `hours` later and every task that ended until then.
fn after(mut s: ValleyState, hours: i64) -> (ValleyState, Vec<TaskEndEvent>) {
    s.record_events = true;
    let mut done = Vec::new();
    let mut workspace = ValleyWorkspace::new();
    for _ in 0..hours {
        let next = Minute(s.minute.0 + 60);
        advance_valley_with_cache(&mut s, next, &mut workspace);
        done.extend(s.last_interval.iter().filter_map(|e| match e {
            ValleyEvent::TaskEnd(e) => Some(e.clone()),
            _ => None,
        }));
    }
    let wrong: Vec<_> = check_valley_invariants(&s)
        .err()
        .into_iter()
        .flatten()
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
    (s, done)
}

fn first(done: &[TaskEndEvent], what: impl Fn(&TaskEndEvent) -> bool) -> usize {
    done.iter().position(what).unwrap_or(usize::MAX)
}

fn kind(kind: TaskKind) -> impl Fn(&TaskEndEvent) -> bool {
    move |e| e.task.kind == kind
}

/// Enough nuts that a floor under them saves more than it costs.
const FULL_STORE: i32 = 150_000;

#[test]
fn someone_strikes_a_flake_and_peels_bark_before_they_lay_a_floor() {
    let (end, done) = after(someone(250, FULL_STORE), 10);
    let (knap, strip, build) = (
        first(&done, kind(TaskKind::Knap)),
        first(&done, kind(TaskKind::Strip)),
        first(&done, kind(TaskKind::Build)),
    );
    assert!(knap < strip && strip < build && build < usize::MAX);
    assert_eq!(end.foragers[0].larder.tier, StoreTier::Floor);
    let t = &end.totals.cord;
    assert!(t.strips_tied >= i64::from(end.config.floor_ties_cm.0));
    assert!(t.bark_cut > 0 && t.nettles_cut == 0);
    // Peeling took minutes, not hours, and only broad-leaved trees gave any.
    assert!(
        done.iter()
            .filter(|e| kind(TaskKind::Strip)(e))
            .all(|e| { e.minute.0 - e.task.start_minute.0 <= 15 })
    );
    let places = &end.layout.places;
    let peeled = |(&tree, _): (&u32, &valley_core::places::TreeState)| tree as usize;
    let trees: Vec<usize> = end
        .stocks
        .trees
        .iter()
        .filter(|(_, t)| t.bark_taken > 0)
        .map(peeled)
        .collect();
    assert!(!trees.is_empty());
    assert!(
        trees
            .iter()
            .all(|&t| places.tree_kind(t) == TreeKind::Broadleaf)
    );
}

#[test]
fn in_winter_the_ties_are_twisted_from_nettles() {
    let (end, done) = after(someone(700, FULL_STORE), 12);
    assert_eq!(end.foragers[0].larder.tier, StoreTier::Floor);
    let t = &end.totals.cord;
    assert_eq!(t.bark_cut, 0);
    assert!(t.nettles_cut > 0);
    let twist = first(&done, kind(TaskKind::Twist));
    assert!(first(&done, kind(TaskKind::Strip)) < twist);
    assert!(twist < first(&done, kind(TaskKind::Build)));
    // Cord is twisted at home.
    let hearth = end.foragers[0].hearth;
    let mut twisting = done.iter().filter(|e| kind(TaskKind::Twist)(e));
    assert!(twisting.all(|e| e.position == hearth));
}

#[test]
fn without_a_stone_nobody_builds_binds_or_dries_anything() {
    let mut s = someone(250, FULL_STORE);
    // Every stone in the valley has gone.
    let places = &s.layout.places;
    for id in 0..places.kind.len() {
        if places.kind[id] == PlaceKind::StoneOutcrop {
            s.totals.initial_stones -= i64::from(s.stocks.stone_stock[id]);
            s.stocks.stone_stock[id] = 0;
            let stones = places.plants(id).map(|stone| stone as u32);
            s.stocks.taken_stones.extend(stones);
        }
    }
    let raw = FoodLot::new(FoodKind::Fish, Kcal(1_000), s.minute);
    s.foragers[0].carried = vec![raw];
    s.totals.initial_kcal += 1_000;
    let (end, done) = after(s, 12);
    let p = &end.foragers[0];
    assert!(
        p.larder.tier == StoreTier::Heap && p.larder.racks == 0 && p.larder.hanging_kcal() == 0
    );
    // They looked for one, and all they could put up was a spit.
    let needs_an_edge = |e: &TaskEndEvent| match e.task.kind {
        TaskKind::Strip | TaskKind::Hang | TaskKind::Make => true,
        TaskKind::Build => e.task.reason != ActionReason::Building(Structure::Spit),
        _ => false,
    };
    let looked = |e: &TaskEndEvent| e.task.reason == ActionReason::FetchingAStoneForFlakes;
    assert!(done.iter().any(looked));
    assert_eq!(first(&done, needs_an_edge), usize::MAX);
}

#[test]
fn an_axe_is_bound_with_cord_and_a_stone_gives_flakes_to_cut_it() {
    let (end, done) = after(someone(250, 0), 12);
    let make = first(&done, kind(TaskKind::Make));
    assert!(make < usize::MAX);
    assert!(first(&done, kind(TaskKind::Knap)) < make);
    assert!(first(&done, kind(TaskKind::Twist)) < make);
    let t = &end.totals.cord;
    assert!(t.cord_tied >= i64::from(end.config.axe_cord_cm.0));
    assert_eq!(t.stones_flaked, 1);
}

#[test]
fn nobody_carries_more_food_than_their_hands_or_their_tray_hold() {
    for tray in [false, true] {
        let mut s = someone(500, 0);
        s.config.tray_build_minutes = Minute(100_000);
        // Every hazel is full of nuts.
        let places = &s.layout.places;
        for id in 0..places.kind.len() {
            if places.kind[id] == PlaceKind::HazelThicket {
                let each = places.capacity(&s.config, id) / places.plant_count(id);
                for bush in places.plants(id) {
                    s.totals.initial_kcal += i64::from(each - s.stocks.food[bush]);
                    s.stocks.food[bush] = each;
                }
                s.stocks.food_stock[id] = each * places.plant_count(id);
            }
        }
        if tray {
            s.foragers[0].gear.tray = Some(s.minute);
            let tied = valley_core::cord::tied_cm(&s);
            s.totals.cord.bark_cut = tied;
            s.totals.cord.bark_regrown = tied;
            s.totals.cord.strips_tied = tied;
        }
        let mut most = 0;
        let mut workspace = ValleyWorkspace::new();
        for _ in 0..12 * 60 {
            let next = Minute(s.minute.0 + 1);
            advance_valley_with_cache(&mut s, next, &mut workspace);
            most = most.max(carried_by_food(&s.foragers[0].carried).nuts);
        }
        let nuts = i64::from(s.config.nut_kcal_per_kg.0);
        let hands = i64::from(s.config.hands_food_kg.0) * nuts;
        if tray {
            assert!(
                most > hands && most <= i64::from(s.config.tray_kg.0) * nuts,
                "{most}"
            );
        } else {
            assert!(most > hands * 8 / 10 && most <= hands, "{most}");
        }
    }
}

#[test]
fn a_tray_and_a_strap_are_only_made_where_they_save_more_walking_than_they_take() {
    for slower in [1, 12] {
        // As if all they need were that many times as far away.
        let mut cfg = ValleyConfig::flat_land().skilled();
        cfg.walk_cm_per_second.0 /= slower;
        let (end, done) = after(someone_in(cfg, 300, 20_000), 48);
        let made = |what: Structure| {
            let is = |e: &TaskEndEvent| e.task.reason == ActionReason::Building(what);
            done.iter().any(is)
        };
        let gear = &end.foragers[0].gear;
        for (what, has) in [
            (Structure::Tray, gear.tray.is_some()),
            (Structure::Strap, gear.strap.is_some()),
        ] {
            assert_eq!(made(what), slower > 1, "{what:?} at {slower}: {gear:?}");
            assert_eq!(has, slower > 1, "{what:?} at {slower}: {gear:?}");
        }
    }
}
