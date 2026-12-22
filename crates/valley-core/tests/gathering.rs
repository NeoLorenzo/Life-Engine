//! What people catch and pick is theirs from the minute they get it, wherever they stop.

use std::collections::{BTreeMap, BTreeSet};

use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    TaskEndEvent, ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache,
    create_valley,
};
use valley_core::gathering::{landings, picked};
use valley_core::invariants::{InvariantKind, check_valley_invariants};
use valley_core::tasks::TaskKind;
use valley_core::units::{Cm, Kcal, Minute, PointCm};
use valley_core::view::PlaceKind;

/// Twelve people in a valley of 2 km with water, bushes and hazels.
fn valley() -> ValleyConfig {
    ValleyConfig {
        founders: 12,
        ..ValleyConfig::default().sized(Cm(200_000))
    }
}

/// Runs `days` minute by minute and shows each minute's state to `see`.
fn watch(days: i64, see: impl FnMut(&ValleyState)) {
    watch_in(valley(), days, see);
}

fn watch_in(config: ValleyConfig, days: i64, mut see: impl FnMut(&ValleyState)) {
    let mut state = create_valley(config).expect("valley");
    let mut workspace = ValleyWorkspace::for_valley(&state);
    for minute in 1..=days * 1_440 {
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        see(&state);
    }
}

fn ended(state: &ValleyState) -> impl Iterator<Item = &TaskEndEvent> {
    state.last_interval.iter().filter_map(|e| match e {
        ValleyEvent::TaskEnd(e) => Some(e),
        _ => None,
    })
}

/// How the task `id` is at ends if they are called away at `stop`, and the valley just after.
fn stopped(state: &ValleyState, id: usize, stop: Minute) -> (TaskEndEvent, ValleyState) {
    let mut state = state.clone();
    state.queue.schedule(WakeEntry::new(
        stop,
        WakePhase::Person,
        id as u32,
        WakeKind::Threshold,
    ));
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let start = state.foragers[id].task.as_ref().map(|t| t.start_minute);
    let mut end = None;
    while end.is_none() {
        let next = Minute(state.minute.0 + 1);
        assert!(next <= stop, "{id} never stopped");
        advance_valley_with_cache(&mut state, next, &mut workspace);
        end = ended(&state)
            .find(|e| e.forager_id == id && Some(e.task.start_minute) == start)
            .cloned();
    }
    let wrong = check_valley_invariants(&state).err();
    assert!(wrong.is_none(), "{wrong:?}");
    (end.expect("ended"), state)
}

#[test]
fn only_whole_fish_come_out_of_the_water() {
    let fish = i64::from(ValleyConfig::default().fish_kcal());
    let (mut trips, mut caught) = (0, 0);
    watch(6, |state| {
        for end in ended(state).filter(|e| e.task.kind == TaskKind::Fish) {
            assert_eq!(end.produced.kcal % fish, 0, "{:?}", end.produced);
            trips += 1;
            caught += end.produced.kcal / fish;
        }
    });
    assert!(trips > 20 && caught > 10, "{trips} trips, {caught} fish");
}

#[test]
fn a_fisher_called_away_keeps_what_they_had_landed_by_then() {
    let mut tried = 0;
    let mut some_way = 0;
    watch(4, |state| {
        if tried >= 5 {
            return;
        }
        for p in &state.foragers {
            let Some(task) = p.task.as_ref().filter(|t| t.kind == TaskKind::Fish) else {
                continue;
            };
            if task.start_minute != state.minute || task.end_minute.0 - state.minute.0 < 40 {
                continue;
            }
            let fish = i64::from(state.config.fish_kcal());
            let (start, end) = (task.start_minute, task.end_minute);
            let landed = |by: Minute| {
                landings(&state.config, p.id, task.production_per_hour, start, by).count() as i64
            };
            let whole = landed(end);
            for part in 1..=4 {
                let stop = Minute(start.0 + (end.0 - start.0) * part / 4);
                let (had, _) = stopped(state, p.id, stop);
                if had.minute == stop {
                    assert_eq!(had.produced.kcal, fish * landed(stop));
                    some_way += i32::from(landed(stop) > 0 && landed(stop) < whole);
                }
            }
            tried += 1;
        }
    });
    assert!(tried >= 5 && some_way > 0, "{tried} {some_way}");
}

#[test]
fn over_many_hours_the_catch_is_the_hourly_rate() {
    let config = ValleyConfig::default();
    for rate in [150, 600, 900] {
        let hours = 20_000;
        let end = Minute(hours * 60);
        let fish = landings(&config, 3, rate, Minute(0), end).count() as i64;
        let (caught, due) = (
            fish * i64::from(config.fish_kcal()),
            i64::from(rate) * hours,
        );
        assert!((caught - due).abs() * 100 < due * 4, "{caught} of {due}");
    }
}

#[test]
fn a_fish_comes_at_no_minute_anyone_could_foretell() {
    let config = ValleyConfig::default();
    let of = |id| -> Vec<Minute> { landings(&config, id, 600, Minute(0), Minute(1_440)).collect() };
    assert_ne!(of(1), of(2));
    let gaps: Vec<i64> = of(1).windows(2).map(|w| w[1].0 - w[0].0).collect();
    assert!(
        gaps.iter().any(|&g| g < 30) && gaps.iter().any(|&g| g > 90),
        "{gaps:?}"
    );
    // Cutting the time in two changes nothing.
    let mut halves: Vec<Minute> = landings(&config, 1, 600, Minute(0), Minute(700)).collect();
    halves.extend(landings(&config, 1, 600, Minute(700), Minute(1_440)));
    assert_eq!(halves, of(1));
}

const PICKING: [TaskKind; 3] = [TaskKind::Pick, TaskKind::Nuts, TaskKind::Store];

/// Those picking fruit now.
fn pickers(state: &ValleyState) -> impl Iterator<Item = (usize, TaskKind)> {
    let at_work = |t: &TaskKind| PICKING.contains(t);
    (state.foragers.iter())
        .filter_map(move |p| Some((p.id, p.task.as_ref().map(|t| t.kind).filter(at_work)?)))
}

/// A year of 24 days has berries and nuts within the first of them.
fn short_year() -> ValleyConfig {
    ValleyConfig {
        days_per_year: 24,
        ..valley()
    }
}

#[test]
fn the_hands_fill_at_the_rate_people_pick() {
    let mut seen = [0; 3];
    watch_in(short_year(), 14, |state| {
        for (id, kind) in pickers(state) {
            let p = &state.foragers[id];
            let task = p.task.as_ref().unwrap();
            let elapsed = state.minute.0 - task.start_minute.0;
            let due = (p.pick_remainder + i64::from(task.production_per_hour) * elapsed) / 60;
            let has: i64 = (picked(state, id, state.minute).iter())
                .map(|s| i64::from(s.takes))
                .sum();
            let whole: i64 = (picked(state, id, task.end_minute).iter())
                .map(|s| i64::from(s.takes))
                .sum();
            assert_eq!(
                has,
                due.min(whole),
                "{kind:?} of {id} at {:?}",
                state.minute
            );
            let slot = PICKING.iter().position(|&k| k == kind).unwrap();
            seen[slot] += i32::from(has > 0 && has < whole);
        }
    });
    assert!(seen.iter().all(|&n| n > 100), "{seen:?}");
}

#[test]
fn no_two_people_pick_the_same_fruit() {
    let mut together = 0;
    watch_in(short_year(), 14, |state| {
        let mut taken = BTreeMap::<usize, i32>::new();
        let mut places = BTreeSet::new();
        for (id, _) in pickers(state) {
            let task = state.foragers[id].task.as_ref().unwrap();
            together += i32::from(!places.insert(task.place_id));
            for share in picked(state, id, task.end_minute) {
                *taken.entry(share.plant).or_default() += share.takes;
            }
        }
        for (plant, kcal) in taken {
            let there = state.stocks.food[plant];
            assert!(kcal <= there, "they take {kcal} of {there}");
        }
    });
    assert!(together > 0);
}

#[test]
fn whoever_stops_picking_has_what_is_gone_from_the_bushes() {
    let mut tried = [0; 3];
    watch_in(short_year(), 14, |state| {
        for (id, kind) in pickers(state) {
            let slot = PICKING.iter().position(|&k| k == kind).unwrap();
            let task = state.foragers[id].task.as_ref().unwrap();
            let long = task.end_minute.0 - task.start_minute.0;
            if tried[slot] >= 4 || task.start_minute != state.minute || long < 20 {
                continue;
            }
            for part in 1..=3 {
                let stop = Minute(task.start_minute.0 + long * part / 4);
                let shares = picked(state, id, stop);
                let (had, after) = stopped(state, id, stop);
                if had.minute != stop {
                    continue;
                }
                let takes: i32 = shares.iter().map(|s| s.takes).sum();
                assert!(takes > 0);
                assert_eq!(had.produced.kcal, i64::from(takes));
                for s in shares {
                    let others: i32 = (pickers(state).filter(|&(o, _)| o != id))
                        .flat_map(|(o, _)| picked(state, o, stop))
                        .filter(|o| o.plant == s.plant)
                        .map(|o| o.takes)
                        .sum();
                    if others == 0 {
                        assert_eq!(after.stocks.hanging_on(s.plant, stop), s.holds - s.takes);
                        tried[slot] += 1;
                    }
                }
            }
        }
    });
    assert!(tried.iter().all(|&n| n >= 4), "{tried:?}");
}

/// `people` hungry at the only thicket with berries on it, which holds the kcal given back.
fn at_a_thicket(people: i32) -> (ValleyState, usize, i32) {
    let mut config = ValleyConfig::flat_land();
    config.founders = people;
    let mut state = create_valley(config).expect("valley");
    let places = state.layout.places.clone();
    let bushes = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::BerryThicket)
        .max_by_key(|&id| places.plant_count(id))
        .expect("berries");
    state.stocks.food.fill(0);
    state.stocks.food_stock.fill(0);
    let ripe = places.capacity(&state.config, bushes);
    state.stocks.set_food(&places, bushes, ripe);
    state.minute = Minute(600);
    state.queue = WakeQueue::new();
    for p in &mut state.foragers {
        p.position = PointCm::new(Cm(places.x[bushes]), Cm(places.y[bushes]));
        p.hearth = p.position;
        p.energy_kcal = Kcal(63_000);
        p.hungry = true;
        p.memory.own_knowledge().fill_all();
        let id = p.id as u32;
        let wake = WakeEntry::new(Minute(600), WakePhase::Person, id, WakeKind::End);
        state.queue.schedule(wake);
    }
    (state, bushes, ripe)
}

#[test]
fn picking_empties_the_nearest_bush_before_the_next() {
    let (mut state, bushes, _) = at_a_thicket(1);
    let order = (state.layout.places).plants_from(bushes, state.foragers[0].position);
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut on_the_way = 0;
    for minute in 601..=640 {
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        let left = |&bush: &usize| state.stocks.hanging_on(bush, state.minute);
        let full = order.iter().map(|&b| state.stocks.food[b]);
        let begun = order.iter().zip(full).filter(|(b, full)| left(b) < *full);
        let hanging: Vec<i32> = begun.map(|(b, _)| left(b)).collect();
        let (last, before) = hanging.split_last().expect("someone picks");
        assert!(before.iter().all(|&kcal| kcal == 0), "{hanging:?}");
        on_the_way += i32::from(*last > 0);
    }
    assert!(on_the_way > 30, "{on_the_way}");
}

#[test]
fn two_at_a_thicket_share_what_hangs_there() {
    let (mut state, bushes, ripe) = at_a_thicket(2);
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut both = 0;
    while state.stocks.food_stock[bushes] > 0 {
        let next = Minute(state.minute.0 + 1);
        assert!(next < Minute(700), "berries left hanging");
        advance_valley_with_cache(&mut state, next, &mut workspace);
        let held: i32 = (0..2)
            .flat_map(|id| picked(&state, id, next))
            .map(|s| s.takes)
            .sum();
        let settled = state.totals.gathered_kcal as i32;
        assert_eq!(settled + held + state.stocks.hanging(bushes, next), ripe);
        both += i32::from(pickers(&state).count() == 2);
        let wrong = check_valley_invariants(&state).err().unwrap_or_default();
        let kinds: Vec<_> = wrong.iter().map(|v| v.kind).collect();
        assert!(
            !kinds.contains(&InvariantKind::StructuralBounds),
            "{wrong:?}"
        );
    }
    assert!(both > 30, "{both}");
    assert_eq!(state.totals.gathered_kcal, i64::from(ripe));
}
