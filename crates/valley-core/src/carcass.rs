//! Deer that people killed. Each lies where its own way brought it, until it is cut up or rots.

use crate::config::ValleyConfig;
use crate::deer::{Antlers, Deer, Species, shoulder_mm};
use crate::units::{Kcal, Minute, PointCm};

/// Live weight of a grown animal in kg, males and then females, and the share of it that is meat
/// and other soft food, bone and sinew, in thousandths. Sources in `docs/CALIBRATION.md`.
const RED_KG: [i64; 2] = [170, 110];
const ROE_KG: [i64; 2] = [26, 24];
const FOOD_PER_MILLE: [i64; 2] = [450, 500];
const BONE_PER_MILLE: i64 = 75;
const SINEW_PER_MILLE: i64 = 2;

/// What there is on a deer besides food.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Remains {
    pub hides: i32,
    pub antlers: i32,
    pub bone_grams: i32,
    pub sinew_grams: i32,
}

impl Remains {
    pub const fn plus(self, other: Self) -> Self {
        Self {
            hides: self.hides + other.hides,
            antlers: self.antlers + other.antlers,
            bone_grams: self.bone_grams + other.bone_grams,
            sinew_grams: self.sinew_grams + other.sinew_grams,
        }
    }

    pub fn is_nothing(self) -> bool {
        self == Self::default()
    }

    pub const fn all(self) -> [i64; 4] {
        [
            self.hides as i64,
            self.antlers as i64,
            self.bone_grams as i64,
            self.sinew_grams as i64,
        ]
    }
}

/// A dead deer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carcass {
    /// The number the deer had.
    pub deer: u32,
    pub species: Species,
    pub female: bool,
    /// Its height at the shoulder, and its antlers.
    pub tall_mm: i32,
    pub antlers: Antlers,
    pub at: PointCm,
    pub facing: (i32, i32),
    pub died: Minute,
    /// Food on it when it fell, and now.
    pub whole: Kcal,
    pub left: Kcal,
    /// What else is still on it.
    pub remains: Remains,
    /// Who hit it.
    pub by: Vec<usize>,
    /// Who knows that it lies here.
    pub known_to: Vec<usize>,
    /// Where it left blood and tracks between the hit and its end, each with its second.
    pub trail: Vec<(i64, PointCm)>,
}

#[derive(Debug, Clone, Default)]
pub struct Carcasses {
    /// In the order in which they fell.
    pub list: Vec<Carcass>,
}

/// What a deer weighs in grams.
pub fn grams(config: &ValleyConfig, deer: &Deer, minute: Minute) -> i64 {
    let sex = usize::from(deer.female);
    let full = match deer.species {
        Species::Red => RED_KG,
        Species::Roe => ROE_KG,
    }[sex];
    // Weight goes with the cube of height.
    let tall = i64::from(deer.shoulder_mm(config, minute));
    let grown = i64::from(shoulder_mm(deer.species, deer.female, 6_000));
    full * 1_000 * tall * tall / grown * tall / grown / grown
}

impl Carcass {
    pub(crate) fn of(
        config: &ValleyConfig,
        deer: &Deer,
        died: Minute,
        at: PointCm,
        facing: (i32, i32),
        trail: Vec<(i64, PointCm)>,
    ) -> Self {
        let grams = grams(config, deer, died);
        let food = grams * FOOD_PER_MILLE[deer.species as usize] / 1_000;
        let whole = Kcal((food * i64::from(config.venison_kcal_per_kg.0) / 1_000) as i32);
        let antlers = deer.antlers(config, died);
        Self {
            deer: deer.id,
            species: deer.species,
            female: deer.female,
            tall_mm: deer.shoulder_mm(config, died),
            antlers,
            at,
            facing,
            died,
            whole,
            left: whole,
            remains: Remains {
                hides: 1,
                antlers: if antlers == Antlers::Hard { 2 } else { 0 },
                bone_grams: (grams * BONE_PER_MILLE / 1_000) as i32,
                sinew_grams: (grams * SINEW_PER_MILLE / 1_000) as i32,
            },
            by: Vec::new(),
            known_to: Vec::new(),
            trail,
        }
    }
}
