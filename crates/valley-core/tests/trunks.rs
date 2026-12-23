//! People walk round trees, not through them.

use std::collections::BTreeMap;

use crate::shared_land::create_valley;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyEvent, ValleyWorkspace, advance_valley_with_cache};
use valley_core::units::{Cm, Minute, PointCm};
use valley_core::view::PlaceKind;

const CELL: i32 = 1_000;

/// How far `c` is from the straight line between `a` and `b`, in cm.
fn off(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let square = (dx * dx + dy * dy).max(1e-9);
    let t = (((c.0 - a.0) * dx + (c.1 - a.1) * dy) / square).clamp(0.0, 1.0);
    (a.0 + t * dx - c.0).hypot(a.1 + t * dy - c.1)
}

fn at(x: i32, y: i32) -> (f64, f64) {
    (f64::from(x), f64::from(y))
}

/// Walks of the first days on `seed`, and those that come too near a standing tree.
fn walks_and_faults(seed: u32) -> (usize, Vec<String>) {
    let mut state = create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("valley");
    let places = &state.layout.places;
    let mut trees: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
    for id in (0..places.count).filter(|&id| places.kind[id] == PlaceKind::WoodStand) {
        for tree in places.plants(id) {
            let PointCm { x: Cm(x), y: Cm(y) } = places.plant_point(tree);
            trees
                .entry((x.div_euclid(CELL), y.div_euclid(CELL)))
                .or_default()
                .push(tree);
        }
    }
    assert!(!trees.is_empty());
    let banks: Vec<(f64, f64)> = (state.nav.access_banks.iter())
        .map(|b| at(b.point.x.0, b.point.y.0))
        .collect();
    state.record_events = true;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let (mut walks, mut faults) = (0, Vec::new());
    for minute in 1..=3 * 1_440 {
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        for event in &state.last_interval {
            let ValleyEvent::Walk(walk) = event else {
                continue;
            };
            let Some(route) = state.routes.get(&walk.route_id) else {
                continue;
            };
            walks += 1;
            let (first, last) = (&route.segments[0], route.segments.last().unwrap());
            let ends = [at(first.x0, first.y0), at(last.x1, last.y1)];
            for pair in route.segments.windows(2) {
                assert_eq!((pair[0].x1, pair[0].y1), (pair[1].x0, pair[1].y0));
            }
            for s in &route.segments {
                let near = |a: i32, b: i32| {
                    (a.min(b) - 100).div_euclid(CELL)..=(a.max(b) + 100).div_euclid(CELL)
                };
                for row in near(s.y0, s.y1) {
                    for col in near(s.x0, s.x1) {
                        for &tree in trees.get(&(col, row)).into_iter().flatten() {
                            if state.stocks.tree(&state.config, tree).felled.is_some() {
                                continue;
                            }
                            let p = state.layout.places.plant_point(tree);
                            let c = at(p.x.0, p.y.0);
                            // Someone already beside a trunk comes no nearer to it.
                            let room = ends
                                .iter()
                                .map(|e| (e.0 - c.0).hypot(e.1 - c.1))
                                .fold(60.0, f64::min);
                            let gap = off(at(s.x0, s.y0), at(s.x1, s.y1), c);
                            if gap < room - 4.0 {
                                faults.push(format!(
                                    "minute {minute}, {} passes tree {tree} at {gap:.0} cm",
                                    walk.forager_id
                                ));
                            }
                            // Nobody walks up to a tree and into it, or sets off from inside one. A few
                            // trees grow right at the spot people fish and drink from.
                            for (end, how) in ends.iter().zip(["starts", "ends"]) {
                                if (end.0 - c.0).hypot(end.1 - c.1) < 40.0 && !banks.contains(end) {
                                    faults.push(format!(
                                        "minute {minute}, {} {how} in tree {tree}",
                                        walk.forager_id
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    (walks, faults)
}

fn check(seed: u32) {
    let (walks, faults) = walks_and_faults(seed);
    assert!(walks > 500, "{walks}");
    assert!(
        faults.is_empty(),
        "{} faults on {walks} walks, such as {:?}",
        faults.len(),
        &faults[..faults.len().min(6)]
    );
}

#[test]
fn walks_keep_clear_of_every_standing_trunk() {
    check(3);
}

#[test]
fn walks_keep_clear_of_trunks_in_another_valley() {
    check(20_260_813);
}
