//! Skins of trapped hares. A raw one rots within days. Scraped and dried it keeps, but is stiff;
//! rubbed with the brain of the animal and smoked over a fire it turns soft and lasts for years.
//! Soft ones are slept on.

use crate::calendar::is_warm_half;
use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyState};
use crate::forager::at_hearth;
use crate::kin::{can_walk, children_at_home};
use crate::tasks::ActionReason;
use crate::units::{Kg, MINUTES_PER_DAY, Minute};

/// A skin stretched out to dry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drying {
    /// When it will be dry, if no more rain falls on it.
    pub dry: Minute,
    /// Minutes it has been wet with rain.
    pub wet: i64,
}

/// The skins somebody keeps. They weigh next to nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Skins {
    /// Raw ones, by when they were taken.
    pub fresh: Vec<Minute>,
    /// Scraped ones stretched out.
    pub drying: Vec<Drying>,
    /// How many of those hang under a roof, the first ones.
    pub inside: usize,
    pub stiff: i32,
    /// Soft ones, in their bed.
    pub soft: i32,
    /// How wet those are, in per mille.
    pub soft_wet: i32,
    /// Work begun on the next skin.
    pub begun: Option<(SkinWork, i64)>,
}

/// Someone finishing a step of the work on a skin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkinEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub work: SkinWork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkinWork {
    /// Scraping a raw skin clean and stretching it out.
    Scraping,
    /// Rubbing a dry one soft and smoking it over the fire.
    Softening,
}

/// The work on a skin that somebody is doing for this reason.
pub(crate) const fn skin_work_of(reason: ActionReason) -> Option<SkinWork> {
    match reason {
        ActionReason::ScrapingASkin => Some(SkinWork::Scraping),
        ActionReason::SofteningASkin => Some(SkinWork::Softening),
        _ => None,
    }
}

impl Skins {
    pub fn count(&self) -> i64 {
        (self.fresh.len() + self.drying.len()) as i64 + i64::from(self.stiff + self.soft)
    }

    /// Feeds everything that can differ between two runs to a digest.
    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        for v in [
            self.fresh.len() as i64,
            i64::from(self.stiff),
            i64::from(self.soft),
            i64::from(self.soft_wet),
        ] {
            write(v);
        }
        write(self.inside as i64);
        for skin in &self.drying {
            write(skin.dry.0);
            write(skin.wet);
        }
    }

    /// Takes over all the skins of `other`.
    pub(crate) fn add(&mut self, other: Self) {
        self.fresh.extend(other.fresh);
        self.drying.extend(other.drying);
        self.stiff += other.stiff;
        self.add_soft(other.soft, other.soft_wet);
    }

    /// Puts `count` more soft skins, so wet, in the bed.
    pub(crate) fn add_soft(&mut self, count: i32, wet: i32) {
        let all = self.soft + count;
        self.soft_wet = (self.soft * self.soft_wet + count * wet) / all.max(1);
        self.soft = all;
    }

    /// The leaves that the soft skins in a bed do the work of.
    pub(crate) fn as_leaves(&self, config: &ValleyConfig) -> Kg {
        Kg(self.soft.min(config.bed_skins) * config.bed_leaves.0 / config.bed_skins)
    }
}

impl SkinWork {
    pub const fn minutes(self, config: &ValleyConfig) -> i64 {
        match self {
            Self::Scraping => config.scrape_minutes.0,
            Self::Softening => config.soften_minutes.0,
        }
    }
}

/// Everybody at `person`'s home whose bed they see to: themselves, their partner and their
/// children, except those who still sleep beside a parent.
pub(crate) fn sleepers(state: &ValleyState, person: &Forager) -> Vec<usize> {
    let partner = person.partner_id.filter(|&pid| {
        let partner = &state.foragers[pid];
        partner.alive && partner.hearth == person.hearth
    });
    std::iter::once(person.id)
        .chain(partner)
        .chain(children_at_home(&state.foragers, person))
        .filter(|&who| can_walk(&state.config, &state.foragers[who]))
        .collect()
}

/// The work on skins that `id` could do at home now, if the household has a use for them.
pub(crate) fn skin_work(state: &ValleyState, id: usize, firelight: bool) -> Option<SkinWork> {
    let config = &state.config;
    let person = &state.foragers[id];
    let skins = &person.skins;
    if (skins.fresh.is_empty() && skins.stiff == 0)
        || person.nature.work_per_mille.0 < 1_000
        || !at_hearth(person)
    {
        return None;
    }
    let lacking: i32 = sleepers(state, person)
        .into_iter()
        .map(|who| (config.bed_skins - state.foragers[who].skins.soft).max(0))
        .sum();
    if !skins.fresh.is_empty() && lacking > skins.drying.len() as i32 + skins.stiff {
        Some(SkinWork::Scraping)
    } else if skins.stiff > 0 && lacking > 0 && firelight {
        Some(SkinWork::Softening)
    } else {
        None
    }
}

/// Minutes of `work` still to do on the next skin.
pub(crate) fn skin_work_left(config: &ValleyConfig, skins: &Skins, work: SkinWork) -> i64 {
    let done = skins.begun.filter(|b| b.0 == work).map_or(0, |b| b.1);
    (work.minutes(config) - done).max(1)
}

/// `minutes` of `work` by `id` on their next skin. Whoever at home has the fewest soft skins gets
/// a finished one. Returns whether the skin is done.
pub(crate) fn work_on_skin(
    state: &mut ValleyState,
    id: usize,
    work: SkinWork,
    minutes: i64,
    minute: Minute,
) -> bool {
    let config = &state.config;
    let left = skin_work_left(config, &state.foragers[id].skins, work) - minutes;
    if left > 0 {
        state.foragers[id].skins.begun = Some((work, work.minutes(config) - left));
        return false;
    }
    let dry = Minute(minute.0 + i64::from(config.skin_dry_days) * MINUTES_PER_DAY);
    let skins = &mut state.foragers[id].skins;
    skins.begun = None;
    match work {
        // It may have rotted under their hands.
        SkinWork::Scraping if skins.fresh.is_empty() => return false,
        SkinWork::Scraping => {
            skins.fresh.remove(0);
            skins.drying.push(Drying { dry, wet: 0 });
        }
        SkinWork::Softening => {
            skins.stiff -= 1;
            let gets = sleepers(state, &state.foragers[id])
                .into_iter()
                .min_by_key(|&who| (state.foragers[who].skins.soft, who != id, who))
                .unwrap_or(id);
            state.foragers[gets].skins.add_soft(1, 0);
        }
    }
    true
}

/// Every hour: raw skins rot, and scraped ones get dry, or rot if they stay wet as long.
pub(crate) fn age_skins(state: &mut ValleyState, minute: Minute) {
    let config = &state.config;
    let keeps = 60
        * i64::from(if is_warm_half(config, minute) {
            config.skin_keeps_warm_hours
        } else {
            config.skin_keeps_cold_hours
        });
    for person in &mut state.foragers {
        let skins = &mut person.skins;
        let before = skins.fresh.len();
        skins.fresh.retain(|taken| minute.0 - taken.0 < keeps);
        let stretched = skins.drying.len();
        skins.drying.retain(|skin| skin.wet < keeps);
        let gone = before - skins.fresh.len() + stretched - skins.drying.len();
        state.traps.skins_rotted += gone as i64;
        let wet = skins.drying.len();
        skins.drying.retain(|skin| skin.dry.0 > minute.0);
        skins.stiff += (wet - skins.drying.len()) as i32;
        skins.inside = skins.inside.min(skins.drying.len());
    }
}
