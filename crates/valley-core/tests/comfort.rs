//! Comfort: what it is made of, how it follows the nights, and what the uncomfortable do about it.

use crate::common::{days, forget, give_shelter, idea, one_hearth, people, run, spring, teach};
use valley_core::comfort::{FULL, Rest};
use valley_core::config::ValleyConfig;
use valley_core::cord::Job;
use valley_core::engine::ValleyState;
use valley_core::huts::{Tier, hut_floor_dm2, parts};
use valley_core::leaves::bed_parts;
use valley_core::lore::Skill;
use valley_core::units::{Kg, PerMille};

const ALL: PerMille = PerMille(1_000);
const NONE: PerMille = PerMille(0);

/// A warm night on leaves under a whole shelter of this tier, with a place for everybody.
fn under(config: &ValleyConfig, tier: Tier) -> Rest {
    Rest {
        roof: Some((tier, ALL)),
        floor_dm2: Some(parts(config, tier, 2).floor_dm2 / 2),
        warmth: ALL,
        leaves: ALL,
        skins: NONE,
    }
}

#[test]
fn every_better_place_to_sleep_is_more_comfortable() {
    let c = ValleyConfig::default();
    let night = under(&c, Tier::LeanTo);
    let open = Rest {
        roof: None,
        floor_dm2: None,
        ..night
    };
    let steps = [
        open,
        night,
        under(&c, Tier::BarkHut),
        under(&c, Tier::PostHouse),
    ];
    let felt: Vec<i64> = steps.iter().map(|rest| rest.comfort()).collect();
    assert!(felt.is_sorted_by(|a, b| a < b), "{felt:?}");

    let bed = |leaves, skins| {
        let rest = Rest {
            leaves,
            skins,
            ..night
        };
        rest.comfort()
    };
    let beds = [
        bed(NONE, NONE),
        bed(NONE, ALL),
        bed(ALL, NONE),
        bed(ALL, ALL),
    ];
    assert!(beds.is_sorted_by(|a, b| a < b), "{beds:?}");

    let cold = Rest {
        warmth: NONE,
        ..night
    };
    let leaky = Rest {
        roof: Some((Tier::LeanTo, NONE)),
        ..night
    };
    let crowded = Rest {
        floor_dm2: Some(hut_floor_dm2(&c, 2) / 4),
        ..night
    };
    for worse in [cold, leaky, crowded] {
        assert!(worse.comfort() < night.comfort(), "{worse:?}");
    }
    let best = Rest {
        skins: ALL,
        floor_dm2: Some(1_000),
        ..under(&c, Tier::PostHouse)
    };
    assert_eq!(best.comfort(), FULL);
    let worst = Rest {
        roof: None,
        floor_dm2: Some(0),
        warmth: NONE,
        leaves: NONE,
        skins: NONE,
    };
    assert_eq!(worst.comfort(), 0);
}

/// Nights pass with nobody in need of anything.
fn nights(s: &mut ValleyState, count: i64) {
    for _ in 0..count {
        for p in &mut s.foragers {
            p.bed.leaves = s.config.bed_leaves;
        }
        for hut in &mut s.huts {
            hut.leaves = hut.full_cover(&s.config);
        }
        days(s, 1);
    }
}

#[test]
fn the_feeling_follows_the_nights_and_not_one_night_alone() {
    let mut s = people(1, spring(), false);
    forget(&mut s.foragers[0], Skill::LeanTo);
    idea(&mut s, Skill::LeanTo, NONE);
    assert_eq!(s.foragers[0].comfort(), None, "nobody has slept yet");
    nights(&mut s, 1);
    let open = s.foragers[0].comfort().expect("slept");
    give_shelter(&mut s, 0, 1);
    idea(&mut s, Skill::BarkHut, NONE);
    nights(&mut s, 1);
    let first = s.foragers[0].comfort().expect("slept");
    assert!(first > open, "{open} {first}");
    nights(&mut s, 8);
    let used = s.foragers[0].comfort().expect("slept");
    assert!(used > first + (first - open), "{open} {first} {used}");
    assert!(used < FULL);
}

/// Someone in a camp, whose fire already keeps them warm, under a lean-to they know how to close.
fn by_the_camp_fire(comfort: i64, neuroticism: i32) -> ValleyState {
    let mut s = people(2, spring(), true);
    give_shelter(&mut s, 0, 1);
    give_shelter(&mut s, 1, 1);
    // Half a year of nights to enjoy it, and it lasts no longer, so that nothing is saved by it.
    s.config.hut_days = 730;
    s.config.bark_hut_days = s.config.hut_days;
    idea(&mut s, Skill::PostHouse, NONE);
    let p = &mut s.foragers[0];
    p.group_id.expect("in a camp");
    teach(p, Skill::BarkHut);
    p.nature.traits.neuroticism = neuroticism;
    p.set_comfort(comfort);
    s
}

fn sets_about_it(mut s: ValleyState) -> bool {
    days(&mut s, 1);
    s.huts[0].becomes == Tier::BarkHut
        || matches!(
            s.foragers[0].job,
            Some(Job::PeelSheets | Job::Better { .. })
        )
}

#[test]
fn the_uncomfortable_make_their_shelter_better_and_the_comfortable_leave_it() {
    assert!(sets_about_it(by_the_camp_fire(300, 0)));
    assert!(!sets_about_it(by_the_camp_fire(950, 0)));
}

#[test]
fn those_who_feel_discomfort_more_set_about_it_sooner() {
    let least = |neuroticism: i32| {
        (0..=20)
            .rev()
            .map(|step| step * 50)
            .find(|&comfort| sets_about_it(by_the_camp_fire(comfort, neuroticism)))
    };
    let soon = least(2_000);
    assert!(soon.is_some(), "somebody that uncomfortable");
    // Whoever hardly minds may never think it worth the work, which is later still.
    assert!(soon > least(-1_500));
}

#[test]
fn an_uncomfortable_night_may_give_the_idea_of_a_better_shelter() {
    let thinks = |comfort: i64| {
        let mut s = people(1, spring(), false);
        give_shelter(&mut s, 0, 1);
        idea(&mut s, Skill::BarkHut, ALL);
        let p = &mut s.foragers[0];
        p.nature.openness_invent = ALL;
        p.set_comfort(comfort);
        let now = s.minute;
        valley_core::shelter_ideas::wake_with_an_idea(&mut s, 0, now, &mut Vec::new());
        s.foragers[0].knows(Skill::BarkHut)
    };
    assert!(thinks(0));
    assert!(!thinks(FULL));
}

/// Someone at home with a whole bed of soft skins and no leaves.
fn on_skins(comfort: i64) -> ValleyState {
    let mut s = people(1, spring(), false);
    give_shelter(&mut s, 0, 1);
    idea(&mut s, Skill::BarkHut, NONE);
    let skins = s.config.bed_skins;
    let p = &mut s.foragers[0];
    p.skins.soft = skins;
    p.set_comfort(comfort);
    p.bed.leaves = Kg(0);
    s
}

#[test]
fn the_uncomfortable_put_leaves_under_their_skins() {
    let lays = |comfort: i64| {
        let mut s = on_skins(comfort);
        assert_eq!(bed_parts(&s, 0), (NONE, ALL));
        // Until the evening: a night without leaves is less comfortable again.
        run(&mut s, 12 * 60);
        bed_parts(&s, 0)
    };
    let (leaves, skins) = lays(200);
    assert!(
        leaves > PerMille(500) && skins == ALL,
        "{leaves:?} {skins:?}"
    );
    // The skins keep them warm enough without.
    assert_eq!(lays(FULL), (NONE, ALL));
}

#[test]
fn leaves_go_over_the_roof_before_they_go_under_skins() {
    let mut s = on_skins(200);
    let gone = s.huts[0].leaves.0 / 2;
    s.huts[0].leaves.0 -= gone;
    s.totals.rotted_leaves += i64::from(gone);
    let whole = s.huts[0].leaves.0 + gone;
    let covered = (0..48).find_map(|_| {
        run(&mut s, 30);
        (s.foragers[0].bed.leaves.0 > 0).then(|| s.huts[0].leaves.0)
    });
    // A kg may rot in the night between.
    assert!(
        covered.is_some_and(|kg| kg >= whole - 1),
        "{covered:?} of {whole}"
    );
}

#[test]
fn whoever_sleeps_there_counts() {
    let mut s = by_the_camp_fire(700, 0);
    let mut two = people(2, spring(), true);
    one_hearth(&mut two, &[0, 1]);
    give_shelter(&mut two, 0, 2);
    let gain = |s: &ValleyState| valley_core::comfort::of_a_better_roof(s, 0, Tier::BarkHut);
    let one = gain(&s);
    for p in &mut two.foragers {
        p.nature.traits.neuroticism = 0;
        p.set_comfort(700);
    }
    assert!(one > 0);
    assert_eq!(gain(&two), 2 * one);
    s.foragers[0].set_comfort(850);
    assert_eq!(2 * gain(&s), one, "half as uncomfortable, half as keen");
}
