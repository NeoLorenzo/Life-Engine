//! People driven by hunger go to others they know of, ask for help and may come to live there.

use std::sync::Arc;

use crate::common::rebalance;
use crate::shared_land::create_valley;
use valley_core::asking::{Guest, Host, Plea, PleaNews, Reserves};
use valley_core::calendar::day_of;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{Pregnancy, ValleyEvent, ValleyState, advance_valley};
use valley_core::food::{FoodKind, FoodLot};
use valley_core::forager::decide_task;
use valley_core::geometry::distance;
use valley_core::invariants::check_valley_invariants;
use valley_core::lifecycle::{deliver, nature_at, set_nature};
use valley_core::nature::{Personality, Sex};
use valley_core::routes::Knowledge;
use valley_core::skills::skills_of;
use valley_core::social::new_group;
use valley_core::tasks::ActionReason;
use valley_core::ties::{NO_TIE, Tie};
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, Ml, PerMille, PointCm};
use valley_core::warming::Feel;

const NOON: i64 = 3 * MINUTES_PER_DAY + 12 * 60 + 5;
/// Reserves, out of 1,000, of someone halfway between no hunger and starving, and of the starving.
const HALFWAY: i64 = 440;
const STARVING: i64 = 290;

/// People living in a camp with full stores, all of an average nature, and person 0 alone by choice
/// `away` from them, just after noon.
fn camp_and_loner(people: i32, away: i32) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().skilled().sized(Cm(200_000));
    cfg.founders = people;
    cfg.scattered = false;
    (cfg.heap_litres, cfg.floor_litres, cfg.crib_litres) = (1_000, 1_000, 1_000);
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(NOON);
    s.queue = WakeQueue::new();
    for id in 0..people as usize {
        let p = &mut s.foragers[id];
        p.memory.own_knowledge().fill_all();
        p.last_wake_minute = Minute(NOON);
        p.position = p.hearth;
        p.partner_id = None;
        p.nature.traits = Personality::default();
        // Nobody finds a partner here.
        p.nature.sex = Sex::Female;
        p.nature.give_goodwill_per_mille = PerMille(1_000);
        p.water_deficit_ml = Ml(0);
        p.gear.flakes = 1;
        p.gear.core = s.config.flakes_per_stone - 1;
        s.totals.initial_stones += 1;
        s.totals.cord.stones_flaked += 1;
        reserves(&mut s, id, 1_000);
        store(&mut s, id, 400_000);
        wake_at(&mut s, id, NOON);
    }
    s.queue.schedule(WakeEntry::new(
        Minute(NOON - NOON % 60 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    let flag = s.groups[0].flag;
    let side = if flag.x.0 > 100_000 { -1 } else { 1 };
    leave_camp(&mut s, 0, PointCm::new(Cm(flag.x.0 + side * away), flag.y));
    s.foragers[0].settled = true;
    s.record_events = true;
    s
}

fn wake_at(s: &mut ValleyState, id: usize, minute: i64) {
    s.queue.schedule(WakeEntry::new(
        Minute(minute),
        WakePhase::Person,
        id as u32,
        WakeKind::End,
    ));
}

/// `id` lives alone at `at`, with nothing to eat.
fn leave_camp(s: &mut ValleyState, id: usize, at: PointCm) {
    for g in &mut s.groups {
        if let Some(i) = g.members.iter().position(|&m| m == id) {
            g.members.remove(i);
            g.hearth_slots.remove(i);
            g.given.remove(i);
        }
    }
    let p = &mut s.foragers[id];
    (p.group_id, p.hearth, p.position) = (None, at, at);
    p.memory.known_flags = vec![0];
    p.memory.seen_minute.fill(-1);
    store(s, id, 0);
}

fn store(s: &mut ValleyState, id: usize, kcal: i32) {
    let p = &mut s.foragers[id];
    s.totals.initial_kcal -= p.store.iter().map(|l| i64::from(l.kcal.0)).sum::<i64>();
    p.store.clear();
    p.store_at = p.hearth;
    if kcal > 0 {
        p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(kcal), Minute(NOON))];
        s.totals.initial_kcal += i64::from(kcal);
    }
}

/// Sets reserves to `per_mille` of full. Below full they have been falling.
fn reserves(s: &mut ValleyState, id: usize, per_mille: i64) {
    let p = &mut s.foragers[id];
    let kcal = i64::from(p.nature.reserve_max_kcal.0) * per_mille / 1_000;
    s.totals.initial_kcal += kcal - i64::from(p.energy_kcal.0);
    p.energy_kcal = Kcal(kcal as i32);
    p.reserves = Reserves {
        day: day_of(Minute(NOON)),
        kcal: p.energy_kcal,
        falling: per_mille < 1_000,
    };
}

/// All stocks add up. (The natures set here do not follow from the traits people were drawn with.)
fn books_balance(s: &ValleyState) {
    let wrong: Vec<_> = check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .filter(|v| !v.message.contains("Incorrect personal"))
        .filter(|v| !v.message.contains("grown body differs"))
        .filter(|v| !v.message.contains("adult_"))
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// Runs `hours`, and tells what `id` did about asking for help.
fn run(s: &mut ValleyState, id: usize, hours: i64) -> Vec<PleaNews> {
    let mut news = Vec::new();
    for _ in 0..hours {
        let next = Minute(s.minute.0 + 60);
        advance_valley(s, next);
        books_balance(s);
        news.extend(s.last_interval.iter().filter_map(|e| match e {
            ValleyEvent::Plea(e) if e.forager_id == id => Some(e.news),
            _ => None,
        }));
    }
    news
}

fn taken_in(news: &[PleaNews]) -> bool {
    news.iter().any(|n| matches!(n, PleaNews::TakenIn { .. }))
}

#[test]
fn someone_going_hungry_beside_a_camp_asks_there_and_is_taken_in() {
    let mut s = camp_and_loner(4, 60_000);
    reserves(&mut s, 0, HALFWAY);
    let before = s.foragers[0].energy_kcal;
    let news = run(&mut s, 0, 24);
    assert_eq!(news[0], PleaNews::SetOut);
    assert!(taken_in(&news), "{news:?}");
    let p = &s.foragers[0];
    assert!(p.group_id == Some(0) && p.guest.is_some() && !p.settled);
    assert!(distance(p.hearth, s.groups[0].flag).0 < 4_000);
    assert!(p.energy_kcal > before, "{:?} of {before:?}", p.energy_kcal);
    // What they were given is owed.
    assert!(p.ties.values().any(|t| t.credit < 0));
}

#[test]
fn nobody_goes_who_is_well_fed_or_who_has_food_or_who_gains() {
    for case in 0..3 {
        let mut s = camp_and_loner(4, 60_000);
        reserves(&mut s, 0, if case == 0 { 900 } else { STARVING });
        match case {
            1 => store(&mut s, 0, 50_000),
            2 => s.foragers[0].reserves.falling = false,
            _ => {}
        }
        assert_eq!(run(&mut s, 0, 8), [], "case {case}");
    }
}

#[test]
fn a_loner_waits_until_they_starve() {
    let loner = Personality {
        extraversion: -2_000,
        neuroticism: 1_000,
        ..Personality::default()
    };
    for (left, goes) in [(HALFWAY, false), (STARVING, true)] {
        let mut s = camp_and_loner(4, 60_000);
        s.foragers[0].nature.traits = loner;
        reserves(&mut s, 0, left);
        assert_eq!(!run(&mut s, 0, 5).is_empty(), goes, "at {left}");
    }
}

#[test]
fn old_grievances_hold_someone_back_until_they_starve() {
    for (left, goes) in [(HALFWAY, false), (STARVING, true)] {
        let mut s = camp_and_loner(4, 60_000);
        s.foragers[0].memory.met_minute[1] = 0;
        let held = Tie {
            grievance: 400,
            ..NO_TIE
        };
        s.foragers[0].ties.insert(1, held);
        reserves(&mut s, 0, left);
        assert_eq!(!run(&mut s, 0, 5).is_empty(), goes, "at {left}");
    }
}

#[test]
fn nobody_goes_to_a_camp_they_do_not_know_of() {
    let mut s = camp_and_loner(4, 60_000);
    s.config.sight_radius_cm = Cm(20_000);
    s.foragers[0].memory.known_flags.clear();
    reserves(&mut s, 0, STARVING);
    assert_eq!(run(&mut s, 0, 5), []);
    // Nor have they come within sight of it while looking for food.
    assert!(s.foragers[0].memory.known_flags.is_empty());
}

/// `id` makes up a second camp at `flag`, which person 0 knows of as well.
fn second_camp(s: &mut ValleyState, id: usize, flag: PointCm) {
    leave_camp(s, id, flag);
    store(s, id, 400_000);
    let mut other = new_group(1, flag, Minute::ZERO);
    (other.members, other.hearth_slots, other.given) = (vec![id], vec![0], vec![0]);
    s.groups.push(other);
    s.foragers[id].group_id = Some(1);
    s.foragers[0].memory.known_flags = vec![0, 1];
}

#[test]
fn a_parent_asks_for_a_starving_child_and_takes_them_along() {
    let mut s = camp_and_loner(4, 60_000);
    s.foragers[0].pregnancy = Some(Pregnancy {
        day: day_of(s.minute),
        father_id: 1,
    });
    let child = deliver(&mut s, 0, Minute(NOON)).forager_id;
    let year = i64::from(s.config.days_per_year) * MINUTES_PER_DAY;
    s.foragers[child].birth_minute = Minute(NOON - NOON % MINUTES_PER_DAY - 6 * year);
    let nature = nature_at(&s.config, &s.foragers[child], s.minute);
    set_nature(&mut s.foragers[child], nature, s.minute);
    let p = &mut s.foragers[child];
    let (known, work) = (p.lore.known_axes(), p.nature.work_per_mille);
    p.skills = skills_of(&s.config, &p.experience, known, false, work);
    p.memory.own_knowledge().fill_all();
    wake_at(&mut s, child, NOON);
    // The parent is well fed, and the child is not.
    reserves(&mut s, child, STARVING);
    rebalance(&mut s);
    let news = run(&mut s, 0, 24);
    assert_eq!(news[0], PleaNews::SetOut);
    assert!(taken_in(&news), "{news:?}");
    let (parent, child) = (&s.foragers[0], &s.foragers[child]);
    assert!(child.alive && child.hearth == parent.hearth);
    assert_eq!((parent.group_id, child.group_id), (Some(0), Some(0)));
}

#[test]
fn someone_in_a_starving_camp_goes_to_another() {
    let mut s = camp_and_loner(5, 60_000);
    let far = s.foragers[0].hearth;
    second_camp(&mut s, 4, far);
    // Person 0 lives in the first camp, where nobody has anything.
    let (flag, home) = (s.groups[0].flag, s.foragers[1].hearth);
    let camp = &mut s.groups[0];
    camp.members.push(0);
    camp.hearth_slots.push(9);
    camp.given.push(0);
    let p = &mut s.foragers[0];
    (p.group_id, p.hearth, p.position) = (Some(0), home, home);
    p.settled = false;
    p.memory.known_flags = vec![0, 1];
    for id in 0..4 {
        store(&mut s, id, 0);
        reserves(&mut s, id, STARVING);
    }
    assert!(distance(flag, far).0 > 50_000);
    let news = run(&mut s, 0, 48);
    assert_eq!(news[0], PleaNews::SetOut);
    assert!(taken_in(&news), "{news:?}");
    assert_eq!(s.foragers[0].group_id, Some(1));
}

#[test]
fn a_refusal_is_remembered_and_they_try_someone_else() {
    let mut s = camp_and_loner(5, 60_000);
    // 4 lives elsewhere, further off, and is kind; the rest are not, and have no food to give.
    for id in 1..4 {
        store(&mut s, id, 0);
        s.foragers[id].nature.give_goodwill_per_mille = PerMille(0);
    }
    let home = s.foragers[0].hearth;
    let up = if home.y.0 > 100_000 { -1 } else { 1 };
    let far = PointCm::new(home.x, Cm(home.y.0 + up * 75_000));
    second_camp(&mut s, 4, far);
    // There is no water in this valley, and nobody goes to ask who has yet to drink.
    s.config.thirst_body_per_mille = PerMille(90);
    s.config.urgent_thirst_body_per_mille = PerMille(95);
    // They do not think of moving of their own accord meanwhile.
    s.foragers[0].weighed_day = day_of(Minute(NOON));
    reserves(&mut s, 0, STARVING);

    let news = run(&mut s, 0, 23);
    let refused = (news.iter()).filter(|n| matches!(n, PleaNews::Refused { .. }));
    assert_eq!(refused.count(), 3, "{news:?}");
    assert_eq!(news.last(), Some(&PleaNews::TurnedAway));
    let p = &s.foragers[0];
    assert!((1..4).all(|o| p.ties[&o].grievance > 0));
    assert!(p.turned_away.contains_key(&Host::Camp(0)) && p.group_id.is_none());

    let news = run(&mut s, 0, 24);
    assert_eq!(news[0], PleaNews::SetOut);
    assert!(taken_in(&news), "{news:?}");
    assert_eq!(s.foragers[0].group_id, Some(1));
}

#[test]
fn a_couple_goes_home_for_each_other_and_moves_in_together() {
    let mut s = camp_and_loner(5, 60_000);
    let home = s.foragers[0].hearth;
    leave_camp(&mut s, 1, home);
    s.foragers[1].settled = true;
    s.foragers[0].partner_id = Some(1);
    s.foragers[1].partner_id = Some(0);
    s.foragers[1].household = s.foragers[0].household;
    reserves(&mut s, 0, STARVING);
    let news = run(&mut s, 0, 48);
    assert!(taken_in(&news), "{news:?}");
    let (a, b) = (&s.foragers[0], &s.foragers[1]);
    assert_eq!((a.group_id, b.group_id), (Some(0), Some(0)));
    assert!(a.hearth == b.hearth && a.guest.is_some() && b.guest.is_some());
}

#[test]
fn whoever_is_chilled_through_on_the_way_to_ask_goes_home_to_their_fire() {
    let mut s = camp_and_loner(4, 60_000);
    let at = s.groups[0].flag;
    let p = &mut s.foragers[0];
    p.position.x = Cm((p.hearth.x.0 + at.x.0) / 2);
    p.hungry = true;
    p.plea = Some(Plea {
        host: Host::Camp(0),
        at,
        since: Minute(NOON),
    });
    let reason = |s: &ValleyState, chilled| {
        let feel = Feel {
            chilled,
            fire: true,
            ..Feel::default()
        };
        decide_task(&s.local_view_of(0, Minute(NOON)).with_feel(feel)).reason
    };
    assert_eq!(reason(&s, false), ActionReason::GoingToAskForHelp);
    assert_eq!(reason(&s, true), ActionReason::GoingHomeToWarmUp);
    s.foragers[0].position = at;
    assert_eq!(reason(&s, false), ActionReason::AskingForHelp);
    assert_eq!(reason(&s, true), ActionReason::GoingHomeToWarmUp);
}

#[test]
fn whoever_knows_no_camp_goes_where_they_last_saw_somebody() {
    let mut s = camp_and_loner(4, 60_000);
    let flag = s.groups[0].flag;
    let p = &mut s.foragers[0];
    p.memory.known_flags.clear();
    p.memory.seen_minute[2] = NOON - 600;
    p.memory.met_position[2] = Some(flag);
    reserves(&mut s, 0, STARVING);
    let news = run(&mut s, 0, 24);
    assert_eq!(news[0], PleaNews::SetOut);
    assert!(taken_in(&news), "{news:?}");
}

#[test]
fn whoever_is_not_where_they_were_seen_is_not_looked_for_there_again() {
    let mut s = camp_and_loner(4, 60_000);
    s.config.sight_radius_cm = Cm(20_000);
    let home = s.foragers[0].hearth;
    let up = if home.y.0 > 100_000 { -1 } else { 1 };
    let place = |far: i32| PointCm::new(home.x, Cm(home.y.0 + up * far));
    let p = &mut s.foragers[0];
    p.memory.known_flags.clear();
    // Two were last seen close together, where nobody is now, and one elsewhere.
    for (o, far) in [(1, 30_000), (2, 31_000), (3, 60_000)] {
        p.memory.seen_minute[o] = NOON - 600;
        p.memory.met_position[o] = Some(place(far));
    }
    reserves(&mut s, 0, STARVING);
    let news = run(&mut s, 0, 8);
    assert_eq!(news, [PleaNews::SetOut], "one search a day");
    let p = &s.foragers[0];
    assert!(p.plea.is_none() && p.turned_away.is_empty());
    assert_eq!(p.memory.met_position[1..3], [None, None]);
    assert!(p.memory.met_position[3].is_some());
}

/// `id` knows no ground but what they see from here on, and nobody sees further than 60 m.
fn a_stranger_here(s: &mut ValleyState, id: usize) {
    s.config.sight_radius_cm = Cm(6_000);
    s.config.fire_sight_cm = Cm(6_000);
    let person = &mut s.foragers[id];
    let ground = person.memory.knowledge.triangles.len();
    person.memory.knowledge = Arc::new(Knowledge::new_empty(ground * 8));
    person.memory.known_flags.clear();
}

#[test]
fn whoever_is_asked_tells_where_others_live() {
    let mut s = camp_and_loner(5, 60_000);
    let home = s.foragers[0].hearth;
    // 4 lives alone nearby and has nothing, but knows of the camp.
    leave_camp(&mut s, 4, PointCm::new(home.x, Cm(home.y.0 + 1_000)));
    s.foragers[4].settled = true;
    a_stranger_here(&mut s, 0);
    reserves(&mut s, 0, STARVING);
    let news = run(&mut s, 0, 28);
    assert!(s.foragers[0].memory.known_flags.contains(&0));
    assert_eq!(news[0], PleaNews::SetOut);
    assert!(taken_in(&news), "{news:?}");
}

#[test]
fn whoever_is_taken_in_far_from_the_camp_is_told_the_way() {
    let mut s = camp_and_loner(5, 60_000);
    let home = s.foragers[0].hearth;
    leave_camp(&mut s, 4, home);
    s.foragers[0].partner_id = Some(4);
    s.foragers[4].partner_id = Some(0);
    s.foragers[4].household = s.foragers[0].household;
    a_stranger_here(&mut s, 0);
    a_stranger_here(&mut s, 4);
    // Someone of the camp is out here.
    s.foragers[1].position = PointCm::new(home.x, Cm(home.y.0 + 500));
    reserves(&mut s, 0, STARVING);
    let news = run(&mut s, 0, 30);
    assert!(taken_in(&news), "{news:?}");
    let camps = [0, 4].map(|id| s.foragers[id].group_id);
    assert_eq!(camps, [Some(0), Some(0)]);
}

#[test]
fn someone_in_need_sees_the_fire_of_a_camp_at_night() {
    for (left, away, sees) in [
        (STARVING, 90_000, true),
        (1_000, 90_000, false),
        (STARVING, 90_001, false),
    ] {
        let mut s = camp_and_loner(4, away);
        s.config.sight_radius_cm = Cm(50_000);
        s.config.fire_sight_cm = Cm(90_000);
        s.foragers[0].memory.known_flags.clear();
        reserves(&mut s, 0, left);
        for id in 1..4 {
            s.foragers[id].wood = Kg(60);
            s.totals.initial_wood += 60;
        }
        run(&mut s, 0, 20);
        let known = s.foragers[0].memory.known_flags.contains(&0);
        assert_eq!(known, sees, "{left} at {away}");
    }
}

/// Person 0 as a guest of 1, having come from `home` starving five days ago.
fn guest(resents: i64, familiarity: i64) -> ValleyState {
    let mut s = camp_and_loner(4, 60_000);
    let home = s.foragers[0].hearth;
    let camp = &mut s.groups[0];
    camp.members.push(0);
    camp.hearth_slots.push(9);
    camp.given.push(0);
    let at = s.foragers[1].hearth;
    let p = &mut s.foragers[0];
    (p.group_id, p.hearth, p.position) = (Some(0), at, at);
    p.settled = false;
    p.guest = Some(Guest {
        host: 1,
        since: Minute(NOON - 5 * MINUTES_PER_DAY),
        home,
        hunger: 1_000,
    });
    for o in 1..4 {
        s.foragers[0].memory.met_minute[o] = 0;
        s.foragers[o].memory.met_minute[0] = 0;
        let tie = Tie {
            grievance: resents,
            familiarity,
            ..NO_TIE
        };
        s.foragers[0].ties.insert(o, tie);
        let back = Tie {
            familiarity,
            ..NO_TIE
        };
        s.foragers[o].ties.insert(0, back);
    }
    store(&mut s, 0, 100_000);
    s
}

#[test]
fn a_guest_who_has_recovered_stays_with_friends_and_leaves_people_they_resent() {
    let mut s = guest(0, 200_000);
    let news = run(&mut s, 0, 36);
    assert_eq!(news, [PleaNews::Stays]);
    assert!(s.foragers[0].group_id == Some(0) && s.foragers[0].guest.is_none());

    let mut s = guest(20_000, 0);
    let home = s.foragers[0].guest.unwrap().home;
    let news = run(&mut s, 0, 36);
    assert_eq!(news, [PleaNews::GoesHome]);
    let p = &s.foragers[0];
    assert!(p.group_id.is_none() && p.settled);
    assert!(distance(p.hearth, home).0 < 6_000);
}

#[test]
fn a_guest_pays_with_firewood_for_what_they_were_given() {
    let owed_after_a_night = |is_guest: bool| {
        let mut s = guest(0, 1_000);
        for (a, b, credit) in [(0, 1, -600), (1, 0, 600)] {
            let tie = Tie { credit, ..NO_TIE };
            s.foragers[a].ties.insert(b, tie);
        }
        if !is_guest {
            s.foragers[0].guest = None;
        }
        s.foragers[0].wood = Kg(40);
        s.totals.initial_wood += 40;
        run(&mut s, 0, 12);
        -s.foragers[0].ties[&1].credit
    };
    let (guest, member) = (owed_after_a_night(true), owed_after_a_night(false));
    assert!(guest < member, "{guest} and {member}");
}
