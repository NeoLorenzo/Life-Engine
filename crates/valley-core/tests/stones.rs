//! The stones a household keeps at home: how many people bring, who uses them, and what becomes of
//! them when people move or die.

use crate::common::{books_balance, forget, one_hearth, people, run, spring};
use valley_core::clock::{WakeEntry, WakeKind, WakePhase};
use valley_core::engine::{TaskEndEvent, ValleyEvent, ValleyState, valley_digest};
use valley_core::forager::forager_load_kg;
use valley_core::geometry::distance;
use valley_core::lore::Skill;
use valley_core::stones::{LeftStones, to_bring};
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::{Cm, Kg, PointCm};
use valley_core::view::PlaceKind;

/// A person on their own who could do with an edge for a floor under their nuts, and used `used`
/// stones the day before.
fn someone_who_uses(used: i32) -> ValleyState {
    let mut s = people(1, spring(), false);
    for shelter in [Skill::LeanTo, Skill::BarkHut, Skill::PostHouse] {
        forget(&mut s.foragers[0], shelter);
    }
    s.foragers[0].stone_pile.used[1] = used;
    // They build at the usual pace, so that what comes after it falls on the same minutes and has
    // the same luck.
    s.foragers[0].skills.build_pace = 100;
    s
}

fn wake(s: &mut ValleyState, id: usize) {
    s.queue.schedule(WakeEntry::new(
        s.minute,
        WakePhase::Person,
        id as u32,
        WakeKind::End,
    ));
}

fn ended(event: &ValleyEvent) -> Option<&TaskEndEvent> {
    match event {
        ValleyEvent::TaskEnd(e) => Some(e),
        _ => None,
    }
}

fn tasks(events: &[ValleyEvent]) -> Vec<&TaskEndEvent> {
    events.iter().filter_map(ended).collect()
}

/// How many times anybody went for stones.
fn trips(events: &[ValleyEvent]) -> usize {
    let went = |e: &&TaskEndEvent| {
        let to_an_outcrop = e.task.kind == TaskKind::Gather && e.task.place_id.is_some();
        to_an_outcrop
            && matches!(
                e.task.reason,
                ActionReason::FetchingAStoneForFlakes
                    | ActionReason::PickingUpAStone
                    | ActionReason::FetchingAStoneToPractise
            )
    };
    tasks(events).into_iter().filter(went).count()
}

/// Puts stones that were not there before on the pile of `id`.
fn give(s: &mut ValleyState, id: usize, stones: i32) {
    s.foragers[id].stone_pile.stones += stones;
    s.totals.initial_stones += i64::from(stones);
}

fn east(at: PointCm, cm: i32) -> PointCm {
    PointCm::new(Cm(at.x.0 + cm), at.y)
}

#[test]
fn people_bring_as_many_stones_as_they_use_and_lay_them_down_at_home() {
    // Without anything to go by, somebody takes the one they came for, and goes again for the next.
    for (used, brought, went) in [(0, 1, 2), (2, 2, 1)] {
        let mut s = someone_who_uses(used);
        let events = run(&mut s, 12 * 60);
        assert_eq!(trips(&events), went, "used {used}");
        let first = tasks(&events).into_iter().find(|e| e.produced.stones > 0);
        assert_eq!(first.expect("a trip").produced.stones, brought);
        let p = &s.foragers[0];
        assert_eq!(
            (p.stone, p.stone_pile.stones),
            (0, brought * went as i32 - 2)
        );
        books_balance(&s);
    }
}

#[test]
fn a_stone_from_the_pile_spares_the_walk() {
    let mut s = someone_who_uses(0);
    give(&mut s, 0, 3);
    let events = run(&mut s, 12 * 60);
    assert_eq!(trips(&events), 0);
    let p = &s.foragers[0];
    assert!(p.stone_pile.stones < 3);
    assert_eq!(p.stone_pile.used[0], 3 - p.stone_pile.stones);
    books_balance(&s);
}

#[test]
fn those_who_live_together_use_one_pile() {
    let mut s = people(2, spring(), true);
    one_hearth(&mut s, &[0, 1]);
    (s.foragers[0].partner_id, s.foragers[1].partner_id) = (Some(1), Some(0));
    forget(&mut s.foragers[0], Skill::Flakes);
    give(&mut s, 0, 4);
    let kept = |s: &ValleyState| -> i32 { s.foragers.iter().map(|p| p.stone_pile.stones).sum() };
    let events = run(&mut s, 12 * 60);
    assert!(kept(&s) < 4);
    assert_eq!(trips(&events), 0);
    books_balance(&s);
}

#[test]
fn stones_weigh_and_nobody_takes_more_than_they_can_carry() {
    let mut s = people(1, spring(), false);
    let each = s.config.stone_kg.0;
    s.foragers[0].stone_pile.used[1] = 1_000;
    let empty = forager_load_kg(&s.config, &s.foragers[0]).0;
    let most = to_bring(&s.config, &s.foragers[0]);
    assert!(most < 1_000 && most * each + empty <= s.foragers[0].nature.load_capacity_kg.0);
    s.foragers[0].stone = 2;
    let laden = forager_load_kg(&s.config, &s.foragers[0]);
    assert_eq!(laden, Kg(empty + 2 * each));
}

/// Someone out with nothing more to do than go home, and an outcrop beside their way.
fn on_their_way_home(used: i32) -> ValleyState {
    let mut s = people(1, spring(), false);
    s.foragers[0].stone_pile.used[1] = used;
    let places = &s.layout.places;
    let hearth = s.foragers[0].hearth;
    let (_, at) = (0..places.kind.len())
        .filter(|&id| places.kind[id] == PlaceKind::StoneOutcrop && s.stocks.stone_stock[id] > 2)
        .map(|id| PointCm::new(Cm(places.x[id]), Cm(places.y[id])))
        .map(|at| (distance(at, hearth).0, at))
        .filter(|&(cm, _)| cm > 10_000)
        .min_by_key(|&(cm, _)| cm)
        .expect("an outcrop");
    let p = &mut s.foragers[0];
    p.position = PointCm::new(
        Cm(at.x.0 + (at.x.0 - hearth.x.0) / 5),
        Cm(at.y.0 + (at.y.0 - hearth.y.0) / 5),
    );
    p.store_trip = true;
    wake(&mut s, 0);
    s
}

#[test]
fn whoever_passes_stones_they_will_use_takes_some_home() {
    let mut s = on_their_way_home(2);
    let events = run(&mut s, 4 * 60);
    assert_eq!(trips(&events), 1);
    books_balance(&s);

    let mut s = on_their_way_home(0);
    let events = run(&mut s, 60);
    let picked = |e: &&TaskEndEvent| e.task.reason == ActionReason::PickingUpAStone;
    assert_eq!(tasks(&events).into_iter().filter(picked).count(), 0);
}

#[test]
fn stones_somebody_left_are_taken_by_whoever_sees_them_and_needs_one() {
    let mut s = someone_who_uses(2);
    let at = east(s.foragers[0].hearth, 300);
    s.left_stones.push(LeftStones { at, stones: 5 });
    s.totals.initial_stones += 5;
    let events = run(&mut s, 12 * 60);
    assert_eq!(trips(&events), 0);
    assert!(s.left_stones.iter().all(|left| left.stones < 5));
    assert!(s.totals.cord.stones_flaked + s.totals.stones_worked > 0);
    books_balance(&s);
}

#[test]
fn the_fingerprint_tells_a_pile_and_what_was_left() {
    let s = people(1, spring(), false);
    let mut piled = s.clone();
    give(&mut piled, 0, 1);
    let mut left = piled.clone();
    left.foragers[0].stone_pile.stones = 0;
    let at = left.foragers[0].hearth;
    left.left_stones.push(LeftStones { at, stones: 1 });
    let mut lost = s.clone();
    lost.foragers[0].stone_pile.stones = 1;
    assert_ne!(valley_digest(&piled), valley_digest(&s));
    assert_ne!(valley_digest(&piled), valley_digest(&left));
    let wrong = valley_core::invariants::check_valley_invariants(&lost);
    assert!(wrong.is_err_and(|w| w.iter().any(|v| v.message.contains("stone"))));
}
