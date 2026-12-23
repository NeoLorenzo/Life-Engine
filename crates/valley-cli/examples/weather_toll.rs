//! Who lives and who dies of what, the wood burned and the shelters standing, season by season.
//!
//! `cargo run --release -p valley-cli --example weather_toll -- <days> <seed> <seed> ...`

use std::collections::BTreeMap;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::growth::{age_milli, age_years};
use valley_core::units::Minute;

/// Days between two lines: a third of the 90-day year.
const SPAN: i64 = 30;

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    for &seed in &args[1..] {
        let mut state = create_valley(ValleyConfig {
            seed: seed as u32,
            ..ValleyConfig::default()
        })
        .expect("valley");
        state.record_events = false;
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let start = std::time::Instant::now();
        println!("seed {seed}");
        let mut told = vec![false; state.foragers.len()];
        for day in 1..=args[0] {
            advance_valley_with_cache(&mut state, Minute(day * 1_440), &mut workspace);
            told.resize(state.foragers.len(), false);
            for p in state.foragers.iter().filter(|p| !p.alive) {
                if !std::mem::replace(&mut told[p.id], true) {
                    let at = p.death_minute.unwrap_or(Minute(0));
                    println!(
                        "  death: day {} hour {} age {} {:?} group {:?}",
                        at.0 / 1_440,
                        at.0 / 60 % 24,
                        age_years(age_milli(&state.config, p.birth_minute, at)),
                        p.death_causes,
                        p.group_id,
                    );
                }
            }
            if day % SPAN != 0 && day != args[0] {
                continue;
            }
            let mut causes: BTreeMap<String, i32> = BTreeMap::new();
            for p in state.foragers.iter().filter(|p| !p.alive) {
                *causes.entry(format!("{:?}", p.death_causes)).or_default() += 1;
            }
            let mut huts: BTreeMap<String, i32> = BTreeMap::new();
            for hut in state.huts.iter().filter(|h| h.sleeps > 0) {
                *huts.entry(format!("{:?}", hut.tier)).or_default() += 1;
            }
            println!(
                "  day {day}: alive {} of {} | dead {causes:?} | wood burned {} | shelters {huts:?} | {:.0} s",
                state.foragers.iter().filter(|p| p.alive).count(),
                state.foragers.len(),
                state.totals.burned_wood,
                start.elapsed().as_secs_f64(),
            );
        }
    }
}
