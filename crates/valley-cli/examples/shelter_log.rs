//! How shelters go up in one valley: how long each takes from its first pole, their sizes, who helps
//! whom, and what those without a roof are doing.
//!
//! `cargo run --release -p valley-cli --example shelter_log -- <seed> <days>`

use std::collections::BTreeMap;

use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyEvent, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::huts::hut_over;
use valley_core::kin::can_walk;
use valley_core::units::Minute;

/// The middle one, and the least and most.
fn spread(mut v: Vec<i64>) -> String {
    v.sort_unstable();
    match v.as_slice() {
        [] => "none".into(),
        v => format!(
            "{} ({} to {}, {} of them)",
            v[v.len() / 2],
            v[0],
            v[v.len() - 1],
            v.len()
        ),
    }
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let seed = args.first().copied().unwrap_or(20_260_813) as u32;
    let days = args.get(1).copied().unwrap_or(20);
    let mut state = create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("valley");
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let (mut frame, mut cover) = (BTreeMap::new(), BTreeMap::new());
    let (mut free, mut paid, mut helped, mut kcal) = (0, 0, 0, 0);
    let mut fallen = 0;
    for tick in 1..=days * 144 {
        let at = Minute(tick * 10);
        advance_valley_with_cache(&mut state, at, &mut workspace);
        for event in &state.last_interval {
            match event {
                ValleyEvent::Help(help) if help.kcal_per_hour == 0 => free += 1,
                ValleyEvent::Help(_) => paid += 1,
                ValleyEvent::HelpPaid(pay) => {
                    helped += pay.minutes;
                    kcal += pay.kcal;
                }
                ValleyEvent::Fall(_) => fallen += 1,
                _ => {}
            }
        }
        for hut in state.huts.iter().filter(|h| h.sleeps > 0) {
            let took = at.0 - hut.begun_minute.0;
            frame.entry(hut.id).or_insert((hut.sleeps, took));
            if hut.leaves >= hut.full_cover(&state.config) {
                cover.entry(hut.id).or_insert((hut.sleeps, took));
            }
        }
    }
    println!("seed {seed}, {days} days, minutes from the first pole (to the next ten):");
    for n in 1..=4 {
        let of = |m: &BTreeMap<usize, (i32, i64)>| {
            spread(m.values().filter(|v| v.0 == n).map(|v| v.1).collect())
        };
        println!(
            "  for {n}: frame up {}; all its leaves on {}",
            of(&frame),
            of(&cover)
        );
    }
    println!(
        "  help promised: {free} for nothing, {paid} for food; paid {kcal} kcal for {helped} min"
    );
    println!("  {fallen} fell down");
    let mut full: BTreeMap<(i32, usize), usize> = BTreeMap::new();
    for hut in state
        .huts
        .iter()
        .filter(|h| h.sleeps > 0 && h.abandoned_minute.is_none())
    {
        let under = |id: usize| hut_over(&state, id) == Some(hut.id);
        let n = (0..state.foragers.len())
            .filter(|&id| state.foragers[id].alive && under(id))
            .count();
        *full.entry((hut.sleeps, n)).or_default() += 1;
    }
    println!("  standing now, (made for, sleeping there): how many {full:?}");
    for p in &state.foragers {
        if !p.alive || !can_walk(&state.config, p) || hut_over(&state, p.id).is_some() {
            continue;
        }
        println!(
            "  no roof: {} in camp {:?}, work {}, hungry {}, no wood {}, moving {}, {:?}",
            p.id,
            p.group_id,
            p.nature.work_per_mille.0,
            p.hungry,
            p.short_of_wood,
            p.move_to.is_some(),
            p.task.as_ref().map(|t| t.reason)
        );
    }
}
