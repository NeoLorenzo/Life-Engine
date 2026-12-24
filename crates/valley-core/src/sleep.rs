//! Why people sleep: the two-process model (Borbély 1982; Daan, Beersma & Borbély 1984).
//!
//! **Sleep pressure** is how much adenosine has built up in the brain. It climbs towards a ceiling
//! while a person is awake and drains while they sleep. The **body clock** is set by daylight: it
//! holds sleep off by day and releases melatonin through the biological night. A person falls
//! asleep when the pressure passes what the clock holds back, and wakes when it has drained below
//! what the clock lets them sleep through. No hour of the day is named anywhere else.

use crate::calendar::{dawn_minute, dusk_minute, minute_of_day};
use crate::config::ValleyConfig;
use crate::engine::Forager;
use crate::growth::age_milli;
use crate::tasks::TaskKind;
use crate::units::{MINUTES_PER_DAY, Minute};

/// The most sleep pressure there can be.
pub const FULL: i64 = 1 << 30;
/// Pressure at which people fall asleep and wake with the clock at neutral: 0.67 and 0.17.
const ASLEEP_ABOVE: i64 = FULL * 67 / 100;
const AWAKE_BELOW: i64 = FULL * 17 / 100;
/// How far the clock moves both: 0.10 either way.
const CLOCK_REACH: i64 = FULL / 10;
/// Minutes in which pressure drains to 1/e of itself during sleep (4.2 hours).
const DRAIN_MINUTES: i64 = 252;
/// Minutes in which pressure closes all but 1/e of the gap to its ceiling, by age in thousandths
/// of a year: quicker in the young, so they nap and sleep longer.
const BUILD_MINUTES: [(i64, i64); 6] = [
    (0, 240),
    (2_000, 300),
    (4_000, 420),
    (10_000, 690),
    (15_000, 924),
    (20_000, 1_092),
];
/// Minutes by which the body clock runs late, by age: early in children and the old, late in youth.
const CLOCK_SHIFT: [(i64, i64); 5] = [
    (0, -60),
    (10_000, -45),
    (18_000, 45),
    (30_000, 0),
    (65_000, -60),
];
/// Middle of the biological night, in minutes after solar midnight.
const NIGHT_MIDDLE: i64 = 120;
/// The biological night follows this share of the change in the length of the real one, per mille.
const NIGHT_FOLLOWS: i64 = 500;
/// Grain in minutes of the search for the next time a person falls asleep or wakes.
const GRAIN: i64 = 5;

fn by_age(table: &[(i64, i64)], age: i64) -> i64 {
    let after = table.partition_point(|&(a, _)| a <= age);
    if after == 0 {
        return table[0].1;
    }
    if after == table.len() {
        return table[after - 1].1;
    }
    let ((a0, v0), (a1, v1)) = (table[after - 1], table[after]);
    v0 + ((v1 - v0) * (age - a0)).div_euclid(a1 - a0)
}

/// `value * exp(-minutes / constant)`, for a `value` of at most [`FULL`].
#[inline]
fn decay(value: i64, minutes: i64, constant: i64) -> i64 {
    let step = FULL - FULL / constant + FULL / (2 * constant * constant);
    decay_step(value, minutes, step)
}

#[inline]
fn decay_step(value: i64, minutes: i64, mut step: i64) -> i64 {
    let mut left = minutes.max(0);
    let mut out = value;
    while left > 0 {
        if left & 1 == 1 {
            out = (out * step) >> 30;
        }
        step = (step * step) >> 30;
        left >>= 1;
    }
    out
}

/// `sin(pi * at / width)` in thousandths, for `at` in `0..=width` (Bhaskara's approximation).
fn arch(at: i64, width: i64) -> i64 {
    let p = at * (width - at);
    (16_000 * p).div_euclid(5 * width * width - 4 * p)
}

/// The body clock at `minute` for someone aged `age` thousandths of a year: above 0 it holds sleep
/// off, below 0 melatonin is out, -1,000 at its height.
pub fn body_clock(config: &ValleyConfig, age: i64, minute: Minute) -> i64 {
    ClockDay::of(config, age, minute).at(minute)
}

/// The biological night on one day, for someone of one age.
struct ClockDay {
    start: i64,
    width: i64,
}

impl ClockDay {
    fn of(config: &ValleyConfig, age: i64, minute: Minute) -> Self {
        let night = MINUTES_PER_DAY - (dusk_minute(config, minute) - dawn_minute(config, minute));
        let half = MINUTES_PER_DAY / 2;
        let width = half + ((night - half) * NIGHT_FOLLOWS).div_euclid(1_000);
        let start = NIGHT_MIDDLE + by_age(&CLOCK_SHIFT, age) - width / 2;
        Self { start, width }
    }

    /// The body clock at `minute` of that day.
    fn at(&self, minute: Minute) -> i64 {
        let into = (minute_of_day(minute) - self.start).rem_euclid(MINUTES_PER_DAY);
        if into < self.width {
            -arch(into, self.width)
        } else {
            arch(into - self.width, MINUTES_PER_DAY - self.width)
        }
    }

    /// Whether someone with this pressure is asleep at `minute`, given whether they were until now.
    fn sleeps(&self, pressure: i64, was_asleep: bool, minute: Minute) -> bool {
        let held = CLOCK_REACH * self.at(minute) / 1_000;
        if was_asleep {
            pressure > AWAKE_BELOW + held
        } else {
            pressure >= ASLEEP_ABOVE + held
        }
    }
}

/// Melatonin in the blood as a share of its nightly height, per mille.
pub fn melatonin_per_mille(config: &ValleyConfig, person: &Forager, minute: Minute) -> i64 {
    (-body_clock(config, age_of(config, person, minute), minute)).max(0)
}

fn age_of(config: &ValleyConfig, person: &Forager, minute: Minute) -> i64 {
    i64::from(age_milli(config, person.birth_minute, minute))
}

/// Sleep pressure after `minutes` more asleep or awake.
pub fn pressure_after(age: i64, pressure: i64, minutes: i64, asleep: bool) -> i64 {
    if asleep {
        decay(pressure, minutes, DRAIN_MINUTES)
    } else {
        FULL - decay(FULL - pressure, minutes, by_age(&BUILD_MINUTES, age))
    }
}

/// The person's sleep pressure at `minute`, part way through their present task.
pub fn pressure_now(config: &ValleyConfig, person: &Forager, minute: Minute) -> i64 {
    match &person.task {
        // A carried child dozes: its need for sleep neither grows nor drains.
        Some(task) if task.kind != TaskKind::Carried => pressure_after(
            age_of(config, person, minute),
            person.sleep_pressure,
            minute.0 - task.start_minute.0,
            task.kind == TaskKind::Sleep,
        ),
        _ => person.sleep_pressure,
    }
}

/// Whether the person's body wants sleep now: they are sleepy enough to drop off, or were woken
/// before they had slept enough.
pub fn sleepy(config: &ValleyConfig, person: &Forager, minute: Minute) -> bool {
    let age = age_of(config, person, minute);
    let unrested = person.short_of_sleep;
    ClockDay::of(config, age, minute).sleeps(person.sleep_pressure, unrested, minute)
}

/// When the person next drops off (`asleep` false) or wakes by themselves (`asleep` true).
pub fn next_change(
    config: &ValleyConfig,
    person: &Forager,
    minute: Minute,
    asleep: bool,
) -> Minute {
    let age = age_of(config, person, minute);
    let constant = if asleep {
        DRAIN_MINUTES
    } else {
        by_age(&BUILD_MINUTES, age)
    };
    let step = FULL - FULL / constant + FULL / (2 * constant * constant);
    let base = if asleep {
        person.sleep_pressure
    } else {
        FULL - person.sleep_pressure
    };
    let mut at = minute;
    let mut clock = ClockDay::of(config, age, at);
    while at.0 < minute.0 + MINUTES_PER_DAY {
        at = Minute(at.0 + GRAIN);
        if minute_of_day(at) < GRAIN {
            clock = ClockDay::of(config, age, at);
        }
        let decayed = decay_step(base, at.0 - minute.0, step);
        let pressure = if asleep { decayed } else { FULL - decayed };
        if clock.sleeps(pressure, asleep, at) != asleep {
            break;
        }
    }
    at
}

/// Sleep pressure on arrival: someone who woke rested that morning.
pub const fn rested() -> i64 {
    AWAKE_BELOW
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ValleyConfig;

    /// Minutes asleep a day over the last ten days of a month of doing only what their body asks,
    /// and when they dropped off and woke on the last one.
    fn settled(config: &ValleyConfig, age: i64, day: i64) -> (i64, Vec<(bool, i64)>) {
        let (mut pressure, mut asleep, mut slept) = (rested(), false, 0);
        let mut changes = Vec::new();
        for step in 0..(30 * MINUTES_PER_DAY / GRAIN) {
            // Hold the season still.
            let of_day = (step * GRAIN) % MINUTES_PER_DAY;
            let at = Minute(day * MINUTES_PER_DAY + of_day);
            pressure = pressure_after(age, pressure, GRAIN, asleep);
            let last_day = step * GRAIN >= 29 * MINUTES_PER_DAY;
            if ClockDay::of(config, age, at).sleeps(pressure, asleep, at) != asleep {
                asleep = !asleep;
                if last_day {
                    changes.push((asleep, of_day));
                }
            }
            if step * GRAIN >= 20 * MINUTES_PER_DAY && asleep {
                slept += GRAIN;
            }
        }
        (slept / 10, changes)
    }

    fn day_at(config: &ValleyConfig, per_mille: i64) -> i64 {
        let year = i64::from(config.days_per_year);
        let day = per_mille * year / 1_000 - crate::calendar::arrival_day(config);
        day.rem_euclid(year)
    }

    #[test]
    fn grown_ups_sleep_once_a_night_starting_hours_after_dark_at_the_equinox() {
        let c = ValleyConfig::default();
        let (slept, changes) = settled(&c, 30_000, day_at(&c, 0));
        assert!((6 * 60 + 54..=8 * 60 + 30).contains(&slept), "{slept}");
        assert_eq!(changes.len(), 2, "{changes:?}");
        let off = changes.iter().find(|c| c.0).unwrap().1;
        let up = changes.iter().find(|c| !c.0).unwrap().1;
        assert!((20 * 60 + 30..=22 * 60 + 30).contains(&off), "{off}");
        assert!((4 * 60..6 * 60).contains(&up), "{up}");
    }

    #[test]
    fn people_sleep_longer_in_winter_but_never_the_whole_night() {
        let c = ValleyConfig::default();
        let (summer, _) = settled(&c, 30_000, day_at(&c, 250));
        let (winter, _) = settled(&c, 30_000, day_at(&c, 750));
        assert!(summer + 30 <= winter, "{summer} {winter}");
        assert!(winter < 9 * 60, "{winter}");
    }

    #[test]
    fn the_young_sleep_longer_and_babies_in_several_stretches() {
        let c = ValleyConfig::default();
        let hours = |age| settled(&c, age, day_at(&c, 0));
        let (newborn, stretches) = hours(0);
        assert!((13 * 60..=17 * 60).contains(&newborn), "{newborn}");
        assert!(stretches.len() >= 4, "{stretches:?}");
        let (four, _) = hours(4_000);
        assert!((11 * 60..=13 * 60).contains(&four), "{four}");
        let (ten, _) = hours(10_000);
        assert!((9 * 60..=11 * 60).contains(&ten), "{ten}");
    }

    #[test]
    fn pressure_builds_awake_drains_asleep_and_splits_exactly_enough() {
        let woke = rested();
        let tired = pressure_after(30_000, woke, 16 * 60, false);
        assert!(tired > woke && tired < FULL);
        let slept = pressure_after(30_000, tired, 8 * 60, true);
        assert!(slept < tired && slept > 0);
        let in_parts = pressure_after(30_000, pressure_after(30_000, tired, 100, true), 380, true);
        assert!((in_parts - slept).abs() < 100);
        // A whole night missed leaves them more tired than any ordinary evening.
        assert!(pressure_after(30_000, woke, 40 * 60, false) > ASLEEP_ABOVE + CLOCK_REACH);
    }
}
