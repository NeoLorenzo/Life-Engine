//! Shelters people would leave behind: camps founded at them, frames finished, and parts taken along.

use crate::common::{
    HOUR, books_balance, days, give_shelter, idea, make_it, people, run, spring, teach,
};
use valley_core::engine::{ValleyEvent, ValleyState};
use valley_core::geometry::distance;
use valley_core::huts::{Tier, hut_over};
use valley_core::lore::Skill;
use valley_core::social::CAMP_REACH_CM;
use valley_core::taking_apart::TookApartEvent;
use valley_core::units::{Cm, PerMille, PointCm};
use valley_core::wear::Fallen;

fn east(at: PointCm, cm: i32) -> PointCm {
    PointCm::new(Cm(at.x.0 + cm), at.y)
}

/// Two people who live alone and stand together `away` from the frame the first of them has begun,
/// with `worked` minutes of work in it.
fn met_away_from_a_frame(away: i32, worked: i64) -> ValleyState {
    let mut s = people(2, spring(), false);
    let hut = give_shelter(&mut s, 0, 1);
    s.foragers[0].hut_id = None;
    let frame = &mut s.huts[hut];
    (frame.sleeps, frame.worked_minutes) = (0, worked);
    let at = frame.position;
    s.foragers[0].position = east(at, away);
    s.foragers[1].position = east(at, away + 300);
    s
}

fn founded(events: &[ValleyEvent]) -> usize {
    let founds = |e: &&ValleyEvent| matches!(e, ValleyEvent::GroupFounded(_));
    events.iter().filter(founds).count()
}

fn took_apart(events: &[ValleyEvent]) -> Vec<TookApartEvent> {
    let of = |e: &ValleyEvent| match e {
        ValleyEvent::TookApart(t) => Some(*t),
        _ => None,
    };
    events.iter().filter_map(of).collect()
}

#[test]
fn a_camp_is_founded_at_a_shelter_that_is_nearly_done() {
    let mut s = met_away_from_a_frame(3_000, 38);
    let frame = s.huts[0].position;
    let events = run(&mut s, 5);
    assert_eq!(founded(&events), 1);
    let fire = s.groups[0].flag;
    assert!(
        distance(fire, frame).0 <= CAMP_REACH_CM,
        "{fire:?} {frame:?}"
    );
    assert_eq!(s.foragers[0].hearth, frame);
    assert_ne!(s.foragers[1].hearth, frame);
    books_balance(&s);
}

#[test]
fn a_frame_kept_as_home_is_finished() {
    let mut s = met_away_from_a_frame(3_000, 38);
    days(&mut s, 2);
    assert_eq!(hut_over(&s, 0), Some(0), "{:?}", s.huts);
    assert!(s.huts[0].sleeps > 0);
    books_balance(&s);
}

#[test]
fn a_few_poles_do_not_draw_a_camp_across_the_valley() {
    let mut s = met_away_from_a_frame(20_000, 0);
    let met = s.foragers[0].position;
    s.totals.rotted_leaves += i64::from(s.huts[0].leaves.0);
    s.huts[0].leaves.0 = 0;
    let events = run(&mut s, 5);
    assert_eq!(founded(&events), 1);
    assert!(distance(s.groups[0].flag, met).0 < 10_000);
    // Whoever began it is gone, and it is there for others from now on.
    assert!(s.huts[0].abandoned_minute.is_some());
    books_balance(&s);
}

/// Someone under a bark hut who has just made another place, `away` from there, their home.
fn moving_from_a_bark_hut(away: i32) -> ValleyState {
    let mut s = people(1, spring(), false);
    let hut = give_shelter(&mut s, 0, 1);
    make_it(&mut s, hut, Tier::BarkHut);
    teach(&mut s.foragers[0], Skill::BarkHut);
    idea(&mut s, Skill::PostHouse, PerMille(0));
    let p = &mut s.foragers[0];
    p.hearth = east(p.hearth, away);
    (p.store_at, p.bed.at) = (p.hearth, p.hearth);
    p.on_the_move = true;
    s
}

#[test]
fn whoever_moves_takes_the_sheets_of_a_bark_hut_along() {
    let mut s = moving_from_a_bark_hut(20_000);
    let bark = s.huts[0].bark;
    let mut events = Vec::new();
    // Until they are home.
    for _ in 0..60 {
        if s.foragers[0].on_the_move {
            events.extend(run(&mut s, 5));
        }
    }
    assert!(!s.foragers[0].on_the_move);
    let took = took_apart(&events);
    assert!(!took.is_empty());
    let sheets: i32 = took.iter().map(|t| t.bark.0).sum();
    let broken: i32 = took.iter().map(|t| t.broken.bark.0).sum();
    assert!(broken > 0 && broken < sheets);
    assert_eq!(s.huts[0].bark.0, bark.0 - sheets - broken);
    let home = s.foragers[0].hearth;
    let there = s.huts.iter().filter(|h| h.position == home);
    let there: i32 = there.map(|h| h.bark.0).sum();
    assert_eq!(
        there + s.foragers[0].bark.0,
        sheets,
        "it lies where the next one goes"
    );
    books_balance(&s);
}

#[test]
fn sheets_brought_along_go_into_the_next_bark_hut() {
    let mut s = moving_from_a_bark_hut(20_000);
    let cut = s.totals.cord.bark_cut;
    days(&mut s, 12);
    let hut = hut_over(&s, 0).expect("a shelter");
    assert_eq!(s.huts[hut].tier, Tier::BarkHut);
    // Little more than what holds it together was peeled for it.
    let peeled = s.totals.cord.bark_cut - cut;
    assert!(peeled < i64::from(s.huts[hut].bark.0) / 2, "{peeled}");
    books_balance(&s);
}

#[test]
fn nobody_carries_sheets_they_could_not_use() {
    let mut s = moving_from_a_bark_hut(20_000);
    crate::common::forget(&mut s.foragers[0], Skill::BarkHut);
    let bark = s.huts[0].bark;
    run(&mut s, 6 * HOUR);
    assert_eq!(s.huts[0].bark, bark);
}

#[test]
fn whoever_closes_their_shelter_takes_the_sheets_of_an_empty_one_nearby() {
    let mut s = people(2, spring(), false);
    let own = give_shelter(&mut s, 0, 1);
    teach(&mut s.foragers[0], Skill::BarkHut);
    let old = give_shelter(&mut s, 1, 1);
    make_it(&mut s, old, Tier::BarkHut);
    let at = east(s.huts[own].position, 2_000);
    (s.huts[old].position, s.huts[old].hearth) = (at, at);
    s.huts[old].abandoned_minute = Some(s.minute);
    s.foragers[1].hut_id = None;
    let events = days(&mut s, 6);
    assert!(
        took_apart(&events)
            .iter()
            .any(|t| t.forager_id == 0 && t.bark.0 > 0)
    );
    books_balance(&s);
}

#[test]
fn nobody_takes_the_sheets_a_neighbour_laid_ready() {
    let mut s = people(2, spring(), false);
    give_shelter(&mut s, 0, 1);
    teach(&mut s.foragers[0], Skill::BarkHut);
    let heap = give_shelter(&mut s, 1, 1);
    make_it(&mut s, heap, Tier::BarkHut);
    let at = east(s.huts[0].position, 2_000);
    (s.huts[heap].position, s.huts[heap].hearth) = (at, at);
    let minute = s.minute;
    s.huts[heap].fallen = Some(Fallen { minute, sleeps: 0 });
    s.huts[heap].sleeps = 0;
    let neighbour = &mut s.foragers[1];
    (neighbour.hut_id, neighbour.hearth) = (None, at);
    let bark = s.huts[heap].bark;
    // Whoever lives there is away, so what goes missing went to the other.
    neighbour.position = east(at, 30_000);
    run(&mut s, 3 * HOUR);
    assert_eq!(s.huts[heap].bark, bark);
}

#[test]
fn whoever_sets_off_to_live_elsewhere_is_not_held_back_by_those_they_leave() {
    let mut s = met_away_from_a_frame(300, 38);
    let new_home = east(s.foragers[0].position, 20_000);
    // The second of them has just chosen to live over there.
    let p = &mut s.foragers[1];
    (p.hearth, p.store_at, p.bed.at) = (new_home, new_home, new_home);
    (p.on_the_move, p.settled) = (true, true);
    let events = run(&mut s, 5);
    assert_eq!(founded(&events), 0);
    assert_eq!(s.foragers[1].hearth, new_home);
}
