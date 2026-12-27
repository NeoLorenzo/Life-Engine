//! What people catch and pick is theirs from the minute they get it, wherever they stop.

use crate::shared_land::create_valley;
use std::collections::{BTreeMap, BTreeSet};

use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    TaskEndEvent, ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache,
};
use valley_core::food::{FoodKind, FoodLot};
use valley_core::gathering::{Landed, catches, landings, picked};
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

/// The same people, who fish with spears and cook on spits.
fn skilled() -> ValleyConfig {
    valley().skilled()
}

/// Runs `days` minute by minute and shows each minute's state to `see`.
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
        WakeKind::Address,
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

/// Weights of a fish that there can be, in kcal, from the lightest to the heaviest.
fn fish_there_are(config: &ValleyConfig) -> std::ops::RangeInclusive<i32> {
    let kcal = |grams: i32| grams * config.fish_kcal_per_kg.0 / 1_000;
    let sizes = config.fish_sizes;
    kcal(sizes[0].from_grams)..=kcal(sizes[sizes.len() - 1].to_grams)
}

#[test]
fn every_fish_landed_is_in_the_hand_at_its_own_weight() {
    let (mut trips, mut weights) = (0, BTreeSet::new());
    let mut fishing: BTreeMap<usize, Vec<Landed>> = BTreeMap::new();
    let mut water_stock: BTreeMap<i32, i64> = BTreeMap::new();
    watch_in(skilled(), 6, |state| {
        for event in &state.last_interval {
            match event {
                ValleyEvent::FishRegrowth(e) => {
                    *water_stock.entry(e.body_id).or_default() += e.kcal;
                }
                ValleyEvent::TaskEnd(end) if end.task.kind == TaskKind::Fish => {
                    // They may have been called away before the last ones, or another fisher may
                    // have emptied the water on the same minute.
                    let mut caught = fishing.remove(&end.forager_id).unwrap_or_default();
                    caught.retain(|fish| fish.minute <= end.minute);
                    if let Some(pid) = end.task.place_id
                        && let Some(bank) = state.foragers[end.forager_id]
                            .memory
                            .known_banks
                            .get_in(&state.nav, pid)
                        && let Some(left) = water_stock.get_mut(&bank.body_id)
                    {
                        caught.retain(|fish| {
                            let kcal = i64::from(fish.kcal.0);
                            let fits = kcal <= *left;
                            if fits {
                                *left -= kcal;
                            }
                            fits
                        });
                    }
                    let whole: i64 = caught.iter().map(|fish| i64::from(fish.kcal.0)).sum();
                    assert_eq!(end.produced.kcal, whole);
                    let carried = &state.foragers[end.forager_id].carried;
                    // What they ate at once is gone again.
                    if end.ate_kcal.is_some_and(|ate| ate > 0) {
                        continue;
                    }
                    for kcal in caught {
                        let kcal = kcal.kcal.0;
                        assert!(fish_there_are(&state.config).contains(&kcal), "{kcal}");
                        let is_it = |l: &&FoodLot| l.food == FoodKind::Fish && l.kcal.0 == kcal;
                        assert!(carried.iter().any(|l| is_it(&l)), "{kcal} in {carried:?}");
                        weights.insert(kcal);
                    }
                    trips += 1;
                }
                _ => {}
            }
        }
        for w in &state.fish {
            water_stock.insert(w.body_id, w.stock);
        }
        for p in &state.foragers {
            let at_it = p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Fish);
            if at_it {
                fishing.insert(p.id, catches(state, p.id));
            }
        }
    });
    assert!(trips > 20 && weights.len() > 10, "{trips} {weights:?}");
}

#[test]
fn nobody_loses_a_fish_from_the_hand_to_another_fisher() {
    let mut tried = 0;
    let config = ValleyConfig {
        founders: 24,
        ..skilled()
    };
    watch_in(config, 4, |state| {
        if tried >= 5 {
            return;
        }
        let now = state.minute;
        let in_hand = |state: &ValleyState, id| {
            let mut fish = catches(state, id);
            fish.retain(|fish| fish.minute <= now);
            fish
        };
        let mut at: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
        for p in &state.foragers {
            let task = p.task.as_ref();
            let task = task.filter(|t| t.kind == TaskKind::Fish && t.end_minute.0 > now.0 + 1);
            if let Some(place) = task.and_then(|t| t.place_id)
                && !in_hand(state, p.id).is_empty()
            {
                let bank = p.memory.known_banks.get_in(&state.nav, place);
                at.entry(bank.expect("known").body_id)
                    .or_default()
                    .push(p.id);
            }
        }
        for (body, ids) in at.into_iter().filter(|(_, ids)| ids.len() > 1) {
            // One fish fewer in the water than they would have between them.
            let mut state = state.clone();
            let kcal = |fish: Vec<Landed>| fish.iter().map(|f| i64::from(f.kcal.0)).sum::<i64>();
            let all: i64 = ids.iter().map(|&id| kcal(in_hand(&state, id))).sum();
            let water = state.fish.iter_mut().find(|w| w.body_id == body);
            let water = water.expect("water");
            let gone = water.stock - (all - 1);
            water.stock -= gone;
            state.fish_kcal -= gone;
            state.totals.initial_kcal -= gone;
            let had: Vec<_> = ids.iter().map(|&id| in_hand(&state, id)).collect();
            assert!(had.iter().cloned().map(kcal).sum::<i64>() < all);
            let (_, after) = stopped(&state, ids[0], Minute(now.0 + 1));
            for (&id, had) in ids.iter().zip(&had).skip(1) {
                let task = |state: &ValleyState| state.foragers[id].task.clone();
                if task(&after).map(|t| t.start_minute) == task(&state).map(|t| t.start_minute) {
                    assert_eq!(in_hand(&after, id), *had);
                    tried += 1;
                }
            }
        }
    });
    assert!(tried >= 5, "{tried}");
}

#[test]
fn a_fisher_called_away_keeps_what_they_had_landed_by_then() {
    let mut tried = 0;
    let mut some_way = 0;
    watch_in(skilled(), 4, |state| {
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
            let (start, end) = (task.start_minute, task.end_minute);
            // No more than there is in the water.
            let fish = catches(state, p.id);
            let landed = |by: Minute| {
                (fish.iter().filter(|fish| fish.minute <= by))
                    .map(|fish| i64::from(fish.kcal.0))
                    .sum::<i64>()
            };
            let whole = landed(end);
            for part in 1..=4 {
                let stop = Minute(start.0 + (end.0 - start.0) * part / 4);
                let (had, _) = stopped(state, p.id, stop);
                if had.minute == stop {
                    assert_eq!(had.produced.kcal, landed(stop));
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
    // From the bare hand to more than a fish a minute.
    for rate in [40, 150, 600, 900, 20_000] {
        // As many fish at any rate.
        let hours = 40_000 * 600 / i64::from(rate);
        let (mut caught, due) = (0, i64::from(rate) * hours);
        for id in 0..4 {
            let end = Minute(hours * 60 / 4);
            let fish = landings(&config, id, rate, Minute(0), end);
            caught += fish.map(|fish| i64::from(fish.kcal.0)).sum::<i64>();
        }
        assert!(
            (caught - due).abs() * 100 < due * 2,
            "{rate}: {caught} of {due}"
        );
    }
}

#[test]
fn small_fish_are_common_and_big_ones_rare() {
    let config = ValleyConfig::default();
    let hours = 40_000;
    let fish: Vec<i32> = landings(&config, 3, 600, Minute(0), Minute(hours * 60))
        .map(|fish| fish.kcal.0)
        .collect();
    let all = fish.len() as i64;
    let whole: i64 = config.fish_sizes.iter().map(|s| i64::from(s.count)).sum();
    for size in config.fish_sizes {
        let kcal = |grams: i32| grams * config.fish_kcal_per_kg.0 / 1_000;
        let class = kcal(size.from_grams)..kcal(size.to_grams);
        let seen = fish.iter().filter(|kcal| class.contains(kcal)).count() as i64;
        let due = all * i64::from(size.count) / whole;
        // Four times what chance alone gives.
        assert!(
            (seen - due).pow(2) < 16 * due.max(1),
            "{size:?}: {seen}, {due}"
        );
    }
    assert_eq!(fish.iter().filter(|f| **f < 30).count(), 0);
    let mean = fish.iter().map(|&f| i64::from(f)).sum::<i64>() / all;
    assert!(
        (mean - i64::from(config.mean_fish_kcal())).abs() < 5,
        "{mean}"
    );
}

/// Every fish somebody has, on the way, on the racks and in the store, is no heavier than the
/// biggest there is, and many are there at the weight they came out of the water with. What comes
/// off the fire is a piece of one raw fish they had; it is eaten from at once, so it is seldom whole.
#[test]
fn a_fish_stays_one_fish_until_it_is_eaten() {
    let mut landed = BTreeSet::new();
    let mut kept: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut raw: BTreeMap<usize, i32> = BTreeMap::new();
    let mut cooked = 0;
    // Mostly nothing is left of a cooked fish after the meal, so it takes a while to see some.
    watch_in(skilled(), 40, |state| {
        let most = *fish_there_are(&state.config).end();
        for end in ended(state).filter(|e| e.task.kind == TaskKind::Fish) {
            let (task, id) = (&end.task, end.forager_id);
            let rate = task.production_per_hour;
            let fish = landings(&state.config, id, rate, task.start_minute, end.minute);
            landed.extend(fish.map(|fish| fish.kcal.0));
        }
        for p in &state.foragers {
            let lots = || p.carried.iter().chain(&p.store);
            for lot in lots() {
                if lot.food == FoodKind::CookedFish && lot.harvest_tick == state.minute {
                    let had = raw.get(&p.id).copied().unwrap_or(0);
                    assert!(lot.kcal.0 <= had, "cooked {} of {had}", lot.kcal.0);
                    cooked += 1;
                }
            }
            let fish = lots().filter(|lot| lot.food == FoodKind::Fish);
            raw.insert(p.id, fish.map(|lot| lot.kcal.0).max().unwrap_or(0));
        }
        if state.minute.0 % 60 != 0 {
            return;
        }
        let mut see = |what, kcal: i32| {
            assert!(kcal <= most, "{what}: {kcal}");
            let of = kept.entry(what).or_default();
            of.0 += 1;
            of.1 += usize::from(landed.contains(&kcal));
        };
        for p in &state.foragers {
            for lot in p.carried.iter().chain(&p.store) {
                match lot.food {
                    FoodKind::Fish => see("fresh", lot.kcal.0),
                    FoodKind::DriedFish => see("dried", lot.kcal.0),
                    _ => {}
                }
            }
            for h in &p.larder.hanging {
                if h.food == FoodKind::Fish {
                    see("hung", h.kcal.0);
                }
            }
        }
    });
    assert!(cooked > 0);
    for what in ["fresh", "hung", "dried"] {
        let (all, whole) = kept.get(what).copied().unwrap_or_default();
        assert!(all > 0 && whole * 2 > all, "{what}: {whole} of {all} whole");
    }
}

#[test]
fn a_fish_comes_at_no_minute_anyone_could_foretell() {
    let config = ValleyConfig::default();
    let of = |id| -> Vec<Landed> { landings(&config, id, 600, Minute(0), Minute(1_440)).collect() };
    assert_ne!(of(1), of(2));
    let gaps: Vec<i64> = of(1)
        .windows(2)
        .map(|w| w[1].minute.0 - w[0].minute.0)
        .collect();
    assert!(
        gaps.iter().any(|&g| g < 7) && gaps.iter().any(|&g| g > 22),
        "{gaps:?}"
    );
    // Cutting the time in two changes nothing.
    let mut halves: Vec<Landed> = landings(&config, 1, 600, Minute(0), Minute(700)).collect();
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

/// A year of 24 days has berries and nuts within the first of them. In this valley people pick
/// berries and nuts to eat and nuts to store, all three.
fn short_year() -> ValleyConfig {
    ValleyConfig {
        seed: 9,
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
                due.clamp(0, whole),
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
                // Whoever has only had time to crack what they ate has nothing yet.
                let picking = &state.stocks.pickers[&id];
                let worked =
                    picking.left_over + i64::from(picking.rate) * (stop.0 - state.minute.0);
                assert!(takes > 0 || worked < 60, "{kind:?} of {id}: {worked}");
                assert_eq!(had.produced.kcal, i64::from(takes));
                for s in shares {
                    // Somebody may also have come to it since.
                    let others: i32 = [state, &after]
                        .into_iter()
                        .flat_map(|state| pickers(state).map(move |(o, _)| (state, o)))
                        .filter(|&(_, o)| o != id)
                        .flat_map(|(state, o)| picked(state, o, stop))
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
