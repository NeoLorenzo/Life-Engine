//! Firewood lies where it was dropped, and those it bothers stack it.

use crate::common::{forget, give_shelter};
use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, step_valley};
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::Skill;
use valley_core::nature::derive_nature;
use valley_core::tidy::loose_wood;
use valley_core::units::{Kg, Minute};

const NOON: i64 = 1_440 + 720;

/// People of these degrees of conscientiousness, well fed at noon, with 40 kg of sticks each lying
/// about at the one hearth they share.
fn hearth_of(conscientiousness: &[i32]) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().skilled();
    cfg.founders = conscientiousness.len() as i32;
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(NOON);
    s.queue = WakeQueue::new();
    let hearth = s.foragers[0].hearth;
    let mut fed = 0;
    for (p, &z) in s.foragers.iter_mut().zip(conscientiousness) {
        p.memory.own_knowledge().fill_all();
        p.last_wake_minute = Minute(NOON);
        p.hearth = hearth;
        p.position = hearth;
        p.bed.at = hearth;
        p.larder.at = hearth;
        p.settled = true;
        let mut body = p.nature.body_draw();
        body.traits.conscientiousness = z;
        p.nature = derive_nature(&s.config, &body);
        fed += i64::from(p.nature.reserve_max_kcal.0 - p.energy_kcal.0);
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.wood = Kg(40);
        s.queue.schedule(WakeEntry::new(
            Minute(NOON),
            WakePhase::Person,
            p.id as u32,
            WakeKind::End,
        ));
    }
    // Each hourly wake-up schedules the next one.
    s.queue.schedule(WakeEntry::new(
        Minute(NOON + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.totals.initial_kcal += fed;
    s.totals.initial_wood += 40 * conscientiousness.len() as i64;
    s
}

fn books_balance(s: &ValleyState) {
    let wrong: Vec<_> = check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_tidy_person_stacks_their_wood_and_a_careless_one_leaves_it() {
    let loose = |z: i32| {
        let mut home = hearth_of(&[z]);
        // Someone without a roof would build with it, or make a better one if they knew how.
        give_shelter(&mut home, 0, 1);
        for better in [Skill::BarkHut, Skill::PostHouse] {
            forget(&mut home.foragers[0], better);
            home.config.skill_rules[better as usize].idea_per_million = 0;
        }
        let end = step_valley(&home, Minute(NOON + 90));
        books_balance(&end);
        loose_wood(&end.foragers[0]).0
    };
    assert_eq!(loose(1_500), 0);
    assert!(loose(-1_500) >= 39);
}

#[test]
fn a_tidy_person_stacks_what_others_leave_lying() {
    let end = step_valley(&hearth_of(&[-1_500, 2_000]), Minute(NOON + 180));
    assert_eq!(loose_wood(&end.foragers[0]).0, 0);
    assert!(end.foragers[0].stacked.0 > 20);
    books_balance(&end);
}

#[test]
fn only_wood_lying_about_rots() {
    let after = |stacked: i32| {
        let mut s = hearth_of(&[-3_000]);
        s.minute = Minute(2 * 1_440 - 30);
        s.queue = WakeQueue::new();
        s.queue.schedule(WakeEntry::new(
            Minute(2 * 1_440),
            WakePhase::World,
            0,
            WakeKind::World,
        ));
        s.foragers[0].last_wake_minute = s.minute;
        s.foragers[0].stacked = Kg(stacked);
        step_valley(&s, Minute(2 * 1_440)).totals.left_wood
    };
    assert_eq!([after(0), after(40)], [2, 0]);
}
