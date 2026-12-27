//! Nobody walks to and fro between two errands without getting anything: what made them set out
//! still holds when they arrive.

use crate::common::{give_shelter, people, rebalance, run, spring, teach};
use valley_core::calendar::year_start_minute;
use valley_core::camp_care::{CampGround, GROUND_DM2};
use valley_core::cord::Gear;
use valley_core::engine::{ValleyEvent, ValleyState};
use valley_core::food::{FoodKind, FoodLot};
use valley_core::geometry::distance;
use valley_core::lore::{Lore, Skill, SkillSet};
use valley_core::perception::Checked;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::traps::Trap;
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PointCm};
use valley_core::view::PlaceKind;

/// What person 0 did in the next `minutes`, one thing after the other.
fn done(s: &mut ValleyState, minutes: i64) -> Vec<(TaskKind, ActionReason)> {
    s.record_events = true;
    let of_first = |e: &ValleyEvent| match e {
        ValleyEvent::TaskEnd(e) if e.forager_id == 0 => Some((e.task.kind, e.task.reason)),
        _ => None,
    };
    run(s, minutes).iter().filter_map(of_first).collect()
}

/// Walks for `why` after which they turned to something else.
fn for_nothing(
    done: &[(TaskKind, ActionReason)],
    why: ActionReason,
    then: &[ActionReason],
) -> usize {
    let left = |w: &&[(TaskKind, ActionReason)]| {
        w[0] == (TaskKind::Walk, why) && w[1].1 != why && !then.contains(&w[1].1)
    };
    done.windows(2).filter(left).count()
}

/// Person 0 has taken all the stones or fallen wood less than `reach` from `at`. How much that was.
fn taken_by_them(s: &mut ValleyState, kind: PlaceKind, at: PointCm, reach: i32) -> i64 {
    let places = &s.layout.places;
    let mut taken = 0;
    for id in 0..places.count {
        let here = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
        if places.kind[id] != kind || distance(here, at).0 >= reach {
            continue;
        }
        let stock = if kind == PlaceKind::StoneOutcrop {
            let stones = places.plants(id).map(|stone| stone as u32);
            s.stocks.taken_stones.extend(stones);
            &mut s.stocks.stone_stock[id]
        } else {
            &mut s.stocks.wood_stock[id]
        };
        taken += i64::from(std::mem::take(stock));
        let none = Checked {
            minute: s.minute.0,
            stock: 0,
            logs: 0,
            leaves_gone: 0,
            fibre_gone: 0,
            birch_gone: 0,
        };
        s.foragers[0].memory.checked[kind as usize].insert(id as u32, none);
    }
    taken
}

/// A trapper without a flake or a stone, 40 m from a trap of theirs far from any stones that has stood
/// for a night, who has found `caught` hares in two hundred nights.
fn by_their_trap(caught: i64) -> ValleyState {
    let mut s = people(1, 12, false);
    let spot = |i: u16| s.hares.land.spots[usize::from(i)];
    let middle = |run: (u16, u16)| {
        let (a, b) = (spot(run.0), spot(run.1));
        PointCm::new(Cm((a.x.0 + b.x.0) / 2), Cm((a.y.0 + b.y.0) / 2))
    };
    let mut runs = s.hares.list.iter().flat_map(|h| h.runs());
    let run = runs.next().expect("a run");
    let at = middle(run);
    let checked = Minute(s.minute.0 - MINUTES_PER_DAY);
    s.traps.list.push(Trap {
        id: s.traps.next_id,
        owner: 0,
        at,
        run,
        checked,
        set: true,
        holds: None,
    });
    s.traps.next_id += 1;
    s.totals.initial_wood += i64::from(s.config.trap_wood.0);
    s.totals.initial_stones -= taken_by_them(&mut s, PlaceKind::StoneOutcrop, at, 50_000);
    give_shelter(&mut s, 0, 1);
    let year = year_start_minute(&s.config, s.minute);
    let p = &mut s.foragers[0];
    // They know nothing else that takes a stone.
    let knows = SkillSet::default().with(Skill::Flakes).with(Skill::Traps);
    p.lore = Lore::arriving_with(knows, Minute(0));
    p.gear = Gear::default();
    // It is autumn, and they have no nuts for the winter yet.
    p.store.clear();
    p.stone = 0;
    p.stone_pile.stones = 0;
    p.wood.0 += 200;
    p.stacked = p.wood;
    s.totals.initial_wood += 200;
    p.position = PointCm::new(Cm(at.x.0 + 4_000), at.y);
    (p.trapping.nights, p.trapping.caught, p.trapping.year) = (20_000, 100 * caught, year);
    s
}

#[test]
fn whoever_goes_for_a_stone_to_skin_with_still_wants_it_when_they_get_there() {
    let why = ActionReason::FetchingAStoneForFlakes;
    let mut went = 0;
    for caught in (5..=200).step_by(5) {
        let did = done(&mut by_their_trap(caught), 120);
        went += did.iter().filter(|d| **d == (TaskKind::Walk, why)).count();
        let turned = for_nothing(&did, why, &[ActionReason::StrikingAFlake]);
        assert_eq!(turned, 0, "{caught} hares: {did:?}");
    }
    assert!(went > 0, "nobody went for a stone");
}

#[test]
fn whoever_goes_to_clear_the_camp_still_wants_to_when_they_get_there() {
    let why = ActionReason::GoingToCare;
    let mut went = 0;
    for age in 1..=20 {
        let mut s = people(4, spring(), true);
        for id in 0..4 {
            give_shelter(&mut s, id, 1);
        }
        // Ten kilos of sticks lie loose at one of the hearths.
        for p in &mut s.foragers {
            p.stacked = p.wood;
        }
        s.foragers[0].stacked.0 -= 10;
        s.grounds.push(CampGround {
            at: s.groups[0].flag,
            shared: true,
            since: Minute(s.minute.0 - age * MINUTES_PER_DAY),
            plants_dm2: GROUND_DM2,
            rubbish_g: 0,
            heap_g: 0,
            logs: Vec::new(),
        });
        let did = done(&mut s, 180);
        went += did.iter().filter(|d| **d == (TaskKind::Walk, why)).count();
        let care = [ActionReason::ClearingTheCamp, ActionReason::LayingALog];
        let turned = for_nothing(&did, why, &care);
        assert_eq!(turned, 0, "after {age} days: {did:?}");
    }
    assert!(went > 0, "nobody went to clear the camp");
}

#[test]
fn whoever_goes_home_to_mend_their_shelter_still_wants_to_when_they_get_there() {
    let mut went = 0;
    for worn in 1..=24 {
        let mut s = people(1, 12, false);
        let hut = give_shelter(&mut s, 0, 2);
        s.huts[hut].worn.wood = Kg(worn);
        s.totals.initial_wood -= i64::from(worn);
        let hearth = s.foragers[0].hearth;
        s.totals.initial_wood -= taken_by_them(&mut s, PlaceKind::WoodStand, hearth, 30_000);
        // It is autumn, and they have no nuts for the winter yet.
        s.foragers[0].store.clear();
        let did = done(&mut s, 240);
        let turned = did.windows(2).filter(|w| {
            let home = matches!(w[0].1, ActionReason::GoingHomeToMend(_));
            went += i32::from(home);
            home && w[1].0 == TaskKind::Walk && w[1].1 == ActionReason::GatheringNutsForTheStore
        });
        assert_eq!(turned.count(), 0, "{worn} kg of poles broken: {did:?}");
    }
    assert!(went > 0, "nobody went home to mend");
}

/// Someone at home in camp with `kcal` of raw deer in their hands and no wood of their own. Whether they
/// keep away from the four others at the fire, and whether it has wood.
fn with_a_deer(kcal: i32, quiet: bool, fire: bool) -> ValleyState {
    let mut s = people(5, spring(), true);
    give_shelter(&mut s, 0, 1);
    teach(&mut s.foragers[0], Skill::Hunting);
    let hearth = s.foragers[0].hearth;
    s.totals.initial_wood -= taken_by_them(&mut s, PlaceKind::WoodStand, hearth, 10_000);
    let pile = Kg(if fire { 200 } else { 0 });
    s.totals.initial_wood += i64::from(pile.0 - s.groups[0].fire_wood.0 - s.foragers[0].wood.0);
    s.groups[0].fire_wood = pile;
    s.groups[0].fire_lit = fire;
    let now = s.minute;
    let p = &mut s.foragers[0];
    p.wood = Kg::ZERO;
    p.stacked = Kg::ZERO;
    p.nature.traits.extraversion = if quiet { -3_000 } else { 0 };
    p.carried = vec![FoodLot::new(FoodKind::Venison, Kcal(kcal), now)];
    rebalance(&mut s);
    s
}

#[test]
fn whoever_goes_for_wood_with_meat_to_cook_is_not_sent_home_with_the_meat() {
    let mut went = 0;
    for kcal in [2_000, 10_000, 35_000] {
        for (quiet, fire) in [(true, true), (true, false), (false, true), (false, false)] {
            let did = done(&mut with_a_deer(kcal, quiet, fire), 240);
            for why in [ActionReason::Gathering, ActionReason::FetchingWoodToCook] {
                went += did.iter().filter(|d| **d == (TaskKind::Walk, why)).count();
                // At their own fire they may still see the others leave it, and cook.
                let turned = for_nothing(&did, why, &[ActionReason::Cooking]);
                assert_eq!(turned, 0, "{kcal}, {quiet}, {fire}: {did:?}");
            }
            let cooked = did.iter().any(|d| d.1 == ActionReason::Cooking);
            assert!(cooked, "{kcal}, {quiet}, {fire}: {did:?}");
        }
    }
    assert!(went > 0, "nobody went for wood");
}
