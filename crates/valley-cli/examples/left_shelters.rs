//! Which shelters are left behind: why, how far built, what was in them, and how far their people
//! went. `cargo run --release -p valley-cli --example left_shelters -- <days> <seed> [seed ...]`

use std::collections::BTreeMap;

use valley_core::config::ValleyConfig;
use valley_core::engine::{
    ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley,
};
use valley_core::geometry::distance;
use valley_core::huts::{Hut, parts};
use valley_core::invariants::check_valley_invariants;
use valley_core::units::{Minute, PointCm};

/// Shelters left for one cause.
#[derive(Default)]
struct Left {
    shelters: i64,
    /// Those whose frame never stood.
    unfinished: i64,
    /// Those that got people again later.
    lived_in_again: i64,
    wood: i64,
    bark_m: i64,
    ties_m: i64,
    leaves: i64,
    /// Work in them, gathering included.
    minutes: i64,
    metres: Vec<i64>,
}

/// What people took out of old shelters that still stood.
#[derive(Default)]
struct Took {
    times: i64,
    wood: i64,
    bark_cm: i64,
    broken_bark_cm: i64,
}

/// Work that went into `hut` so far for someone who gathers at the usual pace.
fn work_in(config: &ValleyConfig, hut: &Hut) -> i64 {
    let hours = |kg: i32, rate: i32| i64::from(kg) * 60 / i64::from(rate);
    parts(config, hut.tier, hut.sleeps).minutes
        + hut.worked_minutes
        + hours(hut.wood.0, config.wood_per_hour.0)
        + hours(hut.leaves.0, config.leaf_kg_per_hour.0)
        + hours(hut.leaves.0, config.leaf_lay_kg_per_hour.0)
        + i64::from((hut.bark.0 + hut.ties.0) / config.strip_cm_per_minute.0)
}

/// What last took each person from one hearth to another.
fn note_causes(state: &ValleyState, homes: &mut Vec<PointCm>, why: &mut Vec<&'static str>) {
    for p in &state.foragers[homes.len()..] {
        homes.push(p.hearth);
        why.push("nobody was left");
    }
    for p in &state.foragers {
        if p.hearth != homes[p.id] {
            homes[p.id] = p.hearth;
            why[p.id] = "partner, guest or shared roof";
        }
    }
    for event in &state.last_interval {
        match event {
            ValleyEvent::GroupFounded(f) => {
                for &id in f.founder_ids.iter().chain(&f.children) {
                    why[id] = "founded a camp";
                }
            }
            ValleyEvent::GroupJoined(j) => {
                for &id in j.children.iter().chain([&j.forager_id]) {
                    why[id] = "joined a camp they met";
                }
            }
            ValleyEvent::Moved(m) => {
                for &id in &m.people {
                    why[id] = match (m.whole_camp, m.joins) {
                        (true, _) => "the whole camp moved",
                        (_, true) => "chose to join a camp",
                        _ => "chose to settle anew",
                    };
                }
            }
            ValleyEvent::Death(d) => why[d.forager_id] = "died",
            _ => {}
        }
    }
}

fn run(seed: u32, days: i64) -> (BTreeMap<&'static str, Left>, String) {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let mut state = create_valley(config).expect("valley");
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut left: BTreeMap<&'static str, Left> = BTreeMap::new();
    let mut waiting: BTreeMap<usize, &'static str> = BTreeMap::new();
    let (mut early, mut young) = (0, 0);
    let mut took = Took::default();
    let mut before: Vec<Hut> = Vec::new();
    let (mut homes, mut causes) = (Vec::new(), Vec::new());
    note_causes(&state, &mut homes, &mut causes);
    for ten in 1..=days * 144 {
        advance_valley_with_cache(&mut state, Minute(ten * 10), &mut workspace);
        note_causes(&state, &mut homes, &mut causes);
        for event in &state.last_interval {
            if let ValleyEvent::TookApart(t) = event {
                took.times += 1;
                took.wood += i64::from(t.wood.0);
                took.bark_cm += i64::from(t.bark.0);
                took.broken_bark_cm += i64::from(t.broken.bark.0);
            }
            let ValleyEvent::Abandon(a) = event else {
                continue;
            };
            let why = causes[a.forager_id];
            let hut = &state.huts[a.hut_id];
            // As it was ten minutes ago, or as it is if it is newer.
            let held = before.get(a.hut_id).filter(|h| h.stands()).unwrap_or(hut);
            let sum = left.entry(why).or_default();
            sum.shelters += 1;
            sum.unfinished += i64::from(hut.sleeps == 0);
            sum.wood += i64::from(held.wood.0);
            sum.bark_m += i64::from(held.bark.0 / 100);
            sum.ties_m += i64::from(held.ties.0 / 100);
            sum.leaves += i64::from(held.leaves.0);
            sum.minutes += work_in(&state.config, held);
            let home = state.foragers[a.forager_id].hearth;
            sum.metres
                .push(i64::from(distance(hut.hearth, home).0) / 100);
            early += i64::from(a.minute.0 < 3 * 1_440);
            young += i64::from(a.minute.0 - hut.begun_minute.0 < 1_440);
            waiting.insert(a.hut_id, why);
        }
        waiting.retain(|&hut, why| {
            let again = state.huts[hut].stands() && state.huts[hut].abandoned_minute.is_none();
            left.get_mut(why).expect("cause").lived_in_again += i64::from(again);
            !again
        });
        before.clone_from(&state.huts);
    }
    let alive = state.foragers.iter().filter(|p| p.alive).count();
    let lying: i64 = (waiting.keys())
        .map(|&hut| i64::from(state.huts[hut].wood.0))
        .sum();
    let faults = check_valley_invariants(&state).err();
    let line = format!(
        "seed {seed}: {} shelters begun, {} left and still empty, {early} left in the first 3 days, \
         {young} within a day of the first pole; {lying} kg of poles lie in them; {alive} alive, \
         {} dead; taken apart {} times: {} kg of poles, {} m of bark, {} m broken; faults \
         {faults:?}\n",
        // Bark laid ready for a shelter is none yet.
        (state.huts.iter())
            .filter(|h| h.fallen.is_none_or(|f| f.sleeps > 0))
            .count(),
        waiting.len(),
        state.foragers.len() - alive,
        took.times,
        took.wood,
        took.bark_cm / 100,
        took.broken_bark_cm / 100,
    );
    (left, line)
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let (&days, seeds) = args.split_first().expect("days and seeds");
    let runs: Vec<_> = std::thread::scope(|scope| {
        let all: Vec<_> = (seeds.iter())
            .map(|&seed| scope.spawn(move || run(seed as u32, days)))
            .collect();
        all.into_iter().map(|r| r.join().expect("a run")).collect()
    });
    let mut all: BTreeMap<&'static str, Left> = BTreeMap::new();
    for (left, line) in runs {
        print!("{line}");
        for (why, some) in left {
            let sum = all.entry(why).or_default();
            sum.shelters += some.shelters;
            sum.unfinished += some.unfinished;
            sum.lived_in_again += some.lived_in_again;
            sum.wood += some.wood;
            sum.bark_m += some.bark_m;
            sum.ties_m += some.ties_m;
            sum.leaves += some.leaves;
            sum.minutes += some.minutes;
            sum.metres.extend(some.metres);
        }
    }
    for (why, mut sum) in all {
        sum.metres.sort_unstable();
        let m = &sum.metres;
        println!(
            "{why}: {} left, {} unfinished, {} lived in again; {} h of work, {} kg wood, {} m \
             bark, {} m ties, {} kg leaves; went {} m ({} to {}), {} of them under 100 m",
            sum.shelters,
            sum.unfinished,
            sum.lived_in_again,
            sum.minutes / 60,
            sum.wood,
            sum.bark_m,
            sum.ties_m,
            sum.leaves,
            m[m.len() / 2],
            m[0],
            m[m.len() - 1],
            m.iter().filter(|&&m| m < 100).count()
        );
    }
}
