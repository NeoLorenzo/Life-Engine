//! How rarely somebody hits on something new, and how it gets from them to the others.

use crate::shared_land::create_valley;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyRunner, ValleyState};
use valley_core::lore::{BROUGHT, How, Lore, Skill, SkillSet};
use valley_core::units::Minute;

fn after(config: ValleyConfig, days: i64, change: impl FnOnce(&mut ValleyState)) -> ValleyState {
    let mut valley = ValleyRunner::from_state(create_valley(config).unwrap());
    valley.state.record_events = false;
    change(&mut valley.state);
    valley.advance_days(days);
    valley.state
}

/// How many know `skill`, and how many of them found it on their own.
fn who_knows(state: &ValleyState, skill: Skill) -> (usize, usize) {
    let all = state.foragers.iter().filter_map(|p| p.lore.learned(skill));
    let all: Vec<How> = all.map(|l| l.how).collect();
    let alone = all.iter().filter(|&&how| how == How::Invented).count();
    (all.len(), alone)
}

/// Forty strangers do not each hit on the same new things in their first days together.
#[test]
fn few_find_the_same_thing_on_their_own() {
    let s = after(ValleyConfig::default(), 10, |_| {});
    let mut found = 0;
    // Whoever has a bow and arrows gets the hang of shooting by practice: that is no invention.
    let new = |&k: &Skill| !BROUGHT.has(k) && k != Skill::Shooting;
    for skill in Skill::ALL.into_iter().filter(new) {
        let (_, alone) = who_knows(&s, skill);
        assert!(alone <= 2, "{alone} people found {skill:?} on their own");
        found += alone;
    }
    assert!(found <= 5, "{found} finds in ten days");
}

/// What one person knows and uses, the others take up from them and from each other. How fast is a
/// matter of who hunts with whom, so it takes more than one valley to tell.
#[test]
fn what_one_person_knows_passes_on() {
    let without_hunting: Vec<Skill> = BROUGHT.iter().filter(|&s| s != Skill::Hunting).collect();
    let taught = |seed: u32| {
        let mut config = ValleyConfig {
            seed,
            founder_skills: SkillSet::of(&without_hunting),
            ..ValleyConfig::default()
        };
        config
            .skill_rules
            .iter_mut()
            .for_each(|r| r.idea_per_million = 0);
        let s = after(config, 30, |s| {
            s.foragers[0].lore = Lore::arriving_with(BROUGHT, Minute(0));
        });
        let (know, alone) = who_knows(&s, Skill::Hunting);
        assert_eq!(alone, 0);
        assert!(know > 1, "nobody took up deer hunting in valley {seed}");
        know
    };
    let seeds = [ValleyConfig::default().seed, 1, 2, 3];
    let known_by = std::thread::scope(|all| {
        let valleys = seeds.map(|seed| all.spawn(move || taught(seed)));
        valleys.map(|v| v.join().expect("a valley that runs"))
    });
    assert!(
        known_by.iter().sum::<usize>() >= 5 * known_by.len(),
        "{known_by:?} know how to hunt deer after thirty days"
    );
}
