//! Who has a roof, of which kind, who knows how to make it and what they have in store, on a few days of one valley.
//!
//! `cargo run --release -p valley-cli --example roofs -- <seed> <day> <day> ...`

use valley_core::config::ValleyConfig;
use valley_core::engine::{Forager, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::growth::{age_milli, age_years};
use valley_core::huts::{Tier, hut_over};
use valley_core::leaves::bed_parts;
use valley_core::shelter_ideas::knows;
use valley_core::stores::store_kcal;
use valley_core::units::Minute;

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let seed = args.first().copied().unwrap_or(20_260_813) as u32;
    let days = if args.len() > 1 {
        &args[1..]
    } else {
        &[5, 15, 35, 90]
    };
    let mut state = create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("valley");
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let start = std::time::Instant::now();
    println!(
        "seed {seed}: day | grown in camps, no roof | grown alone, no roof | stores kcal: all, a head of the roofless | knowing, standing, under way: lean-to, bark hut, post house | sleep under each | on bare ground, leaves, hides, hides over leaves | comfort of 1,000"
    );
    for &day in days {
        // Four in the morning, when everyone is at home.
        let at = Minute(day * 1_440 + 4 * 60);
        // Day by day: the engine keeps every event of one advance.
        while state.minute < at {
            let next = Minute((state.minute.0 + 1_440).min(at.0));
            advance_valley_with_cache(&mut state, next, &mut workspace);
        }
        let grown: Vec<&Forager> = state
            .foragers
            .iter()
            .filter(|p| p.alive)
            .filter(|p| age_years(age_milli(&state.config, p.birth_minute, at)) >= 15)
            .collect();
        let count = |camp: bool| {
            let of: Vec<_> = grown
                .iter()
                .filter(|p| p.group_id.is_some() == camp)
                .collect();
            let bare = of
                .iter()
                .filter(|p| hut_over(&state, p.id).is_none())
                .count();
            (of.len(), bare)
        };
        let ((camp, camp_bare), (alone, alone_bare)) = (count(true), count(false));
        let all: i64 = state
            .foragers
            .iter()
            .filter(|p| p.alive)
            .map(|p| store_kcal(&p.store))
            .sum();
        let bare: Vec<_> = grown
            .iter()
            .filter(|p| hut_over(&state, p.id).is_none())
            .collect();
        let theirs: i64 = bare.iter().map(|p| store_kcal(&p.store)).sum();
        let kinds = [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse].map(|tier| {
            let huts = || state.huts.iter();
            format!(
                "{} {} {}",
                grown.iter().filter(|p| knows(p, tier)).count(),
                huts().filter(|h| h.sleeps > 0 && h.tier == tier).count(),
                huts()
                    .filter(|h| h.unfinished() && h.becomes == tier)
                    .count(),
            )
        });
        // Under which roof the grown people sleep, on what, and how it feels.
        let under = |tier| {
            let roofs = grown.iter().filter_map(|p| hut_over(&state, p.id));
            roofs.filter(|&hut| state.huts[hut].tier == tier).count()
        };
        let roofs = [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse].map(under);
        let beds = [(false, false), (true, false), (false, true), (true, true)].map(|kind| {
            let lies = |p: &&&Forager| {
                let (leaves, skins) = bed_parts(&state, p.id);
                (leaves.0 > 0, skins.0 > 0) == kind
            };
            grown.iter().filter(lies).count()
        });
        let felt: Vec<i64> = grown.iter().filter_map(|p| p.comfort()).collect();
        println!(
            "  {day:4} | {camp:2}, {camp_bare:2} | {alone:2}, {alone_bare:2} | {all:8}, {:6} | {} | {roofs:?} | {beds:?} | {}",
            theirs / (bare.len() as i64).max(1),
            kinds.join(", "),
            felt.iter().sum::<i64>() / (felt.len() as i64).max(1)
        );
    }
    println!("  {:.1} s", start.elapsed().as_secs_f64());
}
