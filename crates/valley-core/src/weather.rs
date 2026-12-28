//! The weather of the valley: temperature, wind, cloud, rain and snow, and what lies and freezes.
//!
//! The weather of a minute is a pure function of the seed and the calendar, so it is the same
//! however a run is stepped. Seasons keep to the year; showers, days and cold spells keep to the
//! day. Snow on the ground and ice on the lakes are carried from hour to hour in [`Sky`].

use crate::calendar::{day_of_year, minute_of_day};
use crate::config::ValleyConfig;
use crate::rng::{StreamKind, derive_stream_seed, random_int};
use crate::units::{MINUTES_PER_DAY, Minute};

/// The air and the sky at one moment, at the foot of the valley.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weather {
    /// Air temperature in hundredths of a degree.
    pub air: i32,
    /// Rain and snow together, in thousandths of a mm of water an hour.
    pub fall: i32,
    /// How much of the sky is covered, in per mille.
    pub cloud: i32,
    /// Wind 10 m up in the open, in cm a second.
    pub wind: i32,
}

/// Snow lying at one height above the foot of the valley.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Snow {
    /// The water in it, in thousandths of a mm.
    pub water: i64,
    /// Its depth, in thousandths of a mm.
    pub depth: i64,
}

/// A lake, and what the frost has made of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lake {
    pub body_id: i32,
    /// Hours by which its water lags behind the air.
    pub lag_hours: i64,
    /// Temperature of the water at its surface, in hundredths of a degree.
    pub water: i32,
    /// The square of the ice's thickness, in mm: it grows evenly with frost.
    pub ice_squared: i64,
}

/// What the weather is, and what it has left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sky {
    /// The weather of the hour now running.
    pub now: Weather,
    /// Snow at the foot of the valley, and on its highest ground.
    pub snow: [Snow; 2],
    /// Heights of those two, in cm.
    pub heights: [i32; 2],
    pub lakes: Vec<Lake>,
}

/// Monthly normals, January first, each at its share of a year of any length. See `docs/DELTA_SPEC_WEATHER.md` for their sources.
struct Climate {
    /// Mean temperature, in hundredths of a degree.
    mean: [i32; 12],
    /// What the warm millennia of the Holocene add in summer.
    warmer: [i32; 12],
    /// Between the coldest and the warmest hour of a day.
    swing: [i32; 12],
    /// How far a typical day is off the normal.
    spell: [i32; 12],
    /// How strong a front must be to bring rain, in thousandths of its spread.
    dry_below: [i32; 12],
    /// Rain in thousandths of a mm an hour for each unit a front is stronger than that.
    heaviness: [i32; 12],
    /// Mean wind, in cm a second.
    wind: [i32; 12],
}

const CLIMATE: Climate = Climate {
    mean: [
        70, 80, 280, 620, 1120, 1400, 1600, 1580, 1240, 870, 450, 200,
    ],
    warmer: [0, 0, 30, 60, 120, 180, 200, 200, 140, 80, 30, 0],
    swing: [420, 450, 610, 860, 975, 900, 880, 970, 780, 640, 490, 420],
    spell: [420, 420, 340, 280, 260, 250, 240, 230, 230, 280, 330, 400],
    dry_below: [470, 730, 660, 860, 900, 860, 840, 790, 680, 590, 450, 430],
    heaviness: [580, 600, 650, 610, 770, 1040, 900, 950, 870, 860, 610, 570],
    wind: [650, 610, 630, 560, 520, 510, 530, 500, 580, 600, 650, 650],
};

/// When the year of the valley starts, at the spring equinox, in thousandths of a month from new year.
const EQUINOX: i64 = 2_600;

/// `1_000 * cos(2 pi * n / 24)`.
const COS: [i32; 24] = [
    1000, 966, 866, 707, 500, 259, 0, -259, -500, -707, -866, -966, -1000, -966, -866, -707, -500,
    -259, 0, 259, 500, 707, 866, 966,
];

/// The warmest hour of the day.
const WARMEST_HOUR: i64 = 15;

/// Colder by this many hundredths of a degree for each km up.
const LAPSE_PER_KM: i64 = 650;

/// All that falls is snow up to the first temperature, and all rain from the second.
const ALL_SNOW: i32 = 0;
const ALL_RAIN: i32 = 200;

/// Snow melts by this many thousandths of a mm of water for each degree and real day.
const MELT_PER_DEGREE_DAY: i64 = 3_500;
/// How many times deeper than its water snow is when it falls, and once it has settled.
const FRESH: i64 = 10;
const SETTLED: i64 = 4;
/// Hours in which it settles most of the way: real hours, whatever the length of the year.
const SETTLES_HOURS: i64 = 48;

/// Ice in mm is this times the root of the degree-days of frost.
const ICE_GROWS: i64 = 20;
/// Ice melts by this many mm for each degree and day.
const ICE_MELTS: i64 = 5;
/// Ice this thick keeps a spear out of the water.
const FROZEN_MM: i64 = 20;

/// `value` of the year's table at the day of `minute`: each month's figure stands in its middle.
fn season(config: &ValleyConfig, table: &[i32; 12], minute: Minute) -> i32 {
    let year = i64::from(config.days_per_year) * MINUTES_PER_DAY;
    let at = day_of_year(config, minute) * MINUTES_PER_DAY + minute_of_day(minute);
    // In thousandths of a month.
    let at = (at * 12_000 / year + EQUINOX - 500).rem_euclid(12_000);
    let month = (at / 1_000) as usize;
    let (from, to) = (i64::from(table[month]), i64::from(table[(month + 1) % 12]));
    (from + (to - from) * (at % 1_000) / 1_000) as i32
}

/// A draw with a mean of 0 and a spread of 1,000, shaped like a bell.
fn bell(seed: u32, layer: u32, knot: i64) -> i64 {
    let knot = knot as u32;
    let mut state = derive_stream_seed(seed, StreamKind::Weather { layer, knot });
    let mut sum = 0;
    for _ in 0..4 {
        let (value, next) = random_int(state, 1_000);
        sum += i64::from(value);
        state = next;
    }
    (sum - 1_998) * 1_000 / 577
}

/// A smooth wave with a knot every `hours`.
fn wave(seed: u32, layer: u32, minute: Minute, hours: i64) -> i64 {
    let span = hours * 60;
    let knot = minute.0.div_euclid(span);
    let (from, to) = (bell(seed, layer, knot), bell(seed, layer, knot + 1));
    let x = minute.0.rem_euclid(span) * 1_000 / span;
    let eased = x * x * (3_000 - 2 * x) / 1_000_000;
    from + (to - from) * eased / 1_000
}

/// The weather at `minute` at the foot of the valley.
pub fn weather_at(config: &ValleyConfig, seed: u32, minute: Minute) -> Weather {
    let of = |table: &[i32; 12]| i64::from(season(config, table, minute));
    let wave = |layer, hours| wave(seed, layer, minute, hours);

    let mean = of(&CLIMATE.mean);
    let front = (wave(3, 34) * 850 + wave(4, 7) * 650) / 1_000;
    let grey = if mean < 600 { 700 } else { 600 };
    let cloud = (grey + front * 42 / 100 + wave(5, 11) * 150 / 1_000).clamp(0, 1_000);
    let fall = (front - of(&CLIMATE.dry_below)).max(0) * of(&CLIMATE.heaviness) / 1_000;

    let mut spell = (wave(0, 9 * 24) * 750 + wave(1, 3 * 24) * 700 + wave(2, 24) * 350) / 1_000;
    if mean < 800 && spell < 0 {
        // Winter's cold spells go further than its mild ones.
        spell = spell * (1_000 - spell / 6) / 1_000;
    }
    let hour = minute_of_day(minute);
    let from_warmest = (hour - WARMEST_HOUR * 60).rem_euclid(MINUTES_PER_DAY);
    let step = (from_warmest / 60) as usize;
    let (from, to) = (i64::from(COS[step]), i64::from(COS[(step + 1) % 24]));
    let of_day = from + (to - from) * (from_warmest % 60) / 60;
    // Under cloud a day swings less; a clear sky warms a summer day and cools a winter one.
    let swing = of_day * of(&CLIMATE.swing) / 2_000 * (1_450 - cloud * 3 / 4) / 1_000;
    let clear = (650 - cloud) * (mean - 750) * 32 / 100_000;
    let air = mean + of(&CLIMATE.warmer) + spell * of(&CLIMATE.spell) / 1_000 + swing + clear;

    let gust = 1_000 + wave(6, 16) * 380 / 1_000 + front * 150 / 1_000;
    let wind = (of(&CLIMATE.wind) * gust / 1_000).max(30);
    Weather {
        air: air as i32,
        fall: fall as i32,
        cloud: cloud as i32,
        wind: wind as i32,
    }
}

/// The weather of the hour that starts at `minute`: that of its middle.
pub fn weather_of_hour(config: &ValleyConfig, seed: u32, minute: Minute) -> Weather {
    let hour = minute.0.div_euclid(60) * 60;
    weather_at(config, seed, Minute(hour + 30))
}

/// How high the sun stands, as the sine of its height in per mille; below 0 at night. 56° north.
pub fn sun_height(config: &ValleyConfig, minute: Minute) -> i32 {
    let turn = |at: i64, whole: i64| {
        let at = at.rem_euclid(whole) * 24;
        let step = (at / whole) as usize;
        let (from, to) = (i64::from(COS[step]), i64::from(COS[(step + 1) % 24]));
        from + (to - from) * (at % whole) / whole
    };
    let year = i64::from(config.days_per_year) * MINUTES_PER_DAY;
    let day = day_of_year(config, minute) * MINUTES_PER_DAY + minute_of_day(minute);
    let swing = i64::from(config.daylight_swing_per_mille.0);
    // The sun's distance from the equator, as a sine: nothing at the equinox, most a quarter on.
    let tilt = turn(day - year / 4, year) * 398 / 1_000 * swing / 1_000;
    let flat = 1_000 - tilt * tilt / 2_000;
    let noon = turn(minute_of_day(minute) - 12 * 60, MINUTES_PER_DAY);
    (829 * tilt / 1_000 + 559 * flat / 1_000 * noon / 1_000) as i32
}

/// The temperature `up` cm above the foot of the valley.
pub fn air_at(air: i32, up: i32) -> i32 {
    (i64::from(air) - i64::from(up.max(0)) * LAPSE_PER_KM / 100_000) as i32
}

/// How much of what falls is snow at this temperature, in per mille.
pub fn snow_share(air: i32) -> i32 {
    ((ALL_RAIN - air) * 1_000 / (ALL_RAIN - ALL_SNOW)).clamp(0, 1_000)
}

impl Weather {
    /// Rain in thousandths of a mm an hour, at this temperature.
    pub fn rain(&self, air: i32) -> i32 {
        self.fall - self.snowfall(air)
    }

    /// Snow in thousandths of a mm of water an hour, at this temperature.
    pub fn snowfall(&self, air: i32) -> i32 {
        (i64::from(self.fall) * i64::from(snow_share(air)) / 1_000) as i32
    }
}

impl Snow {
    /// One hour of `fall` (in thousandths of a mm of water) at `air`.
    fn hour(&mut self, weather: &Weather, air: i32) {
        let fresh = i64::from(weather.snowfall(air));
        self.depth -= (self.depth - self.water * SETTLED).max(0) / SETTLES_HOURS;
        self.water += fresh;
        self.depth += fresh * FRESH;
        let melted = (i64::from(air.max(0)) * MELT_PER_DEGREE_DAY / 2_400).min(self.water);
        if melted > 0 {
            self.depth = self.depth * (self.water - melted) / self.water;
            self.water -= melted;
        }
    }

    /// Its depth in mm.
    pub fn mm(&self) -> i32 {
        (self.depth / 1_000) as i32
    }
}

impl Lake {
    /// A lake of `area_m2` whose water is as warm as the season's air.
    fn new(body_id: i32, area_m2: i64, water: i32) -> Self {
        let days = match area_m2 {
            ..=20_000 => 4,
            20_001..=200_000 => 7,
            200_001..=1_000_000 => 11,
            _ => 16,
        };
        Self {
            body_id,
            lag_hours: days * 24,
            water: water.max(0),
            ice_squared: 0,
        }
    }

    fn hour(&mut self, air: i32) {
        if self.water > 0 {
            let gap = air - self.water;
            // The last of the gap closes too.
            let step = match i64::from(gap) / self.lag_hours {
                0 => gap.signum(),
                step => step as i32,
            };
            self.water = (self.water + step).max(0);
        } else if air < 0 {
            self.ice_squared += ICE_GROWS * ICE_GROWS * i64::from(-air) / 2_400;
        } else if self.ice_squared > 0 {
            let ice = self.ice_squared.isqrt();
            // Hundredths of a mm this hour, taken off the square: d(x²) = 2x dx.
            let melted = 2 * ice * i64::from(air) * ICE_MELTS / 2_400;
            self.ice_squared = (self.ice_squared - melted.max(1)).max(0);
        } else {
            self.water = 1.min(air);
        }
    }

    /// Ice on it, in mm.
    pub fn ice_mm(&self) -> i64 {
        self.ice_squared.isqrt()
    }

    /// Whether nobody can fish in it from the shore.
    pub fn frozen(&self) -> bool {
        self.ice_mm() >= FROZEN_MM
    }
}

impl Sky {
    /// The sky when people arrive, over lakes of these areas.
    pub fn new(
        config: &ValleyConfig,
        seed: u32,
        heights: [i32; 2],
        lakes: impl Iterator<Item = (i32, i64)>,
    ) -> Self {
        let normal =
            season(config, &CLIMATE.mean, Minute(0)) + season(config, &CLIMATE.warmer, Minute(0));
        Self {
            now: weather_of_hour(config, seed, Minute(0)),
            snow: [Snow::default(); 2],
            heights,
            lakes: lakes
                .map(|(id, area)| Lake::new(id, area, normal))
                .collect(),
        }
    }

    /// Ends the hour before `minute`, letting it leave its snow and ice, and starts the next.
    pub fn next_hour(&mut self, config: &ValleyConfig, seed: u32, minute: Minute) {
        let past = self.now;
        for (snow, height) in self.snow.iter_mut().zip(self.heights) {
            snow.hour(&past, air_at(past.air, height - self.heights[0]));
        }
        for lake in &mut self.lakes {
            lake.hour(past.air);
        }
        self.now = weather_of_hour(config, seed, minute);
    }

    /// The air at `height` cm.
    pub fn air(&self, height: i32) -> i32 {
        air_at(self.now.air, height - self.heights[0])
    }

    /// Snow lying at `height` cm, in mm.
    pub fn snow_mm(&self, height: i32) -> i32 {
        let [low, high] = self.heights;
        let [below, above] = self.snow.map(|snow| i64::from(snow.mm()));
        let up = i64::from((height - low).clamp(0, (high - low).max(0)));
        (below + (above - below) * up / i64::from((high - low).max(1))) as i32
    }

    /// Whether the ground is frozen too hard to dig. Nothing here measures the frost in it. A pond gives
    /// off more heat than bare soil before it freezes, so the soil is taken to be shut once a lake is.
    pub fn ground_frozen(&self) -> bool {
        self.lakes.iter().any(Lake::frozen)
    }

    /// Whether the lake `body_id` is frozen over.
    pub fn frozen(&self, body_id: i32) -> bool {
        self.lakes
            .iter()
            .any(|lake| lake.body_id == body_id && lake.frozen())
    }
}

/// What one day's weather was like in the valley bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DayWeather {
    /// Hours counted so far.
    pub hours: i32,
    /// Coldest and warmest hour, and all of them together, in hundredths of a degree.
    pub low: i32,
    pub high: i32,
    pub sum: i64,
    /// Rain and snow in thousandths of a mm of water.
    pub rain: i64,
    pub snow: i64,
    /// Snow on the ground at the end, in mm.
    pub lying_mm: i32,
    /// Strongest wind in cm a second.
    pub wind: i32,
    /// Lakes frozen over at the end.
    pub frozen: i32,
}

/// Something about a day's weather that people talk of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkyNews {
    /// Snow lies, this many mm of it.
    SnowLies(i32),
    LakesFroze,
    IceGone,
    /// The coldest hour of the first day of a hard frost, in hundredths of a degree.
    HardFrost(i32),
    /// The warmest hour of the first day of a hot spell, in hundredths of a degree.
    Heat(i32),
    /// Rain and melted snow in mm.
    Downpour(i32),
    Gale,
}

/// News of the weather, told at midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkyEvent {
    pub minute: Minute,
    pub news: SkyNews,
}

/// Snow that covers the ground, in mm.
const COVERS_MM: i32 = 10;
const HARD_FROST: i32 = -1_200;
const HOT: i32 = 2_800;
const DOWNPOUR_MM: i64 = 20;
/// Mean wind of an hour from which it is a gale (Beaufort 8), in cm a second.
const GALE: i32 = 1_720;

impl DayWeather {
    /// Counts the hour that begins under `sky`.
    pub(crate) fn hour(&mut self, sky: &Sky) {
        let now = &sky.now;
        if self.hours == 0 {
            (self.low, self.high) = (now.air, now.air);
        }
        self.hours += 1;
        self.low = self.low.min(now.air);
        self.high = self.high.max(now.air);
        self.sum += i64::from(now.air);
        self.rain += i64::from(now.rain(now.air));
        self.snow += i64::from(now.snowfall(now.air));
        self.lying_mm = sky.snow[0].mm();
        self.wind = self.wind.max(now.wind);
        self.frozen = sky.lakes.iter().filter(|lake| lake.frozen()).count() as i32;
    }

    /// What was new or unusual about this day, after `before`.
    pub fn news(&self, before: &Self) -> Vec<SkyNews> {
        let fall_mm = (self.rain + self.snow) / 1_000;
        [
            (self.lying_mm >= COVERS_MM && before.lying_mm < COVERS_MM)
                .then_some(SkyNews::SnowLies(self.lying_mm)),
            (self.frozen > 0 && before.frozen == 0).then_some(SkyNews::LakesFroze),
            (self.frozen == 0 && before.frozen > 0).then_some(SkyNews::IceGone),
            (self.low <= HARD_FROST && before.low > HARD_FROST)
                .then_some(SkyNews::HardFrost(self.low)),
            (self.high >= HOT && before.high < HOT).then_some(SkyNews::Heat(self.high)),
            (fall_mm >= DOWNPOUR_MM).then_some(SkyNews::Downpour(fall_mm as i32)),
            (self.wind >= GALE && before.wind < GALE).then_some(SkyNews::Gale),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}
