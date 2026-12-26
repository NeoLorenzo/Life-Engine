//! Who lives and who dies of what, the wood burned and the shelters standing, season by season.
//!
//! `cargo run --release -p valley-cli --example weather_toll -- [calm] <days> <seed> <seed> ...`
//!
//! Clothes are counted as capes, leggings, shoes and tunics. With `calm` there is no weather, for comparison.

use std::collections::BTreeMap;
use std::fmt::Write;
use valley_core::clothes::Garment;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::growth::{age_milli, age_years};
use valley_core::units::Minute;

/// Days between two lines: a third of the 90-day year.
const SPAN: i64 = 30;

/// Valleys lived through at the same time.
const AT_ONCE: usize = 3;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let weather = args.first().is_none_or(|a| a != "calm");
    if !weather {
        args.remove(0);
    }
    let numbers: Vec<i64> = args
        .iter()
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let days = numbers[0];
    for seeds in numbers[1..].chunks(AT_ONCE) {
        std::thread::scope(|scope| {
            let runs: Vec<_> = seeds
                .iter()
                .map(|&seed| scope.spawn(move || toll(seed, days, weather)))
                .collect();
            for run in runs {
                print!("{}", run.join().expect("a whole life of a valley"));
            }
        });
    }
}

fn toll(seed: i64, days: i64, weather: bool) -> String {
    let mut out = String::new();
    let mut state = create_valley(ValleyConfig {
        seed: seed as u32,
        weather,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let start = std::time::Instant::now();
    writeln!(
        out,
        "seed {seed}{}",
        if weather { "" } else { " without weather" }
    )
    .unwrap();
    let mut told = vec![false; state.foragers.len()];
    for day in 1..=days {
        advance_valley_with_cache(&mut state, Minute(day * 1_440), &mut workspace);
        told.resize(state.foragers.len(), false);
        for p in state.foragers.iter().filter(|p| !p.alive) {
            if !std::mem::replace(&mut told[p.id], true) {
                let at = p.death_minute.unwrap_or(Minute(0));
                writeln!(
                    out,
                    "  death: day {} hour {} age {} {:?} group {:?}",
                    at.0 / 1_440,
                    at.0 / 60 % 24,
                    age_years(age_milli(&state.config, p.birth_minute, at)),
                    p.death_causes,
                    p.group_id,
                )
                .unwrap();
            }
        }
        if day % SPAN != 0 && day != days {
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
        let living = || state.foragers.iter().filter(|p| p.alive);
        let clothes = Garment::ALL.map(|g| living().filter(|p| p.clothes.has(g)).count());
        let knowers = Garment::ALL.map(|g| living().filter(|p| p.knows(g.skill())).count());
        writeln!(
            out,
                "  day {day}: alive {} of {} | dead {causes:?} | wood burned {} | shelters {huts:?} | clothes {clothes:?} of {knowers:?} who know | {:.0} s",
                state.foragers.iter().filter(|p| p.alive).count(),
                state.foragers.len(),
                state.totals.burned_wood,
                start.elapsed().as_secs_f64(),
            )
            .unwrap();
    }
    out
}
