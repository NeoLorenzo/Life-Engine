//! What grows wild besides berries and hazels, and the rule by which each food plant bears.
//!
//! Settings hold the amounts of real life. A year here is `days_per_year` days, so what people use
//! up by the day (roots, like berries and nuts) is scaled down to it, and what only nature does by
//! the year keeps its share of a year.

use crate::calendar::window_days;
use crate::config::{CropFactors, SeasonWindow, ValleyConfig};
use crate::engine::Forager;
use crate::food::FoodKind;
use crate::units::{Kcal, Kg, Minute, PerMille};
use crate::view::PlaceKind;
use crate::year::share_of_year;

/// Settings of the wild foods, each with the number of real life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WildFoods {
    /// Clumps of burdock and other plants with a root worth digging, in glades and thin woods.
    pub burdock_per_hectare: i32,
    /// Share of the 5 m squares of land beside water where reedmace stands.
    pub reedmace_per_mille: PerMille,
    /// Food in the roots of a full-grown clump.
    pub burdock_kcal: Kcal,
    pub reedmace_kcal: Kcal,
    /// Each year a clump grows on by this share of what is there, the growth of the same year too, and
    /// this share of a whole one is sown in from around.
    pub root_growth_per_mille: PerMille,
    pub root_seeding_per_mille: PerMille,
    /// Burdock dug in an hour with a digging stick, and with the hands.
    pub stick_kcal_per_hour: Kcal,
    pub hand_dig_kcal_per_hour: Kcal,
    /// Reedmace pulled out of the mud in an hour. A stick is no help there.
    pub reedmace_kcal_per_hour: Kcal,
    pub root_kcal_per_kg: Kcal,
    pub root_keeps_hours: i32,
    /// Wood in a digging stick, the work of making it, and the digging it lasts.
    pub stick_wood: Kg,
    pub stick_make_minutes: Minute,
    pub stick_lasts_minutes: Minute,
}

impl Default for WildFoods {
    fn default() -> Self {
        Self {
            burdock_per_hectare: 3,
            reedmace_per_mille: PerMille(250),
            burdock_kcal: Kcal(720),
            reedmace_kcal: Kcal(5_000),
            root_growth_per_mille: PerMille(400),
            root_seeding_per_mille: PerMille(50),
            stick_kcal_per_hour: Kcal(1_200),
            hand_dig_kcal_per_hour: Kcal(300),
            reedmace_kcal_per_hour: Kcal(250),
            root_kcal_per_kg: Kcal(720),
            root_keeps_hours: 14 * 24,
            stick_wood: Kg(1),
            stick_make_minutes: Minute(30),
            stick_lasts_minutes: Minute(2_400),
        }
    }
}

impl WildFoods {
    /// None of them anywhere, for land that only bears what a test puts there.
    pub fn none() -> Self {
        Self {
            burdock_per_hectare: 0,
            reedmace_per_mille: PerMille(0),
            ..Self::default()
        }
    }

    /// Adds what is wrong with these settings to `errors`.
    pub(crate) fn validate(&self, errors: &mut Vec<String>) {
        for (name, value, least, most) in [
            ("burdock_per_hectare", self.burdock_per_hectare, 0, 40),
            ("reedmace_per_mille", self.reedmace_per_mille.0, 0, 1_000),
            ("burdock_kcal", self.burdock_kcal.0, 1, 100_000),
            ("reedmace_kcal", self.reedmace_kcal.0, 1, 100_000),
            (
                "root_growth_per_mille",
                self.root_growth_per_mille.0,
                0,
                5_000,
            ),
            (
                "root_seeding_per_mille",
                self.root_seeding_per_mille.0,
                0,
                1_000,
            ),
            (
                "hand_dig_kcal_per_hour",
                self.hand_dig_kcal_per_hour.0,
                1,
                5_000,
            ),
            // A stick is made because it digs faster.
            (
                "stick_kcal_per_hour",
                self.stick_kcal_per_hour.0,
                self.hand_dig_kcal_per_hour.0 + 1,
                10_000,
            ),
            (
                "reedmace_kcal_per_hour",
                self.reedmace_kcal_per_hour.0,
                1,
                5_000,
            ),
            ("root_kcal_per_kg", self.root_kcal_per_kg.0, 1, 5_000),
            ("root_keeps_hours", self.root_keeps_hours, 1, 8_760),
            ("stick_wood", self.stick_wood.0, 1, 5),
            (
                "stick_make_minutes",
                self.stick_make_minutes.0 as i32,
                1,
                600,
            ),
            (
                "stick_lasts_minutes",
                self.stick_lasts_minutes.0 as i32,
                60,
                100_000,
            ),
        ] {
            if value < least || value > most {
                errors.push(format!(
                    "wild.{name} ({value}) out of range [{least}..={most}]"
                ));
            }
        }
    }
}

/// How a plant bears once a year: over its season, more in some years than in others, and losing
/// some of what hangs or lies there to rot and animals each day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Crop {
    pub season: SeasonWindow,
    pub factors: CropFactors,
    pub per_year: Kcal,
    pub loss_per_day: PerMille,
}

/// The crop of a plant, or `None` for one that bears none, such as a root that stands in the ground
/// all year.
pub(crate) const fn crop_rule(config: &ValleyConfig, kind: PlaceKind) -> Option<Crop> {
    match kind {
        PlaceKind::BerryThicket => Some(Crop {
            season: config.berry_season,
            factors: config.berry_year_factors,
            per_year: config.berry_kcal_per_year,
            loss_per_day: config.berry_loss_per_mille_per_day,
        }),
        PlaceKind::HazelThicket => Some(Crop {
            season: config.nut_season,
            factors: config.hazel_year_factors,
            per_year: config.hazel_kcal_per_year,
            loss_per_day: config.nut_loss_per_mille_per_day,
        }),
        PlaceKind::WoodStand
        | PlaceKind::StoneOutcrop
        | PlaceKind::Burdock
        | PlaceKind::Reedmace => None,
    }
}

/// The food people take from a plant, or `None` where there is nothing to eat.
pub const fn food_of(kind: PlaceKind) -> Option<FoodKind> {
    match kind {
        PlaceKind::BerryThicket => Some(FoodKind::Berries),
        PlaceKind::HazelThicket => Some(FoodKind::Nuts),
        PlaceKind::Burdock | PlaceKind::Reedmace => Some(FoodKind::Roots),
        PlaceKind::WoodStand | PlaceKind::StoneOutcrop => None,
    }
}

/// Food in a full-grown clump of roots here.
pub(crate) fn root_capacity(config: &ValleyConfig, kind: PlaceKind) -> Kcal {
    let real = match kind {
        PlaceKind::Burdock => config.wild.burdock_kcal,
        PlaceKind::Reedmace => config.wild.reedmace_kcal,
        _ => return Kcal::ZERO,
    };
    Kcal(share_of_year(config.days_per_year, i64::from(real.0)).max(1) as i32)
}

/// What a clump that holds `held` of `capacity` puts on today. Roots grow while there are leaves. A
/// day's growth is a fraction of a kcal, so `phase` thousandths make it whole on different days for
/// different clumps.
pub(crate) fn root_growth(
    config: &ValleyConfig,
    held: i32,
    capacity: i32,
    day_of_year: i64,
    phase: i64,
) -> i32 {
    let (start, end) = window_days(config.days_per_year, config.leaf_season);
    if held >= capacity || !(start..end).contains(&day_of_year) {
        return 0;
    }
    let a_year = i64::from(held) * i64::from(config.wild.root_growth_per_mille.0)
        + i64::from(capacity) * i64::from(config.wild.root_seeding_per_mille.0);
    let days = end - start;
    let grown = (a_year + phase * days) / (1_000 * days);
    (grown as i32).min(capacity - held)
}

/// What a person digs out in an hour where a full clump of `kind` stands, with the stick they have.
/// Whoever is quick at picking berries is quick at this.
pub fn dig_rate(config: &ValleyConfig, person: &Forager, kind: PlaceKind) -> i32 {
    let with_stick = person.digging_stick.is_some();
    dig_rate_with(config, person, kind, with_stick)
}

pub(crate) fn dig_rate_with(
    config: &ValleyConfig,
    person: &Forager,
    kind: PlaceKind,
    with_stick: bool,
) -> i32 {
    let wild = &config.wild;
    let full = match kind {
        PlaceKind::Burdock if with_stick => wild.stick_kcal_per_hour,
        PlaceKind::Burdock => wild.hand_dig_kcal_per_hour,
        PlaceKind::Reedmace => wild.reedmace_kcal_per_hour,
        _ => return 0,
    };
    (i64::from(full.0) * i64::from(person.skills.forage_rate)
        / i64::from(config.berry_kcal_per_hour.0.max(1))) as i32
}
