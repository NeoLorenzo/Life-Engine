//! Better shelters: what each tier takes and gives, who comes to know it, and who builds it.

use crate::common::{
    HOUR, books_balance, days, forget, give_shelter, idea, one_hearth, people, run, spring, teach,
    walk_past,
};
use valley_core::axes::Axe;
use valley_core::calendar::run_day_of;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyEvent, ValleyState};
use valley_core::huts::{Tier, hut_over, parts, stand_days};
use valley_core::leaves::cover_of;
use valley_core::lore::{How, Skill};
use valley_core::tasks::TaskKind;
use valley_core::units::{Cm, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};

/// Someone who lives alone under a whole lean-to and knows how to close it.
fn alone_under_a_lean_to(day: i64) -> ValleyState {
    let mut s = people(1, day, false);
    give_shelter(&mut s, 0, 1);
    teach(&mut s.foragers[0], Skill::BarkHut);
    s
}

#[test]
fn each_tier_takes_more_and_stands_longer() {
    let c = ValleyConfig::default();
    let table: Vec<_> = [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse]
        .iter()
        .map(|&tier| {
            let p = parts(&c, tier, 2);
            (
                (p.floor_dm2, p.wood.0, p.ties.0, p.bark.0, p.logs),
                (p.minutes, stand_days(&c, tier)),
            )
        })
        .collect();
    assert_eq!(
        table,
        [
            ((360, 21, 720, 0, 0), (72, 180)),
            ((360, 36, 1_440, 37_200, 0), (288, 360)),
            ((480, 120, 2_880, 37_200, 9), (1_440, 900)),
        ]
    );
    for tier in [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse] {
        for n in 1..4 {
            let (one, more) = (parts(&c, tier, n), parts(&c, tier, n + 1));
            assert!(more.wood > one.wood && more.minutes > one.minutes);
            assert!(more.bark >= one.bark && more.logs >= one.logs);
        }
    }
}

#[test]
fn whoever_knows_how_closes_their_lean_to_with_bark() {
    let mut s = alone_under_a_lean_to(spring());
    idea(&mut s, Skill::PostHouse, PerMille(0));
    let begun = s.huts[0].begun_minute;
    let mut roofless = 0;
    for _ in 0..6 {
        days(&mut s, 1);
        roofless += i32::from(hut_over(&s, 0).is_none());
        books_balance(&s);
    }
    let hut = s.huts[0];
    let whole = parts(&s.config, Tier::BarkHut, 1);
    assert_eq!((s.huts.len(), hut.tier), (1, Tier::BarkHut));
    assert_eq!(
        (hut.wood, hut.ties, hut.bark),
        (whole.wood, whole.ties, whole.bark)
    );
    assert_eq!(hut.begun_minute, begun, "the same poles, no younger");
    assert_eq!(roofless, 0, "they keep their roof meanwhile");
}

/// Whoever comes home puts the bark down, even when they do something else than build next. With it
/// in their arms they would turn back at the first step to anywhere else.
#[test]
fn bark_is_put_down_at_the_shelter_it_is_for() {
    let mut s = alone_under_a_lean_to(spring());
    while !s.huts[0].improving() {
        run(&mut s, 1);
    }
    // They come home with some after dark, too late to build.
    s.minute = Minute((s.minute.day() + 1) * MINUTES_PER_DAY - 2 * HOUR);
    let (p, there, load) = (&mut s.foragers[0], s.huts[0].bark, 1_000);
    p.position.x.0 += 5_000;
    (p.task, p.last_wake_minute) = (None, s.minute);
    p.bark.0 += load;
    s.totals.cord.bark_cut += i64::from(load);
    s.totals.cord.bark_regrown += i64::from(load);
    s.queue = WakeQueue::new();
    let world = Minute(s.minute.0 + HOUR);
    for (at, phase, kind) in [
        (s.minute, WakePhase::Person, WakeKind::End),
        (world, WakePhase::World, WakeKind::World),
    ] {
        s.queue.schedule(WakeEntry::new(at, phase, 0, kind));
    }
    run(&mut s, 30);
    let p = &s.foragers[0];
    assert_eq!(p.position, p.hearth);
    assert_eq!((p.bark, s.huts[0].bark), (Cm(0), there + Cm(load)));
    books_balance(&s);
}

#[test]
fn nobody_closes_a_shelter_without_knowing_how_or_when_no_bark_peels() {
    let mut s = alone_under_a_lean_to(spring());
    forget(&mut s.foragers[0], Skill::BarkHut);
    idea(&mut s, Skill::BarkHut, PerMille(0));
    days(&mut s, 4);
    assert_eq!(
        (s.huts[0].tier, s.huts[0].becomes),
        (Tier::LeanTo, Tier::LeanTo)
    );
    let c = ValleyConfig::flat_land();
    let autumn = run_day_of(&c, 1, i64::from(c.days_per_year) * 6 / 10);
    let mut s = alone_under_a_lean_to(autumn);
    days(&mut s, 4);
    assert_eq!(
        (s.huts[0].tier, s.huts[0].becomes),
        (Tier::LeanTo, Tier::LeanTo)
    );
}

/// What an hour of sleep costs the first person, under a shelter of this tier, without a fire.
fn sleeping_under(tier: Tier) -> i32 {
    let mut s = people(1, spring(), false);
    let hut = give_shelter(&mut s, 0, 1);
    s.huts[hut].tier = tier;
    s.huts[hut].becomes = tier;
    run(&mut s, 14 * HOUR);
    s.foragers[0].wood = Kg(0);
    run(&mut s, 5 * HOUR);
    let task = s.foragers[0].task.as_ref().expect("a task");
    assert_eq!(task.kind, TaskKind::Sleep);
    // The fire went out after they fell asleep.
    task.rate_changes.last().expect("colder").energy_per_hour.0
}

#[test]
fn a_closed_shelter_is_warmer_and_a_post_house_no_warmer_than_that() {
    let [open, closed, tall] = [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse].map(sleeping_under);
    assert!(closed < open, "{closed} against {open}");
    assert_eq!(closed, tall);
}

#[test]
fn leaves_under_bark_do_not_rot() {
    let c = ValleyConfig::flat_land();
    // Before leaf season begins (days 0..9), so no tree has leaves and nobody lays more on.
    let early = run_day_of(&c, 1, 0);
    let mut s = people(2, early, false);
    give_shelter(&mut s, 0, 1);
    give_shelter(&mut s, 1, 1);
    s.huts[1].tier = Tier::BarkHut;
    s.huts[1].becomes = Tier::BarkHut;
    s.huts[1].leaves.0 -= 10;
    s.totals.rotted_leaves += 10;
    let before = [s.huts[0].leaves.0, s.huts[1].leaves.0];
    days(&mut s, 8);
    assert!(s.huts[0].leaves.0 < before[0]);
    assert_eq!(s.huts[1].leaves.0, before[1]);
    assert_eq!(cover_of(&s.config, &s.huts[1]), PerMille(1_000));
}

#[test]
fn whoever_peels_bark_may_think_of_a_hut_of_it() {
    let peeling = |lean_to: bool| {
        let mut s = people(1, spring(), false);
        idea(&mut s, Skill::BarkHut, PerMille(1_000));
        idea(&mut s, Skill::LeanTo, PerMille(0));
        s.foragers[0].nature.openness_invent = PerMille(1_000);
        if !lean_to {
            forget(&mut s.foragers[0], Skill::LeanTo);
        }
        let events = days(&mut s, 3);
        let peeled = s.totals.cord.bark_cut > 0;
        (peeled, s.foragers[0].knows(Skill::BarkHut), events)
    };
    let (peeled, knows, events) = peeling(true);
    assert!(peeled && knows);
    let thought = |e: &ValleyEvent| matches!(e, ValleyEvent::Skill(i) if i.skill == Skill::BarkHut && i.how == How::Invented && i.forager_id == 0);
    assert!(events.iter().any(thought));
    let (_, knows, _) = peeling(false);
    assert!(!knows, "it grows out of the lean-to");
}

#[test]
fn whoever_makes_an_axe_may_think_of_a_house_of_posts() {
    let mut s = people(1, spring(), false);
    let hut = give_shelter(&mut s, 0, 1);
    s.huts[hut].tier = Tier::BarkHut;
    s.huts[hut].becomes = Tier::BarkHut;
    idea(&mut s, Skill::PostHouse, PerMille(1_000));
    s.foragers[0].nature.openness_invent = PerMille(1_000);
    teach(&mut s.foragers[0], Skill::BarkHut);
    s.foragers[0].stone = 1;
    s.totals.initial_stones += 1;
    days(&mut s, 6);
    assert!(s.foragers[0].seconds_worked.make > 0, "they made one");
    assert!(s.foragers[0].knows(Skill::PostHouse));
}

#[test]
fn a_better_shelter_is_learned_by_seeing_it_more_than_once() {
    let mut s = people(2, spring(), true);
    let hut = give_shelter(&mut s, 0, 1);
    s.huts[hut].tier = Tier::BarkHut;
    s.huts[hut].becomes = Tier::BarkHut;
    teach(&mut s.foragers[0], Skill::BarkHut);
    let at = s.huts[hut].position;
    let past = [(PointCm::new(Cm(at.x.0 + 6_000), at.y), 0), (at, 60_000)];
    s.config.shelter_seen_per_mille = PerMille(0);
    walk_past(&mut s, 1, &past);
    assert!(
        !s.foragers[1].knows(Skill::BarkHut),
        "a glance is not enough"
    );
    s.config.shelter_seen_per_mille = PerMille(1_000);
    forget(&mut s.foragers[1], Skill::LeanTo);
    walk_past(&mut s, 1, &past);
    assert!(
        s.foragers[1].knows(Skill::LeanTo),
        "the frame under it is a lean-to"
    );
    assert!(!s.foragers[1].knows(Skill::BarkHut), "one thing at a time");
    walk_past(&mut s, 1, &past);
    assert!(s.foragers[1].knows(Skill::BarkHut));
}

/// Someone who knows all there is to know, in a whole bark hut of their own.
fn ready_for_a_house(axe: bool) -> ValleyState {
    let mut s = people(1, spring(), false);
    // As long as this, it is worth the work for that alone.
    s.config.post_house_days = 3_650;
    let hut = give_shelter(&mut s, 0, 1);
    let (old, new) = (
        parts(&s.config, Tier::LeanTo, 1),
        parts(&s.config, Tier::BarkHut, 1),
    );
    let h = &mut s.huts[hut];
    (h.tier, h.becomes) = (Tier::BarkHut, Tier::BarkHut);
    (h.wood, h.ties, h.bark) = (new.wood, new.ties, new.bark);
    let more = i64::from(new.ties.0 - old.ties.0);
    s.totals.initial_wood += i64::from(new.wood.0 - old.wood.0);
    s.totals.cord.bark_cut += more + i64::from(new.bark.0);
    s.totals.cord.bark_regrown += more + i64::from(new.bark.0);
    s.totals.cord.strips_tied += more;
    let p = &mut s.foragers[0];
    teach(p, Skill::BarkHut);
    teach(p, Skill::PostHouse);
    if axe {
        p.axe = Some(Axe {
            id: 0,
            technique: 0,
            quality: 100,
            logs_left: 40,
            maker_id: 0,
            made_minute: Minute(0),
        });
    }
    s
}

#[test]
fn a_house_of_posts_takes_an_axe_and_every_log_of_it_is_cut() {
    let mut s = ready_for_a_house(true);
    let begun = s.huts[0].begun_minute;
    let logs = s.totals.logs_cut;
    let events = days(&mut s, 25);
    books_balance(&s);
    let whole = parts(&s.config, Tier::PostHouse, 1);
    assert_eq!((s.huts.len(), s.huts[0].tier), (1, Tier::PostHouse));
    assert_eq!(s.huts[0].logs, whole.logs);
    assert_eq!(s.totals.logs_cut - logs, i64::from(whole.logs));
    assert!(s.huts[0].begun_minute > begun, "it is a new house");
    let better =
        |e: &&ValleyEvent| matches!(e, ValleyEvent::Better(b) if b.tier == Tier::PostHouse);
    assert_eq!(events.iter().filter(better).count(), 1);
}

#[test]
fn without_an_axe_or_a_stone_for_one_nobody_begins_a_house_of_posts() {
    let mut s = ready_for_a_house(false);
    s.stocks.stone_stock.iter_mut().for_each(|n| {
        s.totals.initial_stones -= i64::from(*n);
        *n = 0;
    });
    days(&mut s, 5);
    assert_eq!(
        (s.huts[0].tier, s.huts[0].becomes),
        (Tier::BarkHut, Tier::BarkHut)
    );
    assert_eq!(s.huts[0].logs, 0);
}

#[test]
fn a_fallen_hut_leaves_nothing_unaccounted_for() {
    let mut s = ready_for_a_house(true);
    s.huts[0].logs = 2;
    s.totals.initial_logs += 2;
    let days_of_bark = i64::from(stand_days(&s.config, Tier::BarkHut));
    s.huts[0].begun_minute = Minute(s.minute.0 - days_of_bark * MINUTES_PER_DAY + HOUR);
    s.foragers[0].nature.work_per_mille = PerMille(0);
    run(&mut s, 18 * HOUR);
    assert_eq!(
        (s.huts[0].sleeps, s.huts[0].bark, s.huts[0].logs),
        (0, Cm(0), 0)
    );
    books_balance(&s);
}

#[test]
fn a_new_sleeper_beside_a_closed_hut_gets_a_lean_to_of_their_own() {
    let mut s = people(2, spring(), true);
    one_hearth(&mut s, &[0, 1]);
    let hut = give_shelter(&mut s, 0, 1);
    s.huts[hut].tier = Tier::BarkHut;
    s.huts[hut].becomes = Tier::BarkHut;
    run(&mut s, 12 * HOUR);
    assert_eq!(s.huts.len(), 2);
    assert_eq!((s.huts[1].tier, s.huts[1].sleeps), (Tier::LeanTo, 1));
}
