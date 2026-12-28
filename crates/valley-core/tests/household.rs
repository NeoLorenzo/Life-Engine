//! A couple and their children at one hearth keep one stock of food, firewood, racks and floor.

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cooking::{Building, Structure};
use valley_core::cord::tied_cm;
use valley_core::engine::{Forager, ValleyState, step_valley};
use valley_core::food::{FoodKind, FoodLot, carried_kcal};
use valley_core::forager::decide_task;
use valley_core::homes::MovePlan;
use valley_core::huts::{Hut, Tier};
use valley_core::invariants::check_valley_invariants;
use valley_core::kin::children_at_home;
use valley_core::left_food::left_kcal;
use valley_core::store_tiers::StoreTier;
use valley_core::stores::store_kcal;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::{Cm, Kcal, Kg, Minute};
use valley_core::wear::Stuff;

const MORNING: i64 = 200 * 1_440 + 600;

/// A camp of well-fed grown-ups at home in the morning, each at a hearth of their own, who all know
/// the land. Everyone wakes at once, in order.
fn camp(people: i32) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().skilled();
    cfg.founders = people;
    cfg.scattered = false;
    cfg.death_per_million_by_age = [0; 111];
    // Whatever they have fits, on the ground as well.
    (cfg.heap_litres, cfg.floor_litres, cfg.crib_litres) = (1_000, 1_000, 1_000);
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(MORNING);
    s.queue = WakeQueue::new();
    for id in 0..s.foragers.len() {
        let p = &mut s.foragers[id];
        p.memory.own_knowledge().fill_all();
        p.last_wake_minute = Minute(MORNING);
        p.position = p.hearth;
        p.energy_kcal = p.nature.reserve_max_kcal;
        s.queue.schedule(WakeEntry::new(
            Minute(MORNING),
            WakePhase::Person,
            id as u32,
            WakeKind::End,
        ));
    }
    s.queue.schedule(WakeEntry::new(
        Minute(MORNING + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s
}

fn at_hearth_of(s: &mut ValleyState, id: usize, other: usize) {
    let hearth = s.foragers[other].hearth;
    s.foragers[id].hearth = hearth;
    s.foragers[id].store_at = hearth;
    s.foragers[id].position = hearth;
}

fn pair(s: &mut ValleyState, a: usize, b: usize) {
    s.foragers[a].partner_id = Some(b);
    s.foragers[b].partner_id = Some(a);
}

/// Makes `child` the grown child of `a` and `b`, who live together, at their hearth.
fn family(s: &mut ValleyState, a: usize, b: usize, child: usize) {
    pair(s, a, b);
    at_hearth_of(s, b, a);
    at_hearth_of(s, child, a);
    s.foragers[child].mother_id = Some(a);
    s.foragers[child].father_id = Some(b);
}

fn give(s: &mut ValleyState, id: usize, nuts: i32, wood: i32, stacked: i32) {
    let p = &mut s.foragers[id];
    if nuts > 0 {
        p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(nuts), Minute(MORNING))];
    }
    p.wood = Kg(wood);
    p.stacked = Kg(stacked);
}

fn build(s: &mut ValleyState, id: usize, racks: i32, floor: bool) {
    let p = &mut s.foragers[id];
    p.larder.at = p.hearth;
    p.larder.racks = racks;
    p.larder.tier = [StoreTier::Heap, StoreTier::Floor][usize::from(floor)];
}

/// Writes what the test has handed out into the books.
fn open_the_books(s: &mut ValleyState) {
    let people = &s.foragers;
    s.totals.initial_kcal = s
        .stocks
        .food_stock
        .iter()
        .map(|&v| i64::from(v))
        .sum::<i64>()
        + s.fish_kcal
        + people
            .iter()
            .map(|p| i64::from(p.energy_kcal.0) + carried_kcal(&p.carried) + store_kcal(&p.store))
            .sum::<i64>();
    let place: i64 = s.stocks.wood_stock.iter().map(|&v| i64::from(v)).sum();
    let held: i64 = people.iter().map(|p| i64::from(p.wood.0)).sum();
    s.totals.initial_wood = place + held + valley_core::cooking::built_wood(s);
    let tied = tied_cm(s);
    s.totals.cord.bark_cut = tied;
    s.totals.cord.bark_regrown = tied;
    s.totals.cord.strips_tied = tied;
}

fn books_balance(s: &ValleyState) {
    let wrong: Vec<_> = check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .filter(|v| !v.message.contains("adult_"))
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// One minute later, when everyone has woken up once.
fn after_waking(s: &ValleyState) -> ValleyState {
    let next = step_valley(s, Minute(MORNING + 1));
    books_balance(&next);
    next
}

/// Whether `p` holds anything that belongs to a household.
fn keeps_stock(p: &Forager) -> bool {
    !p.store.is_empty()
        || p.larder.racks > 0
        || p.larder.tier != StoreTier::Heap
        || p.wood > p.trip_wood
        || p.stacked > Kg::ZERO
}

fn keepers(s: &ValleyState, of: &[usize]) -> Vec<usize> {
    let mut of = of.to_vec();
    of.retain(|&id| keeps_stock(&s.foragers[id]));
    of
}

fn sum(s: &ValleyState, of: &[usize], what: impl Fn(&Forager) -> i64) -> i64 {
    of.iter().map(|&id| what(&s.foragers[id])).sum()
}

fn food(p: &Forager) -> i64 {
    store_kcal(&p.store)
}

fn home_wood(p: &Forager) -> i64 {
    i64::from(p.wood.0 - p.trip_wood.0)
}

#[test]
fn a_couple_at_one_hearth_has_one_stock() {
    let mut s = camp(3);
    pair(&mut s, 0, 1);
    at_hearth_of(&mut s, 1, 0);
    give(&mut s, 0, 60_000, 30, 20);
    give(&mut s, 1, 40_000, 26, 26);
    build(&mut s, 0, 1, true);
    build(&mut s, 1, 2, true);
    open_the_books(&mut s);
    let next = after_waking(&s);
    let couple = [0, 1];
    assert_eq!(keepers(&next, &couple).len(), 1);
    assert_eq!(sum(&next, &couple, food), 100_000);
    assert_eq!(sum(&next, &couple, |p| i64::from(p.larder.racks)), 3);
    // The second floor has fallen in, and its sticks are left lying.
    assert_eq!(
        sum(&next, &couple, |p| i64::from(
            p.larder.tier == StoreTier::Floor
        )),
        1
    );
    let floor = i64::from(s.config.floor_wood.0);
    assert_eq!(next.totals.left_wood - s.totals.left_wood, floor);
    // Someone at another hearth has nothing to do with it.
    assert_eq!(food(&next.foragers[2]), 0);
}

#[test]
fn two_people_who_move_in_together_join_their_stocks() {
    let mut s = camp(2);
    pair(&mut s, 0, 1);
    give(&mut s, 0, 60_000, 0, 0);
    give(&mut s, 1, 40_000, 0, 0);
    open_the_books(&mut s);
    let next = after_waking(&s);
    assert_eq!(next.foragers[0].hearth, next.foragers[1].hearth);
    assert_eq!(keepers(&next, &[0, 1]).len(), 1);
    let held = |p: &Forager| food(p) + left_kcal(p) + carried_kcal(&p.carried);
    let ate = next.today.eaten.eaten_store_kcal + next.today.eaten.eaten_nuts_kcal;
    assert_eq!(sum(&next, &[0, 1], held) + ate, 100_000);
    // They walk over with what does not fit in their hands.
    let later = step_valley(&next, Minute(MORNING + 180));
    books_balance(&later);
    assert_eq!(sum(&later, &[0, 1], left_kcal), 0);
    assert_eq!(later.totals.spoiled_kcal, s.totals.spoiled_kcal);
}

#[test]
fn a_household_has_one_winter_target() {
    let end_of_day = |s: &ValleyState| {
        let next = step_valley(s, Minute(201 * 1_440 + 1));
        next.days.last().unwrap().store_target_by_id.clone()
    };
    let mut apart = camp(2);
    open_the_books(&mut apart);
    let apart = end_of_day(&apart);
    let mut s = camp(2);
    pair(&mut s, 0, 1);
    at_hearth_of(&mut s, 1, 0);
    open_the_books(&mut s);
    let together = end_of_day(&s);
    // The two of them eat as much as they did, and it is one store.
    assert_eq!(together.iter().filter(|&&t| t > 0).count(), 1);
    assert_eq!(together.iter().sum::<i64>(), apart.iter().sum::<i64>());
}

#[test]
fn the_books_give_each_of_a_household_an_even_share_of_the_food() {
    let mut s = camp(2);
    pair(&mut s, 0, 1);
    at_hearth_of(&mut s, 1, 0);
    s.foragers[0].store = vec![FoodLot::new(FoodKind::Nuts, Kcal(100_001), Minute(MORNING))];
    open_the_books(&mut s);
    let next = step_valley(&s, Minute(201 * 1_440 + 1));
    let day = next.days.last().unwrap();
    let stored = &day.store_kcal_by_id;
    assert!(stored[1] > 0 && (stored[0] - stored[1]).abs() <= 1);
    assert_eq!(stored.iter().sum::<i64>(), day.stored_kcal);
}

#[test]
fn both_parents_count_a_child_once() {
    let mut s = camp(3);
    family(&mut s, 0, 1, 2);
    let targets = |s: &ValleyState| {
        let next = step_valley(s, Minute(201 * 1_440 + 1));
        next.days
            .last()
            .unwrap()
            .store_target_by_id
            .iter()
            .sum::<i64>()
    };
    let mut two = camp(3);
    pair(&mut two, 0, 1);
    at_hearth_of(&mut two, 1, 0);
    two.foragers[2].alive = false;
    let couple = targets(&two);
    // A child of ten years.
    let year = i64::from(s.config.days_per_year) * 1_440;
    s.foragers[2].birth_minute = Minute(200 * 1_440 - 10 * year);
    let nature = valley_core::lifecycle::nature_at(&s.config, &s.foragers[2], s.minute);
    valley_core::lifecycle::set_nature(&mut s.foragers[2], nature, s.minute);
    let max = s.foragers[2].nature.reserve_max_kcal;
    s.foragers[2].energy_kcal = max;
    assert_eq!(children_at_home(&s.foragers, &s.foragers[0]), [2]);
    let with_child = targets(&s);
    assert!(with_child > couple);
    // A child eats less than a grown-up, so all three need less than half as much again.
    assert!(with_child < couple * 3 / 2, "{with_child} against {couple}");
}

#[test]
fn whoever_is_at_home_can_use_the_stock_while_the_other_is_away() {
    for hungry in [0, 1] {
        let mut s = camp(2);
        pair(&mut s, 0, 1);
        at_hearth_of(&mut s, 1, 0);
        give(&mut s, 0, 50_000, 0, 0);
        open_the_books(&mut s);
        let mut s = after_waking(&s);
        let away = 1 - hungry;
        s.foragers[away].position.x = Cm(s.foragers[away].hearth.x.0 + 20_000);
        s.foragers[away].task = None;
        let p = &mut s.foragers[hungry];
        p.position = p.hearth;
        p.task = None;
        p.carried.clear();
        p.water_deficit_ml = valley_core::units::Ml::ZERO;
        p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 2_000);
        p.hungry = true;
        let choice = decide_task(&s.local_view_of(hungry, s.minute));
        assert_eq!(choice.kind, TaskKind::EatStore, "person {hungry}");
    }
}

#[test]
fn the_household_of_someone_who_dies_keeps_the_stock() {
    // The keeper dies, then the other one, then both parents of a grown child.
    for dead in [vec![0], vec![1], vec![0, 1]] {
        let mut s = camp(3);
        family(&mut s, 0, 1, 2);
        give(&mut s, 0, 60_000, 30, 20);
        build(&mut s, 0, 1, true);
        for &id in &dead {
            s.foragers[id].energy_kcal = Kcal(0);
        }
        open_the_books(&mut s);
        let next = after_waking(&s);
        let left: Vec<usize> = (0..3).filter(|id| !dead.contains(id)).collect();
        assert!(dead.iter().all(|&id| !next.foragers[id].alive));
        assert_eq!(keepers(&next, &left).len(), 1, "{dead:?}");
        assert_eq!(keepers(&next, &dead), [0; 0]);
        assert_eq!(sum(&next, &left, food), 60_000);
        assert_eq!(sum(&next, &left, |p| i64::from(p.larder.racks)), 1);
        assert_eq!(
            sum(&next, &left, |p| i64::from(
                p.larder.tier == StoreTier::Floor
            )),
            1
        );
        // What they burned went on the camp fire.
        let burned: i64 = next.groups.iter().map(|g| i64::from(g.fire_wood.0)).sum();
        assert_eq!(sum(&next, &left, home_wood) + burned, 30);
    }
}

#[test]
fn a_grown_child_who_leaves_takes_their_share() {
    let mut s = camp(4);
    family(&mut s, 0, 1, 2);
    // The child moves in with their partner, who has begun a hut.
    pair(&mut s, 2, 3);
    let hut = Hut {
        id: 0,
        builder_id: 3,
        hearth: s.foragers[3].hearth,
        position: s.foragers[3].hearth,
        tier: Tier::LeanTo,
        becomes: Tier::LeanTo,
        sleeps: 0,
        planned: 2,
        wood: Kg(4),
        ties: Cm(0),
        bark: Cm(0),
        logs: 0,
        worked_minutes: 0,
        leaves: Kg::ZERO,
        bracken: Kg::ZERO,
        begun_minute: Minute(0),
        abandoned_minute: None,
        worn: Stuff::default(),
        renewed: Stuff::default(),
        mending: None,
        fallen: None,
    };
    s.huts.push(hut);
    s.totals.initial_wood += 4;
    s.foragers[2].partner_id = None;
    s.foragers[3].partner_id = None;
    give(&mut s, 0, 90_000, 0, 0);
    build(&mut s, 0, 2, true);
    open_the_books(&mut s);
    let mut s = after_waking(&s);
    assert_eq!(keepers(&s, &[0, 1, 2]).len(), 1);
    pair(&mut s, 2, 3);
    s.foragers[2].task = None;
    s.queue.schedule(WakeEntry::new(
        Minute(MORNING + 2),
        WakePhase::Person,
        2,
        WakeKind::End,
    ));
    let next = step_valley(&s, Minute(MORNING + 3));
    books_balance(&next);
    assert_eq!(next.foragers[2].hearth, next.foragers[3].hearth);
    let eats = |id: usize| i64::from(next.foragers[id].nature.weight_kg.0);
    let share = 90_000 * eats(2) / (eats(0) + eats(1) + eats(2));
    let went = sum(&next, &[2, 3], food);
    assert!((went - share).abs() < 300, "{went} against {share}");
    assert_eq!(sum(&next, &[0, 1], food) + went, 90_000);
    // What is built stays where it stands.
    assert_eq!(sum(&next, &[0, 1], |p| i64::from(p.larder.racks)), 2);
    assert_eq!(
        sum(&next, &[0, 1], |p| i64::from(
            p.larder.tier == StoreTier::Floor
        )),
        1
    );
    assert_eq!(keepers(&next, &[0, 1]).len(), 1);
    assert_eq!(keepers(&next, &[2, 3]).len(), 1);
}

#[test]
fn a_couple_that_parts_divides_the_stock() {
    let mut s = camp(2);
    let elsewhere = s.foragers[1].hearth;
    pair(&mut s, 0, 1);
    at_hearth_of(&mut s, 1, 0);
    give(&mut s, 1, 80_000, 40, 30);
    build(&mut s, 1, 1, true);
    open_the_books(&mut s);
    let mut s = after_waking(&s);
    let wood = sum(&s, &[0, 1], |p| i64::from(p.wood.0));
    for id in [0, 1] {
        s.foragers[id].partner_id = None;
        s.foragers[id].task = None;
        s.foragers[id].position = s.foragers[id].hearth;
    }
    s.foragers[1].hearth = elsewhere;
    s.foragers[1].position = elsewhere;
    s.queue.schedule(WakeEntry::new(
        Minute(MORNING + 2),
        WakePhase::Person,
        1,
        WakeKind::End,
    ));
    let next = step_valley(&s, Minute(MORNING + 3));
    books_balance(&next);
    let (stays, goes) = (&next.foragers[0], &next.foragers[1]);
    // Their share lies where they lived until they come for it.
    assert_eq!(food(goes), 0);
    assert_eq!(goes.left_food[0].at, stays.hearth);
    assert_eq!(food(stays) + left_kcal(goes), 80_000);
    let (a, b) = (
        i64::from(stays.nature.weight_kg.0),
        i64::from(goes.nature.weight_kg.0),
    );
    assert!((left_kcal(goes) - 80_000 * b / (a + b)).abs() < 300);
    assert!(home_wood(goes) > 0 && home_wood(stays) > 0);
    assert!(home_wood(goes) + home_wood(stays) <= wood);
    assert!(stays.larder.tier == StoreTier::Floor && stays.larder.racks == 1);
    assert!(goes.larder.tier == StoreTier::Heap && goes.larder.racks == 0);
}

#[test]
fn nobody_begins_a_floor_or_rack_their_partner_is_building() {
    let builds = |s: &ValleyState, id: usize| {
        matches!(
            s.foragers[id].task.as_ref().map(|t| t.reason),
            Some(
                ActionReason::Building(Structure::Floor)
                    | ActionReason::GoingHomeToBuild(Structure::Floor)
                    | ActionReason::FetchingWoodToBuild(Structure::Floor)
            )
        )
    };
    let start = |couple: bool| {
        let mut s = camp(2);
        for id in [0, 1] {
            give(&mut s, id, 150_000, 60, 60);
            s.foragers[id].gear.flakes = 8;
            s.foragers[id].gear.cord = Cm(1_000);
        }
        if couple {
            pair(&mut s, 0, 1);
            at_hearth_of(&mut s, 1, 0);
        }
        open_the_books(&mut s);
        s.totals.initial_stones += 2;
        s.totals.cord.stones_flaked += 2;
        // Who was at a floor in each quarter of an hour of two days.
        let mut at_it = Vec::new();
        for quarter in 1..=192 {
            s = step_valley(&s, Minute(MORNING + quarter * 15));
            at_it.push([0, 1].map(|id| builds(&s, id)));
        }
        let floors = sum(&s, &[0, 1], |p| {
            i64::from(p.larder.tier == StoreTier::Floor)
        });
        (at_it, floors)
    };
    // Apart, each builds a floor under their own store.
    let (at_it, floors) = start(false);
    assert!([0, 1].iter().all(|&id| at_it.iter().any(|now| now[id])));
    assert_eq!(floors, 2);
    let (at_it, floors) = start(true);
    assert!(!at_it.contains(&[true, true]));
    assert_eq!(floors, 1);
}

#[test]
fn a_floor_begun_before_the_other_stood_is_given_up() {
    let mut s = camp(2);
    pair(&mut s, 0, 1);
    at_hearth_of(&mut s, 1, 0);
    build(&mut s, 0, 0, true);
    s.foragers[1].building = Some(Building {
        what: Structure::Floor,
        at: s.foragers[1].hearth,
        worked_minutes: 5,
    });
    open_the_books(&mut s);
    let next = after_waking(&s);
    assert!(next.foragers[1].building.is_none());
    assert_eq!(
        sum(&next, &[0, 1], |p| i64::from(
            p.larder.tier == StoreTier::Floor
        )),
        1
    );
}

#[test]
fn a_grown_child_who_moves_away_leaves_the_rest_to_their_parents() {
    let mut s = camp(4);
    family(&mut s, 0, 1, 2);
    let nuts = 200_000;
    give(&mut s, 0, nuts, 30, 30);
    build(&mut s, 0, 1, true);
    open_the_books(&mut s);
    let flag = {
        let at = s.foragers[0].hearth;
        valley_core::units::PointCm::new(Cm(at.x.0 + 15_000), at.y)
    };
    let day = MORNING.div_euclid(1_440);
    s.foragers[2].move_to = Some(MovePlan {
        host: None,
        proposer: 2,
        day,
        group_id: None,
        flag,
    });
    let next = after_waking(&s);
    let child = &next.foragers[2];
    assert_ne!(child.hearth, next.foragers[0].hearth);
    // They took what they could carry, which is less than their share, and no firewood.
    let took = carried_kcal(&child.carried) + food(child);
    assert!(took > 0 && took < nuts.into());
    let eaten = |s: &ValleyState| s.today.eaten.eaten_nuts_kcal + s.today.eaten.eaten_store_kcal;
    let ate = eaten(&next) - eaten(&s);
    assert_eq!(sum(&next, &[0, 1], food), i64::from(nuts) - took - ate);
    assert_eq!(next.totals.spoiled_kcal, s.totals.spoiled_kcal);
    assert!(
        sum(&next, &[0, 1], |p| i64::from(
            p.larder.tier == StoreTier::Floor
        )) == 1
    );
}

#[test]
fn a_household_trades_and_asks_for_wood_as_one() {
    // Two of the three have no wood. One of them has a partner with plenty.
    let mut s = camp(3);
    pair(&mut s, 0, 1);
    at_hearth_of(&mut s, 1, 0);
    give(&mut s, 0, 0, 60, 60);
    open_the_books(&mut s);
    let next = after_waking(&s);
    let day = &next.today;
    for id in [0, 1] {
        assert_eq!(day.gift_wood_received_by_id[id], 0);
        assert_eq!(next.foragers[id].swap_totals.wood_bought, 0);
        assert!(!next.foragers[id].short_of_wood || id == 0);
    }
}

#[test]
fn nobody_burns_the_wood_their_partner_means_to_keep() {
    let mut s = camp(2);
    pair(&mut s, 0, 1);
    at_hearth_of(&mut s, 1, 0);
    s.foragers[0].nature.wood_stock_target = Kg(30);
    s.foragers[1].nature.wood_stock_target = Kg(14);
    give(&mut s, 0, 0, 30, 30);
    // A fire that lacks nothing.
    s.groups[0].fire_wood = Kg(500);
    open_the_books(&mut s);
    s.totals.initial_wood += 500;
    let next = step_valley(&s, Minute(MORNING + 1));
    assert_eq!(sum(&next, &[0, 1], home_wood), 30);
    assert_eq!(next.groups[0].fire_wood, Kg(500));
}

/// A couple with firewood for tonight but not enough beside it, and with food still to fetch for the
/// store. They fetch food equally fast, and the first gathers wood at `wood` in a hundred of the
/// pace of the second. Returns what each sets out to do.
fn couple_short_of_wood(wood: i32, partners: bool) -> [(TaskKind, ActionReason); 2] {
    let mut s = camp(2);
    if partners {
        pair(&mut s, 0, 1);
        at_hearth_of(&mut s, 1, 0);
    }
    let skills = s.foragers[1].skills.clone();
    for id in 0..2 {
        s.foragers[id].skills = skills.clone();
        if id == 0 || !partners {
            give(&mut s, id, 200_000, 10, 10);
            build(&mut s, id, 1, true);
        }
    }
    s.foragers[0].skills.wood_rate = skills.wood_rate * wood / 100;
    let next = step_valley(&s, Minute(MORNING + 1));
    [0, 1].map(|id| {
        let task = next.foragers[id].task.as_ref().expect("at something");
        (task.kind, task.reason)
    })
}

/// Whether somebody is out for firewood or on their way home with it.
fn fetches_wood((kind, reason): (TaskKind, ActionReason)) -> bool {
    kind == TaskKind::Gather || reason == ActionReason::TakingALoadHome
}

fn fetches_food((_, reason): (TaskKind, ActionReason)) -> bool {
    reason == ActionReason::GatheringNutsForTheStore
}

#[test]
fn a_couple_leaves_the_firewood_to_whoever_gives_up_less_food_for_it() {
    let alone = couple_short_of_wood(50, false);
    assert!(alone.into_iter().all(fetches_wood), "{alone:?}");
    let slow_first = couple_short_of_wood(50, true);
    assert!(fetches_food(slow_first[0]), "{slow_first:?}");
    assert!(fetches_wood(slow_first[1]), "{slow_first:?}");
    let fast_first = couple_short_of_wood(200, true);
    assert!(fetches_wood(fast_first[0]), "{fast_first:?}");
    assert!(fetches_food(fast_first[1]), "{fast_first:?}");
    let alike = couple_short_of_wood(100, true);
    assert!(alike.into_iter().all(fetches_wood), "{alike:?}");
}
