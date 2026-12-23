//! What each household keeps at home, and what it costs them: stored food, firewood, floors, racks,
//! hours spent on the store, and who lives.
//!
//! `cargo run --release -p valley-cli --example households -- <seed> <days>`. Hours are only
//! counted for runs of up to a year, as they need every event.

use valley_core::config::ValleyConfig;
use valley_core::cooking::Structure;
use valley_core::engine::{
    Forager, ValleyEvent, ValleyWorkspace, advance_valley_with_cache, create_valley,
};
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::Skill;
use valley_core::store_tiers::{StoreTier, is_full};
use valley_core::stores::store_kcal;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::Minute;

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let seed = args.first().map_or(1, |&s| s as u32);
    let days = args.get(1).copied().unwrap_or(90);
    let mut state = create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = days <= 366;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let begun = std::time::Instant::now();
    // Minutes gathering nuts, catching fish to dry, hanging it, and building stores and racks.
    let mut minutes = [0i64; 4];
    let mut dark = 0;
    for hour in 1..=days * 24 {
        advance_valley_with_cache(&mut state, Minute(hour * 60), &mut workspace);
        for event in &state.last_interval {
            let ValleyEvent::TaskEnd(e) = event else {
                continue;
            };
            let slot = match (e.task.kind, e.task.reason) {
                (TaskKind::Store, _) => 0,
                (TaskKind::Fish, ActionReason::FishingToDry) => 1,
                (TaskKind::Hang, _) => 2,
                (
                    _,
                    ActionReason::Building(Structure::Floor | Structure::Crib | Structure::Rack),
                ) => 3,
                _ => continue,
            };
            minutes[slot] += e.minute.0 - e.task.start_minute.0;
        }
        if hour % 24 == 0 {
            dark += state.days.last().map_or(0, |d| d.fire_dark_hours);
        }
        if hour % (24 * 30) == 0 {
            check_valley_invariants(&state).expect("the books balance");
        }
        if hour % (24 * 365) == 0 {
            let living = state.foragers.iter().filter(|p| p.alive).count();
            println!("  after {} days: {living} living", hour / 24);
        }
    }
    let took = begun.elapsed().as_secs_f64();

    let living: Vec<&Forager> = state.foragers.iter().filter(|p| p.alive).collect();
    // Couples at one hearth with their children there, and everyone else by themselves.
    let head = |p: &Forager| {
        let at_home = |id: &usize| {
            let o = &state.foragers[*id];
            o.alive && o.hearth == p.hearth
        };
        let me = p.partner_id.filter(at_home).map_or(p.id, |o| o.min(p.id));
        if p.partner_id.is_some_and(|o| at_home(&o)) {
            return me;
        }
        let parent = p.mother_id.filter(at_home).or(p.father_id.filter(at_home));
        parent.map_or(me, |id| {
            let o = &state.foragers[id];
            o.partner_id.filter(at_home).map_or(id, |x| x.min(id))
        })
    };
    let mut homes: std::collections::BTreeMap<usize, Vec<&Forager>> = Default::default();
    for p in &living {
        homes.entry(head(p)).or_default().push(p);
    }
    let families: Vec<_> = homes.values().filter(|h| h.len() > 1).collect();
    println!("seed {seed}, {days} days, {took:.1} s");
    println!(
        "  living {} of {}; {} households, {} of them families",
        living.len(),
        state.foragers.len(),
        homes.len(),
        families.len()
    );
    let of = |set: &[&Vec<&Forager>], what: &dyn Fn(&Forager) -> i64| {
        let n = set.len().max(1) as f64;
        let all: i64 = set.iter().flat_map(|h| h.iter()).map(|p| what(p)).sum();
        all as f64 / n
    };
    for (name, set) in [
        ("all", homes.values().collect::<Vec<_>>()),
        ("families", families.clone()),
    ] {
        println!(
            "  {name}: {:.0} kcal stored, {:.0} kcal hanging, {:.1} kg wood, {:.2} floors, {:.2} cribs, {:.2} racks each; {:.2} separate stores",
            of(&set, &|p| store_kcal(&p.store)),
            of(&set, &|p| p.larder.hanging_kcal()),
            of(&set, &|p| i64::from(p.wood.0)),
            of(&set, &|p| i64::from(p.larder.tier == StoreTier::Floor)),
            of(&set, &|p| i64::from(p.larder.tier == StoreTier::Crib)),
            of(&set, &|p| i64::from(p.larder.racks)),
            of(&set, &|p| i64::from(store_kcal(&p.store) > 0)),
        );
    }
    println!(
        "  hours: {:.0} nuts, {:.0} fish to dry, {:.0} hanging, {:.0} building stores and racks",
        minutes[0] as f64 / 60.0,
        minutes[1] as f64 / 60.0,
        minutes[2] as f64 / 60.0,
        minutes[3] as f64 / 60.0,
    );
    let grown: Vec<_> = living
        .iter()
        .filter(|p| p.nature.work_per_mille.0 >= 1_000)
        .collect();
    let full = |p: &&&Forager| {
        !p.store.is_empty() && is_full(&state.config, p.larder.tier_at(p.hearth), &p.store)
    };
    println!(
        "  of {} grown-ups {} know floors and {} cribs; {} stores are full",
        grown.len(),
        grown.iter().filter(|p| p.knows(Skill::Floor)).count(),
        grown.iter().filter(|p| p.knows(Skill::Crib)).count(),
        living.iter().filter(full).count(),
    );
    let t = &state.totals;
    println!(
        "  spoiled {} kcal, wood gathered {} kg, dark fire hours {dark}",
        t.spoiled_kcal, t.gathered_wood
    );
    let piles: i64 = state.groups.iter().map(|g| i64::from(g.fire_wood.0)).sum();
    println!(
        "  wood burned {} kg, left behind or rotted {} kg, lying at camp fires {piles} kg, sold {} kg",
        t.burned_wood, t.left_wood, t.swapped_wood
    );
    let sum =
        |f: fn(&valley_core::engine::DaySummary) -> i64| -> i64 { state.days.iter().map(f).sum() };
    println!(
        "  deaths {} (starved {}, thirst {}, illness {}), births {}, wakes {}",
        sum(|d| d.deaths),
        sum(|d| d.starvation_deaths),
        sum(|d| d.dehydration_deaths),
        sum(|d| d.illness_deaths),
        sum(|d| d.births),
        t.wake_ups,
    );
}
