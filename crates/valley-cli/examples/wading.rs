//! How far people walk, how often they cross water on the way and how deep they stand in it, and how
//! long the days take to run.
//!
//! `cargo run --release -p valley-cli --example wading -- <seed> <days> [time]`
//!
//! With `time` it only times the days, a day at a step, and records nothing.

use std::time::Instant;

use valley_core::config::ValleyConfig;
use valley_core::engine::{
    ValleyEvent, ValleyWorkspace, advance_valley_with_cache, create_valley_with_shore,
};
use valley_core::geometry::distance;
use valley_core::mesh::{GROUND_AREA, plane_height, triangle_at};
use valley_core::tasks::{TaskKind, position_at_map};
use valley_core::terrain::height_at;
use valley_core::units::{Cm, Minute, PointCm};
use valley_core::wading::in_water;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize, or: i32| {
        args.get(i)
            .map_or(or, |a| a.parse().expect("a whole number"))
    };
    let (seed, days) = (arg(0, 20_260_813), arg(1, 90));
    let config = ValleyConfig {
        seed: seed as u32,
        ..ValleyConfig::default()
    };
    let mut state = create_valley_with_shore(config, true).expect("valley");
    let mut workspace = ValleyWorkspace::for_valley(&state);
    if args.get(2).is_some_and(|a| a == "time") {
        let start = Instant::now();
        for day in 1..=days {
            advance_valley_with_cache(&mut state, Minute(i64::from(day) * 1_440), &mut workspace);
        }
        println!(
            "seed {seed}: {days} days in {:.2} s",
            start.elapsed().as_secs_f64()
        );
        return;
    }
    state.record_events = true;
    let (mut walks, mut metres, mut straight, mut minutes) = (0u32, 0f64, 0f64, 0i64);
    let (mut crossings, mut wet_walks, mut wet_metres) = (0u32, 0u32, 0f64);
    // Minutes walked in water by depth, in tenths of the walker's height, and the deepest.
    let (mut by_depth, mut deepest, mut person_days) = ([0u32; 11], (0, 0), 0f64);
    let mut stood = 0u32;
    let mut stuck = std::collections::BTreeMap::new();
    for minute in 1..=days * 1_440 {
        advance_valley_with_cache(&mut state, Minute(i64::from(minute)), &mut workspace);
        for person in state.foragers.iter().filter(|p| p.alive) {
            person_days += 1.0 / 1_440.0;
            let task = person.task.as_ref();
            let walks = task.is_some_and(|t| t.kind == TaskKind::Walk);
            let at = position_at_map(
                &state.route_paths,
                person.position,
                task,
                Minute(i64::from(minute)),
            );
            let mesh = &state.nav.mesh;
            if walks
                && let Some(t) = triangle_at(mesh, at.x.0, at.y.0)
                && mesh.area[t] != GROUND_AREA
            {
                let bed = height_at(&state.layout.terrain, at.x.0, at.y.0);
                let deep = (plane_height(mesh, t, at.x.0, at.y.0, false) - bed).max(0);
                let height = person.nature.height_cm.0;
                by_depth[(deep * 10 / height).min(10) as usize] += 1;
                deepest = deepest.max((deep * 100 / height, deep));
            }
            if in_water(&state.nav, person.position)
                && let Some(task) = &person.task
                && task.start_minute.0 == i64::from(minute)
            {
                stood += 1;
                if !matches!(task.kind, TaskKind::Walk | TaskKind::Carried) {
                    *stuck
                        .entry(format!("{:?} {:?}", task.kind, task.reason))
                        .or_insert(0) += 1;
                }
            }
        }
        for event in &state.last_interval {
            let ValleyEvent::Walk(walk) = event else {
                continue;
            };
            let Some(route) = state.routes.get(&walk.route_id) else {
                continue;
            };
            let (Some(a), Some(b)) = (route.segments.first(), route.segments.last()) else {
                continue;
            };
            walks += 1;
            minutes += route.minutes.0;
            straight += f64::from(
                distance(
                    PointCm::new(Cm(a.x0), Cm(a.y0)),
                    PointCm::new(Cm(b.x1), Cm(b.y1)),
                )
                .0,
            ) / 100.0;
            let mut was_wet = false;
            let mut any = false;
            for s in &route.segments {
                let length = f64::from(s.length_cm.0) / 100.0;
                metres += length;
                let wet = state.nav.mesh.area[s.triangle] != 0;
                if wet {
                    wet_metres += length;
                    crossings += u32::from(!was_wet);
                    any = true;
                }
                was_wet = wet;
            }
            wet_walks += u32::from(any);
        }
    }
    println!(
        "seed {seed}: {days} days, {} people, {walks} walks, {:.1} km walked for {:.1} km straight, {:.1} h; {crossings} crossings on {wet_walks} walks, {:.2} km in water",
        state.foragers.iter().filter(|f| f.alive).count(),
        metres / 1_000.0,
        straight / 1_000.0,
        minutes as f64 / 60.0,
        wet_metres / 1_000.0,
    );
    let a_day = by_depth.map(|n| (f64::from(n) / person_days * 100.0).round() / 100.0);
    println!(
        "minutes a day each in water, by tenths of their height: {a_day:?}; deepest {} % of their height, {} cm; {:.2} km a day each",
        deepest.0,
        deepest.1,
        metres / 1_000.0 / person_days,
    );
    println!("stopped in the water {stood} times, and stayed there for {stuck:?}");
}
