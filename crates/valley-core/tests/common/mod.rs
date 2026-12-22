//! What several tests set up.

use valley_core::engine::ValleyState;
use valley_core::huts::{Hut, hut_leaves, hut_ties, hut_wood, settle_places};

/// A whole shelter at the hearth of `id`, with all its leaves.
pub fn give_shelter(s: &mut ValleyState, id: usize, sleeps: i32) -> usize {
    let hut = s.huts.len();
    let hearth = s.foragers[id].hearth;
    let (wood, ties) = (hut_wood(&s.config, sleeps), hut_ties(&s.config, sleeps));
    let leaves = hut_leaves(&s.config, sleeps);
    s.huts.push(Hut {
        id: hut,
        builder_id: id,
        hearth,
        position: hearth,
        sleeps,
        planned: sleeps,
        wood,
        ties,
        worked_minutes: 0,
        leaves,
        begun_minute: s.minute,
        abandoned_minute: None,
    });
    s.totals.initial_wood += i64::from(wood.0);
    s.totals.gathered_leaves += i64::from(leaves.0);
    s.totals.regrown_leaves += i64::from(leaves.0);
    s.totals.cord.bark_cut += i64::from(ties.0);
    s.totals.cord.bark_regrown += i64::from(ties.0);
    s.totals.cord.strips_tied += i64::from(ties.0);
    settle_places(s, hearth);
    hut
}
