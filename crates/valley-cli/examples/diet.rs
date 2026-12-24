//! What people eat in each season, and what becomes of the lakes, over some valleys.
//!
//! `cargo run --release -p valley-cli --example diet -- <days> <seed>...`

use std::time::Instant;

use rayon::prelude::*;
use valley_core::calendar::season_of;
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    DeathCause, ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley,
};
use valley_core::units::{MINUTES_PER_DAY, Minute};

const SEASONS: [&str; 4] = ["spring", "summer", "autumn", "winter"];
const FOODS: [&str; 11] = [
    "berries", "nuts", "store", "fish", "hare", "venison", "roots", "acorns", "mushroom", "duck",
    "eggs",
];

const FOUND: [&str; 10] = [
    "berries", "nuts", "fish", "hare", "venison", "roots", "acorns", "mushroom", "duck", "eggs",
];

struct Lived {
    eaten: [[i64; FOODS.len()]; 4],
    found: [[i64; FOUND.len()]; 4],
    line: String,
}

fn eaten_on(state: &ValleyState) -> [i64; FOODS.len()] {
    let eaten = state.days.last().expect("a day has passed").eaten;
    [
        eaten.eaten_berries_kcal,
        eaten.eaten_nuts_kcal,
        eaten.eaten_store_kcal,
        eaten.eaten_fish_kcal,
        eaten.eaten_hare_kcal,
        eaten.eaten_venison_kcal,
        eaten.eaten_roots_kcal,
        eaten.eaten_acorns_kcal,
        eaten.eaten_mushrooms_kcal,
        eaten.eaten_ducks_kcal,
        eaten.eaten_eggs_kcal,
    ]
}

/// Food got, whether it was eaten that day or put by.
fn found_on(state: &ValleyState) -> [i64; FOUND.len()] {
    let day = state.days.last().expect("a day has passed");
    [
        day.gathered_berries_kcal,
        day.gathered_nuts_kcal,
        day.gathered_fish_kcal,
        day.gathered_hare_kcal,
        day.gathered_venison_kcal,
        day.gathered_roots_kcal,
        day.gathered_acorns_kcal,
        day.gathered_mushrooms_kcal,
        day.gathered_ducks_kcal,
        day.gathered_eggs_kcal,
    ]
}

fn live(seed: u32, days: i64) -> Lived {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let mut state = create_valley(config).expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut eaten = [[0; FOODS.len()]; 4];
    let mut found = [[0; FOUND.len()]; 4];
    let began = Instant::now();
    for _ in 0..days {
        let season = usize::from(season_of(&state.config, state.minute));
        let next = Minute(state.minute.0 + MINUTES_PER_DAY);
        advance_valley_with_cache(&mut state, next, &mut workspace);
        for (sum, kcal) in eaten[season].iter_mut().zip(eaten_on(&state)) {
            *sum += kcal;
        }
        for (sum, kcal) in found[season].iter_mut().zip(found_on(&state)) {
            *sum += kcal;
        }
    }
    let took = began.elapsed();
    let starved = (state.foragers.iter())
        .filter(|p| !p.alive && p.death_causes.contains(&DeathCause::Starvation))
        .count();
    let stock: i64 = state.fish.iter().map(|water| water.stock).sum();
    let full: i64 = state.fish.iter().map(|water| water.capacity).sum();
    let lowest = (state.fish.iter())
        .map(|water| 100 * water.stock / water.capacity.max(1))
        .min()
        .unwrap_or(0);
    let sets = &state.sets;
    let line = format!(
        "seed {seed}: alive {}, starved {starved}, fish {}% (poorest water {lowest}%), hares {}, \
         ducks {}, made {:?} baskets, m2 of net and nooses, fish in them {:?} Mcal, {} ms a day",
        state.foragers.iter().filter(|p| p.alive).count(),
        100 * stock / full.max(1),
        state.hares.list.len(),
        state.ducks.list.len(),
        sets.made,
        sets.fish_kcal.map(|kcal| kcal / 1_000),
        took.as_millis() / days.max(1) as u128,
    );
    Lived { eaten, found, line }
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|arg| arg.parse().expect("a whole number"))
        .collect();
    let (&days, seeds) = args.split_first().expect("days, then seeds");
    let pool = rayon::ThreadPoolBuilder::new().num_threads(3).build();
    let lives: Vec<Lived> = pool.expect("threads").install(|| {
        (seeds.par_iter())
            .map(|&seed| live(seed as u32, days))
            .collect()
    });
    for life in &lives {
        println!("{}", life.line);
    }
    println!("percent of what was eaten, all valleys together");
    println!("season,{},mcal", FOODS.join(","));
    for (name, season) in SEASONS.iter().zip(0..) {
        let of = |food: usize| lives.iter().map(|life| life.eaten[season][food]).sum();
        let kcal: Vec<i64> = (0..FOODS.len()).map(of).collect();
        let all: i64 = kcal.iter().sum();
        let shares: Vec<String> = (kcal.iter())
            .map(|kcal| format!("{:.1}", 100.0 * *kcal as f64 / all.max(1) as f64))
            .collect();
        println!("{name},{},{}", shares.join(","), all / 1_000);
    }
    println!("food found, in Mcal, all valleys together");
    println!("season,{}", FOUND.join(","));
    for (name, season) in SEASONS.iter().zip(0..) {
        let of = |food: usize| {
            lives
                .iter()
                .map(|life| life.found[season][food])
                .sum::<i64>()
        };
        let found: Vec<String> = (0..FOUND.len())
            .map(|food| (of(food) / 1_000).to_string())
            .collect();
        println!("{name},{}", found.join(","));
    }
}
