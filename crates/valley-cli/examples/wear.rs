//! Shelters and the dead over some days: hours spent building and mending, what stands and what is
//! empty, who has a roof, who lives, and how long it took to simulate.
//!
//! `cargo run --release -p valley-cli --example wear -- <first seed> <seeds> <days>`

use std::time::Instant;
use valley_core::burial::Way;
use valley_core::config::ValleyConfig;
use valley_core::engine::{DeathCause, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::huts::{Tier, hut_over};
use valley_core::units::Minute;

/// Minutes between two looks at what everyone is doing.
const STEP: i64 = 10;

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let arg = |i: usize, or: i64| args.get(i).copied().unwrap_or(or);
    let days = arg(2, 90);
    println!(
        "seed days alive starved deaths | build h, mend h, dig h | standing empty | roof people | buried, being, new, unfound, left | in a pit, median days | s"
    );
    for seed in arg(0, 1)..arg(0, 1) + arg(1, 6) {
        let mut state = create_valley(ValleyConfig {
            seed: seed as u32,
            ..ValleyConfig::default()
        })
        .expect("valley");
        state.record_events = false;
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let start = Instant::now();
        let mut spent = [0i64; 3];
        for step in 1..=days * 1_440 / STEP {
            advance_valley_with_cache(&mut state, Minute(step * STEP), &mut workspace);
            for person in state.foragers.iter().filter(|p| p.alive) {
                let Some(task) = &person.task else { continue };
                let reason = format!("{:?}", task.reason);
                let has = |word: &str| reason.contains(word);
                if has("Mend") {
                    spent[1] += STEP;
                } else if has("Hut") || has("Shelter") || has("ToImprove") {
                    spent[0] += STEP;
                } else if has("Grave") || has("Dead") {
                    spent[2] += STEP;
                }
            }
        }
        let took = start.elapsed().as_secs_f64();
        let living: Vec<usize> = state
            .foragers
            .iter()
            .filter(|p| p.alive)
            .map(|p| p.id)
            .collect();
        let starved = state.foragers.iter().filter(|p| {
            let hungry = |c: &DeathCause| matches!(c, DeathCause::Starvation);
            !p.alive && p.death_causes.iter().any(hungry)
        });
        let kinds = |empty: bool| {
            [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse].map(|tier| {
                state
                    .huts
                    .iter()
                    .filter(|h| {
                        h.stands() && h.tier == tier && h.abandoned_minute.is_some() == empty
                    })
                    .count()
            })
        };
        // Of the dead: buried, being buried, dead for less than three days, found by nobody, and
        // known to somebody who left them.
        let mut dead = [0; 5];
        let mut waited = Vec::new();
        let mut pits = 0;
        for d in &state.dead {
            let old = state.minute.0 - d.died.0 > 3 * 1_440;
            let at = match d.buried {
                Some(_) => 0,
                None if d.way.is_some() => 1,
                None if !old => 2,
                None if d.known_to.is_empty() => 3,
                None => 4,
            };
            dead[at] += 1;
            if let Some(minute) = d.buried {
                waited.push((minute.0 - d.died.0) as f64 / 1_440.0);
                pits += i32::from(d.way == Some(Way::Pit));
            }
        }
        waited.sort_by(f64::total_cmp);
        let median = waited.get(waited.len() / 2).copied().unwrap_or(0.0);
        let roofed = living.iter().filter(|&&id| hut_over(&state, id).is_some());
        println!(
            "{seed} {days} {} {} {} | {} {} {} | {:?} {:?} | {} {} | {dead:?} | {pits} {median:.1} | {took:.1}",
            living.len(),
            starved.count(),
            state.foragers.len() - living.len(),
            spent[0] / 60,
            spent[1] / 60,
            spent[2] / 60,
            kinds(false),
            kinds(true),
            roofed.count(),
            living.len(),
        );
    }
}
