//! Children who lost their mother or both parents: how old they were, who was around, and what became
//! of them. A line for each loss, then the counts.
//!
//! `cargo run --release -p valley-cli --example orphans -- <years> <seed> [seed ...]`

use std::collections::BTreeMap;
use std::sync::Mutex;

use valley_core::calendar::day_of;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::growth::age_milli;
use valley_core::units::Minute;

/// Seeds worked on at the same time.
const AT_ONCE: usize = 4;
/// Someone still alive this many days after the loss got through it.
const GOT_THROUGH_DAYS: i64 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Lost {
    Mother,
    Both,
}

struct Loss {
    child: usize,
    lost: Lost,
    day: i64,
    age: i32,
    /// Grown-ups in their camp that evening.
    grown: usize,
}

fn band(age: i32) -> &'static str {
    match age {
        ..500 => "a: under 6 months",
        500..3_000 => "b: 6 months to 3",
        3_000..15_000 => "c: 3 to 14",
        _ => "d: 15 to 17",
    }
}

/// What a child under 18 lacks now.
fn lack(state: &ValleyState, id: usize) -> Option<Lost> {
    let child = &state.foragers[id];
    let dead = |parent: Option<usize>| parent.is_none_or(|p| !state.foragers[p].alive);
    let known = child.mother_id.is_some() || child.father_id.is_some();
    match (known && dead(child.mother_id), dead(child.father_id)) {
        (true, true) => Some(Lost::Both),
        (true, false) => Some(Lost::Mother),
        _ => None,
    }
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
    let mut losses: Vec<Loss> = Vec::new();
    let mut had: Vec<Option<Lost>> = Vec::new();
    for hour in 1..=days * 24 {
        let now = Minute(hour * 60);
        advance_valley_with_cache(&mut state, now, &mut workspace);
        had.resize(state.foragers.len(), None);
        for child in state.foragers.iter().filter(|p| p.alive) {
            let age = age_milli(&state.config, child.birth_minute, now);
            let lost = lack(&state, child.id);
            if age >= 18_000 || lost == had[child.id] {
                continue;
            }
            had[child.id] = lost;
            let Some(lost) = lost else { continue };
            let grown = state.foragers.iter().filter(|o| {
                o.alive
                    && age_milli(&state.config, o.birth_minute, now) >= 18_000
                    && (o.hearth == child.hearth
                        || child.group_id.is_some() && o.group_id == child.group_id)
            });
            losses.push(Loss {
                child: child.id,
                lost,
                day: day_of(now),
                age,
                grown: grown.count(),
            });
        }
    }

    let mut out = String::new();
    let mut counts: BTreeMap<(Lost, &str), [i32; 4]> = BTreeMap::new();
    for loss in &losses {
        let child = &state.foragers[loss.child];
        let lived = child.death_minute.map(|at| day_of(at) - loss.day);
        let fate = match lived {
            Some(d) if d < GOT_THROUGH_DAYS => {
                format!("died after {d} days {:?}", child.death_causes)
            }
            _ if days - loss.day < GOT_THROUGH_DAYS => "alive, too soon to tell".to_owned(),
            _ => "got through it".to_owned(),
        };
        let count = counts.entry((loss.lost, band(loss.age))).or_default();
        count[0] += 1;
        match lived {
            Some(d) if d < GOT_THROUGH_DAYS => count[1] += 1,
            _ if days - loss.day < GOT_THROUGH_DAYS => count[3] += 1,
            _ => count[2] += 1,
        }
        out += &format!(
            "seed {seed} day {} person {} lost {:?} aged {}.{} with {} grown-ups: {fate}\n",
            loss.day,
            loss.child,
            loss.lost,
            loss.age / 1_000,
            loss.age % 1_000 / 100,
            loss.grown,
        );
    }
    for ((lost, age), [all, died, through, open]) in counts {
        out += &format!(
            "# seed {seed} lost {lost:?}, {age}: {all}, died within a year {died}, got through {through}, too soon {open}\n"
        );
    }
    let alive = state.foragers.iter().filter(|p| p.alive).count();
    let born = state.foragers.len();
    out + &format!("## seed {seed}: {alive} of {born} alive after {years} years\n")
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let (years, seeds) = args.split_first().expect("years and seeds");
    let waiting = Mutex::new(seeds.iter().rev().copied().collect::<Vec<_>>());
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                loop {
                    let Some(seed) = waiting.lock().unwrap().pop() else {
                        break;
                    };
                    print!("{}", run(seed as u32, *years));
                }
            });
        }
    });
}
