//! Bracken: ferns that stand man-high in the thin woods and their edges by the end of summer, turn
//! brown at the first frosts and lie flat through the winter. People pull it for beds and roofs as
//! they pick leaves (`leaves.rs`). A plant of the land table is what grows in one 5 m square.

use crate::calendar::day_of_year;
use crate::config::ValleyConfig;
use crate::places::{PlaceStocks, PlaceTable, Taken};
use crate::units::{Kg, Minute, PerMille, PointCm};

/// How bracken grows. The numbers and where they come from are in `docs/CALIBRATION.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrackenRules {
    /// Clumps on a hectare of the valley, each what grows in a square of 5 m.
    pub clumps_per_hectare: i32,
    /// Dry weight of a clump at the end of summer.
    pub clump_kg: Kg,
    /// When the first fronds come up, when they are full-grown, and when frost turns them brown.
    pub comes_up: PerMille,
    pub full_grown: PerMille,
    pub turns_brown: PerMille,
    /// Share of the dead fronds that rots before the next ones come up.
    pub winter_loss: PerMille,
    /// What a person of ordinary grip pulls in an hour.
    pub pull_kg_per_hour: Kg,
}

impl Default for BrackenRules {
    fn default() -> Self {
        Self {
            clumps_per_hectare: 20,
            clump_kg: Kg(15),
            comes_up: PerMille(85),
            full_grown: PerMille(340),
            turns_brown: PerMille(640),
            winter_loss: PerMille(120),
            pull_kg_per_hour: Kg(50),
        }
    }
}

impl BrackenRules {
    pub(crate) fn validate(&self, errors: &mut Vec<String>) {
        if !(0..=400).contains(&self.clumps_per_hectare) {
            errors.push("bracken clumps_per_hectare must be in 0..=400".to_string());
        }
        if self.clump_kg.0 <= 0 || self.pull_kg_per_hour.0 <= 0 {
            errors.push("bracken clump_kg and pull_kg_per_hour must be positive".to_string());
        }
        let seasons = [self.comes_up, self.full_grown, self.turns_brown];
        if self.comes_up.0 < 0 || !seasons.is_sorted_by(|a, b| a < b) || self.turns_brown.0 >= 1_000
        {
            errors.push("bracken must come up, be full-grown and turn brown in a year".to_string());
        }
        if !(0..=1_000).contains(&self.winter_loss.0) {
            errors.push("bracken winter_loss must be in 0..=1000".to_string());
        }
    }

    /// The day of the year on which something at `share` of it happens.
    fn day(config: &ValleyConfig, share: PerMille) -> i64 {
        i64::from(config.days_per_year) * i64::from(share.0) / 1_000
    }
}

/// The day on which the fronds that stand or lie on the day of `minute` came up.
fn came_up(config: &ValleyConfig, minute: Minute) -> i64 {
    let first = BrackenRules::day(config, config.bracken.comes_up);
    let day = day_of_year(config, minute);
    let ago = (day - first).rem_euclid(i64::from(config.days_per_year));
    minute.day() - ago
}

/// Whether the day of `minute` is the one on which new fronds come up.
pub(crate) fn comes_up(config: &ValleyConfig, minute: Minute) -> bool {
    came_up(config, minute) == minute.day()
}

/// How tall the fronds are, against full-grown ones, and how much of a year ago they turned brown:
/// less than nothing while they are green.
pub fn look_of(config: &ValleyConfig, minute: Minute) -> (PerMille, PerMille) {
    let rules = &config.bracken;
    let day = |share| BrackenRules::day(config, share);
    let today = minute.day() - came_up(config, minute) + day(rules.comes_up);
    let grows = (day(rules.full_grown) - day(rules.comes_up)).max(1);
    let grown = (today - day(rules.comes_up) + 1).clamp(0, grows);
    let brown = (today - day(rules.turns_brown)) * 1_000 / i64::from(config.days_per_year);
    (
        PerMille((grown * 1_000 / grows) as i32),
        PerMille(brown as i32),
    )
}

/// Dry fronds that stand or lie in a clump nobody has cut. They put on weight faster and faster
/// until they are full-grown. Dead ones are as good to lie on, and rot slowly.
pub fn bracken_of_a_clump(config: &ValleyConfig, minute: Minute) -> Kg {
    let rules = &config.bracken;
    let (grown, brown) = look_of(config, minute);
    let full = i64::from(rules.clump_kg.0);
    if brown.0 < 0 {
        let grown = i64::from(grown.0);
        return Kg((full * grown * grown / 1_000_000) as i32);
    }
    let day = |share| BrackenRules::day(config, share);
    let dead = day(rules.turns_brown) - day(rules.comes_up);
    let winter = (i64::from(config.days_per_year) - dead).max(1);
    let gone = minute.day() - came_up(config, minute) - dead;
    let lost = i64::from(rules.winter_loss.0) * gone / winter;
    Kg((full * (1_000 - lost) / 1_000) as i32)
}

/// How well bracken grows on dry soil where nothing else stands, against other such ground. `thick`,
/// `woods` and `soil` are from 0 to 1,000: how much of it gathers there, how dense the trees are
/// around, and how rich the soil, where pines have the poor end. It wants light, and spreads under
/// thin woods; it fails in deep shade; and it does best on sour, well drained slopes. `rise` is in
/// thousandths.
pub(crate) fn likes(thick: i32, woods: i32, soil: i32, rise: i32) -> i64 {
    let patchy = i64::from(thick - 450).max(0).pow(2) / 300;
    let light = if woods < 350 {
        700 + woods * 300 / 350
    } else {
        (1_000 - 2 * (woods - 350)).max(0)
    };
    let sour = (800 - soil).clamp(100, 600);
    let drained = 600 + rise.clamp(0, 400);
    patchy * i64::from(light) * i64::from(sour) / 600 * i64::from(drained) / 1_000_000
}

impl PlaceStocks {
    /// What is left in one clump of the `per_clump` kg that an uncut one holds now.
    #[inline]
    pub fn bracken_left(&self, clump: usize, per_clump: Kg) -> i32 {
        let cut = self.bracken_cut.get(&(clump as u32)).unwrap_or(&0);
        (per_clump.0 - cut).max(0)
    }

    /// What is missing from the clumps of one place.
    pub fn bracken_gone(&self, places: &PlaceTable, id: usize, per_clump: Kg) -> i32 {
        let clumps = places.plants(id);
        self.bracken_cut
            .range(clumps.start as u32..clumps.end as u32)
            .map(|(_, cut)| per_clump.0.min(*cut))
            .sum()
    }

    /// Pulls up to `wanted` kg of fronds, from the clump nearest to `from` first.
    pub(crate) fn take_bracken(
        &mut self,
        places: &PlaceTable,
        id: usize,
        wanted: i32,
        from: PointCm,
        per_clump: Kg,
    ) -> Taken {
        let mut taken = Taken::default();
        for clump in places.plants_from(id, from) {
            if taken.amount >= wanted {
                break;
            }
            let some = (wanted - taken.amount).min(self.bracken_left(clump, per_clump));
            if some > 0 {
                *self.bracken_cut.entry(clump as u32).or_default() += some;
                taken.amount += some;
                taken.last = Some(clump);
            }
        }
        taken
    }
}

/// How much of `taken` kg out of a heap of `heap` is bracken, when `bracken` of the heap is.
pub(crate) const fn share_of(bracken: Kg, heap: Kg, taken: i32) -> i32 {
    if heap.0 <= 0 {
        return 0;
    }
    let heap = heap.0 as i64;
    ((bracken.0 as i64 * taken as i64 + heap / 2) / heap) as i32
}

/// Whether anything is to be had for a roof: leaves on or under the trees, or bracken that someone
/// `knows_bracken` of.
pub(crate) fn roof_to_be_had(config: &ValleyConfig, minute: Minute, knows_bracken: bool) -> bool {
    crate::leaves::leaves_of_a_tree(config, minute) > Kg::ZERO
        || knows_bracken && bracken_of_a_clump(config, minute) > Kg::ZERO
}

/// The minute since when what someone saw of a clump still counts.
pub(crate) fn fronds_since(config: &ValleyConfig, minute: Minute) -> i64 {
    Minute::from_days(came_up(config, minute)).0
}
