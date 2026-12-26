//! How much time people give to the ground of their camp, who does it, what the camps look like and
//! where people spend the evening.
//!
//! `cargo run --release -p valley-cli --example camp_care -- <days> <seed> [<seed> ...]`

use valley_core::calendar::is_daylight;
use valley_core::camp_care::{GROUND_DM2, is_care};
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::tasks::ActionReason;
use valley_core::units::{MINUTES_PER_DAY, Minute};

/// Minutes between two looks at everybody.
const STEP: i64 = 5;

fn report(seed: u32, days: i64) {
    let mut state = create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut care = vec![0i64; state.foragers.len()];
    let (mut by_fire, mut at_home, mut on_a_log, mut lives) = (0i64, 0i64, 0i64, 0i64);
    for step in 1..=days * MINUTES_PER_DAY / STEP {
        let at = Minute(step * STEP);
        advance_valley_with_cache(&mut state, at, &mut workspace);
        care.resize(state.foragers.len(), 0);
        for p in state.foragers.iter().filter(|p| p.alive) {
            lives += STEP;
            let Some(task) = &p.task else { continue };
            if is_care(task.reason) {
                care[p.id] += STEP;
            }
            if is_daylight(&state.config, at) {
                continue;
            }
            by_fire += STEP * i64::from(task.reason == ActionReason::ByTheFire);
            at_home += STEP * i64::from(task.reason == ActionReason::RestingAtHome);
            let ground = state.grounds.iter().find(|g| g.at == p.position);
            let seat = ground.zip(p.evening.place).is_some_and(|(g, k)| g.seats(k));
            on_a_log += STEP * i64::from(seat && task.reason == ActionReason::ByTheFire);
        }
    }
    let mut grown: Vec<_> = (state.foragers.iter())
        .filter(|p| p.alive && p.nature.work_per_mille.0 >= 1_000)
        .map(|p| (p.nature.traits.conscientiousness, care[p.id]))
        .collect();
    grown.sort_unstable();
    let third = (grown.len() / 3).max(1);
    let mean = |part: &[(i32, i64)]| {
        part.iter().map(|p| p.1).sum::<i64>() as f64 / part.len() as f64 / days as f64
    };
    let person_days = lives as f64 / MINUTES_PER_DAY as f64;
    println!(
        "seed {seed}, {days} days, {} alive\n  care: {:.1} minutes a grown person a day; least conscientious third {:.1}, middle {:.1}, most {:.1}\n  after dark, minutes a person a day: by a fire {:.0} (on a log {:.0}), resting at home {:.0}",
        state.foragers.iter().filter(|p| p.alive).count(),
        mean(&grown),
        mean(&grown[..third]),
        mean(&grown[third..grown.len() - third]),
        mean(&grown[grown.len() - third..]),
        by_fire as f64 / person_days,
        on_a_log as f64 / person_days,
        at_home as f64 / person_days,
    );
    for g in &state.grounds {
        let fire = |p: &&valley_core::engine::Forager| {
            p.alive && valley_core::camp_care::fire_of(&state, p) == g.at
        };
        let living = state.foragers.iter().filter(fire).count();
        if living == 0 {
            continue;
        }
        println!(
            "  {} of {}: {}% cleared, {} logs, {} g lying about, {} kg heap",
            if g.shared { "camp" } else { "hearth" },
            living,
            100 - g.plants_dm2 * 100 / GROUND_DM2,
            g.logs.len(),
            g.rubbish_g,
            g.heap_g / 1_000,
        );
    }
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    for &seed in &args[1..] {
        report(seed as u32, args[0]);
    }
}
