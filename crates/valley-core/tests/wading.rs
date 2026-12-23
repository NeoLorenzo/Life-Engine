//! People cross water on their way, and do nothing else in it.

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase};
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, ValleyWorkspace, advance_valley_with_cache};
use valley_core::invariants::check_valley_invariants;
use valley_core::tasks::TaskKind;
use valley_core::units::{Cm, Minute, PointCm};
use valley_core::wading::{SHALLOW, in_water};

fn valley() -> ValleyState {
    create_valley(ValleyConfig {
        seed: 3,
        ..ValleyConfig::default()
    })
    .expect("valley")
}

/// People doing anything but walking while in the water.
fn stuck_in_water(state: &ValleyState) -> Vec<String> {
    state
        .foragers
        .iter()
        .filter(|p| p.alive && in_water(&state.nav, p.position))
        .filter_map(|p| p.task.as_ref().map(|task| (p.id, task)))
        .filter(|(_, task)| !matches!(task.kind, TaskKind::Walk | TaskKind::Carried))
        .map(|(id, task)| format!("{id} {:?} {:?}", task.kind, task.reason))
        .collect()
}

#[test]
fn someone_stopped_in_a_ford_goes_ashore_before_anything_else() {
    let mut state = valley();
    let mesh = &state.nav.mesh;
    let fords: Vec<PointCm> = (0..mesh.triangles)
        .filter(|&t| state.nav.wade[t] == SHALLOW)
        .map(|t| PointCm::new(Cm(mesh.cx[t]), Cm(mesh.cy[t])))
        .filter(|&p| in_water(&state.nav, p))
        .step_by(97)
        .collect();
    let now = Minute(1_440 + 23 * 60);
    let mut workspace = ValleyWorkspace::for_valley(&state);
    advance_valley_with_cache(&mut state, now, &mut workspace);
    let mut moved = Vec::new();
    for (id, &ford) in (0..state.foragers.len()).zip(&fords) {
        let person = &mut state.foragers[id];
        person.memory.own_knowledge().fill_all();
        if valley_core::wading::wades(&person.nature) < SHALLOW {
            continue;
        }
        person.position = ford;
        // Where they would lie down there and then.
        person.hearth = ford;
        person.task = None;
        moved.push(id);
        state.queue.cancel_person(id as u32, None);
        state.queue.schedule(WakeEntry::new(
            now,
            WakePhase::Person,
            id as u32,
            WakeKind::Address,
        ));
    }
    assert!(moved.len() > 10);
    let mut workspace = ValleyWorkspace::for_valley(&state);
    for minute in 1..=180 {
        advance_valley_with_cache(&mut state, Minute(now.0 + minute), &mut workspace);
        assert_eq!(stuck_in_water(&state), Vec::<String>::new());
    }
    assert!(moved.iter().all(|&id| {
        let person = &state.foragers[id];
        person
            .task
            .as_ref()
            .is_some_and(|t| t.kind == TaskKind::Walk)
            || !in_water(&state.nav, person.position)
    }));
}

#[test]
fn nobody_does_anything_but_cross_in_the_water() {
    let mut state = valley();
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut crossed = 0;
    for minute in 1..=6 * 1_440 {
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        assert_eq!(
            stuck_in_water(&state),
            Vec::<String>::new(),
            "minute {minute}"
        );
        crossed += state
            .routes
            .values()
            .filter(|r| r.segments.iter().any(|s| state.nav.wade[s.triangle] != 0))
            .count();
        if minute % 720 == 0 {
            assert_eq!(check_valley_invariants(&state), Ok(()));
        }
    }
    assert!(crossed > 0, "nobody crossed any water");
}
