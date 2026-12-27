//! Counts how long people walk to and fro between errands without getting anything: they set out for
//! one, turn to another before they have done anything for the first, and then take up the first
//! again. Picking something up, bringing it home, looking into a trap and looking round new land
//! are all something.
//!
//! `cargo run --release -p valley-cli --example turning_back -- <days> <seed>...`

use std::collections::BTreeMap;

use valley_core::config::ValleyConfig;
use valley_core::engine::{
    Forager, ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley,
};
use valley_core::food::carried_kcal;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::Minute;

type Pair = (ActionReason, ActionReason);

/// Times and minutes by pair of errands, and the person and day of the longest of them.
fn run(seed: u32, days: i64) -> Vec<(i64, i32, Pair, usize, i64, i64)> {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let mut state = create_valley(config).expect("valley");
    let mut workspace = ValleyWorkspace::for_valley(&state);
    // The walks each has made since they last did anything else, by what for and how long.
    let mut walks: BTreeMap<usize, Vec<(ActionReason, i64)>> = BTreeMap::new();
    let mut found: Vec<(i64, i32, Pair, usize, i64, i64)> = Vec::new();
    let has = |s: &ValleyState, p: &Forager| {
        let lying = s.arms.lying.iter().filter(|l| l.owner == p.id).count();
        (carried_kcal(&p.carried), p.gear.clone(), p.trip_wood, lying)
    };
    for minute in state.minute.0 + 1..=days * 1_440 {
        let had: Vec<_> = state.foragers.iter().map(|p| has(&state, p)).collect();
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        for event in std::mem::take(&mut state.last_interval) {
            let ValleyEvent::TaskEnd(e) = event else {
                continue;
            };
            let run = walks.entry(e.forager_id).or_default();
            if e.task.kind != TaskKind::Walk || e.task.reason == ActionReason::Exploring {
                run.clear();
                continue;
            }
            let (why, minutes) = (e.task.reason, e.minute.0 - e.task.start_minute.0);
            let before = run.iter().rposition(|w| w.0 == why);
            if let Some(i) = before
                && i + 1 < run.len()
            {
                // Everything since they first set out for this was for nothing.
                let lost: i64 = run[i..].iter().map(|w| w.1).sum();
                let other = run[i + 1].0;
                let day = e.minute.0 / 1_440;
                let same = |f: &&mut (i64, i32, Pair, usize, i64, i64)| {
                    (f.2 == (why, other) || f.2 == (other, why))
                        && f.3 == e.forager_id
                        && f.4 == day
                };
                match found.iter_mut().find(same) {
                    Some(f) => (f.0, f.1) = (f.0 + lost, f.1 + 1),
                    None => {
                        found.push((lost, 1, (why, other), e.forager_id, day, e.minute.0 % 1_440))
                    }
                }
                run.clear();
            }
            run.push((why, minutes));
        }
        for (id, had) in had.into_iter().enumerate() {
            let now = has(&state, &state.foragers[id]);
            // What they eat on the way is no gain.
            let food = now.0 > had.0 || now.0 == 0 && had.0 > 0;
            let traps = &state.traps.list;
            let looked = traps.iter().any(|t| t.owner == id && t.checked.0 == minute);
            if food || (now.1, now.2, now.3) != (had.1, had.2, had.3) || looked {
                walks.remove(&id);
            }
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found
}

fn main() {
    let mut args = std::env::args().skip(1);
    let days = args.next().and_then(|a| a.parse().ok()).unwrap_or(25);
    let seeds: Vec<u32> = args.filter_map(|a| a.parse().ok()).collect();
    let mut pairs: BTreeMap<String, (i64, i32)> = BTreeMap::new();
    for seed in seeds {
        let found = run(seed, days);
        let (minutes, times) = found.iter().fold((0, 0), |s, f| (s.0 + f.0, s.1 + f.1));
        println!("seed {seed}: {minutes} minutes, {times} times");
        for (minutes, times, pair, who, day, from) in found.iter().take(5) {
            println!(
                "  {minutes} minutes, {times} times, {pair:?}, person {who}, day {day} from {from}"
            );
        }
        for f in found {
            let (a, b) = (format!("{:?}", f.2.0), format!("{:?}", f.2.1));
            let name = if a < b {
                format!("{a} and {b}")
            } else {
                format!("{b} and {a}")
            };
            let all = pairs.entry(name).or_default();
            *all = (all.0 + f.0, all.1 + f.1);
        }
    }
    let mut pairs: Vec<_> = pairs.into_iter().collect();
    pairs.sort_by_key(|p| std::cmp::Reverse(p.1.0));
    for (name, (minutes, times)) in pairs {
        println!("{minutes:6} minutes {times:4} times  {name}");
    }
}
