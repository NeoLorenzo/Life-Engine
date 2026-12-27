//! Swimming for fun: who goes in, when, for how long, and what it does to them.

use crate::common::{forget, give_shelter, idea};
use crate::shared_land::create_valley;
use std::ops::RangeInclusive;
use valley_core::bank_search::BankMemorySet;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    Pregnancy, ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache,
};
use valley_core::food::{FoodKind, FoodLot};
use valley_core::geometry::distance;
use valley_core::invariants::check_valley_invariants;
use valley_core::lifecycle::{deliver, nature_at, set_nature};
use valley_core::lore::Skill;
use valley_core::nature::Personality;
use valley_core::swimming::{SwamEvent, swims, swims_in};
use valley_core::tasks::TaskKind;
use valley_core::ties::{NO_TIE, Tie};
use valley_core::units::{Kcal, Kg, Minute, Ml, PerMille, PointCm};

const DAY: i64 = 1_440;
const NOON: i64 = 13 * 60;

/// The weather of a test, in hundredths of a degree and per mille of the sky.
#[derive(Clone, Copy)]
struct Fair {
    air: i32,
    water: i32,
    cloud: i32,
}

const HOT_DAY: Fair = Fair {
    air: 2_700,
    water: 2_300,
    cloud: 0,
};

/// The first `count` grown people, alone in the valley in July, fed and with firewood and a store, by
/// a lake that is at their hearth, with a shelter that they know nothing better than.
fn by_a_lake(count: usize) -> ValleyState {
    by_the_shore(count, 100..=u8::MAX)
}

/// The same, at the nearest bank with water this deep off it, in cm.
fn by_the_shore(count: usize, deep: RangeInclusive<u8>) -> ValleyState {
    let mut s = create_valley(ValleyConfig {
        seed: 3,
        arrival_per_mille: PerMille(330),
        ..ValleyConfig::default()
    })
    .expect("valley");
    let lakes: Vec<i32> = s.sky.lakes.iter().map(|l| l.body_id).collect();
    let home = s.foragers[0].hearth;
    let bank = (s.nav.access_banks.iter())
        .zip(&s.nav.off_banks)
        .filter(|(b, cm)| lakes.contains(&b.body_id) && deep.contains(cm))
        .map(|(b, _)| *b)
        .min_by_key(|b| distance(b.point, home))
        .expect("a lake");
    let start = Minute(NOON);
    s.minute = start;
    s.queue = WakeQueue::new();
    s.record_events = true;
    let grown: Vec<usize> = (s.foragers.iter())
        .filter(|p| p.nature.work_per_mille.0 >= 1_000)
        .map(|p| p.id)
        .take(count)
        .collect();
    assert_eq!(grown.len(), count);
    for p in &mut s.foragers {
        p.alive = grown.contains(&p.id);
        if !p.alive {
            continue;
        }
        p.memory.own_knowledge().fill_all();
        p.memory.known_banks = BankMemorySet::new();
        p.memory.known_banks.learn_in(&s.nav, bank);
        (p.position, p.hearth) = (bank.point, bank.point);
        (p.group_id, p.settled, p.partner_id) = (None, true, None);
        p.nature.traits = Personality::default();
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.water_deficit_ml = Ml(0);
        p.wood = Kg(60);
        p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(500_000), start)];
        p.store_at = bank.point;
        p.last_wake_minute = Minute(start.0 - 1);
        for better in [Skill::BarkHut, Skill::PostHouse] {
            forget(p, better);
        }
        wake(&mut s.queue, p.id, start);
    }
    for better in [Skill::BarkHut, Skill::PostHouse] {
        idea(&mut s, better, PerMille(0));
    }
    for id in grown {
        give_shelter(&mut s, id, 1);
    }
    s
}

fn wake(queue: &mut WakeQueue, id: usize, minute: Minute) {
    let kind = WakeKind::Address;
    queue.schedule(WakeEntry::new(minute, WakePhase::Person, id as u32, kind));
}

/// A child of these two, this old.
fn child_of(s: &mut ValleyState, [mother, father]: [usize; 2], years: i64) -> usize {
    s.foragers[mother].pregnancy = Some(Pregnancy {
        day: s.minute.day(),
        father_id: father,
    });
    let child = deliver(s, mother, s.minute).forager_id;
    let year = i64::from(s.config.days_per_year) * DAY;
    s.foragers[child].birth_minute = Minute(s.minute.0 - s.minute.0 % DAY - years * year);
    let nature = nature_at(&s.config, &s.foragers[child], s.minute);
    set_nature(&mut s.foragers[child], nature, s.minute);
    s.foragers[child].energy_kcal = s.foragers[child].nature.reserve_max_kcal;
    s.foragers[child].memory.own_knowledge().fill_all();
    child
}

fn alive(s: &ValleyState) -> Vec<usize> {
    let living = s.foragers.iter().filter(|p| p.alive);
    living.map(|p| p.id).collect()
}

/// Has it be `fair` for so long, and tells who came out of the water, and how many minutes everybody
/// was in it.
fn spend(s: &mut ValleyState, fair: Fair, minutes: i64) -> (Vec<SwamEvent>, i64) {
    let mut workspace = ValleyWorkspace::for_valley(s);
    let (mut swam, mut inside) = (Vec::new(), 0);
    for minute in s.minute.0 + 1..=s.minute.0 + minutes {
        (s.sky.now.air, s.sky.now.cloud, s.sky.now.fall) = (fair.air, fair.cloud, 0);
        for lake in &mut s.sky.lakes {
            (lake.water, lake.ice_squared) = (fair.water, 0);
        }
        advance_valley_with_cache(s, Minute(minute), &mut workspace);
        for event in &s.last_interval {
            if let ValleyEvent::Swam(e) = event {
                swam.push(e.clone());
            }
        }
        inside += s.foragers.iter().filter(|p| swims(p)).count() as i64;
    }
    (swam, inside)
}

/// Has them spend half their days together, for long now.
fn know(s: &mut ValleyState, a: usize, b: usize) {
    let tie = Tie {
        familiarity: 200_000,
        ..NO_TIE
    };
    s.foragers[a].ties.insert(b, tie);
    s.foragers[b].ties.insert(a, tie);
}

#[test]
fn people_swim_on_a_hot_day_and_not_in_cold_air_or_cold_water() {
    let swum = |fair: Fair| spend(&mut by_a_lake(8), fair, 180).0.len();
    assert!(swum(HOT_DAY) >= 4, "{}", swum(HOT_DAY));
    let grey = Fair {
        air: 1_600,
        cloud: 1_000,
        ..HOT_DAY
    };
    assert_eq!(swum(grey), 0);
    let icy = Fair {
        water: 1_300,
        ..HOT_DAY
    };
    assert_eq!(swum(icy), 0);
}

#[test]
fn people_swim_only_where_the_water_gets_deep_enough() {
    // They start where it stays shallow, and may find a better place.
    let mut s = by_the_shore(8, 0..=30);
    for _ in 0..180 {
        spend(&mut s, HOT_DAY, 1);
        for p in s.foragers.iter().filter(|p| swims(p)) {
            let bank = p.task.as_ref().and_then(|t| t.place_id).expect("a bank");
            let slot = s.nav.bank_slot_by_halfedge[bank] as usize;
            let deep = i32::from(s.nav.off_banks[slot]);
            assert!(deep * 100 >= p.nature.height_cm.0 * 40, "{deep} cm");
        }
    }
}

#[test]
fn nobody_swims_in_the_dark() {
    let mut s = by_a_lake(8);
    s.minute = Minute(DAY - 30);
    s.queue = WakeQueue::new();
    for id in alive(&s) {
        s.foragers[id].last_wake_minute = Minute(s.minute.0 - 1);
        wake(&mut s.queue, id, s.minute);
    }
    assert_eq!(spend(&mut s, HOT_DAY, 180).1, 0);
}

#[test]
fn someone_stays_longer_in_mild_water_and_comes_out_shivering_of_cool() {
    let mean = |water: i32| {
        let (swam, _) = spend(&mut by_a_lake(8), Fair { water, ..HOT_DAY }, 180);
        assert!(!swam.is_empty(), "nobody swam at {water}");
        let stays: Vec<i64> = swam.iter().map(|e| e.minute.0 - e.began.0).collect();
        assert!(stays.iter().all(|m| (1..=70).contains(m)), "{stays:?}");
        stays.iter().sum::<i64>() / stays.len() as i64
    };
    let (cool, mild) = (mean(1_900), mean(2_500));
    assert!(cool < mild, "{cool} and {mild} minutes");
}

#[test]
fn a_swim_leaves_people_wet_and_costs_them_heat() {
    let mut s = by_a_lake(1);
    let id = alive(&s)[0];
    let cool = Fair {
        water: 1_800,
        ..HOT_DAY
    };
    for _ in 0..240 {
        let (swam, _) = spend(&mut s, cool, 1);
        if !swam.is_empty() {
            let person = &s.foragers[id];
            assert!(person.wet_ml() > 80, "{} ml", person.wet_ml());
            assert!(person.owes_heat() > 0);
            assert!(!person.chilled(&s.config));
            spend(&mut s, HOT_DAY, 120);
            assert!(s.foragers[id].wet_ml() < 80, "they dry again");
            return;
        }
    }
    panic!("they never swam");
}

#[test]
fn friends_in_the_water_draw_people_in() {
    let inside = |friends: bool| {
        let mut s = by_a_lake(8);
        let all = alive(&s);
        for &a in &all {
            s.foragers[a].ties.clear();
        }
        for &a in &all {
            for &b in all.iter().filter(|&&b| friends && a < b) {
                know(&mut s, a, b);
            }
        }
        // Hardly warm enough for it alone.
        let lukewarm = Fair {
            air: 2_350,
            cloud: 1_000,
            ..HOT_DAY
        };
        spend(&mut s, lukewarm, 240).1
    };
    let (friends, strangers) = (inside(true), inside(false));
    assert!(friends > strangers, "{friends} and {strangers} minutes");
}

#[test]
fn children_swim_only_with_somebody_grown_near_and_come_out_with_them() {
    let mut s = by_a_lake(3);
    let near = alive(&s)[0];
    let (at, hearth) = (s.foragers[near].position, s.foragers[near].hearth);
    let banks = s.foragers[near].memory.known_banks.clone();
    let parents = [near, alive(&s)[1]];
    let children = [8, 9, 10].map(|years| child_of(&mut s, parents, years));
    for &id in &children {
        let p = &mut s.foragers[id];
        p.memory.known_banks = banks.clone();
        (p.position, p.hearth, p.store_at) = (at, hearth, hearth);
        (p.group_id, p.settled) = (None, true);
        p.nature.traits = Personality::default();
        p.last_wake_minute = Minute(NOON - 1);
        s.queue.cancel_person(id as u32, None);
        wake(&mut s.queue, id, Minute(NOON));
    }
    let mut played = 0;
    for _ in 0..300 {
        spend(&mut s, HOT_DAY, 1);
        for &id in children.iter().filter(|&&id| swims(&s.foragers[id])) {
            played += 1;
            let here = s.foragers[id].position;
            let watched = s.foragers.iter().any(|o| {
                let stays = |t: &valley_core::tasks::TaskRecord| {
                    !matches!(t.kind, TaskKind::Walk | TaskKind::Sleep)
                };
                o.alive
                    && o.nature.work_per_mille.0 >= 1_000
                    && distance(o.position, here).0 <= 2_000
                    && o.task.as_ref().is_some_and(stays)
            });
            assert!(watched, "child {id} alone in the water at {:?}", s.minute);
        }
    }
    assert!(played > 0, "no child went in");
}

/// They come out where they went in, and the books hold.
#[test]
fn a_swim_is_no_way_across() {
    let mut s = by_a_lake(6);
    let mut last: Vec<Option<PointCm>> = vec![None; s.foragers.len()];
    for _ in 0..240 {
        spend(&mut s, HOT_DAY, 1);
        for p in s.foragers.iter().filter(|p| p.alive) {
            if swims(p) {
                assert!(swims_in(&s, p).is_some());
                assert!(last[p.id].is_none_or(|at| at == p.position));
                last[p.id] = Some(p.position);
            } else {
                last[p.id] = None;
            }
        }
    }
    let wrong: Vec<String> = (check_valley_invariants(&s).err().into_iter().flatten())
        .map(|v| v.message)
        .filter(|m| m.contains("swim") || m.contains("water or not"))
        .collect();
    assert_eq!(wrong, Vec::<String>::new());
}
