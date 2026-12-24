//! The one place that fits real time to the length of the year.
//!
//! A day in the valley is a real day of eating and work, but a year has only
//! [`ValleyConfig::days_per_year`] of them. Settings hold real-life numbers; what is here turns them
//! into days of the valley, so that every ratio of time stays as it is in life. Which clock each
//! timing goes by, and why, stands in `docs/DELTA_SPEC_SAME_TIME.md`. With 365 days a year nothing
//! here changes anything.
//!
//! | What | Use |
//! |---|---|
//! | Nature's clock: how long something takes or lasts | [`minutes_by_year`], [`days_by_year`], [`nature_age`] |
//! | Nature's clock: what happens to it each day | [`natural_days`], once for each, or [`in_a_day`] and [`daily_loss`] |
//! | A yearly amount that people use up by the day | [`share_of_year`] |
//! | Learning and getting to know | [`learned_between`], and chances by [`in_a_day`] |

use std::ops::Range;

use crate::config::ValleyConfig;
use crate::units::{MINUTES_PER_DAY, Minute};

/// Days of a real year.
pub const REAL_DAYS: i64 = 365;

/// A whole, for [`daily_loss`].
pub const MILLION: i64 = 1_000_000;

/// Minutes of the valley that `real_days` of nature's clock take, never less than a day.
#[inline]
pub const fn minutes_by_year(config: &ValleyConfig, real_days: i64) -> i64 {
    let minutes = real_days * MINUTES_PER_DAY * config.days_per_year as i64 / REAL_DAYS;
    if minutes > MINUTES_PER_DAY {
        minutes
    } else {
        MINUTES_PER_DAY
    }
}

/// The same in whole days of the valley, never less than one.
#[inline]
pub const fn days_by_year(days_per_year: i32, real_days: i64) -> i64 {
    let days = share_of_year(days_per_year, real_days);
    if days > 1 { days } else { 1 }
}

/// What a real year's `amount` comes to in a year of the valley, so that each day of eating finds
/// as much as in life. Rounded to the nearest.
#[inline]
pub const fn share_of_year(days_per_year: i32, amount: i64) -> i64 {
    (amount * days_per_year as i64 + REAL_DAYS / 2).div_euclid(REAL_DAYS)
}

/// The days of nature's clock that go by in the day of the valley that `minute` is in, numbered from
/// the start of the run. Over a year of the valley they are always [`REAL_DAYS`].
#[inline]
pub const fn natural_days(config: &ValleyConfig, minute: Minute) -> Range<i64> {
    nature_days(config.days_per_year as i64, minute.day())
}

/// The same for a day of the run by its number.
#[inline]
pub const fn nature_days(days_per_year: i64, day: i64) -> Range<i64> {
    (day * REAL_DAYS).div_euclid(days_per_year)..((day + 1) * REAL_DAYS).div_euclid(days_per_year)
}

/// Whole natural days in `minutes` of the valley: how old something is by nature's clock.
#[inline]
pub const fn nature_age(config: &ValleyConfig, minutes: i64) -> i64 {
    in_a_day(config, minutes).div_euclid(MINUTES_PER_DAY)
}

/// How many [`natural_days`] go by in the day of `minute`.
#[inline]
pub const fn natural_days_in(config: &ValleyConfig, minute: Minute) -> i64 {
    let days = natural_days(config, minute);
    days.end - days.start
}

/// What is lost in the day of `minute`, in millionths, of something that loses `per_million` in each
/// natural day.
pub const fn daily_loss(config: &ValleyConfig, minute: Minute, per_million: i64) -> i64 {
    loss_over(natural_days_in(config, minute), per_million)
}

/// What is lost in so many natural days, in millionths, if each takes `per_million` of what is left.
pub const fn loss_over(natural_days: i64, per_million: i64) -> i64 {
    let mut left = MILLION * MILLION;
    let mut days = natural_days;
    while days > 0 {
        left = left / MILLION * (MILLION - per_million);
        days -= 1;
    }
    MILLION - (left + MILLION / 2) / MILLION
}

/// What `amount` comes to in a day of the valley, if there is so much of it in each natural day.
#[inline]
pub const fn in_a_day(config: &ValleyConfig, amount: i64) -> i64 {
    amount * REAL_DAYS / config.days_per_year as i64
}

/// Minutes of learning or company that the time between two minutes counts for. Many short whiles
/// come to exactly as much as one long one.
#[inline]
pub const fn learned_between(config: &ValleyConfig, from: Minute, to: Minute) -> i64 {
    let year = config.days_per_year as i64;
    (to.0 * REAL_DAYS).div_euclid(year) - (from.0 * REAL_DAYS).div_euclid(year)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valley(days_per_year: i32) -> ValleyConfig {
        ValleyConfig {
            days_per_year,
            ..ValleyConfig::default()
        }
    }

    fn at(day: i64) -> Minute {
        Minute(day * MINUTES_PER_DAY)
    }

    #[test]
    fn a_real_year_goes_by_in_every_year_of_the_valley() {
        for dpy in [8, 90, 180, 365] {
            let c = valley(dpy);
            for start in [0, 3, 1_000] {
                let days = start..start + i64::from(dpy);
                let sum: i64 = days.map(|day| natural_days_in(&c, at(day))).sum();
                assert_eq!(sum, REAL_DAYS, "{dpy} days a year from day {start}");
            }
        }
        let next = natural_days(&valley(90), at(7)).end;
        assert_eq!(natural_days(&valley(90), at(8)).start, next);
    }

    #[test]
    fn a_loss_leaves_the_same_after_a_year_of_any_length() {
        let left = |dpy: i32| {
            (0..i64::from(dpy)).fold(1_000_000_000_i64, |left, day| {
                left - left * daily_loss(&valley(dpy), at(day), 5_000) / MILLION
            })
        };
        // 0.995 to the power of 365.
        for dpy in [8, 90, 180, 365] {
            assert!((left(dpy) - 160_470_000).abs() < 200_000, "{}", left(dpy));
        }
    }

    #[test]
    fn a_year_of_365_days_changes_nothing() {
        let c = valley(365);
        assert_eq!(minutes_by_year(&c, 180), 180 * MINUTES_PER_DAY);
        assert_eq!(days_by_year(365, 180), 180);
        assert_eq!(share_of_year(365, 1_234), 1_234);
        assert_eq!(natural_days(&c, at(17)), 17..18);
        assert_eq!(daily_loss(&c, at(17), 48_000), 48_000);
        assert_eq!(in_a_day(&c, 77), 77);
        assert_eq!(nature_age(&c, 3 * MINUTES_PER_DAY - 1), 2);
        assert_eq!(learned_between(&c, Minute(5), Minute(12)), 7);
    }

    #[test]
    fn short_whiles_together_count_as_much_as_one_long_one() {
        let c = valley(90);
        let short: i64 = (0..90)
            .map(|m| learned_between(&c, Minute(m), Minute(m + 1)))
            .sum();
        assert_eq!(short, 365);
    }
}
