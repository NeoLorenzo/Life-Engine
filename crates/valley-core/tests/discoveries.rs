//! What people know, how they find it out, and how it passes from one to another.

use valley_core::config::ValleyConfig;
use valley_core::engine::ValleyRunner;
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::{How, Skill, SkillSet, first_found};
use valley_core::units::{Cm, Kcal, PerMille};

/// What an ape does with its bare body is no skill: everyone can. Fire is assumed.
#[test]
fn people_arrive_with_fire_and_what_a_bare_body_can_do() {
    let s = ValleyRunner::create(ValleyConfig::default()).unwrap().state;
    let skilled = ValleyRunner::create(ValleyConfig::default().skilled())
        .unwrap()
        .state;
    for (p, with_spear) in s.foragers.iter().zip(&skilled.foragers) {
        assert_eq!(p.lore.known_set(), SkillSet::of(&[Skill::Fire]));
        assert_eq!(p.lore.learned(Skill::Fire).unwrap().how, How::Start);
        assert!(p.skills.nut_rate > 0 && p.skills.forage_rate > 0);
        // They catch fish with their hands, which is slower than with a spear.
        assert!((1..with_spear.skills.fish_rate).contains(&p.skills.fish_rate));
        assert_eq!((p.ideas(), p.known()), (0, 0));
    }
}

/// Somebody born in the valley can do from the start what the founders could.
#[test]
fn children_are_born_with_the_same() {
    let mut s = ValleyRunner::create(ValleyConfig::default()).unwrap();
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
    let mut config = ValleyConfig::default();
    for rule in &mut config.skill_rules {
        rule.idea_per_million = 0;
    }
    config.trap_idea_per_mille = PerMille(0);
    let mut s = ValleyRunner::create(config).unwrap();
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

/// Sitting still costs energy too: food that brings in more than the work adds to that is worth
/// having, however slowly it comes.
#[test]
fn the_hungry_fish_by_hand_even_when_it_is_slow() {
    let mut config = ValleyConfig::default().sized(Cm(300_000));
    config.founders = 1;
    config.trap_idea_per_mille = PerMille(0);
    config.hand_fish_kcal_per_hour = Kcal(170);
    for rule in &mut config.skill_rules {
        rule.idea_per_million = 0;
    }
    let mut s = ValleyRunner::create(config).unwrap();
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
    let mut s = ValleyRunner::create(ValleyConfig::default()).unwrap();
    s.advance_days(20);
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
