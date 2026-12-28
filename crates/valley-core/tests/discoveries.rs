//! What people know, how they find it out, and how it passes from one to another.

use crate::shared_land::create_valley;
use valley_core::config::ValleyConfig;
use valley_core::engine::ValleyRunner;
use valley_core::forager::carrying_full_load;
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::{ASSUMED, BROUGHT, How, Skill, SkillSet, first_found};
use valley_core::tasks::TaskKind;
use valley_core::units::{Cm, Kcal, Kg, Minute, PerMille};

/// Settles on a land that is built once for all tests.
fn settle(config: ValleyConfig) -> ValleyRunner {
    ValleyRunner::from_state(create_valley(config).unwrap())
}

/// Founders bring what keeps people alive, from those they grew up with.
#[test]
fn people_arrive_knowing_how_to_survive() {
    let s = create_valley(ValleyConfig::default()).unwrap();
    for p in &s.foragers {
        assert_eq!(p.lore.known_set(), BROUGHT);
        assert_eq!(p.lore.learned(Skill::LeanTo).unwrap().how, How::Start);
        assert!(p.knows(Skill::FishSpear) && p.knows(Skill::Cord));
        assert!(p.knows(Skill::Hunting) && !p.knows(Skill::Traps));
        assert_eq!((p.ideas(), p.known()), (0, 0));
    }
}

/// People who know nothing but fire, as everybody born here does.
fn with_fire_alone() -> ValleyConfig {
    ValleyConfig {
        founder_skills: ASSUMED,
        ..ValleyConfig::default()
    }
}

/// What an ape does with its bare body is no skill: everyone can. Fire is assumed.
#[test]
fn whoever_knows_fire_alone_does_what_a_bare_body_can_do() {
    let s = create_valley(with_fire_alone()).unwrap();
    let skilled = create_valley(ValleyConfig::default().skilled()).unwrap();
    for (p, with_spear) in s.foragers.iter().zip(&skilled.foragers) {
        assert_eq!(p.lore.known_set(), SkillSet::of(&[Skill::Fire]));
        assert_eq!(p.lore.learned(Skill::Fire).unwrap().how, How::Start);
        assert!(p.skills.nut_rate > 0 && p.skills.forage_rate > 0);
        // They catch fish with their hands, which is slower than with a spear.
        assert!((1..with_spear.skills.fish_rate).contains(&p.skills.fish_rate));
        assert_eq!((p.ideas(), p.known()), (0, 0));
    }
}

/// Somebody born in the valley has all but fire to learn, though their parents brought more.
#[test]
fn children_are_born_with_fire_alone() {
    let mut s = settle(ValleyConfig::default());
    s.state.record_events = false; // a hundred days of them are gigabytes
    s.advance_days(100);
    let born: Vec<_> = s
        .state
        .foragers
        .iter()
        .filter(|p| p.mother_id.is_some())
        .collect();
    assert!(!born.is_empty());
    for p in born {
        let fire = p.lore.learned(Skill::Fire).unwrap();
        assert_eq!((fire.how, fire.minute), (How::Start, p.birth_minute));
        assert_eq!(p.lore.known_set(), ASSUMED);
    }
}

#[test]
fn every_skill_needs_only_skills_before_it() {
    for (i, skill) in Skill::ALL.into_iter().enumerate() {
        assert_eq!(skill as usize, i);
        assert!(skill.needs().iter().all(|&n| (n as usize) < i), "{skill:?}");
    }
}

#[test]
fn nobody_does_what_they_do_not_know() {
    let mut config = with_fire_alone();
    for rule in &mut config.skill_rules {
        rule.idea_per_million = 0;
    }
    config.trap_idea_per_million = 0;
    let mut s = settle(config);
    s.state.record_events = false;
    s.advance_days(12);
    let s = s.state;
    // They fish with their hands and lie on leaves all the same.
    assert!(s.fish.iter().map(|f| f.caught).sum::<i64>() > 0);
    assert!(s.foragers.iter().any(|p| p.bed.leaves.0 > 0));
    assert!(s.traps.list.is_empty() && s.huts.is_empty());
    for p in &s.foragers {
        assert_eq!(p.lore.known_set(), SkillSet::of(&[Skill::Fire]));
        assert_eq!(p.gear.flakes, 0);
        assert!(p.building.is_none() && p.axe.is_none() && p.spear.is_none());
    }
}

/// Someone hungry whose spear breaks makes a new one before they fish on, with the day before them.
#[test]
fn the_hungry_make_a_new_spear_rather_than_fish_all_day_by_hand() {
    new_spear(ValleyConfig::default().skilled());
}

/// So does somebody without a strap, whose armful is less than a night's firewood and a spear.
#[test]
fn nobody_needs_a_whole_nights_firewood_before_they_make_a_spear() {
    new_spear(ValleyConfig {
        founder_skills: SkillSet::of(&[Skill::Fire, Skill::FishSpear]),
        wood_armful: Kg(8),
        ..ValleyConfig::default()
    });
}

/// Leaves fish as the only fresh food of the spring.
fn without_roots(config: &mut ValleyConfig) {
    config.wild.burdock_per_hectare = 0;
    config.wild.reedmace_per_mille = PerMille(0);
}

fn new_spear(config: ValleyConfig) {
    let mut config = config.sized(Cm(300_000));
    config.founders = 1;
    without_roots(&mut config);
    let mut s = settle(config);
    let life = s.state.config.spear_lasts_minutes.0;
    let p = &mut s.state.foragers[0];
    p.memory.own_knowledge().fill_all();
    p.spear.as_mut().unwrap().used = life - 1;
    let spent = p.energy_kcal.0 / 2;
    p.energy_kcal = Kcal(p.energy_kcal.0 - spent);
    p.hungry = true;
    s.state.totals.initial_kcal -= i64::from(spent);
    let made = s.state.totals.spears.made;
    let (mut by_hand, mut with_spear, mut full_hands) = (0, 0, 0);
    for minute in 1..=4 * 1_440 {
        s.advance_to(Minute(minute));
        // Each day starts with a spear on its last minute and little wood at home.
        if minute % 1_440 == 300 {
            let p = &mut s.state.foragers[0];
            if let Some(spear) = &mut p.spear {
                spear.used = life - 1;
            }
            let used = (p.wood.0 - 1).max(0);
            p.wood.0 -= used;
            s.state.totals.left_wood += i64::from(used);
        }
        let p = &s.state.foragers[0];
        let gathers = p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Gather);
        full_hands += i32::from(gathers && carrying_full_load(&s.state.config, p));
        if p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Fish) {
            *(if p.spear.is_some() {
                &mut with_spear
            } else {
                &mut by_hand
            }) += 1;
        }
    }
    assert!(s.state.totals.spears.made > made);
    assert!(by_hand < with_spear, "{by_hand} by hand, {with_spear} not");
    assert!(full_hands < 10, "{full_hands} minutes with full hands");
    assert_eq!(check_valley_invariants(&s.state), Ok(()));
}

/// Sitting still costs energy too: food that brings in more than the work adds to that is worth
/// having, however slowly it comes.
#[test]
fn the_hungry_fish_by_hand_even_when_it_is_slow() {
    let mut config = with_fire_alone().sized(Cm(300_000));
    config.founders = 1;
    config.trap_idea_per_million = 0;
    // Fish is all there is to eat.
    config.berry_kcal_per_year = Kcal::ZERO;
    config.hazel_kcal_per_year = Kcal::ZERO;
    config.hand_fish_kcal_per_hour = Kcal(170);
    without_roots(&mut config);
    for rule in &mut config.skill_rules {
        rule.idea_per_million = 0;
    }
    let mut s = settle(config);
    let p = &mut s.state.foragers[0];
    p.memory.own_knowledge().fill_all();
    let spent = p.energy_kcal.0 / 2;
    p.energy_kcal = Kcal(p.energy_kcal.0 - spent);
    p.hungry = true;
    let rates = p.nature.rates;
    let (rate, cost) = (p.skills.fish_rate, rates.pick_kcal_per_hour.0);
    assert!(rate < cost && rate > cost - rates.rest_kcal_per_hour.0);
    s.state.totals.initial_kcal -= i64::from(spent);
    s.advance_days(2);
    assert!(s.state.fish.iter().map(|f| f.caught).sum::<i64>() > 0);
    assert_eq!(check_valley_invariants(&s.state), Ok(()));
}

#[test]
fn whoever_learned_from_someone_learned_from_one_who_knew() {
    let mut s = settle(ValleyConfig::default());
    s.state.record_events = false;
    // The founders know the early skills. The first new ones come after some weeks.
    s.advance_days(30);
    let s = s.state;
    let mut learned = 0;
    for p in &s.foragers {
        for skill in Skill::ALL {
            let Some(l) = p.lore.learned(skill) else {
                continue;
            };
            assert!(l.minute <= s.minute);
            match l.how {
                How::Start | How::Invented => assert_eq!(l.from, None),
                // Seeing an axe gives the idea of one, whoever holds it.
                _ if skill.takes_attempts() => {}
                How::Seen | How::Shown | How::Parent => {
                    learned += 1;
                    let teacher = &s.foragers[l.from.unwrap()];
                    let theirs = teacher.lore.learned(skill).expect("the teacher knows it");
                    assert!(theirs.minute <= l.minute, "{skill:?}");
                }
            }
        }
        for skill in p.lore.known_set().iter() {
            let (_, found) = first_found(&s.foragers, skill).expect("someone found it");
            assert!(found.minute <= p.lore.learned(skill).unwrap().minute);
        }
    }
    assert!(learned > 0, "nothing passed from one person to another");
}
