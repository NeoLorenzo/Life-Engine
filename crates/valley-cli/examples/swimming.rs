//! How often people swim for fun, by the time of the year and the warmth of the air and the water.
//!
//! `cargo run --release -p valley-cli --example swimming -- <days> <arrival per mille> <seed> [<seed> ...]`

use std::collections::BTreeMap;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyEvent, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::units::{MINUTES_PER_DAY, Minute, PerMille};

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("whole numbers"))
        .collect();
    let [days, arrival, ref seeds @ ..] = args[..] else {
        panic!("give the days, the arrival and a seed");
    };
    for &seed in seeds {
        let mut state = create_valley(ValleyConfig {
            seed: seed as u32,
            arrival_per_mille: PerMille(arrival as i32),
            ..ValleyConfig::default()
        })
        .expect("valley");
        state.record_events = true;
        let mut workspace = ValleyWorkspace::for_valley(&state);
        // Hours of daylight lived through, and swims, by degrees of the air.
        let mut hours: BTreeMap<i32, i64> = BTreeMap::new();
        let mut swims: BTreeMap<i32, i64> = BTreeMap::new();
        let (mut lives, mut minutes, mut in_company, mut children) = (0, 0, 0, 0);
        let (mut warmest, mut who) = (0, std::collections::BTreeSet::new());
        for hour in 1..=days * 24 {
            advance_valley_with_cache(&mut state, Minute(hour * 60), &mut workspace);
            *hours
                .entry(state.sky.now.air.div_euclid(200) * 2)
                .or_default() += 1;
            let lakes = state.sky.lakes.iter().map(|l| l.water);
            warmest = lakes.max().unwrap_or(0).max(warmest);
            lives += state.foragers.iter().filter(|p| p.alive).count() as i64 * 60;
            for event in &state.last_interval {
                let ValleyEvent::Swam(e) = event else {
                    continue;
                };
                *swims.entry(e.air.div_euclid(200) * 2).or_default() += 1;
                minutes += e.minute.0 - e.began.0;
                in_company += i64::from(!e.with.is_empty());
                let grown = state.foragers[e.forager_id].nature.work_per_mille.0 >= 1_000;
                children += i64::from(!grown);
                who.insert(e.forager_id);
            }
        }
        let all: i64 = swims.values().sum();
        println!(
            "seed {seed}, from {arrival} per mille of the year: {all} swims by {} of {} people in \
             {days} days, {:.2} a person a day, {:.0} minutes each, {in_company} with others, \
             {children} by children; warmest lake {:.1}",
            who.len(),
            state.foragers.len(),
            all as f64 * MINUTES_PER_DAY as f64 / lives as f64,
            minutes as f64 / all.max(1) as f64,
            f64::from(warmest) / 100.0,
        );
        println!("  hours by degrees of the air {hours:?}\n  swims {swims:?}");
    }
}
