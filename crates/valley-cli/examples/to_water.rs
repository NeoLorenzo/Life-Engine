//! How far homes lie from water, how much of the day goes on fetching a drink, and where small
//! children were when they died of thirst.
//!
//! `cargo run --release -p valley-cli --example to_water -- <years> <seed> [seed ...]`

use valley_core::config::ValleyConfig;
use valley_core::engine::{
    DeathCause, ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley,
};
use valley_core::geometry::distance_sq;
use valley_core::growth::age_milli;
use valley_core::tasks::ActionReason;
use valley_core::units::{Minute, PointCm};

fn metres(a: PointCm, b: PointCm) -> i64 {
    (distance_sq(a, b) as f64).sqrt() as i64 / 100
}

/// From `p` to the nearest shore they know, in a straight line.
fn to_shore(state: &ValleyState, id: usize, p: PointCm) -> Option<i64> {
    let banks = &state.foragers[id].memory.known_banks;
    let mut near = None;
    banks.for_each_in(&state.nav, |b| {
        let far = metres(p, b.point);
        near = Some(near.map_or(far, |n: i64| n.min(far)));
    });
    near
}

fn spread(mut all: Vec<i64>) -> String {
    all.sort_unstable();
    let at = |per_cent: usize| all.get(all.len().saturating_sub(1) * per_cent / 100);
    format!(
        "n {} 10% {:?} half {:?} 90% {:?} most {:?}",
        all.len(),
        at(10),
        at(50),
        at(90),
        all.last()
    )
}

fn run(seed: u32, years: i64) -> String {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let days = years * i64::from(config.days_per_year);
    let mut state = create_valley(config).expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut homes = Vec::new();
    let (mut hours, mut seeking, mut drinking) = (0_i64, 0_i64, 0_i64);
    for hour in 1..=days * 24 {
        let now = Minute(hour * 60);
        advance_valley_with_cache(&mut state, now, &mut workspace);
        for p in state.foragers.iter().filter(|p| p.alive) {
            if age_milli(&state.config, p.birth_minute, now) < 15_000 {
                continue;
            }
            hours += 1;
            match p.task.as_ref().map(|t| t.reason) {
                Some(ActionReason::SeekingWater) => seeking += 1,
                Some(ActionReason::Drinking) => drinking += 1,
                _ => {}
            }
            if hour % (24 * 10) == 0 && p.household == p.id {
                homes.extend(to_shore(&state, p.id, p.hearth));
            }
        }
    }
    let mut out = format!(
        "seed {seed}: metres from home to water: {}\n  minutes a day walking to water {} drinking {}\n",
        spread(homes),
        seeking * 1_440 / hours,
        drinking * 1_440 / hours
    );
    for p in &state.foragers {
        let (Some(at), true) = (
            p.death_minute,
            p.death_causes.iter().any(|c| {
                matches!(
                    c,
                    DeathCause::Dehydration | DeathCause::StarvationAndDehydration
                )
            }),
        ) else {
            continue;
        };
        out += &format!(
            "thirst: seed {seed} aged {} thousandths, {} m from home, home {:?} m from water\n",
            age_milli(&state.config, p.birth_minute, at),
            metres(p.position, p.hearth),
            p.mother_id
                .or(Some(p.id))
                .and_then(|id| to_shore(&state, id, p.hearth)),
        );
    }
    out
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let (years, seeds) = args.split_first().expect("years and seeds");
    std::thread::scope(|scope| {
        for seed in seeds {
            scope.spawn(|| print!("{}", run(*seed as u32, *years)));
        }
    });
}
