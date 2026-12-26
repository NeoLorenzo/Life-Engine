//! Stage F generation tests ported from `archive/ts-browser-life19:src/valley/generations.test.ts`.

use crate::common::{give_shelter, teach};
use crate::shared_land::create_valley;
use valley_core::calendar::{day_of, run_day_of};
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    DeathCause, DeathEvent, ValleyEvent, ValleyState, clone_valley, step_valley,
};
use valley_core::food::{FoodKind, FoodLot, carried_kcal};
use valley_core::forager::{decide_task, family_food_need, in_range};
use valley_core::geometry::distance;
use valley_core::growth::{age_milli, age_years, day_need};
use valley_core::homes::MovePlan;
use valley_core::huts::{hut_over, hut_ties};
use valley_core::invariants::{check_interval_invariants, check_valley_invariants};
use valley_core::kin::{are_kin_foragers, can_walk, carrier_of, fire_warms, relatedness_of};
use valley_core::layout::draw_birth_minutes;
use valley_core::lifecycle::{
    birth_due, can_conceive, deliver, nature_at, pregnancy_days, set_nature,
};
use valley_core::lore::Skill;
use valley_core::nature::Sex;
use valley_core::nursing::{feed_children, milk_only, wants_feed};
use valley_core::stores::{DependentChild, day_kcal};
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::ties::{NO_TIE, Tie, put_tie};
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, Ml, PerMille, PointCm};
use valley_core::view::PlaceKind;
use valley_core::wading::{LAND, wades};

fn no_deaths_config(founders: i32) -> ValleyConfig {
    let mut cfg = ValleyConfig::flat_land().skilled();
    cfg.founders = founders;
    cfg.scattered = false;
    cfg.death_per_million_by_age = [0; 111];
    cfg
}

fn state_at(minute: i64, cfg: ValleyConfig) -> ValleyState {
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(minute);
    s.queue = WakeQueue::new();
    for id in 0..s.foragers.len() {
        s.foragers[id].memory.own_knowledge().fill_all();
        s.foragers[id].last_wake_minute = Minute(minute);
        s.queue.schedule(WakeEntry::new(
            Minute(minute),
            WakePhase::Person,
            id as u32,
            WakeKind::End,
        ));
    }
    let next_hour = (minute.div_euclid(60) + 1) * 60;
    s.queue.schedule(WakeEntry::new(
        Minute(next_hour),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s
}

fn aged(s: &mut ValleyState, id: usize, milli: i32) {
    let year_min = i64::from(s.config.days_per_year) * MINUTES_PER_DAY;
    let delta = (i128::from(milli) * i128::from(year_min) + 999).div_euclid(1_000) as i64;
    let midnight = s.minute.0 - s.minute.0.rem_euclid(MINUTES_PER_DAY);
    s.foragers[id].birth_minute = Minute(midnight - delta);
    let nat = nature_at(&s.config, &s.foragers[id], s.minute);
    set_nature(&mut s.foragers[id], nat, s.minute);
    let max_e = s.foragers[id].nature.reserve_max_kcal;
    if s.foragers[id].energy_kcal > max_e {
        s.foragers[id].energy_kcal = max_e;
    }
}

fn family(people: i32, minute: i64) -> ValleyState {
    family_in(no_deaths_config(people), minute)
}

fn family_in(config: ValleyConfig, minute: i64) -> ValleyState {
    let mut s = state_at(minute, config);
    let home = s.foragers[0].hearth;
    for id in 0..s.foragers.len() {
        let sex = if id == 0 {
            Sex::Female
        } else if id == 1 {
            Sex::Male
        } else {
            s.foragers[id].nature.sex
        };
        let (h, w, g) = match sex {
            Sex::Female => (
                s.config.woman_height_cm,
                s.config.woman_weight_kg,
                s.config.woman_grip_kg,
            ),
            Sex::Male => (
                s.config.man_height_cm,
                s.config.man_weight_kg,
                s.config.man_grip_kg,
            ),
        };
        let mut draw = s.foragers[id].nature.body_draw();
        draw.sex = sex;
        draw.adult_height_cm = h;
        draw.adult_weight_kg = w;
        draw.adult_grip_kg = g;
        let nat = valley_core::nature::derive_nature(&s.config, &draw);
        set_nature(&mut s.foragers[id], nat, s.minute);
        aged(&mut s, id, 25_000 + 2_000 * id as i32);
        s.foragers[id].position = home;
        s.foragers[id].hearth = home;
        s.foragers[id].store_at = home;
        s.foragers[id].energy_kcal = s.foragers[id].nature.reserve_max_kcal;
        s.foragers[id].water_deficit_ml = Ml::ZERO;
    }
    s.foragers[0].partner_id = Some(1);
    s.foragers[1].partner_id = Some(0);
    // Keep founders aligned to the exact conservation ledger after manual fixture edits.
    s.totals.initial_kcal = s
        .stocks
        .food_stock
        .iter()
        .map(|&v| i64::from(v))
        .sum::<i64>()
        + s.fish_kcal
        + s.foragers
            .iter()
            .map(|p| i64::from(p.energy_kcal.0))
            .sum::<i64>();
    s
}

fn spawn_child(s: &mut ValleyState, mother_id: usize, father_id: usize, milli: i32) -> usize {
    let prev_task = s.foragers[mother_id].task.take();
    let day = day_of(s.minute);
    s.foragers[mother_id].pregnancy = Some(valley_core::engine::Pregnancy { day, father_id });
    let born = deliver(s, mother_id, s.minute);
    s.foragers[mother_id].task = prev_task;
    let kid = born.forager_id;
    aged(s, kid, milli);
    s.foragers[kid].last_fed_minute = -1;
    kid
}

#[test]
fn ages_and_founder_birth_minutes_match_stream_across_year_lengths() {
    for dpy in [90, 365, 8] {
        let cfg = ValleyConfig {
            days_per_year: dpy,
            ..ValleyConfig::default().skilled()
        };
        let birth = Minute(-(2 * i64::from(dpy) + i64::from(dpy).div_euclid(4)) * MINUTES_PER_DAY);
        let expected =
            2_000 + (1_000 * (i64::from(dpy).div_euclid(4))).div_euclid(i64::from(dpy)) as i32;
        assert_eq!(age_milli(&cfg, birth, Minute::ZERO), expected);
        assert_eq!(age_years(expected), 2);
    }

    let s = create_valley(ValleyConfig::default().skilled()).expect("default valley");
    let expected_births = draw_birth_minutes(&s.config);
    let actual_births: Vec<Minute> = s.foragers.iter().map(|p| p.birth_minute).collect();
    assert_eq!(actual_births, expected_births);
    let (first, last) = s.config.founder_age_years;
    for p in &s.foragers {
        let years = age_years(age_milli(&s.config, p.birth_minute, Minute::ZERO));
        assert!(years >= first && years <= last);
    }
}

#[test]
fn growth_scales_child_body_and_enforces_range_limit() {
    let mut s = family(2, 10 * MINUTES_PER_DAY + 600);
    let kid = spawn_child(&mut s, 0, 1, 0);
    for years in [0, 5, 12] {
        aged(&mut s, kid, years * 1_000);
        let w = i64::from(s.config.growth_by_age.weight[years as usize].0);
        let adult_w = i64::from(s.foragers[kid].nature.adult_weight_kg.0);
        assert_eq!(
            s.foragers[kid].nature.weight_kg,
            Kg(((adult_w * w).div_euclid(1_000)).max(1) as i32)
        );
        assert_eq!(
            s.foragers[kid].nature.reserve_max_kcal,
            Kcal(((i64::from(s.config.reserve_max_kcal.0) * w).div_euclid(1_000)) as i32)
        );
        assert!(s.foragers[kid].nature.load_capacity_kg < s.foragers[0].nature.load_capacity_kg);
    }
    aged(&mut s, kid, 4_000);
    let home = s.foragers[kid].hearth;
    let far = PointCm::new(Cm(home.x.0 + 100_000), home.y);
    assert!(!in_range(&s.foragers[kid], far));
    assert!(in_range(&s.foragers[0], far));
}

#[test]
fn carrier_priority_and_non_walker_task_work() {
    let mut s = family(3, 10 * MINUTES_PER_DAY + 600);
    let baby = spawn_child(&mut s, 0, 1, 200);
    let aunt = 2;
    assert!(!can_walk(&s.config, &s.foragers[baby]));
    assert_eq!(
        carrier_of(&s.config, &s.foragers, &s.foragers[baby]),
        Some(0)
    );
    s.foragers[0].alive = false;
    assert_eq!(
        carrier_of(&s.config, &s.foragers, &s.foragers[baby]),
        Some(1)
    );
    s.foragers[1].alive = false;
    // Aunt 2 is unrelated founder -> no carrier.
    assert_eq!(carrier_of(&s.config, &s.foragers, &s.foragers[baby]), None);
    // Make person 2 the mother of mother 0 (grandmother of baby).
    s.foragers[0].mother_id = Some(aunt);
    // A relative carries them only once they have taken them in.
    assert_eq!(carrier_of(&s.config, &s.foragers, &s.foragers[baby]), None);
    s.foragers[baby].raised_by = Some(aunt);
    assert_eq!(
        carrier_of(&s.config, &s.foragers, &s.foragers[baby]),
        Some(aunt)
    );
    assert!(are_kin_foragers(
        &s.foragers,
        &s.foragers[baby],
        &s.foragers[aunt]
    ));
    assert_eq!(
        relatedness_of(&s.foragers, &s.foragers[baby], &s.foragers[aunt]),
        250
    );

    let view = s.local_view_of(baby, s.minute);
    assert_eq!(decide_task(&view).reason, ActionReason::WaitingToBeCarried);
}

#[test]
fn nursing_transfers_milk_and_water_conserving_both_ledgers() {
    let mut s = family(2, 10 * MINUTES_PER_DAY + 600);
    let baby = spawn_child(&mut s, 0, 1, 250);
    assert!(milk_only(&s.config, &s.foragers[baby], s.minute));
    s.foragers[baby].energy_kcal = Kcal(s.foragers[baby].nature.hungry_below_kcal.0 - 500);
    s.foragers[baby].hungry = true;
    s.foragers[baby].water_deficit_ml = Ml(400);
    s.foragers[baby].last_wake_minute = s.minute;
    s.foragers[baby].task = None;

    assert!(wants_feed(&s, &s.foragers[baby], s.minute));
    let e_before = s.foragers[0].energy_kcal.0 + s.foragers[baby].energy_kcal.0;
    let w_before = s.foragers[0].water_deficit_ml.0 + s.foragers[baby].water_deficit_ml.0;

    let now = s.minute;
    let (events, waiting) = feed_children(&mut s, 0, now);
    assert_eq!(events.len(), 1);
    assert_eq!(waiting, vec![baby]);
    assert!(events[0].kcal > Kcal::ZERO);
    assert!(events[0].water_ml > Ml::ZERO);
    assert_eq!(
        s.foragers[0].energy_kcal.0 + s.foragers[baby].energy_kcal.0,
        e_before
    );
    assert_eq!(
        s.foragers[0].water_deficit_ml.0 + s.foragers[baby].water_deficit_ml.0,
        w_before
    );
    assert_eq!(s.today.nursed_kcal, i64::from(events[0].kcal.0));
}

#[test]
fn conception_pregnancy_birth_and_parental_fire_warmth() {
    let mut s = family(2, 20 * MINUTES_PER_DAY);
    let preg_days = pregnancy_days(&s.config);
    let due_minute = Minute((20 + preg_days) * MINUTES_PER_DAY);
    s.foragers[0].pregnancy = Some(valley_core::engine::Pregnancy {
        day: 20,
        father_id: 1,
    });
    assert!(!birth_due(
        &s.config,
        &s.foragers[0],
        Minute(due_minute.0 - MINUTES_PER_DAY)
    ));
    assert!(birth_due(&s.config, &s.foragers[0], due_minute));

    let mom_before = s.foragers[0].energy_kcal;
    let now = s.minute;
    let born = deliver(&mut s, 0, now);
    assert_eq!(s.foragers[0].energy_kcal.0, mom_before.0 - born.kcal.0);
    assert_eq!(s.foragers[born.forager_id].energy_kcal, born.kcal);
    assert!(s.foragers[0].pregnancy.is_none());
    assert_eq!(s.foragers[born.forager_id].group_id, s.foragers[0].group_id);

    // Check ungrouped parental fire warmth sharing.
    let child_id = born.forager_id;
    s.foragers[0].group_id = None;
    s.foragers[child_id].group_id = None;
    s.foragers[0].warm = true;
    s.foragers[child_id].warm = false;
    assert!(fire_warms(&s.foragers, &s.groups, &s.foragers[child_id]));

    // Check conception blocked while nursing infant < amenorrhea_milli_years.
    s.foragers[0].energy_kcal = s.foragers[0].nature.fecund_reserve_kcal;
    s.foragers[child_id].last_fed_minute = s.minute.0 - 60;
    assert!(!can_conceive(&s, &s.foragers[0], s.minute));
    let _ = DependentChild {
        birth_minute: s.foragers[child_id].birth_minute,
        weight_kg: s.foragers[child_id].nature.weight_kg,
        work_per_mille: s.foragers[child_id].nature.work_per_mille,
    };
}

#[test]
fn non_kin_pair_but_kin_never_pair() {
    let mut s = family(2, 10 * MINUTES_PER_DAY + 600);
    s.foragers[0].partner_id = None;
    s.foragers[1].partner_id = None;
    let cap = s.config.ties_remembered as usize;
    let fam = s.config.pair_familiarity_minutes.0;
    put_tie(
        &mut s.foragers[0].ties,
        cap,
        1,
        Tie {
            familiarity: fam,
            ..NO_TIE
        },
    );
    put_tie(
        &mut s.foragers[1].ties,
        cap,
        0,
        Tie {
            familiarity: fam,
            ..NO_TIE
        },
    );
    let next = step_valley(&s, Minute(s.minute.0 + 1));
    assert_eq!(next.foragers[0].partner_id, Some(1));
    assert_eq!(next.foragers[1].partner_id, Some(0));
}

#[test]
fn interval_invariant_checker_accepts_valid_day_and_rejects_corrupted_events() {
    let mut s = family(2, 30 * MINUTES_PER_DAY + 600);
    let baby = spawn_child(&mut s, 0, 1, 250);
    let preg_days = pregnancy_days(&s.config);
    s.foragers[0].pregnancy = Some(valley_core::engine::Pregnancy {
        day: 30 - preg_days + 1,
        father_id: 1,
    });
    let updated = nature_at(&s.config, &s.foragers[0], s.minute);
    set_nature(&mut s.foragers[0], updated, s.minute);

    let before = clone_valley(&s);
    let after = step_valley(&s, Minute(31 * MINUTES_PER_DAY + 600));
    assert!(
        after
            .last_interval
            .iter()
            .any(|e| matches!(e, ValleyEvent::Born(_)))
    );
    assert!(
        after
            .last_interval
            .iter()
            .any(|e| matches!(e, ValleyEvent::Fed(_)))
    );
    assert_eq!(check_valley_invariants(&after), Ok(()));
    assert_eq!(check_interval_invariants(&before, &after), Ok(()));

    // Reject negative feed & wrong mother.
    let mut bad_feed = clone_valley(&after);
    for ev in &mut bad_feed.last_interval {
        if let ValleyEvent::Fed(f) = ev {
            f.kcal = Kcal(-5);
            f.mother_id = 1;
        }
    }
    let errs = check_interval_invariants(&before, &bad_feed).unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("impossible feed")));

    // Reject baby on milk eating solid food.
    let mut bad_eat = clone_valley(&after);
    for ev in &mut bad_eat.last_interval {
        if let ValleyEvent::TaskEnd(t) = ev
            && t.forager_id == baby
        {
            t.ate_kcal = Some(10);
        }
    }
    let errs = check_interval_invariants(&before, &bad_eat).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("a baby on milk ate"))
    );

    // Reject carried away from carrier's walk if a carried start exists.
    if after
        .last_interval
        .iter()
        .any(|e| matches!(e, ValleyEvent::TaskStart(t) if t.task.kind == TaskKind::Carried))
    {
        let mut bad_carried = clone_valley(&after);
        for ev in &mut bad_carried.last_interval {
            if let ValleyEvent::TaskStart(t) = ev
                && t.task.kind == TaskKind::Carried
            {
                t.task.route_id = Some(999_999);
            }
        }
        let errs = check_interval_invariants(&before, &bad_carried).unwrap_err();
        assert!(
            errs.iter()
                .any(|e| e.message.contains("carried away from their carrier's walk"))
        );
    }

    // Reject wrongly grown body.
    let mut bad_body = clone_valley(&after);
    bad_body.foragers[baby].nature.age_milli += 1_000;
    let errs = check_interval_invariants(&before, &bad_body).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("grown body differs"))
    );

    // Reject kin pairing, birth without pregnancy, bogus illness death.
    let mut bad_misc = clone_valley(&after);
    bad_misc
        .last_interval
        .push(ValleyEvent::Paired(valley_core::ties::PairedEvent {
            minute: Minute(after.minute.0 - 60),
            forager_id: 0,
            other_id: baby,
        }));
    bad_misc.last_interval.push(ValleyEvent::Death(DeathEvent {
        minute: Minute(31 * MINUTES_PER_DAY),
        forager_id: 1,
        second: 0,
        cause: DeathCause::Illness,
        draw: Some(1),
        age_milli: 27_000,
    }));
    let mut not_pregnant = clone_valley(&before);
    not_pregnant.foragers[0].pregnancy = None;
    let errs = check_interval_invariants(&not_pregnant, &bad_misc).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("impossible pairing"))
    );
    assert!(
        errs.iter()
            .any(|e| e.message.contains("birth with no pregnancy"))
    );
    assert!(
        errs.iter()
            .any(|e| e.message.contains("Wrong death minute or cause"))
    );
}

fn nuts(kcal: i32) -> Vec<FoodLot> {
    vec![FoodLot::new(FoodKind::Nuts, Kcal(kcal), Minute(0))]
}

/// Moves `initial_kcal` by hand-placed stores so the conservation ledger still balances.
fn rebalance(s: &mut ValleyState) {
    s.totals.initial_kcal = s
        .stocks
        .food_stock
        .iter()
        .map(|&v| i64::from(v))
        .sum::<i64>()
        + s.fish_kcal
        + s.foragers
            .iter()
            .map(|p| i64::from(p.energy_kcal.0) + carried_kcal(&p.carried) + carried_kcal(&p.store))
            .sum::<i64>();
}

#[test]
fn hungry_child_eats_from_a_parents_store_in_the_same_camp() {
    let mut s = family(2, 10 * MINUTES_PER_DAY + 600);
    let kid = spawn_child(&mut s, 0, 1, 4_000);
    s.foragers[kid].memory.own_knowledge().fill_all();
    s.foragers[1].store = nuts(50_000);
    s.foragers[kid].energy_kcal = Kcal(s.foragers[kid].nature.hungry_below_kcal.0 - 2_000);
    s.foragers[kid].hungry = true;
    rebalance(&mut s);
    let before = s.foragers[kid].energy_kcal;
    assert_eq!(
        decide_task(&s.local_view_of(kid, s.minute)).kind,
        TaskKind::EatStore
    );
    let next = step_valley(&s, Minute(s.minute.0 + 120));
    assert!(next.foragers[kid].energy_kcal > before);
    assert!(carried_kcal(&next.foragers[1].store) < 50_000);
    // Food must balance. The fixture ages a newborn without the skills of that age, so only that
    // mismatch may remain.
    for violation in check_valley_invariants(&next).err().unwrap_or_default() {
        assert!(
            violation.message.contains("differs from experience"),
            "{violation:?}"
        );
    }
}

#[test]
fn partners_in_one_camp_share_a_hearth_and_build_one_shelter() {
    let mut config = no_deaths_config(2);
    // There is no water on this land, so nobody gets thirsty for a day.
    config.thirst_body_per_mille = PerMille(80);
    config.urgent_thirst_body_per_mille = PerMille(90);
    let spring = run_day_of(&config, 1, i64::from(config.days_per_year) / 4);
    let mut s = family_in(config, spring * MINUTES_PER_DAY + 420);
    s.foragers[1].hearth.x.0 += 700;
    s.foragers[1].position = s.foragers[1].hearth;
    for person in &mut s.foragers {
        person.wood = Kg(40);
        teach(person, Skill::LeanTo);
    }
    s.totals.initial_wood += 80;
    let mut next = step_valley(&s, Minute(s.minute.0 + 1));
    assert_eq!(next.foragers[0].hearth, next.foragers[1].hearth);
    for _ in 0..12 {
        next = step_valley(&next, Minute(next.minute.0 + 60));
    }
    assert_eq!(next.huts.len(), 1);
    let hut = &next.huts[0];
    assert_eq!((hut.sleeps, hut.ties), (2, hut_ties(&next.config, 2)));
    assert_eq!([0, 1].map(|id| hut_over(&next, id)), [Some(0); 2]);
    assert_eq!(check_valley_invariants(&next), Ok(()));
}

#[test]
fn family_keeps_the_shelter_and_store_of_someone_who_dies() {
    let mut s = family(2, 10 * MINUTES_PER_DAY + 600);
    give_shelter(&mut s, 1, 2);
    s.foragers[1].store = nuts(9_000);
    s.foragers[1].energy_kcal = Kcal(0);
    rebalance(&mut s);
    let next = step_valley(&s, Minute(s.minute.0 + 1));
    assert!(!next.foragers[1].alive);
    assert_eq!(hut_over(&next, 0), Some(0));
    assert_eq!(next.huts[0].abandoned_minute, None);
    assert_eq!(carried_kcal(&next.foragers[0].store), 9_000);
    assert_eq!(check_valley_invariants(&next), Ok(()));
}

#[test]
fn starving_person_is_given_stored_food_but_a_peckish_one_is_not() {
    let given = |energy: i32| {
        let mut s = family(2, 10 * MINUTES_PER_DAY + 600);
        for id in 0..2 {
            s.foragers[id].partner_id = None;
            let other = 1 - id;
            let cap = s.config.ties_remembered as usize;
            let tie = Tie {
                familiarity: 5_000,
                ..NO_TIE
            };
            put_tie(&mut s.foragers[id].ties, cap, other, tie);
        }
        s.foragers[1].store = nuts(90_000);
        s.foragers[0].energy_kcal = Kcal(energy);
        s.foragers[0].hungry = true;
        rebalance(&mut s);
        let next = step_valley(&s, Minute(s.minute.0 + 1));
        90_000 - carried_kcal(&next.foragers[1].store)
    };
    assert!(given(8_000) > 0);
    assert_eq!(given(60_000), 0);
}

#[test]
fn child_too_young_to_walk_eats_at_home() {
    let mut s = family(2, 10 * MINUTES_PER_DAY + 600);
    let kid = spawn_child(&mut s, 0, 1, 1_500);
    assert!(!can_walk(&s.config, &s.foragers[kid]));
    s.foragers[0].store = nuts(50_000);
    s.foragers[kid].energy_kcal = Kcal(s.foragers[kid].nature.hungry_below_kcal.0 - 500);
    s.foragers[kid].hungry = true;
    assert_eq!(
        decide_task(&s.local_view_of(kid, s.minute)).kind,
        TaskKind::EatStore
    );
}

#[test]
fn outgoing_people_visit_another_camp_they_know() {
    let mut s = family(2, 30 * MINUTES_PER_DAY + 600);
    let mut other = s.groups[0].clone();
    other.id = s.groups.len();
    other.flag.x.0 += 50_000;
    let there = other.flag;
    s.groups.push(other);
    let id = 1;
    let wood = s.foragers[id].nature.wood_stock_target;
    s.foragers[id].wood = wood;
    // Nothing lies about in camp to clear away first.
    for person in &mut s.foragers {
        person.stacked = person.wood;
    }
    s.foragers[id].short_of_wood = false;
    s.foragers[id].store = nuts(5_000_000);
    s.foragers[id].memory.known_flags.push(s.groups.len() - 1);
    s.foragers[id].nature.traits.extraversion = -2_000;
    let choice = decide_task(&s.local_view_of(id, s.minute));
    assert_ne!(choice.reason, ActionReason::Visiting);
    s.foragers[id].nature.traits.extraversion = 1_000;
    let choice = decide_task(&s.local_view_of(id, s.minute));
    assert_eq!(choice.reason, ActionReason::Visiting);
    assert_eq!(choice.target, Some(there));
    // Having just been on a visit, they leave it for a while.
    s.foragers[id].visit_minute = s.minute.0 - 60;
    let choice = decide_task(&s.local_view_of(id, s.minute));
    assert_ne!(choice.reason, ActionReason::Visiting);
}

/// Parents 0 and 1 at home with a five-year-old who has `share` percent of a full reserve.
fn hungry_child(share: i32) -> (ValleyState, usize) {
    let mut s = family(2, 10 * 60);
    let child = spawn_child(&mut s, 0, 1, 5_000);
    let full = s.foragers[child].nature.reserve_max_kcal.0;
    s.foragers[child].energy_kcal = Kcal(full * share / 100);
    s.foragers[child].hungry = true;
    (s, child)
}

#[test]
fn a_parent_hands_food_to_a_hungrier_child_before_eating() {
    let (mut s, child) = hungry_child(20);
    let full = s.foragers[0].nature.reserve_max_kcal.0;
    s.foragers[0].energy_kcal = Kcal(full * 9 / 10);
    s.foragers[0].hungry = true;
    s.foragers[0].carried = vec![FoodLot::new(FoodKind::Berries, Kcal(1_500), s.minute)];
    // Years of meals are no debt, and having been asked today is no reason to refuse.
    let owed = Tie {
        credit: 1_000_000,
        ..NO_TIE
    };
    put_tie(&mut s.foragers[0].ties, 150, child, owed);
    let asked = Tie {
        asked_day: Some(day_of(s.minute)),
        ..NO_TIE
    };
    put_tie(&mut s.foragers[child].ties, 150, 0, asked);
    rebalance(&mut s);
    let before = s.foragers[child].energy_kcal.0;
    let next = step_valley(&s, Minute(s.minute.0 + 5));
    assert!(next.foragers[child].energy_kcal.0 > before + 1_300);
    assert!(next.foragers[0].energy_kcal.0 <= full * 9 / 10);
    assert_eq!(next.foragers[0].ties[&child].credit, 1_000_000);
}

#[test]
fn a_hungry_parent_shares_a_meal_with_a_child_as_hungry_as_they_are() {
    // One who is worse off than the child, and one who is starving beside a starving child.
    for (parents, childs) in [(50, 60), (12, 20)] {
        let (mut s, child) = hungry_child(childs);
        let full = s.foragers[0].nature.reserve_max_kcal.0;
        s.foragers[0].energy_kcal = Kcal(full * parents / 100);
        s.foragers[0].hungry = true;
        s.foragers[0].carried = vec![FoodLot::new(FoodKind::Berries, Kcal(1_500), s.minute)];
        assert!(!s.family_need(0, s.minute).1);
        rebalance(&mut s);
        let age = age_milli(&s.config, s.foragers[child].birth_minute, s.minute);
        let need = i64::from(day_need(&s.config, s.foragers[child].nature.weight_kg, age).0);
        let day = need + day_kcal(&s.config, s.foragers[0].nature.weight_kg);
        let part = (1_500 * need / day) as i32;
        let before = [0, child].map(|id| s.foragers[id].energy_kcal.0);
        let next = step_valley(&s, Minute(s.minute.0 + 5));
        let gained = |k: usize, id: usize| next.foragers[id].energy_kcal.0 - before[k];
        // Less what they burned in those five minutes.
        let (childs, theirs) = (gained(1, child), gained(0, 0));
        assert!((part - 20..=part).contains(&childs), "{childs} of {part}");
        let rest = 1_500 - part;
        assert!((rest - 40..=rest).contains(&theirs), "{theirs} of {rest}");
    }
}

#[test]
fn a_parent_forages_for_a_thin_child_and_takes_the_food_home() {
    let (mut s, child) = hungry_child(20);
    s.foragers[0].energy_kcal = Kcal(s.foragers[0].nature.reserve_max_kcal.0 * 9 / 10);
    s.foragers[0].hungry = true;
    let age = age_milli(&s.config, s.foragers[child].birth_minute, s.minute);
    let need = day_need(&s.config, s.foragers[child].nature.weight_kg, age).0;
    let (food, thin) = s.family_need(0, s.minute);
    assert!(thin);
    // A day's food and as much again to make up what is missing.
    assert_eq!(food, i64::from(need) * 2);

    let away = PointCm::new(
        Cm(s.foragers[0].hearth.x.0 + 20_000),
        s.foragers[0].hearth.y,
    );
    s.foragers[0].position = away;
    s.foragers[0].carried = nuts(need * 2);
    let choice = decide_task(&s.local_view_of(0, s.minute));
    assert_eq!(choice.reason, ActionReason::TakingFoodHomeToTheFamily);
    assert_eq!(choice.target, Some(s.foragers[0].hearth));
}

#[test]
fn a_child_too_small_to_wade_is_carried_when_their_home_moves() {
    let mut s = family(2, 10 * 60);
    let child = spawn_child(&mut s, 0, 1, 3_750);
    s.foragers[0].alive = false;
    s.foragers[1].partner_id = None;
    s.foragers[1].memory.own_knowledge().fill_all();
    assert!(can_walk(&s.config, &s.foragers[child]));
    assert_eq!(wades(&s.foragers[child].nature), LAND);
    let old = s.foragers[1].hearth;
    for id in [1, child] {
        s.foragers[id].settled = true;
    }
    s.foragers[1].move_to = Some(MovePlan {
        proposer: 1,
        day: day_of(s.minute),
        group_id: None,
        flag: PointCm::new(Cm(old.x.0 + 20_000), old.y),
        host: None,
    });
    let mut carried = false;
    while s.foragers[1].hearth == old || s.foragers[1].on_the_move {
        assert!(s.minute.0 < 12 * 60, "the father has not arrived");
        s = step_valley(&s, Minute(s.minute.0 + 1));
        carried |= (s.foragers[child].task.as_ref()).is_some_and(|t| t.kind == TaskKind::Carried);
    }
    assert!(distance(s.foragers[1].hearth, old).0 > 10_000);
    assert!(carried, "the child went on foot");
    assert_eq!(s.foragers[child].position, s.foragers[1].hearth);
}

#[test]
fn a_father_takes_a_thirsty_motherless_toddler_to_water() {
    let with_water = ValleyConfig {
        founders: 2,
        scattered: false,
        ..ValleyConfig::default().skilled()
    };
    let mut s = family_in(with_water, 10 * 60);
    let child = spawn_child(&mut s, 0, 1, 1_500);
    s.foragers[child].water_deficit_ml = Ml(500);
    s.foragers[child].thirsty = true;
    s.foragers[1].memory.own_knowledge().fill_all();
    for bank in s.nav.access_banks.clone() {
        s.foragers[1].memory.known_banks.learn_in(&s.nav, bank);
    }
    let shore = s.nav.access_banks[0].point;
    for id in 0..s.foragers.len() {
        s.foragers[id].position = shore;
        s.foragers[id].hearth = shore;
    }
    let goes = |s: &ValleyState| {
        let reason = decide_task(&s.local_view_of(1, s.minute)).reason;
        matches!(reason, ActionReason::SeekingWater | ActionReason::Drinking)
    };
    assert!(!goes(&s), "a nursing mother gives the child milk");
    s.foragers[0].alive = false;
    assert!(goes(&s));
}

#[test]
fn a_father_fetches_a_toddler_left_where_their_mother_died() {
    let mut s = family(2, 10 * 60);
    let child = spawn_child(&mut s, 0, 1, 1_500);
    let spot = PointCm::new(
        Cm(s.foragers[1].hearth.x.0 + 10_000),
        s.foragers[1].hearth.y,
    );
    s.foragers[1].memory.own_knowledge().fill_all();
    s.foragers[child].position = spot;
    s.foragers[0].alive = false;
    let choice = decide_task(&s.local_view_of(1, s.minute));
    assert_eq!(choice.target, Some(spot));
}

#[test]
fn a_fed_parent_gathers_for_the_family_and_leaves_the_store_alone() {
    let mut s = family(2, 45 * MINUTES_PER_DAY + 600);
    let child = spawn_child(&mut s, 0, 1, 5_000);
    for id in [0, 1, child] {
        s.foragers[id].memory.own_knowledge().fill_all();
        s.foragers[id].energy_kcal = s.foragers[id].nature.reserve_max_kcal;
        s.foragers[id].hungry = false;
        // Wood enough, stacked, so that nothing else comes first.
        s.foragers[id].wood = s.foragers[id].nature.wood_stock_target;
        s.foragers[id].stacked = s.foragers[id].wood;
        s.foragers[id].short_of_wood = false;
    }
    // They have been around, and know where the bushes are.
    for patch in 0..s.foragers[0].memory.known_patches.len() {
        s.foragers[0].memory.learn_patch(&s.layout.places, patch);
    }
    let (day, _) = s.family_need(0, s.minute);
    assert!(day > 0);
    // Too little for three days, so there is food to get for the child.
    let holder = s.foragers[0].household;
    s.foragers[holder].store = nuts(day as i32);
    s.foragers[holder].store_at = s.foragers[holder].hearth;
    rebalance(&mut s);
    let choice = decide_task(&s.local_view_of(0, s.minute));
    assert_ne!(choice.kind, TaskKind::EatStore, "{:?}", choice.reason);
    assert!(
        matches!(
            choice.reason,
            ActionReason::GatheringFoodForTheFamily
                | ActionReason::GatheringNuts
                | ActionReason::DiggingRoots
        ),
        "{:?} {:?}",
        choice.kind,
        choice.reason
    );
}

#[test]
fn a_parent_does_not_go_back_for_a_bite_they_ate_on_the_way() {
    let s = family(2, 10 * 60);
    let mut parent = s.foragers[0].clone();
    parent.energy_kcal = parent.nature.satiation_kcal;
    parent.carried = nuts(950);
    assert_eq!(family_food_need(&parent, 1_000), 0);
    parent.carried = nuts(400);
    assert_eq!(family_food_need(&parent, 1_000), 1_000);
}

#[test]
fn a_parent_with_a_days_food_at_home_eats_too() {
    let (mut s, _) = hungry_child(20);
    s.foragers[0].energy_kcal = Kcal(s.foragers[0].nature.reserve_max_kcal.0 * 9 / 10);
    assert!(s.family_need(0, s.minute).1);
    s.foragers[1].store = nuts(50_000);
    assert!(!s.family_need(0, s.minute).1);
}

#[test]
fn a_starving_parent_eats_first() {
    let (mut s, _) = hungry_child(20);
    s.foragers[0].energy_kcal = Kcal(s.foragers[0].nature.reserve_max_kcal.0 / 4);
    s.foragers[1].energy_kcal = Kcal(s.foragers[1].nature.reserve_max_kcal.0 / 2);
    assert!(!s.family_need(0, s.minute).1);
    assert!(s.family_need(1, s.minute).1);
}

#[test]
fn an_orphan_is_fed_by_the_campmate_who_took_them_in() {
    let mut s = family(4, 10 * 60);
    let child = spawn_child(&mut s, 0, 1, 5_000);
    for id in 0..s.foragers.len() {
        s.foragers[id].group_id = Some(0);
    }
    assert_eq!(s.provided_children(0, s.minute), [child]);
    assert!(s.provided_children(3, s.minute).is_empty());
    for parent in [0, 1] {
        s.foragers[parent].alive = false;
    }
    assert!(s.provided_children(3, s.minute).is_empty());
    s.foragers[child].raised_by = Some(3);
    assert_eq!(s.provided_children(3, s.minute), [child]);
    assert!(s.provided_children(2, s.minute).is_empty());

    // They eat from that person's store as they did from their parents'.
    s.foragers[3].store = nuts(50_000);
    s.foragers[child].memory.own_knowledge().fill_all();
    s.foragers[child].energy_kcal = Kcal(s.foragers[child].nature.hungry_below_kcal.0 - 2_000);
    s.foragers[child].hungry = true;
    assert_eq!(
        decide_task(&s.local_view_of(child, s.minute)).kind,
        TaskKind::EatStore
    );
}

#[test]
fn a_child_at_the_far_edge_of_a_patch_does_not_work_out_of_range() {
    let mut s = family(2, 10 * 60);
    let child = spawn_child(&mut s, 0, 1, 5_000);
    let places = &s.layout.places;
    let id = (0..places.x.len())
        .find(|&id| places.kind[id] == PlaceKind::WoodStand)
        .expect("a wood stand");
    let middle = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
    let edge = PointCm::new(Cm(middle.x.0 + 1_000), middle.y);
    assert!(places.is_at(edge, id));
    let range = s.foragers[child]
        .nature
        .range_cm
        .expect("a child's range")
        .0;
    s.foragers[child].hearth = PointCm::new(Cm(middle.x.0 - range + 500), middle.y);
    s.foragers[child].position = edge;
    s.foragers[child].memory.own_knowledge().fill_all();
    let patch = s.layout.places.patch[id] as usize;
    s.foragers[child]
        .memory
        .learn_patch(&s.layout.places, patch);
    s.foragers[child].trip_wood = Kg(1);
    assert!(in_range(&s.foragers[child], middle));
    assert!(!in_range(&s.foragers[child], edge));
    let gathers =
        |s: &ValleyState| decide_task(&s.local_view_of(child, s.minute)).kind == TaskKind::Gather;
    assert!(!gathers(&s));
    // A step back into range, still at the same patch, and the child gathers.
    s.foragers[child].position = middle;
    assert!(gathers(&s));
}
