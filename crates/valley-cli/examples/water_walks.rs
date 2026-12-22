//! Prints each walk to drink or to fish next to the water that was nearest: how far they went, how far
//! the nearest shore was, and how far the nearest place on it that people can drink from.
//!
//! `cargo run --release -p valley-cli --example water_walks -- <seed> <first day> <days>`

use std::collections::BTreeMap;

use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyEvent, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::geometry::distance;
use valley_core::tasks::ActionReason;
use valley_core::units::{Cm, Minute, PointCm};

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let arg = |i: usize, or: i64| args.get(i).copied().unwrap_or(or);
    let mut state = create_valley(ValleyConfig {
        seed: arg(0, 20_260_813) as u32,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = true;
    let (first, days) = (arg(1, 0), arg(2, 1));
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mesh = &state.nav.mesh;
    let vertex = |v: usize| PointCm::new(Cm(mesh.vx[v]), Cm(mesh.vy[v]));
    // Water nobody can drink from has no number here and shows as -1.
    let ids: BTreeMap<i32, i32> = state
        .nav
        .access_banks
        .iter()
        .map(|b| (mesh.body[mesh.tn[b.id] as usize], b.body_id))
        .collect();
    let mut shore = Vec::new();
    for t in 0..mesh.triangles {
        for e in 0..3 {
            let other = mesh.tn[3 * t + e];
            if mesh.shore[3 * t + e] == 0 || other < 0 || mesh.body[t] >= 0 {
                continue;
            }
            let index = mesh.body[other as usize];
            if index >= 0 {
                let a = vertex(mesh.tv[3 * t + e] as usize);
                let b = vertex(mesh.tv[3 * t + (e + 1) % 3] as usize);
                let drinkable = state.nav.bank_slot_by_halfedge[3 * t + e] >= 0;
                shore.push((a, b, ids.get(&index).copied().unwrap_or(-1), drinkable));
            }
        }
    }
    println!(
        "{} stretches of shore, {} with a place to drink from",
        shore.len(),
        state.nav.access_banks.len()
    );
    // Distance to the nearest of eleven points along each stretch.
    let nearest = |from: PointCm, need: bool| {
        shore
            .iter()
            .filter(|s| s.3 || !need)
            .flat_map(|&(a, b, body, _)| {
                (0..=10).map(move |i| {
                    let mix = |p: i32, q: i32| Cm(p + (q - p) / 10 * i);
                    (PointCm::new(mix(a.x.0, b.x.0), mix(a.y.0, b.y.0)), body)
                })
            })
            .map(|(p, body)| (distance(from, p).0 / 100, body))
            .min()
            .unwrap_or((0, -1))
    };

    if first > 0 {
        state.record_events = false;
        advance_valley_with_cache(&mut state, Minute(first * 1_440), &mut workspace);
        state.record_events = true;
    }
    for minute in first * 1_440 + 1..=(first + days) * 1_440 {
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        for event in &state.last_interval {
            let ValleyEvent::Walk(w) = event else {
                continue;
            };
            let person = &state.foragers[w.forager_id];
            let (Some(task), Some(route)) = (&person.task, state.routes.get(&w.route_id)) else {
                continue;
            };
            let fishing = matches!(
                task.reason,
                ActionReason::Fishing | ActionReason::FishingToDry
            );
            if task.reason != ActionReason::SeekingWater && !fishing {
                continue;
            }
            let (Some(a), Some(b)) = (route.segments.first(), route.segments.last()) else {
                continue;
            };
            let from = PointCm::new(Cm(a.x0), Cm(a.y0));
            let to = PointCm::new(Cm(b.x1), Cm(b.y1));
            let length: i32 = route.segments.iter().map(|s| s.length_cm.0).sum();
            let mut known = i32::MAX;
            person.memory.known_banks.for_each_in(&state.nav, |b| {
                known = known.min(distance(from, b.point).0 / 100)
            });
            let fish = |body: i32| {
                state
                    .fish
                    .iter()
                    .find(|f| f.body_id == body)
                    .map_or(0, |f| f.stock * 100 / f.capacity.max(1))
            };
            let (shore_m, shore_body) = nearest(from, false);
            let (place_m, place_body) = nearest(from, true);
            let end_body = nearest(to, false).1;
            println!(
                "day {} {:02}:{:02} #{:<3} {:<12} walked {:>5} m, straight {:>5} m to water {}, {} min, {:?} | nearest shore {} m (water {}), with a place {} m (water {}), known place {} m | fish {}% here {}%",
                minute / 1_440,
                minute / 60 % 24,
                minute % 60,
                w.forager_id,
                format!("{:?}", task.reason),
                length / 100,
                distance(from, to).0 / 100,
                end_body,
                route.minutes.0,
                w.plan,
                shore_m,
                shore_body,
                place_m,
                place_body,
                known,
                fish(shore_body),
                fish(end_body),
            );
        }
    }
}
