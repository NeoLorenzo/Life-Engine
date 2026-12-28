//! What the weather does to people: heat they must make, wet skin, thirst, and death from cold.

use crate::shared_land::create_valley;
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    DeathCause, ValleyState, ValleyWorkspace, advance_valley, advance_valley_with_cache,
    valley_digest,
};
use valley_core::heat::{Place, heat_need};
use valley_core::invariants::check_valley_invariants;
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::underfoot::pace_in_snow;
use valley_core::units::{Cm, Minute, PerMille};
use valley_core::warming::{Feel, away_from_the_weather};
use valley_core::weather::Snow;

const HOUR: i64 = 60;
const DAY: i64 = 1_440;

/// The small test land under a real sky, reached at this point of the year from the spring equinox.
fn land(arrival: i32) -> ValleyConfig {
    ValleyConfig {
        weather: true,
        arrival_per_mille: PerMille(arrival),
        ..ValleyConfig::flat_land()
    }
}

const JULY: i32 = 330;
const JANUARY: i32 = 830;

fn still(air: i64) -> Place {
    Place {
        air,
        ..Place::default()
    }
}

#[test]
fn a_naked_body_at_rest_needs_what_was_measured() {
    // Someone naked in still air is comfortable at about 27 to 28 degrees on their resting heat.
    let at = |air| heat_need(&still(air));
    assert!((50..=70).contains(&at(2_700)), "{}", at(2_700));
    // Below that the need grows evenly, to more than double at 10 degrees (Scholander 1950).
    assert!((140..=180).contains(&at(1_000)), "{}", at(1_000));
    // Nobody can shiver out a frost in the wind naked: they make at most about 250 kcal an hour.
    let windy = Place {
        wind: 400,
        ..still(0)
    };
    assert!(heat_need(&windy) > 280, "{}", heat_need(&windy));
}

#[test]
fn wind_and_wet_cost_heat_and_cover_fire_and_arms_save_it() {
    let bare = still(500);
    let need = heat_need(&bare);
    assert!(heat_need(&Place { wind: 300, ..bare }) > need * 5 / 4);
    assert!(heat_need(&Place { wet: true, ..bare }) > need + 10);
    assert!(
        heat_need(&Place {
            cover: 1_000,
            ..bare
        }) < need * 7 / 10
    );
    assert!(
        heat_need(&Place {
            glow: 1_000,
            ..bare
        }) < need * 3 / 4
    );
    assert_eq!(heat_need(&Place { held: true, ..bare }), need / 2);
}

#[test]
fn a_wet_skin_costs_the_body_no_more_than_gets_to_it_through_the_flesh() {
    // Water dries off the skin and cools it, and a cooler skin loses less to the air. Even a skin as cold
    // as the air takes no more than 0.9 clo of flesh lets through: 9.6 * 20 / 0.9 kcal at 17 degrees.
    for wind in [0, 100, 300, 600] {
        let dry = Place {
            wind,
            ..still(1_700)
        };
        let wet = Place { wet: true, ..dry };
        assert!(heat_need(&wet) > heat_need(&dry), "wind {wind}");
        assert!(heat_need(&wet) <= 213, "{} in wind {wind}", heat_need(&wet));
    }
}

#[test]
fn a_naked_body_in_the_cold_lasts_about_as_long_as_was_reckoned() {
    // Hours until a naked man in nearly calm air has cooled to 30 degrees, after Tikuisis 1995.
    for (air, hours) in [(-3_000, 18), (-2_000, 25), (-1_000, 41)] {
        let need = heat_need(&Place {
            wind: 28,
            ..still(air)
        });
        // He shivers 250 kcal an hour, and 50 make a degree.
        let lasts = 7 * 50 * 10 / (need - 250);
        assert!((hours / 2..=hours * 2).contains(&lasts), "{lasts} at {air}");
    }
    let mild = Place {
        wind: 28,
        ..still(1_000)
    };
    assert!(heat_need(&mild) < 250);
}

/// Has everyone go through `days`, and gives the valley.
fn after(config: ValleyConfig, days: i64) -> ValleyState {
    let mut state = create_valley(config).expect("test land");
    advance_valley(&mut state, Minute(days * DAY));
    state
}

#[test]
fn nobody_shivers_through_a_summer_afternoon() {
    let mut state = after(land(JULY), 1);
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut hours = 0;
    for hour in 1..=5 * 24 {
        advance_valley_with_cache(&mut state, Minute(DAY + hour * HOUR), &mut workspace);
        let warm = state.sky.now.air >= 2_200 && state.sky.now.fall == 0;
        if !warm || !(10..=18).contains(&(hour % 24)) {
            continue;
        }
        hours += 1;
        for p in state.foragers.iter().filter(|p| p.alive) {
            assert!(p.heat.extra <= 25, "{} at hour {hour}", p.heat.extra);
            assert!(p.core(&state.config) >= 3_650);
        }
    }
    assert!(hours > 0, "no warm afternoon to look at");
}

#[test]
fn people_who_arrive_naked_in_january_die_of_cold() {
    let mut state = create_valley(land(JANUARY)).expect("test land");
    advance_valley(&mut state, Minute(12 * DAY));
    let cold = state
        .foragers
        .iter()
        .filter(|p| p.death_causes.contains(&DeathCause::Cold))
        .count();
    let days: i64 = state.days.iter().map(|day| day.cold_deaths).sum();
    assert!(cold > 0, "nobody froze");
    assert_eq!(cold as i64, days);
}

#[test]
fn the_weather_is_the_same_however_the_valley_is_stepped() {
    let config = || land(JANUARY);
    let whole = after(config(), 4);
    let mut pieces = create_valley(config()).expect("test land");
    let mut at = 0;
    for step in [1, 7, 59, 61, 333, 1_440].into_iter().cycle() {
        at = (at + step).min(4 * DAY);
        advance_valley(&mut pieces, Minute(at));
        if at == 4 * DAY {
            break;
        }
    }
    assert_eq!(valley_digest(&whole), valley_digest(&pieces));
}

#[test]
fn the_books_balance_in_snow() {
    // There is no water on this land, so nobody lives there for long.
    let mut state = after(land(JANUARY), 1);
    let deep = Snow {
        water: 40_000,
        depth: 300_000,
    };
    state.sky.snow = [deep, deep];
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut snowed = false;
    for hour in 1..=5 * 24 {
        advance_valley_with_cache(&mut state, Minute(DAY + hour * HOUR), &mut workspace);
        snowed |= (state.foragers.iter()).any(|p| p.alive && p.nature.pace < PerMille(1_000));
        assert_eq!(check_valley_invariants(&state), Ok(()), "hour {hour}");
    }
    assert!(snowed, "nobody walked in snow");
}

#[test]
fn a_land_without_weather_has_no_heat() {
    let state = after(ValleyConfig::flat_land(), 2);
    for p in &state.foragers {
        assert_eq!((p.heat.need, p.heat.owed, p.heat.wet), (0, 0, 0));
        assert_eq!(p.nature.pace, PerMille(1_000));
    }
}

fn someone(home: bool) -> valley_core::engine::Forager {
    let state = create_valley(land(JULY)).expect("test land");
    let mut p = state.foragers[0].clone();
    p.hearth = p.position;
    if !home {
        p.hearth.x.0 += 50_000;
    }
    (p.hungry, p.thirsty) = (false, false);
    p
}

#[test]
fn a_chilled_person_goes_to_the_fire_even_when_hungry() {
    let feel = Feel {
        chilled: true,
        fire: true,
        ..Feel::default()
    };
    let mut out = someone(false);
    out.hungry = true;
    let choice = away_from_the_weather(&out, &feel).expect("goes home");
    assert_eq!(choice.kind, TaskKind::Walk);
    assert_eq!(choice.target, Some(out.hearth));
    assert_eq!(choice.reason, ActionReason::GoingHomeToWarmUp);
    let home = away_from_the_weather(&someone(true), &feel).expect("stays");
    assert_eq!(
        (home.kind, home.reason),
        (TaskKind::Rest, ActionReason::WarmingUp)
    );
    // With neither fire nor roof at home, moving is the only warmth there is.
    let bare = Feel {
        chilled: true,
        ..Feel::default()
    };
    assert!(away_from_the_weather(&out, &bare).is_none());
    // A bed of leaves does it without either.
    let bed = Feel { bed: true, ..bare };
    assert!(away_from_the_weather(&out, &bed).is_some());
    // A cold hut without wood warms nobody as well as going for some.
    let hut = Feel { roof: true, ..bare };
    let mut p = someone(true);
    p.short_of_wood = false;
    assert!(away_from_the_weather(&p, &hut).is_some());
    p.short_of_wood = true;
    assert!(away_from_the_weather(&p, &hut).is_none());
}

#[test]
fn nobody_lies_cooling_at_home_when_work_would_warm_them() {
    let feel = Feel {
        chilled: true,
        fire: true,
        bed: true,
        ..Feel::default()
    };
    assert!(away_from_the_weather(&someone(true), &feel).is_some());
    let cooling = Feel {
        warmer_at_work: true,
        ..feel
    };
    assert!(away_from_the_weather(&someone(true), &cooling).is_none());
}

/// Asleep on wet ground people lose more than they would sitting up, and three of them slept until their
/// hearts stopped on mild nights of rain.
#[test]
fn the_cold_wakes_people_long_before_it_kills_them() {
    // There is water on this land, so that nobody walks the night in search of some.
    let land = ValleyConfig::default().sized(Cm(300_000));
    let mut state = after(land, 1);
    advance_valley(&mut state, Minute(DAY + 90));
    let asleep = |state: &ValleyState, id: usize| {
        let task = state.foragers[id].task.as_ref();
        task.is_some_and(|task| task.kind == TaskKind::Sleep)
    };
    let sleepers: Vec<usize> = (0..state.foragers.len())
        .filter(|&id| state.foragers[id].nature.weight_kg.0 > 40 && asleep(&state, id))
        .collect();
    let [cold, warm, ..] = sleepers[..] else {
        panic!("two asleep at half past one: {sleepers:?}");
    };
    // Four degrees below 37.
    state.foragers[cold].heat.owed = 200 * i64::from(state.foragers[cold].nature.weight_kg.0);
    advance_valley(&mut state, Minute(DAY + 121));
    assert!(state.foragers[cold].chilled(&state.config));
    assert!(!asleep(&state, cold), "sleeps on, chilled through");
    assert!(asleep(&state, warm));
}

#[test]
fn nobody_sits_out_the_rain_under_a_tree_once_they_shiver() {
    let feel = Feel {
        pouring: true,
        tree: true,
        ..Feel::default()
    };
    assert!(away_from_the_weather(&someone(false), &feel).is_some());
    let cold = Feel {
        shivering: true,
        ..feel
    };
    assert!(away_from_the_weather(&someone(false), &cold).is_none());
}

#[test]
fn people_sit_out_a_downpour_unless_they_are_hungry() {
    let feel = Feel {
        pouring: true,
        roof: true,
        tree: true,
        ..Feel::default()
    };
    for home in [true, false] {
        let mut p = someone(home);
        let choice = away_from_the_weather(&p, &feel).expect("waits");
        assert_eq!(
            (choice.kind, choice.reason),
            (TaskKind::Rest, ActionReason::OutOfTheRain)
        );
        p.hungry = true;
        assert!(away_from_the_weather(&p, &feel).is_none());
    }
    let open = Feel {
        pouring: true,
        ..Feel::default()
    };
    assert!(away_from_the_weather(&someone(true), &open).is_none());
}

#[test]
fn people_short_of_wood_go_out_for_it_in_the_cold() {
    let feel = Feel {
        bitter: true,
        fire: true,
        ..Feel::default()
    };
    let mut p = someone(true);
    p.short_of_wood = false;
    assert!(away_from_the_weather(&p, &feel).is_some());
    p.short_of_wood = true;
    assert!(away_from_the_weather(&p, &feel).is_none());
}

#[test]
fn snow_slows_people_as_much_as_was_measured() {
    assert_eq!(pace_in_snow(0), PerMille(1_000));
    // Pandolf 1976: 1.3 + 0.082 a cm times the cost of a hard path, which goes with the speed squared.
    assert!((640..=700).contains(&pace_in_snow(100).0));
    assert!((560..=600).contains(&pace_in_snow(200).0));
}
