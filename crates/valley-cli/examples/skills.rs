//! Prints how skills came into the valley and how people fared meanwhile: who died of what and when,
//! and for each skill the day it was first found, how, the day half the adults had it, and how many
//! have it at the end.
//!
//! `cargo run --release -p valley-cli --example skills -- <days> <seed> [<seed> ...]`, one thread for
//! each seed. `skilled:<seed>` lets the founders arrive with their crafts, to compare with.

use std::fmt::Write;
use valley_core::config::ValleyConfig;
use valley_core::engine::ValleyRunner;
use valley_core::lore::{How, Skill, first_found};
use valley_core::units::MINUTES_PER_DAY;

/// How often to print how people are doing.
const EVERY_DAYS: i64 = 10;

fn report(seed: u32, skilled: bool, days: i64) -> String {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let config = if skilled { config.skilled() } else { config };
    let mut run = ValleyRunner::create(config).expect("valley");
    let who = if skilled {
        "skilled founders"
    } else {
        "founders with fire and their hands"
    };
    let mut out = format!("== seed {seed}, {who}, {days} days\n");
    let mut half: [Option<i64>; Skill::COUNT] = [None; Skill::COUNT];
    for day in 1..=days {
        run.advance_days(1);
        let s = &run.state;
        let adults = || {
            s.foragers
                .iter()
                .filter(|p| p.alive && p.nature.work_per_mille.0 >= 1_000)
        };
        for skill in Skill::ALL {
            let know = adults().filter(|p| p.knows(skill)).count();
            if know > 0 && know * 2 >= adults().count() {
                half[skill as usize].get_or_insert(day);
            }
        }
        if day % EVERY_DAYS == 0 || day == days {
            let alive = s.foragers.iter().filter(|p| p.alive);
            let n = alive.clone().count();
            let share: i64 = alive
                .map(|p| {
                    i64::from(p.energy_kcal.0) * 100 / i64::from(p.nature.reserve_max_kcal.0).max(1)
                })
                .sum();
            let known: usize = adults().map(|p| p.lore.known_set().iter().count()).sum();
            let eaten = s.days.iter().rev().take(EVERY_DAYS as usize);
            let (mut nuts, mut berries, mut fish, mut hare) = (0, 0, 0, 0);
            for d in eaten {
                nuts += d.eaten.eaten_nuts_kcal;
                berries += d.eaten.eaten_berries_kcal;
                fish += d.eaten.eaten_fish_kcal;
                hare += d.eaten.eaten_hare_kcal;
            }
            let _ = writeln!(
                out,
                "day {day}: {n} alive, reserves {}%, {} skills each; ate nuts {nuts} berries \
                 {berries} fish {fish} hare {hare}; fish in the water {}",
                share / n.max(1) as i64,
                known / adults().count().max(1),
                s.fish_kcal,
            );
        }
    }
    let s = &run.state;
    let lost = i64::from(1_000 - s.config.raw_yield_per_mille.0);
    let raw = s.totals.undigested_kcal * 1_000 / lost.max(1);
    let fish_and_hare: i64 = s
        .days
        .iter()
        .map(|d| d.eaten.eaten_fish_kcal + d.eaten.eaten_hare_kcal)
        .sum();
    let _ = writeln!(
        out,
        "of {fish_and_hare} kcal of fish and hare, {raw} eaten raw"
    );
    for p in s.foragers.iter().filter(|p| !p.alive) {
        let day = p.death_minute.map_or(0, |m| m.0 / MINUTES_PER_DAY);
        let _ = writeln!(
            out,
            "died day {day}: person {} aged {}, {}",
            p.id,
            (p.death_minute.map_or(0, |m| m.0) - p.birth_minute.0)
                / (MINUTES_PER_DAY * i64::from(s.config.days_per_year)),
            if p.death_causes.is_empty() {
                "illness".to_string()
            } else {
                format!("{:?}", p.death_causes)
            }
        );
    }
    let adults = s
        .foragers
        .iter()
        .filter(|p| p.alive && p.nature.work_per_mille.0 >= 1_000);
    for skill in Skill::ALL {
        let ways = |how: How| {
            s.foragers
                .iter()
                .filter(|p| p.lore.learned(skill).is_some_and(|l| l.how == how))
                .count()
        };
        let first = first_found(&s.foragers, skill).map_or("never".to_string(), |(id, l)| {
            format!("day {} by {id}", l.minute.0 / MINUTES_PER_DAY)
        });
        let _ = writeln!(
            out,
            "{:<28} first {first:<14} half {:<5} now {:>2} of {:>2}; invented {} seen {} shown {} \
             parent {}",
            skill.name(),
            half[skill as usize].map_or("never".to_string(), |d| d.to_string()),
            adults.clone().filter(|p| p.knows(skill)).count(),
            adults.clone().count(),
            ways(How::Invented),
            ways(How::Seen),
            ways(How::Shown),
            ways(How::Parent),
        );
    }
    out
}

fn main() {
    let mut args = std::env::args().skip(1);
    let days: i64 = args.next().map_or(90, |d| d.parse().expect("days"));
    let runs: Vec<_> = args
        .map(|arg| {
            let (skilled, seed) = match arg.strip_prefix("skilled:") {
                Some(seed) => (true, seed),
                None => (false, arg.as_str()),
            };
            let seed = seed.parse().expect("seed");
            std::thread::spawn(move || report(seed, skilled, days))
        })
        .collect();
    for run in runs {
        println!("{}", run.join().expect("run"));
    }
}
