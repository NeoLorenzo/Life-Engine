//! Prints what people really did between two times of a day, one line per task: how long it took and
//! what it moved. For checking that work takes a believable time.
//!
//! `cargo run --release -p valley-cli --example follow -- <seed> <person or all> <day> <from> <to>`,
//! with times as hhmm.

use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyEvent, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::geometry::distance;
use valley_core::tasks::TaskKind;
use valley_core::units::Minute;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize, or: &str| args.get(i).cloned().unwrap_or_else(|| or.to_string());
    let seed: u32 = arg(0, "20260813").parse().expect("seed");
    let who: Option<usize> = arg(1, "0").parse().ok();
    let day: i64 = arg(2, "0").parse().expect("day");
    let time = |s: String| {
        let t: i64 = s.parse().expect("hhmm");
        day * 1_440 + t / 100 * 60 + t % 100
    };
    let (from, to) = (time(arg(3, "0500")), time(arg(4, "0730")));

    let mut state = create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = true;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut minute = 0;
    while minute < to {
        minute += 10;
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        for event in &state.last_interval {
            let ValleyEvent::TaskEnd(e) = event else {
                continue;
            };
            if e.minute.0 < from || who.is_some_and(|w| e.forager_id != w) {
                continue;
            }
            let t = &e.task;
            let took = e.minute.0 - t.start_minute.0;
            let clock = |m: i64| format!("{:02}:{:02}", m / 60 % 24, m % 60);
            let mut moved = String::new();
            let p = &e.produced;
            if p.wood > 0 {
                moved += &format!(" wood {} kg", p.wood);
            }
            if p.kcal > 0 {
                moved += &format!(" food {} kcal", p.kcal);
            }
            if p.logs + p.stones > 0 {
                moved += &format!(" logs {} stones {}", p.logs, p.stones);
            }
            if matches!(
                t.kind,
                TaskKind::Tidy | TaskKind::Lay | TaskKind::Hang | TaskKind::Leaves
            ) {
                moved += &format!(
                    " about {} kg or kcal at {} an hour",
                    i64::from(t.production_per_hour) * took / 60,
                    t.production_per_hour
                );
            }
            if matches!(t.kind, TaskKind::Strip | TaskKind::Twist) {
                moved += &format!(
                    " about {} cm or stems",
                    i64::from(t.production_per_hour) * took / 60
                );
            }
            if t.kind == TaskKind::Drink {
                moved += &format!(" {} ml", e.paid.drank_ml);
            }
            println!(
                "#{:<3} {}-{} {:>4} min {:<8} {:<32}{} | load {} kg, {} m from home",
                e.forager_id,
                clock(t.start_minute.0),
                clock(e.minute.0),
                took,
                format!("{:?}", t.kind),
                format!("{:?}", t.reason),
                moved,
                t.start_load_kg.map_or(0, |k| k.0),
                distance(e.position, state.foragers[e.forager_id].hearth).0 / 100,
            );
        }
    }
}
