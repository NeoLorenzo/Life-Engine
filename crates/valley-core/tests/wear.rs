//! How shelters wear and are mended, and what becomes of those that nobody mends.

use crate::common::{
    HOUR, books_balance, days, forget, give_shelter, grow_old, make_it, people, run, spring, teach,
};
use valley_core::engine::{ValleyEvent, ValleyState};
use valley_core::huts::{Tier, hut_over, parts, stand_days};
use valley_core::leaves::cover_of;
use valley_core::lore::Skill;
use valley_core::units::{Cm, Kg, MINUTES_PER_DAY, PerMille, PointCm};
use valley_core::wear::soundness;

const TIERS: [Tier; 3] = [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse];

/// Someone alone under a shelter of this kind, `share` thousandths of the way to its end.
fn under_an_old(tier: Tier, share: i64) -> ValleyState {
    let mut s = people(1, spring(), false);
    let hut = give_shelter(&mut s, 0, 1);
    make_it(&mut s, hut, tier);
    let age = i64::from(stand_days(&s.config, tier)) * share / 1_000;
    grow_old(&mut s, hut, age);
    s
}

/// Nobody does any work, so that things take their course.
fn idle(s: &mut ValleyState) {
    for p in &mut s.foragers {
        p.nature.work_per_mille = PerMille(0);
    }
}

fn mended(events: &[ValleyEvent]) -> usize {
    let is = |e: &&ValleyEvent| matches!(e, ValleyEvent::Mended(_));
    events.iter().filter(is).count()
}

#[test]
fn every_part_of_a_shelter_goes_bad_bit_by_bit() {
    for tier in TIERS {
        let mut s = people(1, spring(), false);
        let hut = give_shelter(&mut s, 0, 1);
        make_it(&mut s, hut, tier);
        idle(&mut s);
        // Twenty days in a year of 90, so quick that it shows in some days.
        s.config.hut_days = 82;
        s.config.bark_hut_days = 82;
        s.config.post_house_days = 82;
        let whole = parts(&s.config, tier, 1);
        let mut before = 1_000;
        for _ in 0..4 {
            days(&mut s, 4);
            let now = soundness(&s.config, &s.huts[hut]).0;
            assert!(now < before, "{tier:?}: {now} after {before}");
            before = now;
            books_balance(&s);
        }
        let sound = s.huts[hut].sound();
        assert!(sound.wood < whole.wood && sound.ties < whole.ties);
        assert!(whole.bark.0 == 0 || sound.bark < whole.bark);
        assert_eq!(s.huts[hut].wood, whole.wood, "what is bad is still in it");
        assert!(cover_of(&s.config, &s.huts[hut]).0 <= before);
    }
}

#[test]
fn a_shelter_nobody_mends_comes_down_on_its_last_day() {
    for tier in TIERS {
        let mut s = under_an_old(tier, 0);
        idle(&mut s);
        let lasts = i64::from(stand_days(&s.config, tier));
        grow_old(&mut s, 0, lasts - 2);
        run(&mut s, 24 * HOUR);
        assert!(s.huts[0].stands(), "{tier:?}");
        let events = run(&mut s, 24 * HOUR);
        assert!(!s.huts[0].stands(), "{tier:?}");
        let fell = |e: &ValleyEvent| matches!(e, ValleyEvent::Fall(f) if f.hut_id == 0);
        assert!(events.iter().any(fell));
        assert_eq!(hut_over(&s, 0), None);
        books_balance(&s);
    }
}

#[test]
fn what_came_down_lies_there_and_rots_away() {
    let mut s = under_an_old(Tier::BarkHut, 0);
    idle(&mut s);
    // Twelve days in a year of 90.
    s.config.bark_hut_days = 49;
    grow_old(&mut s, 0, 11);
    days(&mut s, 1);
    let mut left = s.huts[0].wood.0;
    assert!(s.huts[0].ruined() && left > 0);
    for _ in 0..3 {
        days(&mut s, 3);
        assert!(s.huts[0].wood.0 < left);
        left = s.huts[0].wood.0;
        books_balance(&s);
    }
    days(&mut s, 5);
    assert_eq!((s.huts[0].wood, s.huts[0].bark), (Kg(0), Cm(0)));
    assert!(!s.huts[0].ruined());
    books_balance(&s);
}

#[test]
fn a_worn_shelter_keeps_out_less_wind() {
    for tier in TIERS {
        let cover = |share| {
            let s = under_an_old(tier, share);
            cover_of(&s.config, &s.huts[0]).0
        };
        let [new, worn, old] = [0, 400, 900].map(cover);
        assert_eq!(new, 1_000);
        assert!(new > worn && worn > old && old >= 500, "{tier:?}");
    }
}

#[test]
fn whoever_lives_in_a_worn_shelter_mends_it_with_real_parts() {
    let mut s = under_an_old(Tier::LeanTo, 800);
    let ties = s.huts[0].ties;
    let tied = s.totals.cord.strips_tied;
    let (left, gone) = (s.totals.left_wood, s.totals.cord.ties_gone);
    let events = days(&mut s, 6);
    assert!(mended(&events) > 0);
    let hut = &s.huts[0];
    let whole = parts(&s.config, Tier::LeanTo, 1);
    assert_eq!((hut.wood, hut.ties), (whole.wood, ties));
    // As good as new, but for what a few days take from it since.
    let worn = 500 * 6 / stand_days(&s.config, Tier::LeanTo);
    assert!(soundness(&s.config, hut).0 >= 980 - worn);
    assert!(s.totals.cord.strips_tied > tied, "with new ties");
    assert!(s.totals.left_wood > left && s.totals.cord.ties_gone > gone);
    assert_eq!(s.huts.len(), 1, "they did not build anew");
    books_balance(&s);
}

#[test]
fn nobody_mends_a_shelter_that_is_as_good_as_new() {
    let mut s = under_an_old(Tier::LeanTo, 20);
    let events = days(&mut s, 4);
    assert_eq!(mended(&events), 0);
}

#[test]
fn whoever_never_learnt_to_build_one_cannot_mend_it() {
    let mut s = under_an_old(Tier::BarkHut, 800);
    s.config.shelter_seen_per_mille = PerMille(0);
    forget(&mut s.foragers[0], Skill::BarkHut);
    let events = days(&mut s, 4);
    assert_eq!(mended(&events), 0);
}

#[test]
fn a_bark_hut_and_a_house_are_mended_too() {
    for (tier, skill) in [
        (Tier::BarkHut, Skill::BarkHut),
        (Tier::PostHouse, Skill::PostHouse),
    ] {
        let mut s = under_an_old(tier, 800);
        teach(&mut s.foragers[0], Skill::BarkHut);
        teach(&mut s.foragers[0], skill);
        let before = soundness(&s.config, &s.huts[0]);
        let bark = s.huts[0].sound().bark;
        let events = days(&mut s, 15);
        assert!(mended(&events) > 0, "{tier:?}");
        assert!(s.huts[0].sound().bark > bark);
        assert!(tier == Tier::PostHouse || soundness(&s.config, &s.huts[0]) > before);
        books_balance(&s);
    }
}

#[test]
fn careful_people_mend_sooner() {
    let day = |conscientiousness: i32| {
        let mut s = under_an_old(Tier::LeanTo, 0);
        s.foragers[0].nature.traits.conscientiousness = conscientiousness;
        (1..18)
            .map(|tenth| tenth * 50)
            .find(|&share| {
                let mut s = s.clone();
                let age = i64::from(stand_days(&s.config, Tier::LeanTo)) * share / 1_000;
                grow_old(&mut s, 0, age);
                mended(&days(&mut s, 3)) > 0
            })
            .unwrap_or(1_000)
    };
    let (careful, careless) = (day(2_000), day(-2_000));
    assert!(careful < careless, "{careful} against {careless}");
}

/// Someone who needs poles, with an empty shelter `away` from their hearth.
fn beside_an_empty_one(away: i32) -> ValleyState {
    let mut s = people(2, spring(), false);
    let hut = give_shelter(&mut s, 1, 2);
    let at = s.foragers[0].hearth;
    s.huts[hut].position = PointCm::new(Cm(at.x.0 + away), at.y);
    s.huts[hut].hearth = s.huts[hut].position;
    s.huts[hut].abandoned_minute = Some(s.minute);
    // The other one lives far off, at a hearth of their own.
    s.foragers[1].hut_id = None;
    s
}

#[test]
fn poles_of_a_shelter_nobody_uses_are_taken_for_a_new_one() {
    let mut s = beside_an_empty_one(2_000);
    let old = s.huts[0].wood;
    days(&mut s, 3);
    assert!(hut_over(&s, 0).is_some_and(|hut| hut != 0));
    assert!(s.huts[0].wood < old, "{:?}", s.huts[0]);
    books_balance(&s);
}

#[test]
fn nobody_takes_poles_from_a_shelter_people_live_in() {
    let mut s = beside_an_empty_one(2_000);
    s.huts[0].abandoned_minute = None;
    s.foragers[1].hut_id = Some(0);
    s.foragers[1].hearth = s.huts[0].hearth;
    s.foragers[1].position = s.huts[0].hearth;
    let old = s.huts[0].wood;
    days(&mut s, 1);
    assert_eq!(s.huts[0].wood, old);
}

#[test]
fn an_empty_shelter_that_lost_its_poles_comes_down() {
    let mut s = beside_an_empty_one(2_000);
    idle(&mut s);
    let half = s.huts[0].wood.0 / 2 + 1;
    s.huts[0].wood.0 -= half;
    s.totals.left_wood += i64::from(half);
    days(&mut s, 1);
    assert!(!s.huts[0].stands());
    books_balance(&s);
}

#[test]
fn whoever_builds_where_one_fell_clears_it_away() {
    let mut s = under_an_old(Tier::LeanTo, 0);
    s.foragers[0].nature.work_per_mille = PerMille(0);
    let last = i64::from(stand_days(&s.config, Tier::LeanTo)) - 1;
    grow_old(&mut s, 0, last);
    days(&mut s, 1);
    assert!(s.huts[0].ruined());
    let site = s.huts[0].position;
    s.foragers[0].nature.work_per_mille = PerMille(1_000);
    days(&mut s, 4);
    let new = hut_over(&s, 0).expect("a new shelter");
    if s.huts[new].position == site {
        assert_eq!(s.huts[0].wood, Kg(0));
    }
    assert!(s.huts[new].begun_minute.0 >= s.huts[0].begun_minute.0 + last * MINUTES_PER_DAY);
    books_balance(&s);
}
