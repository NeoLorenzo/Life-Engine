//! How people live and die over the years, half a year at a time.
//!
//! `cargo run --release -p valley-cli --example years -- <seed> <days>`

use std::collections::BTreeMap;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::growth::{age_milli, age_years};
use valley_core::stores::store_kcal;
use valley_core::units::Minute;

const STEP: i64 = 20;
const SPAN: i64 = 45;

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let mut state = create_valley(ValleyConfig {
        seed: args[0] as u32,
        ..ValleyConfig::default()
    })
    .expect("valley");
    // Nothing here reads them, and ten years of events fill a gigabyte.
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut spent: BTreeMap<String, i64> = BTreeMap::new();
    let (mut grown_seen, mut dead_grown, mut dead_young) = (0, 0, 0);
    for step in 1..=args[1] * 1_440 / STEP {
        let at = Minute(step * STEP);
        advance_valley_with_cache(&mut state, at, &mut workspace);
        for p in &state.foragers {
            let grown = age_years(age_milli(&state.config, p.birth_minute, at)) >= 15;
            if !p.alive {
                if p.death_minute.is_some_and(|m| m.0 > at.0 - STEP) {
                    *if grown {
                        &mut dead_grown
                    } else {
                        &mut dead_young
                    } += 1;
                }
            } else if grown {
                grown_seen += 1;
                *spent
                    .entry(
                        p.task
                            .as_ref()
                            .map_or("None".into(), |t| format!("{:?}", t.kind)),
                    )
                    .or_default() += 1;
            }
        }
        if step * STEP % (SPAN * 1_440) != 0 {
            continue;
        }
        let alive = state.foragers.iter().filter(|p| p.alive);
        let mut camps: BTreeMap<usize, i64> = BTreeMap::new();
        alive
            .clone()
            .filter_map(|p| p.group_id)
            .for_each(|g| *camps.entry(g).or_default() += 1);
        let store: i64 = alive.clone().map(|p| store_kcal(&p.store)).sum();
        let fish: i64 = state.fish.iter().map(|f| f.stock).sum();
        println!(
            "day {} alive {} grown {} dead {dead_grown}+{dead_young} store {} fish {} camps {:?} | {}",
            step * STEP / 1_440,
            alive.count(),
            grown_seen / (SPAN * 1_440 / STEP),
            store / 1_000,
            fish / 1_000,
            camps.values().collect::<Vec<_>>(),
            spent
                .iter()
                .map(|(k, n)| format!("{k} {}", n * 1_440 / grown_seen.max(1)))
                .collect::<Vec<_>>()
                .join(" ")
        );
        spent.clear();
        (grown_seen, dead_grown, dead_young) = (0, 0, 0);
    }
}
