//! What people do after dark, and what it brings: hours awake and asleep, how many sit together,
//! what they talk of, tales, skills, ties, and who is alive.
//!
//! `cargo run --release -p valley-cli --example evenings -- <days> <threads> <seed> [<seed> ...]`

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Mutex;
use std::time::Instant;
use valley_core::calendar::is_daylight;
use valley_core::config::ValleyConfig;
use valley_core::engine::{DeathCause, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::geometry::distance;
use valley_core::tales::Tale;
use valley_core::tasks::TaskKind;
use valley_core::units::{MINUTES_PER_DAY, Minute};

/// Minutes between two looks at everybody.
const STEP: i64 = 20;

fn report(seed: u32, days: i64) -> String {
    let mut state = create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let began = Instant::now();
    let mut dark: BTreeMap<String, i64> = BTreeMap::new();
    // Minutes asleep and awake in the dark, and minutes awake in the dark with so many others.
    let (mut lives, mut asleep, mut awake) = (0i64, 0i64, 0i64);
    let mut together = [0i64; 9];
    // Looks at a fire where something is told, by what it is about.
    let mut talk: BTreeMap<String, i64> = BTreeMap::new();
    for step in 1..=days * MINUTES_PER_DAY / STEP {
        let at = Minute(step * STEP);
        advance_valley_with_cache(&mut state, at, &mut workspace);
        let night = !is_daylight(&state.config, at);
        let up = |p: &&valley_core::engine::Forager| {
            p.alive
                && p.task
                    .as_ref()
                    .is_some_and(|t| !matches!(t.kind, TaskKind::Sleep | TaskKind::Walk))
        };
        for t in &state.talks {
            *talk.entry(kind(&t.tale)).or_default() += 1;
        }
        for p in &state.foragers {
            if !p.alive || p.nature.work_per_mille.0 < 1_000 {
                continue;
            }
            lives += STEP;
            let Some(task) = &p.task else { continue };
            if task.kind == TaskKind::Sleep {
                asleep += STEP;
            } else if night {
                awake += STEP;
                *dark.entry(format!("{:?}", task.reason)).or_default() += STEP;
                if task.kind != TaskKind::Walk {
                    let others = state
                        .foragers
                        .iter()
                        .filter(up)
                        .filter(|o| o.id != p.id && distance(o.position, p.position).0 <= 300)
                        .count();
                    together[others.min(8)] += STEP;
                }
            }
        }
    }
    let took = began.elapsed().as_secs();
    let a_day = |n: i64| n * MINUTES_PER_DAY / lives.max(1);
    let alive = state.foragers.iter().filter(|p| p.alive);
    let grown: Vec<_> = alive
        .clone()
        .filter(|p| p.nature.work_per_mille.0 >= 1_000)
        .collect();
    let starved = state
        .foragers
        .iter()
        .filter(|p| !p.alive && p.death_causes.contains(&DeathCause::Starvation))
        .count();
    let mut how: BTreeMap<String, usize> = BTreeMap::new();
    let mut skills = 0;
    for p in &grown {
        for skill in p.lore.known_set().iter() {
            skills += 1;
            if let Some(l) = p.lore.learned(skill) {
                *how.entry(format!("{:?}", l.how)).or_default() += 1;
            }
        }
    }
    let close = |least: i64| {
        let n: usize = grown
            .iter()
            .map(|p| p.ties.values().filter(|t| t.familiarity >= least).count())
            .sum();
        n * 10 / grown.len().max(1)
    };
    let wakes = state.totals.wake_ups;
    let tales = || grown.iter().flat_map(|p| p.tales.0.iter());
    let heard = tales().filter(|h| h.from.is_some()).count();
    let of_the_dead = tales()
        .filter(|h| !state.foragers[h.tale.who].alive)
        .count();
    let looks: i64 = talk.values().sum();
    let talk: Vec<String> = talk
        .iter()
        .map(|(k, n)| format!("{k} {}%", n * 100 / looks.max(1)))
        .collect();
    let regarded: Vec<i64> = (state.foragers.iter().filter(|p| p.alive))
        .map(|p| {
            grown
                .iter()
                .map(|o| o.tales.regard(&state.config, p.id))
                .sum()
        })
        .collect();
    let mut out = format!(
        "== seed {seed}, {days} days: {} alive ({} grown), {starved} starved, {} s, {wakes} wakes\n",
        alive.count(),
        grown.len(),
        took
    );
    let _ = writeln!(
        out,
        "a grown-up's day: asleep {} min, awake in the dark {} min",
        a_day(asleep),
        a_day(awake)
    );
    let mut doing: Vec<_> = dark.into_iter().collect();
    doing.sort_by_key(|(_, n)| -n);
    let doing: Vec<String> = doing
        .iter()
        .take(9)
        .map(|(k, n)| format!("{k} {}", a_day(*n)))
        .collect();
    let _ = writeln!(out, "  in the dark: {}", doing.join(", "));
    let _ = writeln!(
        out,
        "  minutes awake in the dark with 0, 1, 2 ... 8+ others awake within 3 m: {:?}",
        together.map(a_day)
    );
    let _ = writeln!(
        out,
        "skills a grown-up x10: {}, by {how:?}; ties x10 over 1 h {}, over 1 day {}, over 5 days {}",
        skills * 10 / grown.len().max(1),
        close(60),
        close(1_440),
        close(7_200)
    );
    let _ = writeln!(
        out,
        "told of: {}\ntales a grown-up x10: {}, {heard} heard and {} seen, passed on up to {} \
         times, {of_the_dead} of people now dead; regard for one person, in minutes, {:?} to {:?}",
        talk.join(", "),
        tales().count() * 10 / grown.len().max(1),
        tales().count() - heard,
        tales().map(|h| h.mouths).max().unwrap_or(0),
        regarded.iter().min(),
        regarded.iter().max(),
    );
    out
}

/// What a tale is about, in one word.
fn kind(tale: &Tale) -> String {
    let words = format!("{:?}", tale.what);
    words
        .split([' ', '{'])
        .next()
        .unwrap_or_default()
        .to_string()
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let seeds = Mutex::new(args[2..].iter().rev().copied().collect::<Vec<_>>());
    std::thread::scope(|scope| {
        for _ in 0..args[1] {
            scope.spawn(|| {
                while let Some(seed) = { seeds.lock().expect("lock").pop() } {
                    println!("{}", report(seed as u32, args[0]));
                }
            });
        }
    });
}
