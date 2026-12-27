//! How often people go for stones, how many they bring each time, and how long it takes them.
//!
//! `cargo run --release -p valley-cli --example stone_trips -- <days> <seed>...`

use std::collections::BTreeMap;

use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyEvent, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::Minute;

/// More tasks for stones in a day than anybody has a use for.
const MOST: i32 = 12;

fn run(seed: u32, days: i64) -> String {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let mut state = create_valley(config).expect("valley");
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut stooped = 0;
    let mut brought: BTreeMap<i32, i32> = BTreeMap::new();
    // Tasks and minutes of walking for stones, by day and person.
    let mut days_of: BTreeMap<(i64, usize), (i32, i64)> = BTreeMap::new();
    // Times picked up and minutes walked, by what for.
    let mut by_reason: BTreeMap<String, (i32, i64)> = BTreeMap::new();
    for hour in 1..=days * 24 {
        advance_valley_with_cache(&mut state, Minute(hour * 60), &mut workspace);
        for event in std::mem::take(&mut state.last_interval) {
            let ValleyEvent::TaskEnd(e) = event else {
                continue;
            };
            if !matches!(
                e.task.reason,
                ActionReason::FetchingAStoneForFlakes
                    | ActionReason::PickingUpAStone
                    | ActionReason::FetchingAStoneToPractise
            ) {
                continue;
            }
            let minutes = e.minute.0 - e.task.start_minute.0;
            let day = days_of
                .entry((e.minute.0 / 1_440, e.forager_id))
                .or_default();
            day.0 += 1;
            let why = by_reason.entry(format!("{:?}", e.task.reason)).or_default();
            if e.task.kind == TaskKind::Walk {
                day.1 += minutes;
                why.1 += minutes;
            } else {
                stooped += minutes;
                why.0 += i32::from(e.produced.stones > 0);
                *brought.entry(e.produced.stones).or_default() += 1;
            }
        }
    }
    let trips: i32 = brought
        .iter()
        .filter(|(n, _)| **n > 0)
        .map(|(_, t)| t)
        .sum();
    let stones: i32 = brought.iter().map(|(n, t)| n * t).sum();
    let used = state.totals.cord.stones_flaked + state.totals.stones_worked;
    // Some walk to and fro all day without ever getting there; they are counted apart.
    let astray = |&&(tasks, _): &&(i32, i64)| tasks > MOST;
    let walked = |stray: bool| -> i64 {
        let of = days_of.values().filter(|d| astray(d) == stray);
        of.map(|d| d.1).sum()
    };
    format!(
        "seed {seed}: {trips} times picked up {stones} stones, used {used}, {} minutes walked for \
         them and {stooped} picking up; stones at a time {brought:?}; {} days of a person with more \
         than {MOST} tasks for stones, {} minutes; picked up and walked by reason {by_reason:?}\n",
        walked(false),
        days_of.values().filter(astray).count(),
        walked(true),
    )
}

fn main() {
    let mut args = std::env::args().skip(1);
    let days = args.next().and_then(|a| a.parse().ok()).unwrap_or(25);
    let seeds: Vec<u32> = args.filter_map(|a| a.parse().ok()).collect();
    for seed in seeds {
        print!("{}", run(seed, days));
    }
}
