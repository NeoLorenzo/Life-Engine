//! Children whose parents have died are taken in by those around them who say yes, or by nobody.

use crate::common::{books_balance, rebalance};
use crate::shared_land::create_valley;
use valley_core::asking::{PleaNews, Reserves};
use valley_core::body::water_thresholds;
use valley_core::burial::Dead;
use valley_core::calendar::day_of;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{Pregnancy, ValleyEvent, ValleyState, advance_valley, step_valley};
use valley_core::food::{FoodKind, FoodLot, carried_kcal};
use valley_core::forager::decide_task;
use valley_core::geometry::distance;
use valley_core::homes::MovePlan;
use valley_core::household::members;
use valley_core::invariants::check_interval_invariants;
use valley_core::kin::{can_walk, carrier_of};
use valley_core::lifecycle::{deliver, nature_at, set_nature};
use valley_core::nature::{Personality, Sex};
use valley_core::nursing::{feed_children, wants_feed};
use valley_core::skills::skills_of;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::ties::{NO_TIE, Tie, put_tie};
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, Ml, PerMille, PointCm};

const NOON: i64 = 3 * MINUTES_PER_DAY + 12 * 60 + 5;
/// Reserves, out of 1,000, of someone who is starving.
const STARVING: i64 = 290;

/// Grown people of an average nature in one camp, fed and with full stores, just after noon. Persons
/// 0 and 1 are to be the parents. Nobody wakes unless a test wakes them.
fn camp(people: i32) -> ValleyState {
    camp_on(
        ValleyConfig::flat_land().skilled().sized(Cm(200_000)),
        people,
    )
}

fn camp_on(mut cfg: ValleyConfig, people: i32) -> ValleyState {
    cfg.founders = people;
    cfg.scattered = false;
    cfg.death_per_million_by_age = [0; 111];
    (cfg.heap_litres, cfg.floor_litres, cfg.crib_litres) = (1_000, 1_000, 1_000);
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(NOON);
    s.queue = WakeQueue::new();
    for id in 0..people as usize {
        let p = &mut s.foragers[id];
        p.memory.own_knowledge().fill_all();
        p.last_wake_minute = Minute(NOON - 1);
        p.position = p.hearth;
        p.partner_id = None;
        p.nature.traits = Personality::default();
        p.nature.sex = Sex::Female;
        p.nature.give_goodwill_per_mille = PerMille(1_000);
        p.water_deficit_ml = Ml(0);
        reserves(&mut s, id, 1_000);
        store(&mut s, id, 400_000);
    }
    s.queue.schedule(WakeEntry::new(
        Minute(NOON - NOON % 60 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.record_events = true;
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

fn nuts(kcal: i32) -> Vec<FoodLot> {
    vec![FoodLot::new(FoodKind::Nuts, Kcal(kcal), Minute(NOON))]
}

fn store(s: &mut ValleyState, id: usize, kcal: i32) {
    s.foragers[id].store = if kcal > 0 { nuts(kcal) } else { Vec::new() };
    s.foragers[id].store_at = s.foragers[id].hearth;
}

/// Sets reserves to `per_mille` of full. Below full they have been falling.
fn reserves(s: &mut ValleyState, id: usize, per_mille: i64) {
    let p = &mut s.foragers[id];
    p.energy_kcal = Kcal((i64::from(p.nature.reserve_max_kcal.0) * per_mille / 1_000) as i32);
    p.hungry = p.energy_kcal < p.nature.hungry_below_kcal;
    p.reserves = Reserves {
        day: day_of(Minute(NOON)),
        kcal: p.energy_kcal,
        falling: per_mille < 1_000,
    };
}

/// A child of persons `mother` and 1, of `milli` thousandths of a year.
fn child_of(s: &mut ValleyState, mother: usize, milli: i64) -> usize {
    s.foragers[mother].pregnancy = Some(Pregnancy {
        day: day_of(s.minute),
        father_id: 1,
    });
    let id = deliver(s, mother, s.minute).forager_id;
    let year = i64::from(s.config.days_per_year) * MINUTES_PER_DAY;
    let midnight = s.minute.0 - s.minute.0 % MINUTES_PER_DAY;
    s.foragers[id].birth_minute = Minute(midnight - (milli * year + 999) / 1_000);
    let nature = nature_at(&s.config, &s.foragers[id], s.minute);
    set_nature(&mut s.foragers[id], nature, s.minute);
    let p = &mut s.foragers[id];
    p.nature.traits = Personality::default();
    let (known, work) = (p.lore.known_axes(), p.nature.work_per_mille);
    p.skills = skills_of(&s.config, &p.experience, known, false, work);
    p.memory.own_knowledge().fill_all();
    p.last_fed_minute = -1;
    p.last_wake_minute = Minute(NOON - 1);
    reserves(s, id, 1_000);
    // The birth put a waking of the child in the queue.
    s.queue.cancel_person(id as u32, None);
    id
}

/// Person `id` died at `at`, and `known_to` know.
fn dies(s: &mut ValleyState, id: usize, at: PointCm, known_to: &[usize]) {
    let p = &mut s.foragers[id];
    p.alive = false;
    p.death_minute = Some(Minute(NOON - 60));
    p.position = at;
    p.store.clear();
    s.dead.push(Dead {
        person: id,
        died: Minute(NOON - 60),
        partner: None,
        at,
        known_to: known_to.iter().map(|&k| (k, Minute(NOON - 60))).collect(),
        carrier: None,
        site: None,
        way: None,
        worked: 0,
        hands: Vec::new(),
        wood: Kg::ZERO,
        gifts: Vec::new(),
        stood: Vec::new(),
        gave_up: Vec::new(),
        buried: None,
    });
}

/// Far enough from everybody that nobody sees a body there.
fn out_of_sight(s: &ValleyState) -> PointCm {
    let flag = s.groups[0].flag;
    let side = if flag.x.0 > 100_000 { -1 } else { 1 };
    PointCm::new(Cm(flag.x.0 + side * 15_000), flag.y)
}

/// Both parents died out of sight, and everybody else knows.
fn parents_die(s: &mut ValleyState) {
    let all: Vec<usize> = (2..s.foragers.len()).collect();
    let at = out_of_sight(s);
    for id in [0, 1] {
        dies(s, id, at, &all);
    }
}

fn knows(s: &mut ValleyState, id: usize, other: usize, tie: Tie) {
    put_tie(&mut s.foragers[id].ties, 150, other, tie);
}

/// `a` and `b` have spent this many minutes together.
fn together(s: &mut ValleyState, a: usize, b: usize, familiarity: i64) {
    let tie = Tie {
        familiarity,
        ..NO_TIE
    };
    knows(s, a, b, tie);
    knows(s, b, a, tie);
}

/// Everybody of `ids` stands beside `to`, and everybody else far from them.
fn beside(s: &mut ValleyState, to: usize, ids: &[usize]) {
    let (at, far) = (s.foragers[to].position, out_of_sight(s));
    let far = PointCm::new(far.x, Cm(far.y.0 + 6_000));
    for p in &mut s.foragers {
        if p.alive && p.id != to {
            p.position = if ids.contains(&p.id) { at } else { far };
        }
    }
}

fn hour(s: &mut ValleyState) -> Vec<ValleyEvent> {
    minutes(s, 60)
}

fn minutes(s: &mut ValleyState, n: i64) -> Vec<ValleyEvent> {
    rebalance(s);
    advance_valley(s, Minute(s.minute.0 + n));
    s.last_interval.clone()
}

fn took_in(events: &[ValleyEvent]) -> Vec<(usize, usize)> {
    let of = |e: &ValleyEvent| match e {
        ValleyEvent::TookIn(t) => Some((t.child, t.by)),
        _ => None,
    };
    events.iter().filter_map(of).collect()
}

fn refused(events: &[ValleyEvent]) -> Vec<usize> {
    let of = |e: &ValleyEvent| match e {
        ValleyEvent::Plea(p) => match p.news {
            PleaNews::Refused { host_id } => Some(host_id),
            _ => None,
        },
        _ => None,
    };
    events.iter().filter_map(of).collect()
}

#[test]
fn a_baby_is_nursed_by_a_woman_of_the_house_who_already_nurses() {
    // Person 3 has the baby with her partner 2, and 4 nurses too but lives elsewhere.
    let mut s = camp(5);
    let (own, other, orphan) = (
        child_of(&mut s, 3, 1_000),
        child_of(&mut s, 4, 1_000),
        child_of(&mut s, 0, 200),
    );
    parents_die(&mut s);
    s.foragers[2].nature.sex = Sex::Male;
    (s.foragers[2].partner_id, s.foragers[3].partner_id) = (Some(3), Some(2));
    let home = s.foragers[2].hearth;
    for id in [3, own, orphan] {
        s.foragers[id].hearth = home;
    }
    for p in s.foragers.iter_mut().filter(|p| p.alive) {
        p.position = home;
    }
    s.foragers[orphan].raised_by = Some(2);
    for (baby, by) in [(own, 3), (other, 4)] {
        s.foragers[baby].last_fed_minute = NOON - 120;
        s.foragers[baby].nursed_by = Some(by);
    }
    reserves(&mut s, orphan, 500);
    s.foragers[orphan].hungry = true;
    s.foragers[orphan].last_wake_minute = s.minute;
    assert!(wants_feed(&s, &s.foragers[orphan], s.minute));

    // Whoever stopped nursing days ago has no milk.
    let mut dry = s.clone();
    dry.foragers[own].last_fed_minute = NOON - 2 * MINUTES_PER_DAY;
    assert!(!wants_feed(&dry, &dry.foragers[orphan], dry.minute));

    let now = s.minute;
    for not_her in [2, 4] {
        assert!(feed_children(&mut s, not_her, now).0.is_empty());
    }
    let before = s.foragers[3].energy_kcal.0 + s.foragers[orphan].energy_kcal.0;
    let hers = s.foragers[3].energy_kcal;
    let (fed, _) = feed_children(&mut s, 3, now);
    assert_eq!((fed.len(), fed[0].forager_id), (1, orphan));
    assert_eq!(hers - s.foragers[3].energy_kcal, fed[0].kcal);
    assert_eq!(
        s.foragers[3].energy_kcal.0 + s.foragers[orphan].energy_kcal.0,
        before
    );

    // Her milk does not dry up while she nurses the orphan.
    s.foragers[own].alive = false;
    s.minute = Minute(NOON + MINUTES_PER_DAY / 2);
    s.foragers[orphan].last_wake_minute = s.minute;
    reserves(&mut s, orphan, 500);
    assert!(wants_feed(&s, &s.foragers[orphan], s.minute));
}

#[test]
fn a_baby_whose_father_lives_is_nursed_by_a_campmate_who_would_take_them_in() {
    for (kind, nursed) in [(2_500, true), (0, false)] {
        let mut s = camp(3);
        let own = child_of(&mut s, 2, 1_000);
        let baby = child_of(&mut s, 0, 200);
        let far = out_of_sight(&s);
        dies(&mut s, 0, far, &[1, 2]);
        s.foragers[own].last_fed_minute = NOON - 120;
        s.foragers[own].nursed_by = Some(2);
        s.foragers[2].nature.give_goodwill_per_mille = PerMille(kind);
        for p in s.foragers.iter_mut().filter(|p| p.alive) {
            p.position = p.hearth;
        }
        s.foragers[2].position = s.foragers[baby].position;
        reserves(&mut s, baby, 500);
        s.foragers[baby].hungry = true;
        wake(&mut s, baby);
        let events = hour(&mut s);
        let by = |e: &ValleyEvent| matches!(e, ValleyEvent::Fed(f) if f.forager_id == baby && f.mother_id == 2);
        assert_eq!(events.iter().any(by), nursed, "kindness {kind}");
        assert_eq!(s.foragers[baby].raised_by, None, "the child stays his");
    }
}

#[test]
fn brothers_and_sisters_stay_together_when_somebody_takes_them_all() {
    let mut s = camp(4);
    let kids = [child_of(&mut s, 0, 7_000), child_of(&mut s, 0, 5_000)];
    parents_die(&mut s);
    // Person 2 is closest to the elder, and would only have that one. Person 3 would have both.
    together(&mut s, 2, kids[0], 6_000);
    let against = Tie {
        grievance: 5_000,
        ..NO_TIE
    };
    knows(&mut s, 2, kids[1], against);
    for kid in kids {
        together(&mut s, 3, kid, 4_000);
    }
    beside(&mut s, kids[0], &[2, 3, kids[1]]);
    wake(&mut s, kids[0]);
    let events = minutes(&mut s, 5);
    assert_eq!(took_in(&events), [(kids[0], 3), (kids[1], 3)]);
    for kid in kids {
        assert_eq!(s.foragers[kid].hearth, s.foragers[3].hearth);
    }
    books_balance(&s);
}

#[test]
fn brothers_and_sisters_are_split_only_when_nobody_takes_them_all() {
    let mut s = camp(4);
    let kids = [child_of(&mut s, 0, 7_000), child_of(&mut s, 0, 5_000)];
    parents_die(&mut s);
    let against = Tie {
        grievance: 5_000,
        ..NO_TIE
    };
    for (host, theirs, not) in [(2, kids[0], kids[1]), (3, kids[1], kids[0])] {
        together(&mut s, host, theirs, 6_000);
        knows(&mut s, host, not, against);
    }
    beside(&mut s, kids[0], &[2, 3, kids[1]]);
    wake(&mut s, kids[0]);
    wake(&mut s, kids[1]);
    let mut found = took_in(&minutes(&mut s, 5));
    found.sort_unstable();
    assert_eq!(found, [(kids[0], 2), (kids[1], 3)]);
}

#[test]
fn a_neighbour_goes_below_their_ten_days_of_food_only_for_a_starving_child() {
    // Whether the asker is a child, and how hungry the neighbour is.
    let given = |young: bool, neighbour: i64| {
        let mut s = camp(4);
        let asker = if young {
            // Any child, not only an orphan: their parents are away and have nothing.
            for parent in [0, 1] {
                store(&mut s, parent, 0);
            }
            child_of(&mut s, 0, 8_000)
        } else {
            3
        };
        let day = i64::from(s.config.store_kcal_per_day.0);
        let held = (day * i64::from(s.config.store_keep_days) / 2) as i32;
        store(&mut s, 2, held);
        store(&mut s, asker, 0);
        reserves(&mut s, asker, STARVING);
        reserves(&mut s, 2, neighbour);
        together(&mut s, 2, asker, 6_000);
        beside(&mut s, 2, &[asker]);
        s.foragers[2].position = s.foragers[2].hearth;
        wake(&mut s, asker);
        minutes(&mut s, 1);
        i64::from(held) - carried_kcal(&s.foragers[2].store)
    };
    assert!(given(true, 1_000) > 0);
    assert_eq!(given(false, 1_000), 0);
    assert_eq!(given(true, STARVING), 0);
}

#[test]
fn an_aunt_is_asked_before_a_friend_and_a_friend_before_a_stranger() {
    let mut s = camp(7);
    // Person 4 is the mother's sister.
    for id in [0, 4] {
        s.foragers[id].mother_id = Some(5);
        s.foragers[id].father_id = Some(6);
    }
    let child = child_of(&mut s, 0, 6_000);
    parents_die(&mut s);
    for grandparent in [5, 6] {
        let at = out_of_sight(&s);
        dies(&mut s, grandparent, at, &[]);
    }
    let against = Tie {
        grievance: 50_000,
        ..NO_TIE
    };
    for host in [2, 3, 4] {
        knows(&mut s, host, child, against);
    }
    let friend = Tie {
        familiarity: 500,
        ..NO_TIE
    };
    knows(&mut s, child, 3, friend);
    beside(&mut s, child, &[2, 3, 4]);
    wake(&mut s, child);
    let events = minutes(&mut s, 5);
    assert_eq!(refused(&events), [4, 3, 2]);
    assert_eq!(took_in(&events), []);
    // Nobody is asked again within five days.
    s.foragers[child].task = None;
    wake(&mut s, child);
    assert_eq!(refused(&minutes(&mut s, 5)), []);
}

#[test]
fn the_kind_and_the_fed_say_yes_and_the_unkind_and_the_needy_no() {
    // Kindness, whether they are fed and have food, and the answer.
    for (kind, fed, answer) in [
        (3_000, true, true),
        (300, true, false),
        (3_000, false, false),
    ] {
        let mut s = camp(3);
        let child = child_of(&mut s, 0, 6_000);
        parents_die(&mut s);
        s.foragers[2].nature.give_goodwill_per_mille = PerMille(kind);
        if !fed {
            store(&mut s, 2, 0);
            reserves(&mut s, 2, STARVING);
        }
        beside(&mut s, child, &[2]);
        wake(&mut s, child);
        let events = minutes(&mut s, 5);
        let found = s.foragers[child].raised_by == Some(2);
        assert_eq!(found, answer, "kindness {kind}, fed {fed}");
        assert_eq!(refused(&events).is_empty(), answer);
    }
}

#[test]
fn a_toddler_without_relatives_is_carried_watered_and_fed_by_who_took_them_in() {
    let mut s = camp_on(ValleyConfig::default().skilled(), 3);
    let child = child_of(&mut s, 0, 1_500);
    parents_die(&mut s);
    assert!(!can_walk(&s.config, &s.foragers[child]));
    assert_eq!(carrier_of(&s.config, &s.foragers, &s.foragers[child]), None);
    s.foragers[2].nature.give_goodwill_per_mille = PerMille(3_000);
    beside(&mut s, child, &[2]);
    wake(&mut s, child);
    let mut home = s.clone();
    minutes(&mut home, 1);
    assert_eq!(home.foragers[child].raised_by, Some(2));
    assert_eq!(
        carrier_of(&home.config, &home.foragers, &home.foragers[child]),
        Some(2)
    );
    assert_eq!(home.provided_children(2, home.minute), [child]);
    assert_eq!(home.foragers[child].household, home.foragers[2].household);

    // They eat from the store there.
    let hearth = home.foragers[2].hearth;
    home.foragers[child].position = hearth;
    reserves(&mut home, child, 400);
    let choice = decide_task(&home.local_view_of(child, home.minute));
    assert_eq!(choice.kind, TaskKind::EatStore);

    // By the shore, when the child is thirsty, that one goes for water.
    let shore = home.nav.access_banks[0].point;
    for bank in home.nav.access_banks.clone() {
        home.foragers[2]
            .memory
            .known_banks
            .learn_in(&home.nav, bank);
    }
    for id in [2, child] {
        home.foragers[id].position = shore;
        home.foragers[id].hearth = shore;
    }
    home.foragers[child].water_deficit_ml = Ml(500);
    home.foragers[child].thirsty = true;
    let reason = decide_task(&home.local_view_of(2, home.minute)).reason;
    assert!(
        matches!(reason, ActionReason::SeekingWater | ActionReason::Drinking),
        "{reason:?}"
    );
}

#[test]
fn a_household_with_an_orphaned_toddler_moves_camp() {
    let mut s = camp(4);
    let child = child_of(&mut s, 0, 1_500);
    parents_die(&mut s);
    s.foragers[2].nature.give_goodwill_per_mille = PerMille(3_000);
    beside(&mut s, child, &[2]);
    s.minute = Minute(NOON - 4 * 60);
    wake(&mut s, child);
    minutes(&mut s, 1);
    assert_eq!(s.foragers[child].raised_by, Some(2));
    let old = s.foragers[2].hearth;
    s.foragers[2].move_to = Some(MovePlan {
        proposer: 2,
        day: day_of(s.minute),
        group_id: None,
        flag: out_of_sight(&s),
        host: None,
    });
    let mut carried = false;
    while s.foragers[2].hearth == old || s.foragers[2].on_the_move {
        assert!(s.minute.0 < NOON + 60, "they have not arrived");
        s = step_valley(&s, Minute(s.minute.0 + 1));
        assert_eq!(s.foragers[child].hearth, s.foragers[2].hearth);
        carried |= (s.foragers[child].task.as_ref()).is_some_and(|t| t.kind == TaskKind::Carried);
    }
    assert!(distance(s.foragers[2].hearth, old).0 > 5_000);
    assert!(carried);
    assert_eq!(s.foragers[child].position, s.foragers[2].position);
}

#[test]
fn what_the_parents_left_goes_along_and_the_refused_are_nobodys_duty() {
    for kind in [3_000, 0] {
        let mut s = camp(3);
        let child = child_of(&mut s, 0, 6_000);
        parents_die(&mut s);
        s.foragers[child].hearth = s.foragers[0].hearth;
        store(&mut s, child, 9_000);
        store(&mut s, 2, 50_000);
        s.foragers[2].nature.give_goodwill_per_mille = PerMille(kind);
        beside(&mut s, child, &[2]);
        wake(&mut s, child);
        minutes(&mut s, 1);
        let kept = |s: &ValleyState, who: usize| -> i64 {
            let all = members(s, who);
            all.map(|p| {
                let left: i64 = p.left_food.iter().map(|h| carried_kcal(&h.lots)).sum();
                carried_kcal(&p.store) + carried_kcal(&p.carried) + left
            })
            .sum()
        };
        if kind > 0 {
            assert_eq!(s.foragers[child].raised_by, Some(2));
            // Whatever is missing was eaten in that minute.
            assert_eq!(kept(&s, 2) + s.today.eaten.eaten_nuts_kcal, 59_000);
        } else {
            assert_eq!(s.foragers[child].raised_by, None);
            assert_eq!((kept(&s, 2), kept(&s, child)), (50_000, 9_000));
            assert!(s.provided_children(2, s.minute).is_empty());
            assert_eq!(s.family_need(2, s.minute).0, 0);
        }
    }
}

#[test]
fn nobody_acts_on_a_death_they_have_not_seen_or_heard_of() {
    // The age of the child, whether they know, whether the grown-up knows, and what comes of it.
    for (age, child_knows, host_knows, found) in [
        (1_500, false, false, false),
        // A toddler cannot tell.
        (1_500, true, false, false),
        (1_500, false, true, true),
        (6_000, false, false, false),
        (6_000, true, false, true),
    ] {
        let mut s = camp(3);
        let child = child_of(&mut s, 0, age);
        let mut known = Vec::new();
        known.extend(child_knows.then_some(child));
        known.extend(host_knows.then_some(2));
        let at = out_of_sight(&s);
        for parent in [0, 1] {
            dies(&mut s, parent, at, &known);
        }
        s.foragers[2].nature.give_goodwill_per_mille = PerMille(3_000);
        let here = s.foragers[child].position;
        s.foragers[2].position = here;
        // News of the dead goes round in a camp, so these two are of different ones.
        s.foragers[2].group_id = None;
        s.foragers[2].settled = true;
        wake(&mut s, child);
        let events = minutes(&mut s, 1);
        let case = format!("{age} {child_knows} {host_knows}");
        assert_eq!(s.foragers[child].raised_by.is_some(), found, "{case}");
        assert_eq!(refused(&events), [], "{case}");
    }
}

#[test]
fn children_left_alone_set_out_for_a_camp_they_know_as_far_as_their_age_allows() {
    // Age, the way to the camp, and whether they go.
    for (age, goes) in [(10_000, true), (4_000, false)] {
        let mut s = camp(4);
        let elder = child_of(&mut s, 0, age);
        let toddler = (age > 9_000).then(|| child_of(&mut s, 0, 1_200));
        parents_die(&mut s);
        let flag = s.groups[0].flag;
        let side = if flag.x.0 > 100_000 { -1 } else { 1 };
        let home = PointCm::new(Cm(flag.x.0 + side * 80_000), flag.y);
        for id in std::iter::once(elder).chain(toddler) {
            let p = &mut s.foragers[id];
            (p.group_id, p.hearth, p.position) = (None, home, home);
            (p.store_at, p.memory.known_flags) = (home, vec![0]);
            p.memory.seen_minute.fill(-1);
            s.groups[0].members.retain(|&m| m != id);
        }
        let g = &mut s.groups[0];
        let n = g.members.len();
        g.hearth_slots.truncate(n);
        g.given.truncate(n);
        for host in [2, 3] {
            s.foragers[host].nature.give_goodwill_per_mille = PerMille(3_000);
            s.foragers[host].position = flag;
            wake(&mut s, host);
        }
        wake(&mut s, elder);
        if let Some(toddler) = toddler {
            assert_eq!(
                carrier_of(&s.config, &s.foragers, &s.foragers[toddler]),
                Some(elder)
            );
            wake(&mut s, toddler);
        }
        let mut found = Vec::new();
        for _ in 0..9 {
            found.extend(took_in(&hour(&mut s)));
        }
        assert_eq!(!found.is_empty(), goes, "at {age}");
        if goes {
            assert!(s.foragers[elder].group_id == Some(0) && s.foragers[elder].raised_by.is_some());
            let toddler = toddler.expect("a toddler");
            assert_eq!(s.foragers[toddler].raised_by, s.foragers[elder].raised_by);
        }
    }
}

#[test]
fn a_toddler_left_lying_is_fetched_by_a_campmate_who_knows_and_would_take_them_in() {
    // Whether the campmate knows, how kind they are, and whether they go.
    for (known, kind, goes) in [(true, 3_000, true), (false, 3_000, false), (true, 0, false)] {
        let mut s = camp(3);
        let child = child_of(&mut s, 0, 1_500);
        let spot = out_of_sight(&s);
        let know: &[usize] = if known { &[2] } else { &[] };
        for parent in [0, 1] {
            dies(&mut s, parent, spot, know);
        }
        s.foragers[child].position = spot;
        s.foragers[2].nature.give_goodwill_per_mille = PerMille(kind);
        let choice = decide_task(&s.local_view_of(2, s.minute));
        let fetches = choice.reason == ActionReason::FetchingAChild && choice.target == Some(spot);
        assert_eq!(fetches, goes, "known {known}, kindness {kind}");
        // Even when the child is fast asleep. (They sleep here as they do that night.)
        let mut night = s.clone();
        wake(&mut night, child);
        minutes(&mut night, 11 * 60);
        let mut sleep = night.foragers[child].task.clone().expect("a task");
        assert_eq!(sleep.kind, TaskKind::Sleep);
        (sleep.start_minute, sleep.end_minute) = (s.minute, Minute(NOON + 600));
        for asleep in [false, true] {
            let mut s = s.clone();
            if asleep {
                s.foragers[child].task = Some(sleep.clone());
                s.queue.schedule(WakeEntry::new(
                    sleep.end_minute,
                    WakePhase::Person,
                    child as u32,
                    WakeKind::End,
                ));
            }
            wake(&mut s, 2);
            minutes(&mut s, 30);
            let found = s.foragers[child].raised_by == Some(2);
            assert_eq!(found, goes, "asleep {asleep}, known {known}, {kind}");
        }
    }
}

#[test]
fn it_ends_when_the_child_is_grown_and_when_the_carer_dies() {
    for carer_dies in [false, true] {
        let mut s = camp(3);
        // A day later one of them has turned 18.
        let age = if carer_dies { 8_000 } else { 17_995 };
        let child = child_of(&mut s, 0, age);
        parents_die(&mut s);
        s.foragers[child].raised_by = Some(2);
        s.foragers[child].hearth = s.foragers[2].hearth;
        s.foragers[child].store_at = s.foragers[2].hearth;
        s.foragers[child].position = s.foragers[2].hearth;
        if carer_dies {
            s.foragers[2].energy_kcal = Kcal(0);
        }
        wake(&mut s, 2);
        wake(&mut s, child);
        rebalance(&mut s);
        let before = s.clone();
        advance_valley(&mut s, Minute(NOON + 13 * 60));
        assert_eq!(s.foragers[2].alive, !carer_dies);
        assert!(s.foragers[child].alive);
        assert_eq!(s.foragers[child].raised_by, None);
        let wrong: Vec<_> = check_interval_invariants(&before, &s)
            .err()
            .into_iter()
            .flatten()
            .filter(|v| v.message.contains("rais") || v.message.contains("household"))
            .collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}

#[test]
fn a_small_child_whose_parents_die_in_camp_is_alive_five_days_later() {
    // The child's age, whether the parents die by night, and whether the campmate has milk.
    for (age, night, nurses) in [
        (200, false, true),
        (200, true, true),
        (1_500, false, true),
        (800, false, false),
        (800, true, false),
        (1_500, false, false),
        (1_500, true, false),
        (2_500, false, false),
    ] {
        let mut s = camp_on(ValleyConfig::default().skilled(), 3);
        let child = child_of(&mut s, 0, age);
        // Person 2 is kind.
        if nurses {
            let own = child_of(&mut s, 2, 1_000);
            s.foragers[own].father_id = None;
            s.foragers[own].last_fed_minute = NOON - 120;
            s.foragers[own].nursed_by = Some(2);
        }
        s.foragers[2].nature.give_goodwill_per_mille = PerMille(3_000);
        for bank in s.nav.access_banks.clone() {
            for id in 0..3 {
                s.foragers[id].memory.known_banks.learn_in(&s.nav, bank);
            }
        }
        for id in 0..s.foragers.len() {
            wake(&mut s, id);
        }
        minutes(&mut s, if night { 13 * 60 } else { 60 });
        for parent in [0, 1] {
            let p = &mut s.foragers[parent];
            (p.task, p.position) = (None, p.hearth);
            p.water_deficit_ml = Ml(1_000_000);
            wake(&mut s, parent);
        }
        let mut news = Vec::new();
        let mut driest = 0;
        for hour in 0..5 * 24 {
            news.extend(minutes(&mut s, 60).into_iter().filter(|e| {
                matches!(
                    e,
                    ValleyEvent::TookIn(_) | ValleyEvent::Plea(_) | ValleyEvent::Death(_)
                )
            }));
            let c = &s.foragers[child];
            let fatal = water_thresholds(&s.config, c.nature.weight_kg).fatal;
            driest = driest.max(c.water_deficit_ml.0 * 1_000 / fatal.0);
            let case =
                format!("{age}, night {night}, nurses {nurses}, hour {hour}, {driest}: {news:?}");
            assert!(c.alive, "{case}");
        }
        assert!(!s.foragers[0].alive && !s.foragers[1].alive);
        assert_eq!(s.foragers[child].raised_by, Some(2));
        assert!(driest < 1_000);
    }
}

#[test]
fn someone_with_more_small_children_than_they_can_lift_sees_to_all_of_them() {
    // Whether all of them are out in the field, away from home.
    for afield in [false, true] {
        let mut s = camp_on(ValleyConfig::default().skilled(), 3);
        let children: Vec<usize> = (0..3).map(|_| child_of(&mut s, 0, 2_600)).collect();
        parents_die(&mut s);
        for bank in s.nav.access_banks.clone() {
            let memory = &mut s.foragers[2].memory;
            memory.known_banks.learn_in(&s.nav, bank);
        }
        let out = out_of_sight(&s);
        let place = if afield { out } else { s.foragers[2].hearth };
        for &child in &children {
            let of = &mut s.foragers[child];
            assert!(!can_walk(&s.config, of));
            (of.raised_by, of.position) = (Some(2), place);
        }
        s.foragers[2].position = place;
        let kg = |id: usize| s.foragers[id].nature.weight_kg.0;
        let all: i32 = children.iter().map(|&c| kg(c)).sum();
        let most = s.foragers[2].nature.load_capacity_kg.0;
        assert!(all > most && all - kg(children[0]) <= most, "{all} {most}");
        for id in 2..s.foragers.len() {
            wake(&mut s, id);
        }
        for hour in 0..3 * 24 {
            minutes(&mut s, 60);
            for &child in &children {
                let c = &s.foragers[child];
                let lacks = c.water_deficit_ml;
                let case = format!("afield {afield}, hour {hour}, {child} lacks {lacks:?}");
                assert!(c.alive, "{case}");
            }
        }
        if afield {
            // Everybody has been brought home.
            for &child in &children {
                assert!(
                    distance(s.foragers[child].position, out).0 > 2_000,
                    "{child}"
                );
            }
        }
    }
}

#[test]
fn a_neighbour_notices_a_small_child_who_has_long_been_left_without_water() {
    // How far the child's thirst has gone, whether anybody is near, and whether they are taken in.
    for (urgent, near, found) in [
        (true, true, true),
        (false, true, false),
        (true, false, false),
    ] {
        let mut s = camp(3);
        let child = child_of(&mut s, 0, 1_500);
        let at = out_of_sight(&s);
        for parent in [0, 1] {
            dies(&mut s, parent, at, &[]);
        }
        s.foragers[2].nature.give_goodwill_per_mille = PerMille(3_000);
        let limits = s.foragers[child].nature.thirst_thresholds;
        let lacks = if urgent {
            limits.urgent
        } else {
            limits.thirsty
        };
        s.foragers[child].water_deficit_ml = lacks;
        s.foragers[child].thirsty = true;
        beside(&mut s, child, if near { &[2] } else { &[] });
        wake(&mut s, child);
        minutes(&mut s, 1);
        let case = format!("urgent {urgent}, near {near}");
        assert_eq!(s.foragers[child].raised_by.is_some(), found, "{case}");
    }
}
