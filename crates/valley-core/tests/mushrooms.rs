//! Mushrooms come up in the woods in autumn. Some make people ill, and which ones has to be learned.

use crate::common::forget;
use crate::shared_land::create_valley;
use valley_core::calendar::arrival_day;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyEvent, ValleyState};
use valley_core::food::{FoodKind, FoodLot, keeps_hours};
use valley_core::layout::generate_layout;
use valley_core::lore::Skill;
use valley_core::mushrooms::{eat_mushrooms, picks_here, risk_per_hour};
use valley_core::places::{PlaceStocks, regrow_places};
use valley_core::units::{Cm, Kcal, MINUTES_PER_DAY, Minute};
use valley_core::view::PlaceKind;

fn moraine() -> ValleyConfig {
    ValleyConfig::default().sized(Cm(200_000))
}

#[test]
fn mushrooms_come_up_in_autumn_and_rot_within_weeks() {
    let config = moraine();
    let places = generate_layout(&config).expect("layout").places;
    let patches: Vec<usize> = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::Mushrooms)
        .collect();
    let harmful = patches.iter().filter(|&&id| places.is_harmful(id)).count();
    assert!((20..=40).contains(&(harmful * 100 / patches.len())));
    let mut stocks = PlaceStocks::untouched(&config, &places);
    let days: Vec<i64> = (0..90)
        .map(|day| {
            regrow_places(
                &config,
                &places,
                &mut stocks,
                Minute((day - arrival_day(&config)) * MINUTES_PER_DAY),
                None,
            );
            patches
                .iter()
                .map(|&id| i64::from(stocks.food_stock[id]))
                .sum()
        })
        .collect();
    let most = (0..90).max_by_key(|&d| days[d]).unwrap();
    assert!((36..=56).contains(&most), "most on day {most}");
    assert_eq!(
        days[..34].iter().sum::<i64>() + days[75..].iter().sum::<i64>(),
        0
    );
}

fn valley() -> ValleyState {
    create_valley(ValleyConfig::default().skilled()).expect("create valley")
}

/// Whoever knows them leaves the bad ones, and nobody else can tell.
#[test]
fn only_who_knows_them_can_tell_the_bad_ones() {
    let mut s = valley();
    let places = std::sync::Arc::clone(&s.layout.places);
    let of = |bad: bool| {
        (0..places.count)
            .find(|&id| places.kind[id] == PlaceKind::Mushrooms && places.is_harmful(id) == bad)
            .unwrap()
    };
    let p = &mut s.foragers[0];
    assert!(picks_here(&places, p, of(false)) && !picks_here(&places, p, of(true)));
    assert_eq!(risk_per_hour(&s.config, p), 0);
    forget(p, Skill::Mushrooms);
    assert!(picks_here(&places, p, of(false)) && picks_here(&places, p, of(true)));
    assert!(risk_per_hour(&s.config, p) > 0);
}

/// The bad ones bring no food, a day in bed, and now and then death.
#[test]
fn bad_mushrooms_make_people_ill_and_kill_a_few() {
    let s = valley();
    let (mut ill, mut dead) = (0, 0);
    for minute in 0..2_000 {
        let mut s = s.clone();
        forget(&mut s.foragers[0], Skill::Mushrooms);
        let now = Minute(s.minute.0 + minute);
        let eaten = [FoodLot::new(FoodKind::BadMushrooms, Kcal(300), now)];
        let mut news = Vec::new();
        let died = eat_mushrooms(&mut s, 0, &eaten, now, &mut news);
        assert!(
            news.iter()
                .any(|e| matches!(e, ValleyEvent::FellIll(e) if e.forager_id == 0))
        );
        ill += i32::from(s.foragers[0].ill_until.is_some_and(|until| until > now));
        dead += i32::from(died);
    }
    assert_eq!(ill, 2_000);
    assert!((5..=80).contains(&dead), "{dead} of 2,000 died");
    let mut s = s;
    let now = s.minute;
    let good = [FoodLot::new(FoodKind::Mushrooms, Kcal(300), now)];
    assert!(!eat_mushrooms(&mut s, 0, &good, now, &mut Vec::new()));
    assert_eq!(s.foragers[0].ill_until, None);
}

/// Being ill once makes people warier than a year of good meals.
#[test]
fn whoever_was_ill_trusts_them_less() {
    let mut s = valley();
    let config = s.config.clone();
    let p = &mut s.foragers[0];
    forget(p, Skill::Mushrooms);
    let first = risk_per_hour(&config, p);
    p.mushrooms.meals = 10;
    let used_to_them = risk_per_hour(&config, p);
    p.mushrooms.ills = 2;
    let after = risk_per_hour(&config, p);
    assert!(
        used_to_them < first && first < after,
        "{used_to_them} {first} {after}"
    );
}

#[test]
fn mushrooms_keep_two_days() {
    let config = ValleyConfig::default();
    for food in [FoodKind::Mushrooms, FoodKind::BadMushrooms] {
        assert!(food.is_ready() && !food.keeps());
        assert_eq!(
            keeps_hours(&config, &FoodLot::new(food, Kcal(1), Minute(0))),
            48
        );
    }
}
