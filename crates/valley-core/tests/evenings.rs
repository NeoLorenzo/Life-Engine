//! Evenings by the fire: who comes, what is told, and what it does.

use crate::common::{HOUR, books_balance, forget, one_hearth, people, run, spring, teach};
use crate::shared_land::create_valley;
use valley_core::calendar::{dusk_minute, minute_of_day};
use valley_core::engine::{ValleyEvent, ValleyState};
use valley_core::evenings::{ToldEvent, sitting_at};
use valley_core::lore::Skill;
use valley_core::nature::Personality;
use valley_core::tales::{Happening, Held, Tale};
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::ties::{NO_TIE, Tie};
use valley_core::units::{Kg, MINUTES_PER_DAY, Minute, PointCm};

/// `count` people of one camp with a stocked fire, all fond of each other.
fn camp(count: i32) -> ValleyState {
    let mut s = people(count, spring(), true);
    s.groups[0].fire_wood = Kg(200);
    s.totals.initial_wood += 200;
    for a in 0..count as usize {
        for b in 0..count as usize {
            if a != b {
                know(&mut s, a, b, 150_000);
            }
        }
    }
    s
}

fn know(s: &mut ValleyState, a: usize, b: usize, familiarity: i64) {
    s.foragers[a].ties.insert(
        b,
        Tie {
            familiarity,
            ..NO_TIE
        },
    );
}

/// Runs to `minute` of the day and on in steps, and says how many sat at `fire` at each.
fn watch(s: &mut ValleyState, fire: PointCm, hours: i64) -> (Vec<Vec<usize>>, Vec<ToldEvent>) {
    let (mut sat, mut told) = (Vec::new(), Vec::new());
    for _ in 0..hours * 6 {
        for e in run(s, 10) {
            if let ValleyEvent::Told(e) = e {
                told.push(e);
            }
        }
        books_balance(s);
        sat.push(sitting_at(s, fire));
    }
    (sat, told)
}

/// Runs to a little before dark.
fn until_dusk(s: &mut ValleyState) {
    let dusk = dusk_minute(&s.config, s.minute);
    run(s, dusk - 10 - minute_of_day(s.minute));
}

fn most(sat: &[Vec<usize>]) -> usize {
    sat.iter().map(Vec::len).max().unwrap_or(0)
}

/// `id` lived through `what`, that happened to `who`, a day ago.
fn lived(s: &mut ValleyState, id: usize, who: usize, what: Happening) -> Tale {
    let minute = Minute(s.minute.0 - MINUTES_PER_DAY);
    let tale = Tale { minute, who, what };
    s.foragers[id].tales.0.push(Held {
        tale,
        from: None,
        minute,
        mouths: 0,
        told: None,
    });
    tale
}

#[test]
fn friends_of_one_camp_come_to_one_fire_and_go_to_bed_at_home() {
    let mut s = camp(6);
    until_dusk(&mut s);
    for id in 0..6 {
        let kcal = 20_000 + id as i64;
        lived(&mut s, id, id, Happening::CutMeat { kcal });
    }
    let fire = s.groups[0].flag;
    let (sat, told) = watch(&mut s, fire, 6);
    assert!(most(&sat) >= 3, "{sat:?}");
    assert!(!told.is_empty());
    // They do not all come or go at once.
    let sizes: std::collections::BTreeSet<_> = sat.iter().map(Vec::len).collect();
    assert!(sizes.len() >= 3, "{sat:?}");
    assert_eq!(sitting_at(&s, fire), Vec::<usize>::new());
    for p in &s.foragers {
        assert_eq!(p.position, p.hearth);
        assert_eq!(p.task.as_ref().map(|t| t.kind), Some(TaskKind::Sleep));
    }
}

#[test]
fn people_who_know_nobody_stay_at_home() {
    let mut s = camp(6);
    until_dusk(&mut s);
    let fire = s.groups[0].flag;
    for _ in 0..5 * 6 {
        // Living side by side they would get to know each other.
        for p in &mut s.foragers {
            p.ties.clear();
        }
        run(&mut s, 10);
        assert_eq!(sitting_at(&s, fire), Vec::<usize>::new());
    }
}

#[test]
fn nobody_sits_at_a_fire_that_is_out() {
    let mut s = camp(6);
    s.totals.initial_wood -= 200;
    s.groups[0].fire_wood = Kg(0);
    for p in &mut s.foragers {
        s.totals.initial_wood -= i64::from(p.wood.0);
        p.wood = Kg(0);
    }
    until_dusk(&mut s);
    let fire = s.groups[0].flag;
    let (sat, _) = watch(&mut s, fire, 3);
    for there in sat {
        assert!(there.is_empty() || s.groups[0].fire_lit);
    }
}

/// Two who live alone 60 m apart, each with wood for a fire.
fn two_alone() -> ValleyState {
    let mut s = people(2, spring(), false);
    let hearth = s.foragers[0].hearth;
    let p = &mut s.foragers[1];
    p.hearth.x.0 = hearth.x.0 + 6_000;
    p.hearth.y = hearth.y;
    p.position = p.hearth;
    p.bed.at = p.hearth;
    p.store_at = p.hearth;
    for p in &mut s.foragers {
        p.nature.traits = Personality::default();
        p.settled = true;
    }
    s
}

#[test]
fn someone_who_lives_alone_sits_with_a_friend_nearby_and_not_with_a_stranger() {
    for (fond, friend) in [(150_000, true), (0, false)] {
        let mut s = two_alone();
        until_dusk(&mut s);
        for (a, b) in [(0, 1), (1, 0)] {
            s.foragers[a].ties.remove(&b);
            if friend {
                know(&mut s, a, b, fond);
            }
        }
        let fires = [s.foragers[0].hearth, s.foragers[1].hearth];
        let mut together = false;
        for _ in 0..5 * 6 {
            run(&mut s, 10);
            books_balance(&s);
            together |= fires.iter().any(|&f| sitting_at(&s, f).len() == 2);
        }
        assert_eq!(together, friend);
        for p in &s.foragers {
            assert_eq!(p.position, p.hearth, "they sleep at home");
        }
    }
}

#[test]
fn news_goes_round_the_fire_with_whom_it_came_from() {
    let mut s = camp(6);
    until_dusk(&mut s);
    // Nobody has anything else to tell.
    for p in &mut s.foragers {
        p.tales.0.clear();
    }
    let news = lived(&mut s, 0, 0, Happening::CutMeat { kcal: 30_000 });
    let fire = s.groups[0].flag;
    let (_, told) = watch(&mut s, fire, 5);
    let told: Vec<_> = told.iter().filter(|e| e.tale == news).collect();
    let first = told.first().expect("they tell of the meat");
    assert_eq!((first.forager_id, first.from), (0, None));
    assert!(!first.new_to.is_empty());
    for &id in &first.new_to {
        let held = s.foragers[id].tales.get(&news).unwrap();
        assert_eq!((held.from, held.mouths), (Some(0), 1));
        assert_eq!(held.minute, first.minute);
    }
    for p in &s.foragers {
        let heard = told.iter().any(|e| e.new_to.contains(&p.id));
        assert_eq!(p.tales.get(&news).is_some(), heard || p.id == 0);
    }
}

#[test]
fn what_someone_hears_of_a_water_stays_apart_from_what_they_saw() {
    let mut s = camp(6);
    until_dusk(&mut s);
    for p in &mut s.foragers {
        p.tales.0.clear();
    }
    let water = Happening::Fished {
        body_id: 7,
        at: s.foragers[0].hearth,
        kcal: 3_000,
        stock: 90,
        capacity: 100,
    };
    let news = lived(&mut s, 2, 2, water);
    let fire = s.groups[0].flag;
    watch(&mut s, fire, 5);
    let mut heard = 0;
    for p in s.foragers.iter().filter(|p| p.id != 2) {
        assert!(!p.fish_memory.contains_key(&7));
        heard += usize::from(p.tales.get(&news).is_some());
    }
    assert!(heard > 0);
}

#[test]
fn nobody_shows_skills_at_another_fire_after_dark() {
    // The teacher sits at home and the pupil at theirs, 10 m away: neither is by the same fire.
    let mut s = camp(2);
    s.foragers[1].hearth.x.0 = s.foragers[0].hearth.x.0 + 1_000;
    s.foragers[1].hearth.y = s.foragers[0].hearth.y;
    until_dusk(&mut s);
    // By day neighbours at home do show each other things.
    run(&mut s, 20);
    for p in &mut s.foragers {
        p.ties.clear();
    }
    teach(&mut s.foragers[0], Skill::BarkHut);
    forget(&mut s.foragers[1], Skill::BarkHut);
    s.config.skill_rules[Skill::BarkHut as usize]
        .shown_per_mille
        .0 = 1_000;
    run(&mut s, 4 * HOUR);
    assert!(!s.foragers[1].knows(Skill::BarkHut));
    // At one hearth they do.
    let mut s = camp(2);
    one_hearth(&mut s, &[0, 1]);
    until_dusk(&mut s);
    teach(&mut s.foragers[0], Skill::BarkHut);
    forget(&mut s.foragers[1], Skill::BarkHut);
    s.config.skill_rules[Skill::BarkHut as usize]
        .shown_per_mille
        .0 = 1_000;
    run(&mut s, 4 * HOUR);
    assert!(s.foragers[1].knows(Skill::BarkHut));
}

#[test]
fn in_a_whole_valley_only_what_happened_is_told_by_those_who_know_it() {
    let mut s = create_valley(Default::default()).expect("valley");
    s.record_events = true;
    let mut told = Vec::new();
    for _ in 0..20 * 24 {
        let known: Vec<_> = s.foragers.iter().map(|p| p.tales.clone()).collect();
        let began = s.minute;
        for e in run(&mut s, HOUR) {
            let ValleyEvent::Told(e) = e else { continue };
            // Somebody knew it before, or it happened within the hour.
            let before = known.iter().any(|t| t.get(&e.tale).is_some());
            assert!(before || e.tale.minute >= began, "{e:?}");
            for &id in &e.new_to {
                assert_ne!(id, e.forager_id);
            }
            told.push(e);
        }
        assert_eq!(valley_core::invariants::check_valley_invariants(&s), Ok(()));
    }
    assert!(told.len() > 20, "{} tales in 20 days", told.len());
    assert!(
        told.iter().any(|e| e.from.is_some()),
        "and some at second hand"
    );
    let going = |r| r == ActionReason::GoingToTheFire;
    assert!(s.foragers.iter().all(|p| {
        p.task
            .as_ref()
            .is_none_or(|t| !going(t.reason) || t.kind == TaskKind::Walk)
    }));
}

/// Two camps can have their fires on one spot.
#[test]
fn friends_sit_down_at_the_fire_of_their_camp_though_another_camp_has_its_own_there() {
    let mut s = camp(5);
    // The first camp is that of 3 and 4, whom the others do not know.
    let mut other = s.groups[0].clone();
    other.id = 1;
    for (group, ids) in [(&mut s.groups[0], 3..5), (&mut other, 0..3)] {
        group.hearth_slots = group.hearth_slots[ids.clone()].to_vec();
        group.given = group.given[ids.clone()].to_vec();
        group.members = ids.collect();
        group.fire_wood = Kg(100);
    }
    let fire = other.flag;
    s.groups.push(other);
    for p in &mut s.foragers {
        p.group_id = Some(usize::from(p.id < 3));
        p.memory.known_flags = vec![0, 1];
        for stranger in (0..5).filter(|o| (o / 3) != (p.id / 3)) {
            p.ties.remove(&stranger);
        }
    }
    until_dusk(&mut s);
    for camp in &mut s.groups {
        camp.fire_lit = true;
    }
    for p in &mut s.foragers[..3] {
        p.nature.traits.extraversion = 2_000;
    }
    let went = |e: &ValleyEvent| match e {
        ValleyEvent::TaskStart(e) => {
            e.forager_id < 3 && e.task.reason == ActionReason::GoingToTheFire
        }
        _ => false,
    };
    let (mut times, mut sat) = (0, 0);
    for _ in 0..180 {
        times += run(&mut s, 1).iter().filter(|e| went(e)).count();
        sat = sat.max(sitting_at(&s, fire).iter().filter(|&&id| id < 3).count());
    }
    assert_eq!(
        (times, sat),
        (3, 3),
        "times they went, and how many sat there"
    );
}
