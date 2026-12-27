//! What people do who begin to shiver at home in the dark.

use crate::common::{HOUR, books_balance, one_hearth, people, run};
use valley_core::calendar::minute_of_day;
use valley_core::engine::ValleyState;
use valley_core::tasks::ActionReason;
use valley_core::units::Kg;

/// Someone alone at their own fire, without a bed and not tired, in the evening.
fn sitting_up() -> ValleyState {
    let mut s = people(1, 30, false);
    s.config.weather = true;
    one_hearth(&mut s, &[0]);
    s.config.leaf_kg_per_year = Kg(0);
    let left = 19 * HOUR - minute_of_day(s.minute);
    run(&mut s, left);
    let p = &mut s.foragers[0];
    p.position = p.hearth;
    s.totals.rotted_leaves += i64::from(p.bed.leaves.0);
    p.bed.leaves = Kg(0);
    s.totals.initial_wood += 40;
    p.wood.0 += 40;
    s
}

fn reason(s: &ValleyState) -> ActionReason {
    s.foragers[0].task.as_ref().expect("at something").reason
}

#[test]
fn whoever_begins_to_shiver_while_they_sit_up_creeps_together_and_keeps_the_fire_fed() {
    let mut s = sitting_up();
    let warm = reason(&s);
    assert!(warm.sits_up(), "{warm:?}");
    s.foragers[0].heat.owed = 6_000;
    run(&mut s, 61);
    assert_eq!(reason(&s), ActionReason::WarmingUp);
    let burned = s.totals.burned_wood;
    s.foragers[0].heat.owed = 6_000;
    run(&mut s, 60);
    assert_eq!(reason(&s), ActionReason::WarmingUp);
    assert_eq!(s.totals.burned_wood - burned, 1, "a kg an hour");
    assert!(s.foragers[0].warm);
    books_balance(&s);
}
