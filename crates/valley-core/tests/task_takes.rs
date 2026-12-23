//! What a viewer is told a task will take is what the engine settles when the task ends.

use crate::shared_land::create_valley;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, task_takes};
use valley_core::tasks::TaskKind;
use valley_core::units::Minute;

#[test]
fn a_task_takes_what_was_foretold() {
    let mut state = create_valley(ValleyConfig::default().skilled()).expect("valley");
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut checked = [0; 3];
    for minute in 1..=1_440 {
        // Those about to finish, with what they hold and what they are said to take.
        let ending: Vec<_> = (state.foragers.iter())
            .filter_map(|p| {
                let task = p.task.as_ref()?;
                let place = task.place_id?;
                let alone = state.foragers.iter().all(|o| {
                    o.id == p.id || o.task.as_ref().is_none_or(|t| t.place_id != Some(place))
                });
                let takes: i32 = task_takes(&state, p.id).iter().map(|s| s.takes).sum();
                let has = [p.stone, p.trip_wood.0, p.leaves.0];
                (task.end_minute.0 == minute && alone).then_some((p.id, task.kind, has, takes))
            })
            .collect();
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        for (id, kind, had, takes) in ending {
            let p = &state.foragers[id];
            let has = [p.stone, p.trip_wood.0, p.leaves.0];
            let slot = match kind {
                TaskKind::Gather if has[0] > had[0] => 0,
                TaskKind::Gather => 1,
                TaskKind::Leaves => 2,
                _ => continue,
            };
            assert_eq!(has[slot] - had[slot], takes, "{kind:?} of {id} at {minute}");
            checked[slot] += 1;
        }
    }
    assert!(checked.iter().all(|&n| n > 2), "{checked:?}");
}
