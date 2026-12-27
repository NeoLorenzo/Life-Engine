//! Oaks among the broad-leaved trees drop acorns in autumn, few in most years and many in some.
//! They are bitter until somebody has pounded them and left them in water for days.

use crate::roots::{balance, digger, hours};
use valley_core::bank_search::knows_bank_within;
use valley_core::calendar::arrival_day;
use valley_core::config::ValleyConfig;
use valley_core::engine::ValleyState;
use valley_core::food::{FoodKind, FoodLot, keeps_hours, raw_kcal, ready_kcal};
use valley_core::layout::generate_layout;
use valley_core::lore::{Skill, SkillSet};
use valley_core::places::{
    CropClass, PlaceStocks, TreeKind, harvest_of, laden_bush, regrow_places,
};
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PointCm};
use valley_core::view::PlaceKind;

fn moraine() -> ValleyConfig {
    ValleyConfig::default().sized(Cm(200_000))
}

#[test]
fn oaks_are_some_of_the_broad_leaved_trees_and_there_is_an_acorn_ground_under_each() {
    let config = moraine();
    let places = generate_layout(&config).expect("layout").places;
    let oaks: Vec<usize> = places.trees().filter(|&t| places.is_oak(t)).collect();
    let hectares = i64::from(config.valley_size_cm.0 / 10_000).pow(2);
    let each = oaks.len() as i64 * 10 / hectares;
    assert!(
        (15..=80).contains(&each),
        "{each} tenths of an oak a hectare"
    );
    let grounds: Vec<PointCm> = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::Oak)
        .flat_map(|id| places.plants(id))
        .map(|plant| places.plant_point(plant))
        .collect();
    assert_eq!(grounds.len(), oaks.len());
    for tree in oaks {
        assert_eq!(places.tree_kind(tree), TreeKind::Broadleaf);
        assert!(grounds.contains(&places.plant_point(tree)));
    }
}

/// Midnight of a day of a year. A run begins on the day people arrive, not on the first of a year.
fn day_in(config: &ValleyConfig, year: i64, day: i64) -> Minute {
    let days = year * i64::from(config.days_per_year) + day;
    Minute((days - arrival_day(config)) * MINUTES_PER_DAY)
}

/// Acorns lying under all oaks at the end of each day of a year.
fn through_a_year(year: i64) -> Vec<i64> {
    let config = moraine();
    let places = generate_layout(&config).expect("layout").places;
    let mut stocks = PlaceStocks::untouched(&config, &places);
    let dpy = i64::from(config.days_per_year);
    (0..dpy)
        .map(|day| {
            let minute = day_in(&config, year, day);
            regrow_places(&config, &places, &mut stocks, minute, None);
            (0..places.count)
                .filter(|&id| places.kind[id] == PlaceKind::Oak)
                .map(|id| i64::from(stocks.food_stock[id]))
                .sum()
        })
        .collect()
}

#[test]
fn acorns_fall_in_autumn_and_are_gone_by_spring() {
    let config = moraine();
    let good = (0..40)
        .find(|&y| harvest_of(&config, y).acorns == CropClass::Good)
        .expect("a good year comes");
    let days = through_a_year(good);
    let most = (0..days.len()).max_by_key(|&d| days[d]).unwrap();
    assert!((45..=62).contains(&most), "most on day {most}");
    assert_eq!(days[..40].iter().sum::<i64>(), 0);
    assert!(days[89] * 10 < days[most]);
}

/// The rate of picking is the one of a full plant, so there has to be a day on which it is full.
#[test]
fn the_ground_is_full_of_acorns_and_mushrooms_on_the_best_day_of_a_good_year() {
    for days_per_year in [90, 365] {
        let config = ValleyConfig {
            days_per_year,
            ..moraine()
        };
        let places = generate_layout(&config).expect("layout").places;
        for kind in [PlaceKind::Oak, PlaceKind::Mushrooms] {
            let good = (0..60)
                .find(|&y| {
                    let harvest = harvest_of(&config, y);
                    let class = match kind {
                        PlaceKind::Oak => harvest.acorns,
                        _ => harvest.mushrooms,
                    };
                    class == CropClass::Good
                })
                .expect("a good year comes");
            let id = (0..places.count)
                .find(|&id| places.kind[id] == kind)
                .unwrap();
            let mut stocks = PlaceStocks::untouched(&config, &places);
            let most = (0..i64::from(days_per_year)).map(|day| {
                let minute = day_in(&config, good, day);
                regrow_places(&config, &places, &mut stocks, minute, None);
                stocks.food_stock[id]
            });
            let laden = laden_bush(&config, kind) * i64::from(places.plant_count(id));
            let share = 100_000 * i64::from(most.max().unwrap()) / laden;
            assert!((90..=100).contains(&share), "{kind:?}: {share}% full");
        }
    }
}

#[test]
fn some_years_have_hardly_any_acorns() {
    let config = moraine();
    let of = |class| {
        let year = (0..40).find(|&y| harvest_of(&config, y).acorns == class);
        through_a_year(year.expect("such a year comes"))
            .into_iter()
            .max()
            .unwrap()
    };
    let (poor, normal, good) = (
        of(CropClass::Poor),
        of(CropClass::Normal),
        of(CropClass::Good),
    );
    assert!(
        poor * 5 < normal && normal * 2 < good,
        "{poor} {normal} {good}"
    );
}

#[test]
fn a_felled_oak_bears_no_more() {
    let config = moraine();
    let places = generate_layout(&config).expect("layout").places;
    let mut stocks = PlaceStocks::untouched(&config, &places);
    let tree = places.trees().find(|&t| places.is_oak(t)).unwrap();
    let ground = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::Oak)
        .flat_map(|id| places.plants(id))
        .find(|&p| places.plant_point(p) == places.plant_point(tree))
        .unwrap();
    let dpy = i64::from(config.days_per_year);
    let good = (0..40)
        .find(|&y| harvest_of(&config, y).acorns == CropClass::Good)
        .unwrap();
    let stand = places.place_of(tree);
    let mut before = 0;
    for day in 0..dpy {
        let minute = day_in(&config, good, day);
        regrow_places(&config, &places, &mut stocks, minute, None);
        let now = stocks.food[ground];
        if day == 50 {
            assert!(now > before && before > 0, "acorns are falling");
            // The nearest tree to where someone stands is the one they cut.
            let cut = stocks.cut_log(&config, &places, stand, places.plant_point(tree), minute);
            assert_eq!(cut.map(|c| (c.tree, c.felled)), Some((tree, true)));
        } else if day > 50 {
            assert!(now <= before, "{before} to {now} under a felled oak");
        }
        before = now;
    }
    assert!(stocks.mismatches(&config, &places).is_empty());
}

/// Nobody is born with it, and nobody bothers with acorns without it.
#[test]
fn acorns_are_no_food_until_they_have_lain_in_water() {
    assert!(!SkillSet::of(&[Skill::Fire]).has(Skill::Leaching));
    let config = ValleyConfig::default();
    assert!(!FoodKind::Acorns.is_ready() && !FoodKind::Acorns.keeps());
    assert!(FoodKind::SweetAcorns.is_ready() && FoodKind::SweetAcorns.keeps());
    let bitter = [FoodLot::new(FoodKind::Acorns, Kcal(1), Minute(0))];
    assert_eq!(raw_kcal(&bitter) + ready_kcal(&bitter), 0);
    // Fire does not help.
    assert_eq!(FoodKind::Acorns.cooked(), FoodKind::Acorns);
    let sweet = FoodLot::new(FoodKind::SweetAcorns, Kcal(1), Minute(0));
    let dried = FoodLot::new(FoodKind::DriedFish, Kcal(1), Minute(0));
    assert_eq!(keeps_hours(&config, &sweet), keeps_hours(&config, &dried));
}

/// A fed person in October with acorns under every oak and nothing else on the bushes.
fn in_october(skills: &[Skill]) -> ValleyState {
    let mut s = digger(610, skills);
    let places = std::sync::Arc::clone(&s.layout.places);
    for id in 0..places.count {
        if places.kind[id] == PlaceKind::Oak {
            s.stocks
                .set_food(&places, id, places.capacity(&s.config, id));
        }
    }
    let p = &mut s.foragers[0];
    p.energy_kcal = p.nature.satiation_kcal;
    p.hungry = false;
    p.wood = Kg(300);
    p.store.clear();
    balance(&mut s);
    s
}

/// They gather them for the winter, pound and rinse them by the water, and only then take them home.
#[test]
fn who_knows_how_puts_acorns_by_for_the_winter() {
    let (mut gathered, mut leached) = (false, false);
    let end = hours(in_october(&[Skill::Leaching]), 38, |s| {
        let p = &s.foragers[0];
        assert!(p.store.iter().all(|lot| lot.food != FoodKind::Acorns));
        let Some(task) = &p.task else { return };
        gathered |= task.kind == TaskKind::Store && task.reason == ActionReason::GatheringAcorns;
        if task.kind == TaskKind::Leach {
            leached = true;
            let reach = s.config.reach_cm;
            let banks = &p.memory.known_banks;
            assert!(knows_bank_within(&s.nav, banks, p.position, reach));
        }
    });
    assert!(
        gathered && leached,
        "gathered {gathered}, leached {leached}"
    );
    let store = &end.foragers[0].store;
    assert!(
        store.iter().any(|lot| lot.food == FoodKind::SweetAcorns),
        "{store:?}"
    );
}

/// Nothing hangs on the bushes, and acorns lie under every oak.
#[test]
fn the_hungry_who_know_how_live_on_acorns_too() {
    let mut start = in_october(&[Skill::Leaching]);
    let p = &mut start.foragers[0];
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 * 9 / 10);
    p.hungry = true;
    balance(&mut start);
    let (mut gathered, mut eaten) = (false, false);
    hours(start, 38, |s| {
        let task = s.foragers[0].task.as_ref().map(|task| task.reason);
        gathered |= task == Some(ActionReason::GatheringAcorns) && s.foragers[0].hungry;
        eaten |= s.today.eaten.eaten_acorns_kcal > 0;
    });
    assert!(gathered, "nobody bent down for them");
    assert!(eaten, "and ate none");
}

#[test]
fn who_does_not_know_how_leaves_acorns_lying() {
    let mut start = in_october(&[]);
    start.config.skill_rules[Skill::Leaching as usize].idea_per_million = 0;
    hours(start, 38, |s| {
        let p = &s.foragers[0];
        assert!(p.carried.iter().all(|lot| lot.food != FoodKind::Acorns));
        let task = p.task.as_ref().map(|task| task.reason);
        assert_ne!(task, Some(ActionReason::GatheringAcorns));
    });
}

#[test]
fn whoever_passes_oaks_with_acorns_under_them_may_think_of_it() {
    let mut start = in_october(&[]);
    start.config.skill_rules[Skill::Leaching as usize].idea_per_million = 1_000_000;
    let end = hours(start, 14, |_| {});
    assert!(end.foragers[0].knows(Skill::Leaching));
}
