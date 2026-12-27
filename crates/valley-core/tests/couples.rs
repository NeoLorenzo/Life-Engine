//! Two of a camp who become partners live together where there is a roof for both, and make room for
//! it first where there is none.

use crate::common::{
    HOUR, books_balance, days, give_shelter, make_it, one_hearth, people, run, spring,
};
use valley_core::engine::ValleyState;
use valley_core::huts::{Tier, hut_over};
use valley_core::leaves::leaves_of_a_tree;
use valley_core::units::{Cm, Kg, MINUTES_PER_DAY};

/// So many people of one camp, each with their hearth 7 m from the last.
fn camp(count: usize, day: i64) -> ValleyState {
    let mut s = people(count as i32, day, true);
    let first = s.foragers[0].hearth;
    for (id, p) in s.foragers.iter_mut().enumerate() {
        p.hearth.x = Cm(first.x.0 + 700 * id as i32);
        p.hearth.y = first.y;
        (p.position, p.store_at, p.bed.at) = (p.hearth, p.hearth, p.hearth);
        p.larder.at = p.hearth;
    }
    s
}

fn pair(s: &mut ValleyState, a: usize, b: usize) {
    s.foragers[a].partner_id = Some(b);
    s.foragers[b].partner_id = Some(a);
}

fn together(s: &ValleyState) -> bool {
    s.foragers[0].hearth == s.foragers[1].hearth
}

#[test]
fn a_couple_keep_their_own_roofs_until_one_of_them_has_made_room() {
    for tier in [Tier::LeanTo, Tier::BarkHut] {
        let mut s = camp(2, spring());
        for id in 0..2 {
            let hut = give_shelter(&mut s, id, 1);
            make_it(&mut s, hut, tier);
        }
        pair(&mut s, 0, 1);
        for _ in 0..24 * HOUR {
            run(&mut s, 1);
            let roofs = [0, 1].map(|id| hut_over(&s, id).is_some());
            assert_eq!(roofs, [true; 2], "{tier:?}, minute {}", s.minute.0);
        }
        days(&mut s, 11);
        assert!(together(&s), "{tier:?}: nobody made room");
        assert!([0, 1].iter().all(|&id| hut_over(&s, id).is_some()));
        books_balance(&s);
    }
}

#[test]
fn a_couple_live_where_there_is_a_place_for_both() {
    let mut s = camp(3, spring());
    one_hearth(&mut s, &[0, 2]);
    give_shelter(&mut s, 0, 2);
    give_shelter(&mut s, 1, 2);
    pair(&mut s, 0, 1);
    run(&mut s, 1);
    assert!(together(&s));
    assert_ne!(s.foragers[0].hearth, s.foragers[2].hearth);
    assert!((0..3).all(|id| hut_over(&s, id).is_some()));
    books_balance(&s);
}

#[test]
fn whoever_has_no_roof_moves_in_with_their_partner_at_once() {
    let mut s = camp(2, spring());
    give_shelter(&mut s, 1, 1);
    pair(&mut s, 0, 1);
    run(&mut s, 1);
    assert!(together(&s));
    assert!(hut_over(&s, 1).is_some());
}

#[test]
fn a_couple_keep_their_own_roofs_while_there_are_no_leaves_for_a_wider_one() {
    let mut s = camp(2, 0);
    while leaves_of_a_tree(&s.config, s.minute) > Kg::ZERO {
        s = camp(2, s.minute.0 / MINUTES_PER_DAY + 5);
    }
    // Nor any bracken.
    s.config.bracken.clump_kg = Kg::ZERO;
    give_shelter(&mut s, 0, 1);
    give_shelter(&mut s, 1, 1);
    pair(&mut s, 0, 1);
    for _ in 0..24 * HOUR {
        run(&mut s, 1);
        assert!([0, 1].iter().all(|&id| hut_over(&s, id).is_some()));
    }
    assert!(!together(&s));
    books_balance(&s);
}
