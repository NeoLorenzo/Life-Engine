//! How a valley comes through its winters: people, lakes, animals and stores, a line for each year
//! from one spring to the next.
//!
//! `cargo run --release -p valley-cli --example winters -- <seed> <years> [days per year]`

use valley_core::calendar::day_of_year;
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    DeathCause, ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley,
};
use valley_core::stores::store_kcal;
use valley_core::units::{MINUTES_PER_DAY, Minute};

/// Everything counted since the valley began: born, starved, died otherwise, hares born and
/// trapped, deer born and killed.
fn counts(state: &ValleyState) -> [i64; 7] {
    let count = |of: &dyn Fn(&valley_core::engine::Forager) -> bool| {
        state.foragers.iter().filter(|p| of(p)).count() as i64
    };
    let starved = |p: &valley_core::engine::Forager| {
        p.death_causes
            .iter()
            .any(|c| matches!(c, DeathCause::Starvation))
    };
    [
        count(&|p| p.birth_minute.0 > 0),
        count(&|p| !p.alive && starved(p)),
        count(&|p| !p.alive && !starved(p)),
        state.hares.born,
        state.traps.trapped,
        state.deer.born.iter().sum(),
        state.deer.killed.iter().sum(),
    ]
}

/// Food in all stores, and how many days it feeds those alive.
fn stored(state: &ValleyState) -> (i64, i64) {
    let kcal: i64 = state
        .foragers
        .iter()
        .filter(|p| p.alive)
        .map(|p| store_kcal(&p.store))
        .sum();
    let alive = state.foragers.iter().filter(|p| p.alive).count() as i64;
    let day = i64::from(state.config.store_kcal_per_day.0) * alive.max(1);
    (kcal / 1_000, kcal / day)
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let dpy = args.get(2).copied().unwrap_or(90);
    let mut state = create_valley(ValleyConfig {
        seed: args[0] as u32,
        days_per_year: dpy as i32,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let nuts_in = i64::from(state.config.nut_season.end_per_mille.0) * dpy / 1_000;
    let (mut before, mut autumn) = (counts(&state), (0, 0));
    let mut year = 0;
    println!(
        "seed,dpy,year,alive,born,starved,died,fish_pct,hares,hares_born,trapped,deer,deer_born,\
         deer_killed,store_autumn_mcal,store_autumn_days,store_spring_mcal,store_spring_days"
    );
    while year < args[1] {
        let at = Minute(state.minute.0 + MINUTES_PER_DAY);
        advance_valley_with_cache(&mut state, at, &mut workspace);
        let day = day_of_year(&state.config, at);
        if day == nuts_in {
            autumn = stored(&state);
        }
        if day != 0 {
            continue;
        }
        year += 1;
        let now = counts(&state);
        let new: Vec<i64> = now.iter().zip(before).map(|(a, b)| a - b).collect();
        before = now;
        let sum = |of: &dyn Fn(&valley_core::fish::FishStock) -> i64| -> i64 {
            state.fish.iter().map(of).sum()
        };
        let fish = 100 * sum(&|f| f.stock) / sum(&|f| f.capacity).max(1);
        let spring = stored(&state);
        println!(
            "{},{dpy},{year},{},{},{},{},{fish},{},{},{},{},{},{},{},{},{},{}",
            args[0],
            state.foragers.iter().filter(|p| p.alive).count(),
            new[0],
            new[1],
            new[2],
            state.hares.list.len(),
            new[3],
            new[4],
            state.deer.list.len(),
            new[5],
            new[6],
            autumn.0,
            autumn.1,
            spring.0,
            spring.1,
        );
    }
}
