//! People drink and fish at the water beside them, not at a bank down the shore or across the river.

use crate::shared_land::create_valley;
use std::collections::BTreeMap;

use valley_core::config::ValleyConfig;
use valley_core::engine::{Forager, ValleyEvent, ValleyWorkspace, advance_valley_with_cache};
use valley_core::geometry::distance;
use valley_core::routes::cached_height;
use valley_core::tasks::ActionReason;
use valley_core::units::{Cm, Minute, PointCm};

/// The share of its fish that `person` thinks is left in a water, per mille. They count on less in
/// a water they have not tried.
fn fish_left(config: &ValleyConfig, person: &Forager, body: i32) -> i64 {
    let untried = i64::from(person.expected_share(config).0);
    person.fish_memory.get(&body).map_or(untried, |m| {
        i64::from(m.stock) * 1_000 / i64::from(m.capacity.max(1))
    })
}

/// Every walk for one of `reasons` on the first day up to `until`: how far they went, and how far the
/// nearest place they knew that was as good was, in metres. For drinking all are, for fishing those
/// with as big a share of their fish left. A metre up counts as the walk of the same minute.
fn walks(reasons: &[ActionReason], until: i64) -> Vec<(i32, i32)> {
    let mut state = create_valley(ValleyConfig::default().skilled()).expect("valley");
    state.record_events = true;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut out = Vec::new();
    for minute in 1..=until {
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        for event in &state.last_interval {
            let ValleyEvent::Walk(walk) = event else {
                continue;
            };
            let person = &state.foragers[walk.forager_id];
            // Walks of a minute may be over already.
            let Some(route) = state.routes.get(&walk.route_id) else {
                continue;
            };
            if person
                .task
                .as_ref()
                .is_none_or(|t| !reasons.contains(&t.reason))
            {
                continue;
            }
            let from = PointCm::new(Cm(route.segments[0].x0), Cm(route.segments[0].y0));
            let task = person.task.as_ref().expect("a walk");
            let end = route.segments.last().expect("a way");
            let end = PointCm::new(Cm(end.x1), Cm(end.y1));
            let mut chosen = None;
            person.memory.known_banks.for_each_in(&state.nav, |bank| {
                if bank.point == end {
                    chosen = Some(bank.body_id);
                }
            });
            // Exploring for water leads elsewhere.
            let Some(chosen) = chosen else {
                continue;
            };
            let fishing = task.reason != ActionReason::SeekingWater;
            let least = fish_left(&state.config, person, chosen);
            let mut heights = BTreeMap::new();
            let mut height = |at| cached_height(&state.nav.mesh, at, &mut heights);
            let start = height(from);
            let per_metre_up = person.nature.walk_cm_per_second.0
                * 60
                * state.config.climb_minutes_per_metre.0 as i32
                / 100;
            let mut nearest = i32::MAX;
            person.memory.known_banks.for_each_in(&state.nav, |bank| {
                if !fishing || fish_left(&state.config, person, bank.body_id) >= least {
                    let climb = (height(bank.point) - start).max(0);
                    nearest = nearest.min(distance(from, bank.point).0 + climb * per_metre_up);
                }
            });
            let walked: i32 = route.segments.iter().map(|s| s.length_cm.0).sum();
            out.push((walked / 100, nearest / 100));
        }
    }
    out
}

#[test]
fn people_drink_at_the_water_beside_them() {
    let walks = walks(&[ActionReason::SeekingWater], 8 * 60);
    assert!(walks.len() > 20, "only {} walks", walks.len());
    // A steep or winding way there may make a bank a little further off the better one.
    let far: Vec<_> = walks
        .iter()
        .filter(|(w, near)| *w > 2 * near + 25)
        .collect();
    assert!(far.is_empty(), "walked and nearest, m: {far:?}");
}

#[test]
fn people_fish_at_the_water_beside_them() {
    // They build all morning, and after a cool night they are hungry and dig roots before they fish.
    let walks = walks(
        &[ActionReason::Fishing, ActionReason::FishingToDry],
        16 * 60,
    );
    assert!(walks.len() > 10, "only {} walks", walks.len());
    let far: Vec<_> = walks
        .iter()
        .filter(|(w, near)| *w > 2 * near + 25)
        .collect();
    assert!(far.is_empty(), "walked and nearest, m: {far:?}");
}
