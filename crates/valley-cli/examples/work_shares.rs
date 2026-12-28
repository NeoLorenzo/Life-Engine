//! What grown-ups spend their working hours on in the last 90 days of a run, how much of it goes to
//! one kind of work, and how differently the two of a couple spend theirs.
//!
//! `cargo run --release -p valley-cli --example work_shares -- <days> <seed> <seed> ...`

use valley_core::config::ValleyConfig;
use valley_core::engine::{Forager, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::skills::TECHNIQUE;
use valley_core::units::Minute;

const KINDS: usize = TECHNIQUE + 1;
const NAMES: [&str; KINDS] = [
    "picking", "wood", "fishing", "hunting", "trapping", "building", "axes",
];
const SPAN: i64 = 90;
/// Valleys lived through at the same time.
const AT_ONCE: usize = 4;

type Shares = [f64; KINDS];

fn main() {
    let numbers: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let days = numbers[0];
    for seeds in numbers[1..].chunks(AT_ONCE) {
        std::thread::scope(|scope| {
            let runs: Vec<_> = seeds
                .iter()
                .map(|&seed| scope.spawn(move || shares(seed, days)))
                .collect();
            for run in runs {
                println!("{}", run.join().expect("a whole life of a valley"));
            }
        });
    }
}

fn worked(p: &Forager) -> Shares {
    let mut seconds = p.seconds_worked;
    std::array::from_fn(|slot| *seconds.of_mut(slot) as f64)
}

/// The share of work two people spend on different things: 0 if they do the same, 1 if nothing is.
fn apart(a: &Shares, b: &Shares) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / 2.0
}

fn mean(of: &[f64]) -> f64 {
    of.iter().sum::<f64>() / of.len().max(1) as f64
}

fn shares(seed: i64, days: i64) -> String {
    let config = ValleyConfig {
        seed: seed as u32,
        ..ValleyConfig::default()
    };
    let mut state = create_valley(config).expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let start = (days - SPAN).max(0);
    advance_valley_with_cache(&mut state, Minute(start * 1_440), &mut workspace);
    let before: Vec<Shares> = state.foragers.iter().map(worked).collect();
    let grown: Vec<bool> = (state.foragers.iter())
        .map(|p| p.nature.work_per_mille.0 >= 1_000)
        .collect();
    advance_valley_with_cache(&mut state, Minute(days * 1_440), &mut workspace);
    let mut each: Vec<(usize, Shares)> = Vec::new();
    let mut total = [0.0; KINDS];
    for (p, was) in state.foragers.iter().zip(&before) {
        let now = worked(p);
        let hours: Shares = std::array::from_fn(|k| (now[k] - was[k]) / 3_600.0);
        let all: f64 = hours.iter().sum();
        if p.alive && grown[p.id] && all > 0.0 {
            total = std::array::from_fn(|k| total[k] + hours[k]);
            each.push((p.id, hours.map(|h| h / all)));
        }
    }
    let most: Vec<f64> = (each.iter())
        .map(|(_, s)| s.iter().copied().fold(0.0, f64::max))
        .collect();
    let (mut couples, mut others) = (Vec::new(), Vec::new());
    for (i, (a, mine)) in each.iter().enumerate() {
        for (b, theirs) in &each[i + 1..] {
            let (p, o) = (&state.foragers[*a], &state.foragers[*b]);
            if p.partner_id == Some(*b) && p.household == o.household {
                couples.push(apart(mine, theirs));
            } else if p.group_id.is_some() && p.group_id == o.group_id {
                others.push(apart(mine, theirs));
            }
        }
    }
    let people = each.len().max(1) as f64;
    let hours: Vec<String> = (NAMES.iter().zip(total))
        .map(|(name, h)| format!("{name} {:.2}", h / people / SPAN as f64))
        .collect();
    format!(
        "seed {seed}: {} grown | hours a day: {} | most done {:.0}% | apart: {} couples {:.2}, {} others of a camp {:.2}",
        each.len(),
        hours.join(", "),
        mean(&most) * 100.0,
        couples.len(),
        mean(&couples),
        others.len(),
        mean(&others),
    )
}
