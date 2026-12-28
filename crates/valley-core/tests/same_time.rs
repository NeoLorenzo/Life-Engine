//! Ratios of time that must not change with the length of the year. What each stands for, and why
//! these, is in `docs/DELTA_SPEC_SAME_TIME.md`.

use crate::shared_land::create_valley;
use valley_core::calendar::{arrival_day, is_warm_half, window_days};
use valley_core::config::ValleyConfig;
use valley_core::engine::ValleyState;
use valley_core::fish::{FishStock, grow_lake, lake_capacity};
use valley_core::food::{FoodKind, shelf_life_of};
use valley_core::huts::{Tier, stand_days};
use valley_core::outside::OutsideRules;
use valley_core::places::{PlaceStocks, harvest_of, regrow_places};
use valley_core::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};
use valley_core::view::PlaceKind;

const YEARS: [i32; 3] = [90, 180, 365];

fn small(days_per_year: i32) -> ValleyState {
    create_valley(ValleyConfig {
        days_per_year,
        founders: 1,
        ..ValleyConfig::flat_land()
    })
    .expect("flat valley")
}

fn day_at(day: i64) -> Minute {
    Minute(day * MINUTES_PER_DAY)
}

/// Whether all of `found`, one for each of [`YEARS`], are within `percent` of the last.
fn alike(what: &str, found: &[i64], percent: i64) {
    let last = found[found.len() - 1];
    assert!(last > 0, "{what}: nothing to compare in {found:?}");
    for &one in found {
        assert!(
            (one - last).abs() * 100 <= last * percent,
            "{what} for {YEARS:?} days a year: {found:?}"
        );
    }
}

/// A valley with one lake of 10 hectares.
fn by_a_lake(days_per_year: i32) -> ValleyState {
    let mut state = small(days_per_year);
    let capacity = lake_capacity(&state.config, 100_000).expect("a small lake");
    state.fish = vec![FishStock {
        body_id: 0,
        capacity,
        stock: capacity,
        remainder: 0,
        grown: 0,
        caught: 0,
    }];
    state
}

/// Thousandths of a year until the lake has gone from `from` to `to` per mille of what it can hold
/// when people take `kcal` a day.
fn milli_years(state: &mut ValleyState, (from, to): (i64, i64), kcal: i64) -> i64 {
    let full = state.fish[0].capacity;
    state.fish[0].stock = full * from / 1_000;
    let goal = full * to / 1_000;
    let year = i64::from(state.config.days_per_year);
    for day in 1..60 * year {
        grow_lake(&state.config, &mut state.fish[0], day_at(day));
        state.fish[0].stock -= kcal.min(state.fish[0].stock);
        if (state.fish[0].stock - goal) * (to - from).signum() >= 0 {
            return day * 1_000 / year;
        }
    }
    panic!("the lake never got to {to} per mille")
}

#[test]
fn a_lake_is_fished_down_and_recovers_in_as_many_years() {
    // Food for three people each day, where the lake can give about two for ever.
    let down = YEARS.map(|y| milli_years(&mut by_a_lake(y), (1_000, 300), 3_000));
    alike("years to fish a lake down", &down, 3);
    let back = YEARS.map(|y| milli_years(&mut by_a_lake(y), (100, 500), 0));
    alike("years for a lake to recover", &back, 2);
    // The logarithm of nine over 40% a year.
    assert!((back[0] - 5_490).abs() < 150, "{back:?}");
}

#[test]
fn a_lake_gives_as_much_for_ever_for_each_day() {
    let most = YEARS.map(|y| {
        let mut state = by_a_lake(y);
        state.fish[0].stock = state.fish[0].capacity / 2;
        let grown: i64 = (1..=i64::from(y))
            .map(|day| {
                let before = state.fish[0].stock;
                grow_lake(&state.config, &mut state.fish[0], day_at(day));
                std::mem::replace(&mut state.fish[0].stock, before) - before
            })
            .sum();
        grown / i64::from(y)
    });
    alike("fish a lake can give each day", &most, 2);
}

/// Per mille of the nuts that fell which still lie on the ground when the harvest ends and at the
/// next spring, if nobody takes any.
fn nuts_left(days_per_year: i32) -> (i64, i64) {
    let state = small(days_per_year);
    let (config, places) = (&state.config, &state.layout.places);
    let mut stocks = PlaceStocks::untouched(config, places);
    let year = i64::from(days_per_year);
    let spring = year - arrival_day(config);
    let (_, last) = window_days(days_per_year, config.nut_season);
    let (mut fell, mut at_end) = (0, 0);
    let held = |stocks: &PlaceStocks| -> i64 {
        (0..places.count)
            .filter(|&id| places.kind[id] == PlaceKind::HazelThicket)
            .map(|id| i64::from(stocks.food_stock[id]))
            .sum()
    };
    for day in 0..year {
        fell += regrow_places(config, places, &mut stocks, day_at(spring + day), None).crop[1];
        if day == last - 1 {
            at_end = held(&stocks) * 1_000 / fell;
        }
    }
    assert_eq!(harvest_of(config, 1).year, 1);
    (at_end, held(&stocks) * 100_000 / fell)
}

#[test]
fn as_many_nuts_lie_there_when_the_harvest_ends() {
    let left = YEARS.map(nuts_left);
    alike("nuts left at the end of the harvest", &left.map(|l| l.0), 8);
    assert!(left.iter().all(|l| l.1 < 100), "{left:?}");
}

#[test]
fn as_many_years_of_fallen_wood_lie_under_a_tree() {
    let found = YEARS.map(|y| {
        let state = small(y);
        let (config, places) = (&state.config, &state.layout.places);
        let mut stocks = PlaceStocks::untouched(config, places);
        let wood = |stocks: &PlaceStocks| stocks.wood_stock.iter().map(|&kg| i64::from(kg)).sum();
        let whole: i64 = wood(&stocks);
        for id in (0..places.count).filter(|&id| places.kind[id] == PlaceKind::WoodStand) {
            let at = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
            stocks.take_wood(config, places, id, i32::MAX, at);
        }
        assert_eq!(wood(&stocks), 0);
        for day in 1..=4 * i64::from(y) {
            regrow_places(config, places, &mut stocks, day_at(day), None);
        }
        let year = wood(&stocks) / 4;
        (whole / i64::from(y), year / i64::from(y))
    });
    alike("fallen wood for each day of a year", &found.map(|f| f.0), 3);
    alike("wood that falls each day", &found.map(|f| f.1), 3);
}

/// Young hares for each grown female in a year, in hundredths, and thousandths of a year until one
/// is grown.
fn hares(days_per_year: i32) -> (i64, i64) {
    let mut state = create_valley(ValleyConfig {
        days_per_year,
        founders: 1,
        hares_per_km2: 200,
        outside: OutsideRules {
            hares_per_km2: 50, // the most there may be
            ..OutsideRules::default()
        },
        ..ValleyConfig::flat_land()
    })
    .expect("flat valley");
    let year = i64::from(days_per_year);
    let start = year - arrival_day(&state.config);
    let (mut mothers, mut days) = (0, 0);
    let born = state.hares.born;
    for day in start..start + 6 * year {
        let config = state.config.clone();
        if is_warm_half(&config, day_at(day)) {
            let grown =
                |h: &&valley_core::hares::Hare| h.female && h.is_grown(&config, day_at(day));
            mothers += state.hares.list.iter().filter(grown).count() as i64;
            days += 1;
        }
        valley_core::hares::hares_at_midnight(&mut state, day_at(day));
    }
    let young = (state.hares.born - born) * 100 * days / 6 / mothers.max(1);
    let hare = state.hares.list.last().expect("a hare").clone();
    let grown = (0..)
        .find(|&day| hare.is_grown(&state.config, Minute(hare.birth.0 + day_at(day).0)))
        .unwrap();
    (young, grown * 1_000 / year)
}

#[test]
fn hares_have_as_many_generations_in_a_childhood() {
    let found = YEARS.map(hares);
    alike("days until a hare is grown", &found.map(|f| f.1), 3);
    alike("young of a hare in a year", &found.map(|f| f.0), 15);
}

#[test]
fn nuts_last_a_year() {
    for y in YEARS {
        let config = &small(y).config;
        assert_eq!(shelf_life_of(config, FoodKind::Nuts), 24 * y);
    }
}

#[test]
fn shelters_last_as_many_winters() {
    for (tier, real) in [
        (Tier::LeanTo, 493),
        (Tier::BarkHut, 986),
        (Tier::PostHouse, 2_466),
    ] {
        for y in YEARS {
            let years = i64::from(stand_days(&small(y).config, tier)) * 1_000 / i64::from(y);
            assert!((years - real).abs() <= 12, "{tier:?} at {y}: {years}");
        }
    }
}
