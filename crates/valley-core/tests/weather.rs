//! The weather against thirty years of records from Denmark, and what it does to people.

use valley_core::config::ValleyConfig;
use valley_core::units::Minute;
use valley_core::weather::{DayWeather, Sky, SkyNews, Weather, snow_share, sun_height, weather_at};

const MONTHS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
const SEEDS: [u32; 3] = [20_260_813, 1, 7];
const YEARS: i64 = 30;

fn real_year() -> ValleyConfig {
    ValleyConfig {
        days_per_year: 365,
        ..ValleyConfig::default()
    }
}

/// What a weather station writes down in one month, summed over all its years.
#[derive(Default, Clone, Debug)]
struct Month {
    days: i64,
    mean: i64,
    max: i64,
    min: i64,
    lowest: i64,
    highest: i64,
    water: i64,
    wet: i64,
    wetter: i64,
    pouring: i64,
    snowy: i64,
    white: i64,
    frost: i64,
    ice: i64,
    hot: i64,
    wind: i64,
}

/// Runs the station for `YEARS` years of 365 days on each seed.
fn station() -> [Month; 12] {
    let config = real_year();
    let arrival = valley_core::calendar::arrival_day(&config);
    let mut months: [Month; 12] = Default::default();
    for seed in SEEDS {
        let mut sky = Sky::new(&config, seed, [0, 0], std::iter::empty());
        for day in 0..YEARS * 365 {
            let mut date = (day + arrival + 79).rem_euclid(365);
            let mut month = 0;
            while date >= MONTHS[month] {
                date -= MONTHS[month];
                month += 1;
            }
            let entry = &mut months[month];
            let (mut sum, mut max, mut min) = (0, i64::MIN, i64::MAX);
            let (mut water, mut snow, mut wind) = (0, 0, 0);
            for hour in 0..24 {
                sky.next_hour(&config, seed, Minute((day * 24 + hour) * 60));
                let now: Weather = sky.now;
                let air = i64::from(now.air);
                sum += air;
                max = max.max(air);
                min = min.min(air);
                water += i64::from(now.fall);
                snow += i64::from(now.snowfall(now.air));
                wind += i64::from(now.wind);
                if hour == 7 {
                    entry.white += i64::from(sky.snow[0].mm() >= 10);
                }
            }
            entry.days += 1;
            entry.mean += sum / 24;
            entry.max += max;
            entry.min += min;
            entry.lowest = entry.lowest.min(min);
            entry.highest = entry.highest.max(max);
            entry.water += water;
            entry.wet += i64::from(water >= 100);
            entry.wetter += i64::from(water >= 1_000);
            entry.pouring += i64::from(water >= 10_000);
            entry.snowy += i64::from(snow >= 100);
            entry.frost += i64::from(min < 0);
            entry.ice += i64::from(max < 0);
            entry.hot += i64::from(max > 2_500);
            entry.wind += wind / 24;
        }
    }
    months
}

#[track_caller]
fn near(what: &str, got: i64, want: i64, slack: i64) {
    assert!(
        (got - want).abs() <= slack,
        "{what}: {got}, but the records say {want} (within {slack})"
    );
}

#[test]
fn a_real_year_has_the_weather_of_denmark() {
    let months = station();
    let runs = YEARS * SEEDS.len() as i64;
    let year = |of: fn(&Month) -> i64| months.iter().map(of).sum::<i64>() / runs;
    println!(
        "month  mean   max   min  lowest highest | mm wet >1 >10 | snow white frost ice hot | wind"
    );
    for (i, m) in months.iter().enumerate() {
        let day = |sum: i64| sum / m.days;
        let tenth = |sum: i64| sum as f64 / runs as f64;
        println!(
            "{:5} {:5} {:5} {:5} {:6} {:6} | {:.0} {:.1} {:.1} {:.1} | {:.1} {:.1} {:.1} {:.1} {:.1} | {}",
            i + 1,
            day(m.mean),
            day(m.max),
            day(m.min),
            m.lowest,
            m.highest,
            tenth(m.water) / 1_000.0,
            tenth(m.wet),
            tenth(m.wetter),
            tenth(m.pouring),
            tenth(m.snowy),
            tenth(m.white),
            tenth(m.frost),
            tenth(m.ice),
            tenth(m.hot),
            day(m.wind),
        );
    }
    // Karup 1971-2000, and up to 2 degrees more in the summers of the warm Holocene.
    let mean = [
        70, 80, 310, 680, 1240, 1580, 1800, 1780, 1380, 950, 480, 200,
    ];
    let max = [
        290, 320, 620, 1110, 1710, 2040, 2270, 2270, 1780, 1280, 730, 420,
    ];
    let min = [
        -200, -200, -20, 240, 730, 1110, 1350, 1300, 980, 600, 190, -70,
    ];
    let water = [68, 46, 56, 41, 48, 63, 59, 69, 85, 87, 81, 77];
    let wet = [191, 149, 167, 123, 119, 130, 129, 140, 160, 176, 193, 199];
    for (i, m) in months.iter().enumerate() {
        near(
            &format!("mean of month {}", i + 1),
            m.mean / m.days,
            mean[i],
            90,
        );
        near(
            &format!("daily high of month {}", i + 1),
            m.max / m.days,
            max[i],
            130,
        );
        near(
            &format!("daily low of month {}", i + 1),
            m.min / m.days,
            min[i],
            130,
        );
        near(
            &format!("mm in month {}", i + 1),
            m.water / runs / 1_000,
            water[i],
            18,
        );
        near(
            &format!("wet days in month {}", i + 1),
            m.wet * 10 / runs,
            wet[i],
            40,
        );
    }
    near("mm in a year", year(|m| m.water) / 1_000, 745, 70);
    near("days of 0.1 mm", year(|m| m.wet), 180, 18);
    near("days of 1 mm", year(|m| m.wetter), 121, 18);
    near("days of 10 mm", year(|m| m.pouring), 17, 9);
    near("days it snows", year(|m| m.snowy), 29, 12);
    near("mornings with snow lying", year(|m| m.white), 33, 14);
    near("days of frost", year(|m| m.frost), 84, 16);
    near("days below 0 all day", year(|m| m.ice), 23, 8);
}

#[test]
fn records_are_broken_about_as_far_as_in_life() {
    let months = station();
    let lowest = months.iter().map(|m| m.lowest).min().unwrap();
    let highest = months.iter().map(|m| m.highest).max().unwrap();
    // Karup in forty years: -28.4 and 34.6; the warm Holocene adds 2.
    near("coldest hour of ninety years", lowest, -2_840, 700);
    near("warmest hour of ninety years", highest, 3_600, 400);
}

#[test]
fn a_short_year_has_the_same_seasons_and_the_same_days() {
    let short = ValleyConfig::default();
    let long = real_year();
    // January's average comes at January's share of the year.
    let coldest = |config: &ValleyConfig| {
        let year = i64::from(config.days_per_year);
        let mut mean = vec![0i64; 12];
        for day in 0..year * 40 {
            let month = valley_core::calendar::day_of_year(config, Minute(day * 1_440)) * 12 / year;
            for hour in 0..24 {
                let minute = Minute((day * 24 + hour) * 60);
                mean[month as usize] += i64::from(weather_at(config, 1, minute).air);
            }
        }
        let hours = 40 * year * 24 / 12;
        mean.iter().map(|sum| sum / hours).collect::<Vec<_>>()
    };
    for (a, b) in coldest(&short).into_iter().zip(coldest(&long)) {
        near("mean of a twelfth of a short year", a, b, 160);
    }
}

#[test]
fn snow_lies_melts_and_is_deeper_higher_up() {
    let config = real_year();
    let mut sky = Sky::new(&config, 1, [0, 20_000], std::iter::empty());
    let cold = Weather {
        air: 60,
        fall: 1_000,
        cloud: 1_000,
        wind: 300,
    };
    for hour in 0..12 {
        sky.now = cold;
        sky.next_hour(&config, 1, Minute(hour * 60));
    }
    assert!(sky.snow[0].mm() > 40, "{:?}", sky.snow);
    assert!(sky.snow[1].water > sky.snow[0].water, "{:?}", sky.snow);
    assert!(sky.snow_mm(10_000) > sky.snow_mm(0) && sky.snow_mm(10_000) < sky.snow_mm(20_000));
    let warm = Weather {
        air: 800,
        fall: 0,
        cloud: 0,
        wind: 300,
    };
    for hour in 12..36 {
        sky.now = warm;
        sky.next_hour(&config, 1, Minute(hour * 60));
    }
    assert_eq!(sky.snow[0].water, 0);
    assert_eq!(sky.snow[0].depth, 0);
    assert_eq!(
        (snow_share(-50), snow_share(100), snow_share(250)),
        (1_000, 500, 0)
    );
}

#[test]
fn ponds_freeze_before_large_lakes_and_thaw_again() {
    let config = real_year();
    let lakes = [(1, 10_000), (2, 3_000_000)];
    let mut sky = Sky::new(&config, 1, [0, 0], lakes.into_iter());
    for lake in &mut sky.lakes {
        lake.water = 400;
    }
    let mut closed = [None, None];
    let frost = Weather {
        air: -500,
        fall: 0,
        cloud: 0,
        wind: 300,
    };
    for hour in 0..60 * 24 {
        sky.now = frost;
        sky.next_hour(&config, 1, Minute(hour * 60));
        for (i, day) in closed.iter_mut().enumerate() {
            if day.is_none() && sky.lakes[i].frozen() {
                *day = Some(hour / 24);
            }
        }
    }
    let [pond, lake] = closed.map(|day| day.expect("sixty days of hard frost close every lake"));
    assert!(
        (2..8).contains(&pond) && lake > pond,
        "{pond} and {lake} days"
    );
    // 2 cm times the root of some 280 degree-days.
    assert!(
        (280..360).contains(&sky.lakes[0].ice_mm()),
        "{} mm",
        sky.lakes[0].ice_mm()
    );
    let thaw = Weather { air: 600, ..frost };
    for hour in 0..20 * 24 {
        sky.now = thaw;
        sky.next_hour(&config, 1, Minute(hour * 60));
    }
    assert!(!sky.frozen(1) && !sky.frozen(2));
    assert!(sky.lakes[0].water > 0);
}

#[test]
fn the_sun_stands_high_in_summer_and_low_in_winter() {
    let config = ValleyConfig {
        arrival_per_mille: valley_core::units::PerMille(0),
        ..real_year()
    };
    let noon = |day: i64| sun_height(&config, Minute(day * 1_440 + 720));
    // Sine of 34, 57.4 and 10.6 degrees.
    near("equinox", noon(0).into(), 559, 15);
    near("midsummer", noon(91).into(), 842, 15);
    near("midwinter", noon(274).into(), 184, 15);
    assert!(sun_height(&config, Minute(0)) < 0);
}

#[test]
fn only_what_is_new_about_a_day_is_news() {
    let mild = DayWeather {
        hours: 24,
        low: 200,
        high: 900,
        ..DayWeather::default()
    };
    assert_eq!(mild.news(&mild), []);
    let white = DayWeather {
        low: -1_300,
        high: -400,
        snow: 21_000,
        lying_mm: 150,
        frozen: 2,
        ..mild
    };
    assert_eq!(
        white.news(&mild),
        [
            SkyNews::SnowLies(150),
            SkyNews::LakesFroze,
            SkyNews::HardFrost(-1_300),
            SkyNews::Downpour(21),
        ]
    );
    // The next day like it is no news, and then the thaw is.
    let same = DayWeather { snow: 0, ..white };
    assert_eq!(same.news(&white), []);
    assert_eq!(mild.news(&same), [SkyNews::IceGone]);
}
