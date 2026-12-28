//! People count for more in each other's eyes by the food they are seen to bring home.

use crate::common::{books_balance, rebalance};
use crate::shared_land::create_valley;
use valley_core::bank_search::BankMemorySet;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    FishMemory, ValleyEvent, ValleyState, ValleyWorkspace, advance_valley,
    advance_valley_with_cache, valley_digest,
};
use valley_core::food::{FoodKind, FoodLot};
use valley_core::geometry::distance;
use valley_core::influence::{ProposedEvent, believed};
use valley_core::invariants::check_valley_invariants;
use valley_core::nature::{Personality, Sex};
use valley_core::tasks::{ActionReason, StartTaskParams, TaskKind, Warmth, start_task};
use valley_core::ties::{NO_TIE, Tie, tie_of};
use valley_core::units::{Cm, Kcal, MINUTES_PER_DAY, Minute, Ml, PerMille, PointCm};

const NOON: i64 = 3 * MINUTES_PER_DAY + 12 * 60 + 5;
const EVENING: i64 = MINUTES_PER_DAY + 1_200;

/// Grown people of an average nature in one camp, fed, just after noon. Nobody wakes unless a test
/// wakes them.
fn camp(people: i32) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().skilled().sized(Cm(200_000));
    cfg.founders = people;
    cfg.scattered = false;
    cfg.death_per_million_by_age = [0; 111];
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(NOON);
    s.queue = WakeQueue::new();
    for p in &mut s.foragers {
        p.memory.own_knowledge().fill_all();
        p.last_wake_minute = Minute(NOON - 1);
        p.position = p.hearth;
        p.partner_id = None;
        p.nature.traits = Personality::default();
        p.nature.sex = Sex::Female;
        p.nature.give_goodwill_per_mille = PerMille(1_000);
        p.water_deficit_ml = Ml(0);
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.hungry = false;
    }
    s.queue.schedule(WakeEntry::new(
        Minute(NOON - NOON % 60 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.record_events = true;
    s
}

fn wake(s: &mut ValleyState, id: usize) {
    s.queue.schedule(WakeEntry::new(
        s.minute,
        WakePhase::Person,
        id as u32,
        WakeKind::End,
    ));
}

fn minutes(s: &mut ValleyState, n: i64) -> Vec<ValleyEvent> {
    rebalance(s);
    advance_valley(s, Minute(s.minute.0 + n));
    s.last_interval.clone()
}

fn seen(s: &ValleyState, by: usize, of: usize) -> i64 {
    tie_of(&s.foragers[by].ties, of).seen
}

/// `id` comes home with `has` kcal of nuts, of `gathered` that they picked.
fn comes_home(s: &mut ValleyState, id: usize, gathered: i64, has: i32) {
    let p = &mut s.foragers[id];
    p.position = p.hearth;
    p.catch = gathered;
    p.carried = vec![FoodLot::new(FoodKind::Nuts, Kcal(has), s.minute)];
    wake(s, id);
}

#[test]
fn whoever_is_awake_and_near_sees_what_comes_home() {
    let mut s = camp(5);
    let home = s.foragers[0].hearth;
    let side = if home.x.0 > 100_000 { -1 } else { 1 };
    // 1 is beside them, 2 too far off to see, 3 asleep and 4 of another camp.
    for p in &mut s.foragers[1..5] {
        p.position = home;
    }
    s.foragers[2].position.x.0 += side * 3_500;
    s.foragers[4].group_id = None;
    s.foragers[4].hearth.x.0 += side * 3_000;
    s.foragers[3].hearth = home;
    s.foragers[3].energy_kcal = s.foragers[3].nature.reserve_max_kcal;
    goes_on_with(&mut s, 3, TaskKind::Sleep);
    comes_home(&mut s, 0, 3_000, 3_000);
    minutes(&mut s, 5);
    assert_eq!(s.foragers[0].brought, 3_000);
    assert_eq!([1, 2, 3, 4].map(|id| seen(&s, id, 0)), [3_000, 0, 0, 0]);
    assert_eq!(seen(&s, 0, 1), 0);
    books_balance(&s);
}

/// `id` sleeps or rests for hours where they are.
fn goes_on_with(s: &mut ValleyState, id: usize, kind: TaskKind) {
    let params = StartTaskParams {
        kind,
        minute: s.minute,
        end_minute: Minute(s.minute.0 + 300),
        place_id: None,
        route_id: None,
        reason: ActionReason::Sleepy,
        warmth: Warmth::Cold,
    };
    let task = start_task(&s.config, &s.foragers[id].task_actor(), params);
    s.foragers[id].task = Some(task.expect("at home"));
}

#[test]
fn food_counts_once_and_only_what_they_gathered_and_still_have() {
    let mut s = camp(2);
    s.foragers[1].position = s.foragers[0].hearth;
    // They ate half of it on the way, or gave it away.
    comes_home(&mut s, 0, 6_000, 3_000);
    minutes(&mut s, 5);
    assert_eq!((s.foragers[0].brought, seen(&s, 1, 0)), (3_000, 3_000));
    // It is still there the next time they wake at home.
    wake(&mut s, 0);
    minutes(&mut s, 5);
    assert_eq!((s.foragers[0].brought, seen(&s, 1, 0)), (3_000, 3_000));
    // Food somebody gave them is not their catch.
    s.foragers[1].position = s.foragers[0].hearth;
    comes_home(&mut s, 0, 500, 4_000);
    minutes(&mut s, 5);
    assert_eq!((s.foragers[0].brought, seen(&s, 1, 0)), (3_500, 3_500));
}

#[test]
fn what_was_seen_fades_like_the_rest_of_a_tie() {
    let mut s = camp(2);
    s.foragers[0].brought = 1_000_000;
    let tie = Tie {
        seen: 1_000_000,
        ..NO_TIE
    };
    s.foragers[1].ties.insert(0, tie);
    let to_midnight = MINUTES_PER_DAY - s.minute.0 % MINUTES_PER_DAY;
    minutes(&mut s, to_midnight + 1);
    let left = 1_000_000 - i64::from(s.config.tie_fade_per_million_per_day);
    assert_eq!((s.foragers[0].brought, seen(&s, 1, 0)), (left, left));
}

#[test]
fn the_word_of_whoever_brings_home_more_weighs_more() {
    // Three times as much as I do: three quarters.
    assert_eq!(believed(100, 200, 1_000, 3_000), 175);
    // I have never seen them bring anything, or never brought anything myself.
    assert_eq!(believed(100, 200, 1_000, 0), 100);
    assert_eq!(believed(100, 200, 0, 1), 200);
    // Nobody has a record.
    assert_eq!(believed(100, 200, 0, 0), 150);
    for (mine, theirs) in [(1, 7), (9_999_999, 3), (0, 0), (5, 5)] {
        assert!((3..=1_440).contains(&believed(3, 1_440, mine, theirs)));
        assert!((3..=1_440).contains(&believed(1_440, 3, mine, theirs)));
    }
}

/// One camp of eight in a valley 7 km across, on an evening when all are home by the fire and know
/// all the land and every shore, are old friends, and take every water to be full.
fn evening_camp() -> ValleyState {
    let mut cfg = ValleyConfig::default().sized(Cm(700_000));
    cfg.founders = 8;
    cfg.scattered = false;
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(EVENING);
    s.queue = WakeQueue::new();
    for id in 0..8 {
        let p = &mut s.foragers[id];
        p.position = p.hearth;
        p.memory.own_knowledge().fill_all();
        for (slot, bank) in s.nav.access_banks.iter().enumerate() {
            p.memory.learn_bank_slot(slot, bank.body_id);
        }
        p.last_wake_minute = Minute(EVENING);
        p.partner_id = None;
        p.nature.sex = Sex::Female;
        p.memory.met_minute.fill(0);
        for other in (0..8).filter(|&o| o != id) {
            let familiarity = 200_000;
            let tie = Tie {
                familiarity,
                ..NO_TIE
            };
            p.ties.insert(other, tie);
        }
        // Tired enough to be up at dawn, not before.
        let rested = p.sleep_pressure;
        p.sleep_pressure = valley_core::sleep::pressure_after(30_000, rested, 15 * 60, false);
    }
    s.queue.schedule(WakeEntry::new(
        Minute(EVENING + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    for id in 0..8 {
        takes_water_for(&mut s, id, 10_000_000);
    }
    s
}

/// `id` takes the waters within 2.8 km of the camp to hold `stock` of 10,000,000 kcal, and the rest
/// to be full.
fn takes_water_for(s: &mut ValleyState, id: usize, stock: i32) {
    let camp = s.groups[0].flag;
    let mut near = std::collections::BTreeSet::new();
    for bank in &s.nav.access_banks {
        if distance(bank.point, camp).0 < 280_000 {
            near.insert(bank.body_id);
        }
    }
    for bank in &s.nav.access_banks {
        let known = FishMemory {
            stock: if near.contains(&bank.body_id) {
                stock
            } else {
                10_000_000
            },
            capacity: 10_000_000,
            minute: Minute(EVENING),
        };
        s.foragers[id].fish_memory.insert(bank.body_id, known);
    }
}

/// `by` remembers that `of` brought home this much.
fn remembers(s: &mut ValleyState, by: usize, of: usize, kcal: i64) {
    s.foragers[of].brought = s.foragers[of].brought.max(kcal);
    if by != of {
        s.foragers[by].ties.get_mut(&of).expect("friends").seen = kcal;
    }
}

/// What person 0 proposes when they weigh where to live this evening.
fn proposals(s: &mut ValleyState) -> Vec<ProposedEvent> {
    s.record_events = true;
    wake(s, 0);
    let of = |e: &ValleyEvent| match e {
        ValleyEvent::Proposed(p) if p.proposer == 0 => Some(p.clone()),
        _ => None,
    };
    let mut out = Vec::new();
    while s.foragers[0].weighed_day < 1 {
        advance_valley(s, Minute(s.minute.0 + 10));
        out.extend(s.last_interval.iter().filter_map(of));
    }
    out
}

const PLENTY: i64 = 2_000_000;

#[test]
fn a_good_provider_is_believed_and_an_unproven_one_is_not() {
    for trusted in [true, false] {
        let mut s = evening_camp();
        // Only person 0 has seen how little is left here.
        takes_water_for(&mut s, 0, 1_000_000);
        for id in 1..8 {
            if trusted {
                remembers(&mut s, id, 0, PLENTY);
            } else {
                remembers(&mut s, id, id, PLENTY);
            }
        }
        let made = proposals(&mut s);
        let came = made.iter().map(|p| p.came.len()).max();
        assert_eq!(came, Some(if trusted { 7 } else { 0 }), "{made:?}");
        assert!(made.iter().all(|p| p.asked == [1, 2, 3, 4, 5, 6, 7]));
        // Those who said yes mean to go with them.
        let goes = s.foragers.iter().filter(|p| p.move_to.is_some()).count();
        assert_eq!(goes, if trusted { 8 } else { 0 });
    }
}

#[test]
fn some_follow_while_others_stay() {
    let mut s = evening_camp();
    takes_water_for(&mut s, 0, 1_000_000);
    for id in 1..8 {
        if id < 5 {
            remembers(&mut s, id, 0, PLENTY);
        } else {
            remembers(&mut s, id, id, PLENTY);
            // And would not miss the others.
            for other in 0..5 {
                s.foragers[id].ties.remove(&other);
            }
        }
    }
    let made = proposals(&mut s);
    let last = made.last().expect("a proposal");
    assert!(last.came.contains(&1), "{made:?}");
    assert!(!last.came.contains(&7), "{made:?}");
    for (id, p) in s.foragers.iter().enumerate() {
        let goes = id == 0 || last.came.contains(&id);
        assert_eq!(p.move_to.is_some(), goes, "person {id}");
    }
}

/// Everybody would like to go if all the others went, and nobody likes to be the first.
#[test]
fn a_camp_goes_together_though_nobody_would_go_first() {
    let mut s = evening_camp();
    for id in 0..8 {
        takes_water_for(&mut s, id, 9_000_000);
    }
    let made = proposals(&mut s);
    let came = made.iter().map(|p| p.came.len()).max();
    assert_eq!(came, Some(7), "{made:?}");
}

/// Person 1 cares only for 5, 6 and 7, and goes along with them but not without them.
#[test]
fn whoever_only_goes_if_others_do_drops_out_when_they_stay() {
    for friends_go in [true, false] {
        let mut s = evening_camp();
        for id in 0..8 {
            if id < 5 || friends_go {
                takes_water_for(&mut s, id, 8_700_000);
            } else {
                remembers(&mut s, id, id, PLENTY);
                s.foragers[id].ties.retain(|&other, _| other >= 5);
            }
        }
        for other in [0, 2, 3, 4] {
            s.foragers[1].ties.remove(&other);
        }
        let made = proposals(&mut s);
        let came: Vec<&Vec<usize>> = made.iter().map(|p| &p.came).collect();
        let along = |id: usize| came.iter().any(|c| c.contains(&id));
        assert_eq!([along(2), along(1)], [true, friends_go], "{made:?}");
    }
}

/// Whoever knows nothing of the new place takes it to be like home, and goes by the word of the
/// proposer for the rest.
#[test]
fn people_go_to_ground_they_do_not_know() {
    let mut s = evening_camp();
    let camp = s.groups[0].flag;
    takes_water_for(&mut s, 0, 1_000_000);
    for id in 1..8 {
        remembers(&mut s, id, 0, PLENTY);
        remembers(&mut s, id, id, PLENTY);
        s.foragers[id].memory.known_banks = BankMemorySet::for_nav(&s.nav);
        let near = s.nav.access_banks.iter().enumerate();
        let near = near.filter(|(_, b)| distance(b.point, camp).0 < 30_000);
        for (slot, bank) in near {
            s.foragers[id].memory.learn_bank_slot(slot, bank.body_id);
        }
    }
    let made = proposals(&mut s);
    let came = made.iter().map(|p| p.came.len()).max();
    assert_eq!(came, Some(7), "{made:?}");
}

#[test]
fn spare_food_is_offered_to_kin_then_creditors_then_providers() {
    let mut s = camp(6);
    let home = s.foragers[0].hearth;
    // 5 is a sister, 4 has given a lot, 3 brings home much, and 1 and 2 are only known.
    for id in [0, 5] {
        (s.foragers[id].mother_id, s.foragers[id].father_id) = (Some(1), None);
    }
    s.foragers[1].position = PointCm::new(Cm(home.x.0), Cm(100));
    for id in 1..6 {
        let tie = Tie {
            familiarity: 200_000,
            credit: if id == 4 { -500 } else { 0 },
            seen: if id == 3 { 9_000 } else { 0 },
            ..NO_TIE
        };
        s.foragers[0].ties.insert(id, tie);
        let p = &mut s.foragers[id];
        p.hearth = home;
        if id > 1 {
            p.position = home;
        }
        p.energy_kcal = Kcal(p.nature.reserve_max_kcal.0 / 2);
        p.hungry = true;
        goes_on_with(&mut s, id, TaskKind::Rest);
    }
    s.foragers[3].brought = 9_000;
    s.foragers[0].carried = vec![FoodLot::new(FoodKind::CookedFish, Kcal(200_000), s.minute)];
    wake(&mut s, 0);
    let events = minutes(&mut s, 1);
    let to = |e: &ValleyEvent| match e {
        ValleyEvent::Gift(g) if g.giver_id == 0 && g.offered => Some(g.receiver_id),
        _ => None,
    };
    let order: Vec<usize> = events.iter().filter_map(to).collect();
    assert_eq!(order, [5, 4, 3, 2]);
}

#[test]
fn in_a_living_valley_nobody_remembers_more_than_was_gathered() {
    let mut cfg = ValleyConfig::default().sized(Cm(200_000));
    cfg.founders = 16;
    let mut s = create_valley(cfg).expect("create valley");
    s.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&s);
    for day in 1..=10 {
        advance_valley_with_cache(&mut s, Minute(day * MINUTES_PER_DAY), &mut workspace);
        check_valley_invariants(&s).expect("a valley in order");
    }
    let brought: i64 = s.foragers.iter().map(|p| p.brought).sum();
    assert!(brought > 0 && brought <= s.totals.gathered_kcal);
    let seen: i64 = (s.foragers.iter())
        .flat_map(|p| p.ties.values())
        .map(|t| t.seen)
        .sum();
    assert!(seen > 0);
}

#[test]
fn what_people_have_seen_is_part_of_the_fingerprint() {
    let s = camp(2);
    let changed = |change: &dyn Fn(&mut ValleyState)| {
        let mut other = s.clone();
        change(&mut other);
        valley_digest(&other).combined != valley_digest(&s).combined
    };
    assert!(changed(&|s| s.foragers[0].brought += 1));
    assert!(changed(&|s| s.foragers[0].catch += 1));
    assert!(changed(&|s| {
        let tie = Tie { seen: 1, ..NO_TIE };
        s.foragers[0].ties.insert(1, tie);
    }));
}

#[test]
fn a_count_nobody_could_have_is_found_out() {
    let mut s = camp(2);
    let tie = Tie {
        seen: 5_000,
        ..NO_TIE
    };
    s.foragers[1].ties.insert(0, tie);
    s.foragers[0].brought = 5_000;
    let wrong = |s: &ValleyState| check_valley_invariants(s).err().map_or(0, |v| v.len());
    let before = wrong(&s);
    s.foragers[0].brought = 4_000;
    assert_eq!(wrong(&s), before + 1);
}
