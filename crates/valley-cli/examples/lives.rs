//! How people come together, move, learn and spend their days, to compare years of other lengths.
//!
//! `cargo run --release -p valley-cli --example lives -- <seed> <years> [days per year]`

use std::collections::{BTreeMap, BTreeSet};

use valley_core::config::ValleyConfig;
use valley_core::cooking::Structure;
use valley_core::engine::{
    Forager, ValleyEvent, ValleyWorkspace, advance_valley_with_cache, create_valley,
};
use valley_core::growth::age_milli;
use valley_core::lore::Skill;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::{MINUTES_PER_DAY, Minute};

/// What two people have been to each other: when they first spent time together, both grown, and
/// for how long since.
#[derive(Default)]
struct Pair {
    met: i64,
    minutes: i64,
    /// Day on which they had spent 50 and 200 hours together: about what an acquaintance and a
    /// close friend take (Hall 2018).
    after: [Option<i64>; 2],
}

const fn for_a_shelter(reason: ActionReason) -> bool {
    matches!(
        reason,
        ActionReason::Building(Structure::Hut)
            | ActionReason::GoingHomeToBuild(Structure::Hut)
            | ActionReason::FetchingWoodToBuild(Structure::Hut)
            | ActionReason::ImprovingAShelter(_)
            | ActionReason::GoingHomeToImprove(_)
            | ActionReason::FetchingPolesToImprove(_)
            | ActionReason::PeelingSheets
            | ActionReason::CoveringTheHut
    )
}

/// Lowest quarter, middle and highest quarter.
fn spread(mut all: Vec<i64>) -> String {
    all.sort_unstable();
    let n = all.len();
    if n == 0 {
        return "none".into();
    }
    format!("{} / {} / {} ({n})", all[n / 4], all[n / 2], all[n * 3 / 4])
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
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut pairs: BTreeMap<(usize, usize), Pair> = BTreeMap::new();
    let mut couples: Vec<(usize, usize, i64, i64, i64)> = Vec::new();
    let mut shared: BTreeMap<(usize, usize), i64> = BTreeMap::new();
    let mut partners: BTreeMap<usize, i64> = BTreeMap::new();
    let (mut moves, mut adult_days, mut awake, mut shelter) = (0i64, 0i64, 0i64, 0i64);
    let mut huts = BTreeSet::new();
    let mut found: BTreeMap<Skill, i64> = BTreeMap::new();
    for day in 1..=args[1] * dpy {
        let now = Minute(day * MINUTES_PER_DAY);
        advance_valley_with_cache(&mut state, now, &mut workspace);
        let config = &state.config;
        let grown = |p: &Forager| age_milli(config, p.birth_minute, now) >= 15_000;
        adult_days += state
            .foragers
            .iter()
            .filter(|p| p.alive && grown(p))
            .count() as i64;
        for event in &state.last_interval {
            match event {
                ValleyEvent::Together(e) => {
                    let (a, b) = (e.forager_id, e.other_id);
                    if !grown(&state.foragers[a]) || !grown(&state.foragers[b]) {
                        continue;
                    }
                    let pair = pairs.entry((a.min(b), a.max(b))).or_insert(Pair {
                        met: e.minute.0 - e.minutes,
                        ..Pair::default()
                    });
                    pair.minutes += e.minutes;
                    for (after, hours) in pair.after.iter_mut().zip([50, 200]) {
                        if after.is_none() && pair.minutes >= hours * 60 {
                            *after = Some((e.minute.0 - pair.met) / MINUTES_PER_DAY);
                        }
                    }
                }
                ValleyEvent::Paired(e) => {
                    let (a, b) = (e.forager_id, e.other_id);
                    let key = (a.min(b), a.max(b));
                    let (met, hours) = pairs.get(&key).map_or((-1, 0), |p| (p.met, p.minutes / 60));
                    couples.push((key.0, key.1, met, e.minute.0, hours));
                    *partners.entry(a).or_default() += 1;
                    *partners.entry(b).or_default() += 1;
                }
                ValleyEvent::Moved(e) => {
                    moves += e
                        .people
                        .iter()
                        .filter(|&&p| grown(&state.foragers[p]))
                        .count() as i64;
                }
                ValleyEvent::TaskEnd(e) if grown(&state.foragers[e.forager_id]) => {
                    let took = e.minute.0 - e.task.start_minute.0;
                    if e.task.kind != TaskKind::Sleep {
                        awake += took;
                    }
                    if for_a_shelter(e.task.reason) {
                        shelter += took;
                    }
                }
                _ => {}
            }
        }
        huts.extend(state.huts.iter().filter(|h| h.sleeps > 0).map(|h| h.id));
        for &(a, b, ..) in &couples {
            let (one, other) = (&state.foragers[a], &state.foragers[b]);
            if one.hearth == other.hearth {
                shared.entry((a, b)).or_insert(day);
            }
        }
        for skill in Skill::ALL {
            if !found.contains_key(&skill) && state.foragers.iter().any(|p| p.knows(skill)) {
                found.insert(skill, day);
            }
        }
        if day % dpy != 0 {
            continue;
        }
        let adults: Vec<&Forager> = state
            .foragers
            .iter()
            .filter(|p| p.alive && grown(p))
            .collect();
        let known = |least: i64| {
            let count = |p: &&Forager| p.ties.values().filter(|t| t.familiarity >= least).count();
            spread(adults.iter().map(|p| count(p) as i64).collect())
        };
        let who = |skill: Skill| {
            100 * adults.iter().filter(|p| p.knows(skill)).count() / adults.len().max(1)
        };
        println!(
            "year {}: {} alive, {} grown; know 50 h {}, 168 h {}, 1000 h {}",
            day / dpy,
            state.foragers.iter().filter(|p| p.alive).count(),
            adults.len(),
            known(3_000),
            known(10_080),
            known(60_000),
        );
        let share: Vec<String> = Skill::ALL.map(|s| format!("{s:?} {}", who(s))).to_vec();
        println!("  % of adults who can: {}", share.join(", "));
    }
    let reached = |i: usize| spread(pairs.values().filter_map(|p| p.after[i]).collect());
    println!(
        "days from meeting to 50 h together: {}; to 200 h: {}",
        reached(0),
        reached(1)
    );
    for (name, early) in [
        ("couples who met on the first day", true),
        ("couples who met later", false),
    ] {
        let these: Vec<_> = couples
            .iter()
            .filter(|c| c.2 >= 0 && (c.2 < MINUTES_PER_DAY) == early)
            .collect();
        println!(
            "{name}: days from meeting to couple {}; hours together {}; days from couple to one home {}",
            spread(
                these
                    .iter()
                    .map(|c| (c.3 - c.2) / MINUTES_PER_DAY)
                    .collect()
            ),
            spread(these.iter().map(|c| c.4).collect()),
            spread(
                these
                    .iter()
                    .filter_map(|c| Some(shared.get(&(c.0, c.1))? - c.3 / MINUTES_PER_DAY))
                    .collect()
            ),
        );
    }
    let mut firsts = BTreeSet::new();
    let again: Vec<i64> = couples
        .iter()
        .filter(|c| !firsts.insert(c.0) | !firsts.insert(c.1))
        .map(|c| c.3 / MINUTES_PER_DAY)
        .collect();
    println!(
        "{} couples, {} of them with somebody who had a partner before (days {again:?}); most partners {:?}",
        couples.len(),
        again.len(),
        partners.values().max()
    );
    let years = adult_days as f64 / dpy as f64;
    println!(
        "for each grown person and year: {:.2} moves, {:.2} shelters, {:.2} new partners; {:.1}% of waking time on shelters",
        moves as f64 / years,
        huts.len() as f64 / years,
        2.0 * couples.len() as f64 / years,
        100.0 * shelter as f64 / awake as f64
    );
    println!("first day somebody could: {found:?}");
}
