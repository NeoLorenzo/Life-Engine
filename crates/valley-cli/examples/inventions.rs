//! Who finds out what, when, and how it passes on: for each skill nobody arrives with, when it was
//! first found, by how many on their own, who has it from others, and whether finders use it. Then
//! deaths, food in store and hare traps, to see what it does to people.
//!
//! `cargo run --release -p valley-cli --example inventions -- <days> <seed> [<seed> ...]`

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::food::carried_kcal;
use valley_core::lore::{How, Skill, shown_by};
use valley_core::stores::store_kcal;
use valley_core::units::{MINUTES_PER_DAY, Minute};

/// Minutes between two looks at everybody.
const STEP: i64 = 10;

/// The food `id` has at hand: what they carry, their own store and their household's.
fn at_hand(state: &ValleyState, id: usize) -> i64 {
    let p = &state.foragers[id];
    let house = &state.foragers[p.household];
    let theirs = if p.household == id {
        0
    } else {
        store_kcal(&house.store)
    };
    carried_kcal(&p.carried) + store_kcal(&p.store) + theirs
}

fn run(seed: u32, days: i64) -> String {
    let mut state = create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = false;
    let half_year = i64::from(state.config.days_per_year) / 2;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut uses: Vec<BTreeSet<Skill>> = Vec::new();
    let mut food: Vec<i64> = Vec::new();
    let mut out = String::new();
    let mut starved_with_food = 0;
    for step in 1..=days * MINUTES_PER_DAY / STEP {
        let at = Minute(step * STEP);
        advance_valley_with_cache(&mut state, at, &mut workspace);
        uses.resize(state.foragers.len(), BTreeSet::new());
        food.resize(state.foragers.len(), 0);
        for p in &state.foragers {
            if !p.alive {
                if p.death_minute.is_some_and(|m| m.0 > at.0 - STEP)
                    && format!("{:?}", p.death_causes).contains("Starvation")
                {
                    starved_with_food += i32::from(food[p.id] > 0);
                }
                continue;
            }
            food[p.id] = at_hand(&state, p.id);
            // These two are made in a moment and seen by what people carry with them.
            let gear = [
                (Skill::Tray, p.gear.tray.is_some()),
                (Skill::Strap, p.gear.strap.is_some()),
            ];
            uses[p.id].extend(gear.iter().filter(|g| g.1).map(|g| g.0));
            if let Some(skill) = p.task.as_ref().and_then(|t| shown_by(&state, p, t)) {
                uses[p.id].insert(skill);
            }
        }
        if at.0 % (half_year * MINUTES_PER_DAY) == 0 {
            let grown: Vec<_> = (state.foragers.iter())
                .filter(|p| p.alive && p.nature.work_per_mille.0 >= 1_000)
                .collect();
            let alive = state.foragers.iter().filter(|p| p.alive);
            let store: i64 = alive.clone().map(|p| store_kcal(&p.store)).sum();
            writeln!(
                out,
                "  day {}: {} alive ({} grown), {} kcal in store each, {} hare traps, {} who can set them",
                at.0 / MINUTES_PER_DAY,
                alive.clone().count(),
                grown.len(),
                store / alive.count().max(1) as i64,
                state.traps.list.len(),
                grown.iter().filter(|p| p.knows(Skill::Traps)).count(),
            )
            .unwrap();
        }
    }
    let brought = state.config.founder_skills;
    let grown = |p: &&valley_core::engine::Forager| p.alive && p.nature.work_per_mille.0 >= 1_000;
    let adults = state.foragers.iter().filter(grown).count();
    writeln!(
        out,
        "  skill          first  found alone (day 1, 10, year 1, all)  from others  now know, of {adults}  in hearths  finders who used it, all who did"
    )
    .unwrap();
    let mut found: Vec<(i64, String)> = Vec::new();
    for skill in Skill::ALL.into_iter().filter(|&s| !brought.has(s)) {
        let all: Vec<_> = (state.foragers.iter())
            .filter_map(|p| p.lore.learned(skill).map(|l| (p, l)))
            .collect();
        let Some(first) = all.iter().map(|(_, l)| l.minute.day()).min() else {
            continue;
        };
        let alone = |before: i64| {
            let own = all.iter().filter(|(_, l)| l.how == How::Invented);
            own.filter(|(_, l)| l.minute.day() < before).count()
        };
        let from_others = all.iter().filter(|(_, l)| l.from.is_some()).count();
        let living = || all.iter().filter(|(p, _)| grown(p));
        let hearths: BTreeSet<_> = living().map(|(p, _)| (p.hearth.x, p.hearth.y)).collect();
        let used = |finder: bool| {
            let who = all
                .iter()
                .filter(|(_, l)| !finder || l.how == How::Invented);
            who.filter(|(p, _)| uses[p.id].contains(&skill)).count()
        };
        let line = format!(
            "  {:<14} {first:>5}  {:>4} {:>4} {:>4} {:>4} {:>12} {:>10} {:>10} {:>10} {:>4}",
            format!("{skill:?}"),
            alone(1),
            alone(10),
            alone(2 * half_year),
            alone(i64::MAX),
            from_others,
            living().count(),
            hearths.len(),
            used(true),
            used(false),
        );
        found.push((first, line));
    }
    found.sort();
    for (_, line) in found {
        writeln!(out, "{line}").unwrap();
    }
    let mut causes = BTreeMap::<String, i32>::new();
    for p in state.foragers.iter().filter(|p| !p.alive) {
        *causes.entry(format!("{:?}", p.death_causes)).or_default() += 1;
    }
    format!(
        "seed {seed}, {days} days, {} lives; dead {causes:?}; starved with food at hand {starved_with_food}\n{out}",
        state.foragers.len(),
    )
}

fn main() {
    let numbers: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let (&days, seeds) = numbers.split_first().expect("days, then seeds");
    for four in seeds.chunks(4) {
        std::thread::scope(|scope| {
            let runs: Vec<_> = (four.iter())
                .map(|&seed| scope.spawn(move || run(seed as u32, days)))
                .collect();
            for run in runs {
                println!("{}", run.join().expect("a valley"));
            }
        });
    }
}
