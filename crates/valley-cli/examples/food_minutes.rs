//! How many minutes a day a grown person spends on each kind of work, day by day, with what was
//! picked and dug, what is in store and who died.
//!
//! `cargo run --release -p valley-cli --example food_minutes -- <days> <seed>...`

use std::collections::BTreeMap;

use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::growth::age_milli;
use valley_core::stores::store_kcal;
use valley_core::tasks::TaskKind;
use valley_core::units::Minute;

/// How often everyone is looked at.
const EVERY: i64 = 2;

fn run(seed: u32, days: i64) -> String {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let mut state = create_valley(config).expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut doing: BTreeMap<String, i64> = BTreeMap::new();
    // Each person's task as last seen, to count how often each is begun.
    let mut last: BTreeMap<usize, String> = BTreeMap::new();
    let mut begun: BTreeMap<String, i64> = BTreeMap::new();
    let mut grown_minutes = 0;
    let mut out = format!(
        "seed {seed}, {:?} year for berries\n",
        state.harvest.berries
    );
    for day in 0..days {
        let (mut food, mut grown_today) = ([0; 6], 0);
        for step in 1..=1_440 / EVERY {
            let at = Minute(day * 1_440 + step * EVERY);
            advance_valley_with_cache(&mut state, at, &mut workspace);
            for p in state.foragers.iter().filter(|p| p.alive) {
                if age_milli(&state.config, p.birth_minute, at) < 15_000 {
                    continue;
                }
                grown_today += EVERY;
                let Some(task) = &p.task else { continue };
                let picks = matches!(task.kind, TaskKind::Pick | TaskKind::Nuts | TaskKind::Store);
                let plant = task.place_id.filter(|_| picks);
                // Whoever gathers for the family says so whatever they pick.
                let what = plant.map_or_else(
                    || format!("{:?}", task.reason),
                    |place| format!("{:?}", state.layout.places.kind[place]),
                );
                *doing.entry(what.clone()).or_default() += EVERY;
                if last.get(&p.id) != Some(&what) {
                    *begun.entry(what.clone()).or_default() += 1;
                }
                let at = match (task.kind, what.as_str()) {
                    (_, "BerryThicket") => 0,
                    (_, "Burdock" | "Reedmace") => 1,
                    (TaskKind::Nuts, _) => 2,
                    (TaskKind::Store, _) => 3,
                    (TaskKind::Fish, _) => 4,
                    _ => 5,
                };
                food[at] += EVERY;
                last.insert(p.id, what);
            }
        }
        grown_minutes += grown_today;
        let each = food.map(|m| m * 1_440 / grown_today.max(1));
        let today = state.days.last().expect("a day");
        let alive = state.foragers.iter().filter(|p| p.alive).count();
        let store: i64 = (state.foragers.iter().filter(|p| p.alive))
            .map(|p| store_kcal(&p.store))
            .sum();
        out += &format!(
            "  day {:2} alive {alive} min: berries {:3} roots {:3} nuts {:3} store {:3} fish {:3} | kcal \
             berries {:6} roots {:6} nuts {:6} fish {:6} | in store {store}\n",
            day + 1,
            each[0],
            each[1],
            each[2],
            each[3],
            each[4],
            today.gathered_berries_kcal,
            today.gathered_roots_kcal,
            today.gathered_nuts_kcal,
            today.gathered_fish_kcal,
        );
    }
    let mut all: Vec<_> = doing.into_iter().collect();
    all.sort_by_key(|&(_, minutes)| -minutes);
    out += "  minutes a day of a grown person (times begun in all):";
    for (what, minutes) in all {
        let each = minutes as f64 * 1_440.0 / grown_minutes.max(1) as f64;
        if each >= 0.05 {
            out += &format!(" {what} {each:.1} ({})", begun[&what]);
        }
    }
    out + "\n"
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let (days, seeds) = args.split_first().expect("days and seeds");
    std::thread::scope(|scope| {
        for seed in seeds {
            scope.spawn(|| print!("{}", run(*seed as u32, *days)));
        }
    });
}
