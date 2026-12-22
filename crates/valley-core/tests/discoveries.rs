//! What people know, how they find it out, and how it passes from one to another.

use valley_core::config::ValleyConfig;
use valley_core::engine::ValleyRunner;
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::{How, Skill, SkillSet, first_found};
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::{Cm, Kcal, Minute, PerMille};

#[test]
fn founders_know_only_nuts_and_fire() {
    let s = ValleyRunner::create(ValleyConfig::default()).unwrap().state;
    for p in &s.foragers {
        for skill in Skill::ALL {
            let start = matches!(skill, Skill::Nuts | Skill::Fire);
            assert_eq!(p.knows(skill), start, "person {} {skill:?}", p.id);
        }
        assert_eq!(p.lore.learned(Skill::Nuts).unwrap().how, How::Start);
        assert!(p.skills.nut_rate > 0);
        assert_eq!((p.skills.berry_rate, p.skills.fish_rate), (0, 0));
        assert_eq!((p.ideas(), p.known()), (0, 0));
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
    assert_eq!(s.fish.iter().map(|f| f.caught).sum::<i64>(), 0);
    assert!(s.traps.list.is_empty() && s.huts.is_empty());
    for p in &s.foragers {
        assert_eq!(
            p.lore.known_set(),
            SkillSet::of(&[Skill::Nuts, Skill::Fire])
        );
        assert_eq!(p.gear.flakes, 0);
        assert!(p.building.is_none() && p.axe.is_none());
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
    config.founder_skills = SkillSet::of(&[Skill::Nuts, Skill::Fire, Skill::HandFishing]);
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

/// Someone who knows no food in season goes and looks at what might be food, even where there is no
/// new ground left to see.
#[test]
fn the_hungry_go_and_look_at_what_might_be_food() {
    let mut config = ValleyConfig::default().sized(Cm(300_000));
    config.founders = 1;
    config.trap_idea_per_mille = PerMille(0);
    for rule in &mut config.skill_rules {
        rule.idea_per_million = 0;
    }
    let mut s = ValleyRunner::create(config).unwrap();
    let p = &mut s.state.foragers[0];
    p.memory.own_knowledge().fill_all();
    let spent = p.energy_kcal.0 / 2;
    p.energy_kcal = Kcal(p.energy_kcal.0 - spent);
    p.hungry = true;
    s.state.totals.initial_kcal -= i64::from(spent);
    let (mut looking, mut at_home) = (0, 0);
    for half_hour in 1..=48 {
        s.advance_to(Minute(half_hour * 30));
        let p = &s.state.foragers[0];
        let Some(task) = p.task.as_ref().filter(|t| t.kind == TaskKind::Rest) else {
            continue;
        };
        match task.reason {
            ActionReason::SeekingFood => {
                assert_ne!(p.position, p.hearth);
                looking += 1;
            }
            ActionReason::NoKnownRoute => at_home += 1,
            _ => {}
        }
    }
    assert!(
        looking > 10 && at_home == 0,
        "looking {looking}, idle at home {at_home}"
    );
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
