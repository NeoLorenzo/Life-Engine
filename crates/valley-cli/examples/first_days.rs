//! What grown-ups do in the first three days, when each skill is first invented, and which shelters
//! are left behind. `cargo run --release -p valley-cli --example first_days -- <days> <seed> [seed ...]`

use std::collections::BTreeMap;

use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::geometry::distance_sq;
use valley_core::lore::{How, Skill};
use valley_core::units::Minute;

fn run(seed: u32, days: i64) -> String {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let mut state = create_valley(config).expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut doing: BTreeMap<String, i64> = BTreeMap::new();
    for ten in 1..=3 * 144 {
        advance_valley_with_cache(&mut state, Minute(ten * 10), &mut workspace);
        for p in state.foragers.iter().filter(|p| p.alive) {
            let what = p.task.as_ref().map(|t| format!("{:?}", t.reason));
            *doing.entry(what.unwrap_or_default()).or_default() += 10;
        }
    }
    let people = state.foragers.len() as i64;
    for hour in 73..=days * 24 {
        advance_valley_with_cache(&mut state, Minute(hour * 60), &mut workspace);
    }
    let mut out = format!("seed {seed}: {people} people; minutes each a day, first 3 days:");
    let mut doing: Vec<_> = doing.into_iter().collect();
    doing.sort_by_key(|&(_, m)| -m);
    for (what, minutes) in doing {
        out += &format!(" {what} {}", minutes / people / 3);
    }
    out += "\n  first invented on day:";
    let mut found: Vec<(i64, Skill, usize)> = Vec::new();
    for skill in Skill::ALL {
        let all: Vec<i64> = (state.foragers.iter())
            .filter_map(|p| p.lore.learned(skill))
            .filter(|l| l.how == How::Invented)
            .map(|l| l.minute.0 / 1_440)
            .collect();
        if let Some(&first) = all.iter().min() {
            found.push((first, skill, all.len()));
        }
    }
    found.sort_by_key(|f| f.0);
    for (day, skill, times) in found {
        out += &format!(" {skill:?} {day} (x{times})");
    }
    out += "\n  shelters left:";
    for hut in state.huts.iter().filter(|h| h.abandoned_minute.is_some()) {
        let builder = &state.foragers[hut.builder_id];
        out += &format!(
            " [day {} sleeps {} planned {} wood {} builder now {} m off]",
            hut.abandoned_minute.unwrap().0 / 1_440,
            hut.sleeps,
            hut.planned,
            hut.wood.0,
            (distance_sq(hut.position, builder.hearth) as f64).sqrt() as i64 / 100
        );
    }
    out + &format!("\n  shelters in all {}\n", state.huts.len())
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
