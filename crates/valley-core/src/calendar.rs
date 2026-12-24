//! Minute calendar and seasonal window math ported from `archive/ts-browser-life19:src/valley/calendar.ts`.

use crate::config::{SeasonWindow, ValleyConfig};
use crate::units::{MINUTES_PER_DAY, Minute};

/// Zero-based run day of `minute` (floored, matching `Math.floor(minute / 1440)` for negatives).
#[inline]
pub const fn day_of(minute: Minute) -> i64 {
    minute.day()
}

/// Minute within the current 24-hour day (`0..1_440`).
#[inline]
pub const fn minute_of_day(minute: Minute) -> i64 {
    minute.minute_of_day()
}

/// Minutes by which half a day's light at 56 degrees north is longer than six hours, at equal
/// steps from the spring equinox to midsummer: `acos(-tan 56 * tan d)`, with the sun's declination
/// `d = 23.44 * sin(2 pi * year)`.
const HALF_DAY_GAIN: [i64; 10] = [0, 24, 48, 72, 94, 115, 133, 147, 157, 160];

/// Minutes by which half the daylight of the day holding `minute` is longer than six hours
/// (below 0 in the winter half of the year).
#[inline]
const fn half_day_gain(config: &ValleyConfig, minute: Minute) -> i64 {
    let year = config.days_per_year as i64;
    let day = day_of_year(config, minute);
    let half = if 2 * day >= year {
        2 * day - year
    } else {
        2 * day
    };
    // Nine steps a quarter, rising to the solstice and falling back.
    let up = if 2 * half > year { year - half } else { half };
    let step = (18 * up).div_euclid(year);
    let rest = (18 * up).rem_euclid(year);
    let low = HALF_DAY_GAIN[step as usize];
    let high = HALF_DAY_GAIN[if step < 9 { step + 1 } else { 9 } as usize];
    let gain = (low * year + (high - low) * rest).div_euclid(year);
    let gain = (gain * config.daylight_swing_per_mille.0 as i64).div_euclid(1_000);
    if 2 * day >= year { -gain } else { gain }
}

/// Sunrise on the day of `minute`, as a minute of the day. The sun is highest at noon.
#[inline]
pub const fn dawn_minute(config: &ValleyConfig, minute: Minute) -> i64 {
    6 * 60 - half_day_gain(config, minute)
}

/// Sunset on the day of `minute`, as a minute of the day.
#[inline]
pub const fn dusk_minute(config: &ValleyConfig, minute: Minute) -> i64 {
    18 * 60 + half_day_gain(config, minute)
}

/// The first sunrise after `minute`.
#[inline]
pub const fn next_dawn(config: &ValleyConfig, minute: Minute) -> Minute {
    let start = minute.0 - minute_of_day(minute);
    let today = start + dawn_minute(config, minute);
    if today > minute.0 {
        return Minute(today);
    }
    let tomorrow = Minute(start + MINUTES_PER_DAY);
    Minute(tomorrow.0 + dawn_minute(config, tomorrow))
}

/// True from sunrise until sunset.
#[inline]
pub const fn is_daylight(config: &ValleyConfig, minute: Minute) -> bool {
    let m = minute_of_day(minute);
    m >= dawn_minute(config, minute) && m < dusk_minute(config, minute)
}

/// Day of the calendar year (counted from spring equinox) on which founders arrive (run day 0).
#[inline]
pub const fn arrival_day(config: &ValleyConfig) -> i64 {
    ((config.arrival_per_mille.0 as i64) * (config.days_per_year as i64)).div_euclid(1_000)
}

/// Zero-based calendar year of `minute` counted from the spring equinox.
#[inline]
pub const fn year_of(config: &ValleyConfig, minute: Minute) -> i64 {
    (day_of(minute) + arrival_day(config)).div_euclid(config.days_per_year as i64)
}

/// Zero-based day within the current calendar year (`0..days_per_year`).
#[inline]
pub const fn day_of_year(config: &ValleyConfig, minute: Minute) -> i64 {
    (day_of(minute) + arrival_day(config)).rem_euclid(config.days_per_year as i64)
}

/// Run day corresponding to `(year, day)` of the calendar (may be negative before arrival).
#[inline]
pub const fn run_day_of(config: &ValleyConfig, year: i64, day: i64) -> i64 {
    year * (config.days_per_year as i64) + day - arrival_day(config)
}

/// Quarter-year season index `0..=3` (observers own the names; `valley-core` uses indices).
#[inline]
pub const fn season_of(config: &ValleyConfig, minute: Minute) -> u8 {
    let day = day_of_year(config, minute);
    let dpy = config.days_per_year as i64;
    if day < dpy.div_euclid(4) {
        0
    } else if day < (2 * dpy).div_euclid(4) {
        1
    } else if day < (3 * dpy).div_euclid(4) {
        2
    } else {
        3
    }
}

/// Whether the day of `minute` is in the half of the year with the longer days.
#[inline]
pub const fn is_warm_half(config: &ValleyConfig, minute: Minute) -> bool {
    2 * day_of_year(config, minute) < config.days_per_year as i64
}

/// Half-open day range `[start, end)` for a season window, always at least 1 day long.
#[inline]
pub const fn window_days(days_per_year: i32, window: SeasonWindow) -> (i64, i64) {
    let (start, end) = window.window_days(days_per_year);
    (start as i64, end as i64)
}

/// Day position inside a seasonal window (`index: Some(0..days)` inside, `None` outside).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowDayIndex {
    pub index: Option<i64>,
    pub days: i64,
}

#[inline]
pub const fn window_day_index(
    config: &ValleyConfig,
    window: SeasonWindow,
    minute: Minute,
) -> WindowDayIndex {
    let (start, end) = window_days(config.days_per_year, window);
    let day = day_of_year(config, minute);
    let index = if day >= start && day < end {
        Some(day - start)
    } else {
        None
    };
    WindowDayIndex {
        index,
        days: end - start,
    }
}

#[inline]
pub const fn in_window(config: &ValleyConfig, window: SeasonWindow, minute: Minute) -> bool {
    window_day_index(config, window, minute).index.is_some()
}

/// Days from the day of `minute` until the next start of `window` (`0` on the start day itself).
#[inline]
pub const fn days_to_window(config: &ValleyConfig, window: SeasonWindow, minute: Minute) -> i64 {
    let (start, _) = window_days(config.days_per_year, window);
    let dpy = config.days_per_year as i64;
    (start - day_of_year(config, minute)).rem_euclid(dpy)
}

/// First minute of `window`'s most recent start at or before `minute` (negative if before run start).
#[inline]
pub const fn last_window_start_minute(
    config: &ValleyConfig,
    window: SeasonWindow,
    minute: Minute,
) -> Minute {
    let (start, _) = window_days(config.days_per_year, window);
    let year = year_of(config, minute)
        - if day_of_year(config, minute) >= start {
            0
        } else {
            1
        };
    Minute(run_day_of(config, year, start) * MINUTES_PER_DAY)
}

/// First minute of the calendar year that `minute` is in (negative if before run start).
#[inline]
pub const fn year_start_minute(config: &ValleyConfig, minute: Minute) -> Minute {
    Minute(run_day_of(config, year_of(config, minute), 0) * MINUTES_PER_DAY)
}

/// Exact integer daily slice of an annual quantity so summing over `0..days_per_year` equals `amount_per_year`.
#[inline]
pub const fn daily_share(amount_per_year: i64, day: i64, days_per_year: i64) -> i64 {
    (amount_per_year * (day + 1)).div_euclid(days_per_year)
        - (amount_per_year * day).div_euclid(days_per_year)
}

/// Converts whole years to run days, never below 1 day.
#[inline]
pub const fn years_to_days(days_per_year: i32, years: i64) -> i64 {
    let days = years * (days_per_year as i64);
    if days > 1 { days } else { 1 }
}

/// Converts thousandths of a year to run days, never below 1 day.
#[inline]
pub const fn milli_years_to_days(days_per_year: i32, milli_years: i64) -> i64 {
    let days = (milli_years * (days_per_year as i64)).div_euclid(1_000);
    if days > 1 { days } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::PerMille;

    #[test]
    fn daily_shares_sum_exactly_to_yearly_amount() {
        for days in [8i64, 90, 365] {
            let total: i64 = (0..days).map(|d| daily_share(54_001, d, days)).sum();
            assert_eq!(total, 54_001);
        }
    }

    #[test]
    fn derives_day_year_and_season_from_minute() {
        let cfg = ValleyConfig {
            days_per_year: 8,
            arrival_per_mille: PerMille(0),
            ..ValleyConfig::default()
        };
        assert_eq!(day_of(Minute(1_439)), 0);
        assert_eq!(minute_of_day(Minute(1_441)), 1);
        assert_eq!(year_of(&cfg, Minute::from_days(8)), 1);
        assert_eq!(day_of_year(&cfg, Minute::from_days(9)), 1);
        assert_eq!(season_of(&cfg, Minute::from_days(2)), 1);
        assert_eq!(season_of(&cfg, Minute::from_days(7)), 3);
    }

    #[test]
    fn rounds_first_three_season_boundaries_down() {
        let cfg = ValleyConfig {
            days_per_year: 9,
            arrival_per_mille: PerMille(0),
            ..ValleyConfig::default()
        };
        let seasons: Vec<u8> = (1..=8)
            .map(|d| season_of(&cfg, Minute::from_days(d)))
            .collect();
        assert_eq!(seasons, vec![0, 1, 1, 2, 2, 3, 3, 3]);
    }

    #[test]
    fn counts_year_from_spring_equinox_with_founders_arriving_on_first_berry_day() {
        for (dpy, exp_arr, exp_berries, exp_nuts) in [
            (90, 29, (29, 40), (40, 52)),
            (365, 120, (120, 164), (164, 211)),
            (8, 2, (2, 3), (3, 4)),
        ] {
            let cfg = ValleyConfig {
                days_per_year: dpy,
                ..ValleyConfig::default()
            };
            assert_eq!(arrival_day(&cfg), exp_arr);
            assert_eq!(
                window_days(cfg.days_per_year, cfg.berry_season),
                exp_berries
            );
            assert_eq!(window_days(cfg.days_per_year, cfg.nut_season), exp_nuts);
        }

        let cfg = ValleyConfig::default();
        assert_eq!(day_of_year(&cfg, Minute(0)), 29);
        assert_eq!(year_of(&cfg, Minute::from_days(60)), 0);
        assert_eq!(year_of(&cfg, Minute::from_days(61)), 1);
        assert_eq!(day_of_year(&cfg, Minute::from_days(61)), 0);
    }

    #[test]
    fn keeps_narrow_windows_and_year_conversions_at_least_one_day() {
        let narrow = SeasonWindow {
            start_per_mille: PerMille(500),
            end_per_mille: PerMille(501),
        };
        assert_eq!(window_days(8, narrow), (4, 5));
        assert_eq!(years_to_days(8, 0), 1);
        assert_eq!(years_to_days(8, 20), 160);
        assert_eq!(milli_years_to_days(8, 50), 1);
        assert_eq!(milli_years_to_days(8, 500), 4);
    }

    #[test]
    fn counts_days_to_window_and_last_window_start_minute() {
        let cfg = ValleyConfig::default();
        assert_eq!(
            days_to_window(&cfg, cfg.berry_season, Minute::from_days(0)),
            0
        );
        assert_eq!(
            days_to_window(&cfg, cfg.berry_season, Minute::from_days(1)),
            89
        );
        assert_eq!(
            days_to_window(&cfg, cfg.berry_season, Minute::from_days(60)),
            30
        );
        assert_eq!(
            days_to_window(&cfg, cfg.berry_season, Minute::from_days(89)),
            1
        );
        assert_eq!(
            last_window_start_minute(&cfg, cfg.berry_season, Minute::from_days(0)),
            Minute(0)
        );
        assert_eq!(
            last_window_start_minute(&cfg, cfg.nut_season, Minute::from_days(0)),
            Minute::from_days(-79)
        );
        assert!(in_window(&cfg, cfg.berry_season, Minute(0)));
        assert!(!in_window(&cfg, cfg.nut_season, Minute(0)));
    }
}
