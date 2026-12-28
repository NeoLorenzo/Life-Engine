//! People cross water on their way, and do nothing else in it.

use std::collections::BTreeSet;

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase};
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, ValleyWorkspace, advance_valley_with_cache};
use valley_core::invariants::check_valley_invariants;
use valley_core::mesh::triangle_at;
use valley_core::routes::NavMap;
use valley_core::tasks::TaskKind;
use valley_core::units::{Cm, Minute, PointCm};
use valley_core::wading::{DEEP, LAND, SHALLOW, in_water, wades};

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

/// People put into water that is `deep`, and what became of them within three hours.
fn all_go_ashore(deep: std::ops::RangeInclusive<u8>) {
    let mut state = valley();
    let mesh = &state.nav.mesh;
    let fords: Vec<PointCm> = (0..mesh.triangles)
        .filter(|&t| deep.contains(&state.nav.wade[t]))
        .map(|t| PointCm::new(Cm(mesh.cx[t]), Cm(mesh.cy[t])))
        .filter(|&p| in_water(&state.nav, p))
        .collect();
    let apart = (fords.len() / state.foragers.len()).max(1);
    let fords: Vec<PointCm> = fords.into_iter().step_by(apart).collect();
    let now = Minute(1_440 + 23 * 60);
    let mut workspace = ValleyWorkspace::for_valley(&state);
    advance_valley_with_cache(&mut state, now, &mut workspace);
    let mut moved = Vec::new();
    for (id, &ford) in (0..state.foragers.len()).zip(&fords) {
        let person = &mut state.foragers[id];
        person.memory.own_knowledge().fill_all();
        if wades(&person.nature) < SHALLOW {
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
fn someone_stopped_in_a_ford_goes_ashore_before_anything_else() {
    all_go_ashore(1..=SHALLOW);
}

/// Children carried by them come along: they are walked ashore as well.
#[test]
fn someone_in_water_deeper_than_they_wade_goes_ashore_too() {
    all_go_ashore(90..=DEEP);
}

/// Ground that people reach from `from`, wading no deeper than `wade`.
fn reached(nav: &NavMap, from: usize, wade: u8) -> Vec<bool> {
    let mut seen = vec![false; nav.mesh.triangles];
    let mut todo = vec![from];
    seen[from] = true;
    while let Some(t) = todo.pop() {
        for e in 0..3 {
            if let Ok(next) = usize::try_from(nav.mesh.tn[3 * t + e])
                && !seen[next]
                && nav.wade[next] <= wade
            {
                seen[next] = true;
                todo.push(next);
            }
        }
    }
    seen
}

/// Only some islands in the lakes, and the odd pool on them, are out of reach of somebody short that a
/// tall person can wade to. No home is.
#[test]
fn nobody_is_cut_off_by_wading_less_deep() {
    for seed in [3, 7, 20_260_813] {
        let state = create_valley(ValleyConfig {
            seed,
            ..ValleyConfig::default()
        })
        .expect("valley");
        let nav = &state.nav;
        let on = |p: PointCm| triangle_at(&nav.mesh, p.x.0, p.y.0).expect("in the valley");
        let shortest = (state.foragers.iter())
            .map(|p| wades(&p.nature))
            .filter(|&cm| cm > SHALLOW)
            .min()
            .expect("somebody grown");
        let home = on(state.foragers[0].hearth);
        let (all, some) = (reached(nav, home, DEEP), reached(nav, home, shortest));
        for person in &state.foragers {
            assert!(
                some[on(person.hearth)],
                "seed {seed}: home of {}",
                person.id
            );
        }
        let waters = |seen: &[bool]| -> BTreeSet<i32> {
            let banks = nav.access_banks.iter();
            banks
                .filter(|b| seen[b.triangle])
                .map(|b| b.body_id)
                .collect()
        };
        let (every, near) = (waters(&all).len(), waters(&some).len());
        assert!(
            (every - near) * 200 <= every,
            "seed {seed}: {near} of {every} waters"
        );
        let land = |seen: &[bool]| {
            let dry = (0..nav.mesh.triangles).filter(|&t| nav.wade[t] == LAND && seen[t]);
            dry.count()
        };
        let (all, some) = (land(&all), land(&some));
        println!("seed {seed}, {shortest} cm: {some} of {all} pieces of land");
        assert!((all - some) * 200 <= all, "seed {seed}: {some} of {all}");
    }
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
