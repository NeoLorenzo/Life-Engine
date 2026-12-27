//! What people do about a bed that the rain has soaked.

use crate::common::{HOUR, books_balance, give_shelter, one_hearth, people, run};
use valley_core::engine::ValleyState;

/// Someone under a whole roof in the season of leaves, with a whole bed that is so wet, a day later.
fn a_day_later(wet: i32) -> (ValleyState, i64) {
    let mut s = people(1, 30, false);
    s.config.weather = true;
    one_hearth(&mut s, &[0]);
    give_shelter(&mut s, 0, 1);
    let p = &mut s.foragers[0];
    (p.bed.at, p.bed_wet) = (p.hearth, wet);
    let before = s.totals.gathered_leaves;
    run(&mut s, 24 * HOUR);
    books_balance(&s);
    let fetched = s.totals.gathered_leaves - before;
    (s, fetched)
}

#[test]
fn whoever_has_a_soaked_bed_fetches_dry_leaves_and_throws_out_the_wet_ones() {
    let (soaked, fetched) = a_day_later(1_000);
    let (_, for_a_dry_one) = a_day_later(0);
    assert!(fetched > for_a_dry_one, "{fetched} against {for_a_dry_one}");
    let p = &soaked.foragers[0];
    assert!(p.bed_wet < 600, "{}", p.bed_wet);
    assert!(p.bed.leaves <= soaked.config.bed_leaves);
    assert!(p.bed.leaves.0 >= soaked.config.bed_leaves.0 - 1);
}
