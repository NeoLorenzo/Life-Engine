//! How comfortable people feel. It comes from where they have slept: what was over them, how warm
//! they were, what they lay on and how much room they had. Those who sleep badly look for something
//! better, and weigh it against the work like anything else.
//!
//! The parts and what comfort is worth are judgments (`docs/CALIBRATION.md`). Comfort does nothing
//! to the body: what the cold costs is already in the food they burn.

use crate::body::heat_made;
use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyState};
use crate::forager::at_hearth;
use crate::huts::{Hut, Tier, hut_over, parts, wind_kcal_per_hour};
use crate::kin::can_walk;
use crate::leaves::{bed_parts, cover_of, for_body};
use crate::nature::trait_factor;
use crate::tasks::TaskRecord;
use crate::units::{Kcal, Minute, PerMille};

/// Nothing left to wish for.
pub const FULL: i64 = 1_000;

/// What each part brings at most. Together they are [`FULL`].
const SHELTER: i64 = 350;
const WARMTH: i64 = 300;
pub(crate) const LEAVES: i64 = 150;
const SKINS: i64 = 100;
const ROOM: i64 = 100;
/// Floor for each sleeper beyond which more makes no difference.
const ROOMY_DM2: i64 = 250;
/// Nights of eight hours that the feeling looks back on.
const NIGHTS: i64 = 3;
const NIGHT_MINUTES: i64 = 480;
/// Work a day that someone without any comfort would do to have all of it.
const WORTH_MINUTES: i64 = 60;

/// How someone lay for a night.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rest {
    /// The shelter over them, and how much of it was covered.
    pub roof: Option<(Tier, PerMille)>,
    /// Floor for each sleeper, or `None` in the open.
    pub floor_dm2: Option<i32>,
    /// From 0 in the wind on bare ground to 1,000 with nothing lost to the cold.
    pub warmth: PerMille,
    /// Leaves under them, and soft skins, as shares of a whole bed.
    pub leaves: PerMille,
    pub skins: PerMille,
}

impl Rest {
    /// From 0 to [`FULL`].
    pub fn comfort(&self) -> i64 {
        roof_part(self.roof, self.floor_dm2)
            + of_warmth(i64::from(self.warmth.0), FULL)
            + bed_part(self.leaves, self.skins)
    }
}

/// Rain kept off, then wind kept out, then room to stand up in.
fn roof_part(roof: Option<(Tier, PerMille)>, floor_dm2: Option<i32>) -> i64 {
    let shelter = roof.map_or(0, |(tier, cover)| {
        let steps = match tier {
            Tier::LeanTo => 1,
            Tier::BarkHut => 2,
            Tier::PostHouse => 3,
        };
        SHELTER * steps * i64::from(cover.0) / 3_000
    });
    let room = floor_dm2.map_or(ROOM, |floor| {
        ROOM * i64::from(floor).min(ROOMY_DM2) / ROOMY_DM2
    });
    shelter + room
}

fn of_warmth(part: i64, whole: i64) -> i64 {
    WARMTH * part.clamp(0, whole) / whole.max(1)
}

fn bed_part(leaves: PerMille, skins: PerMille) -> i64 {
    (LEAVES * i64::from(leaves.0) + SKINS * i64::from(skins.0)) / FULL
}

/// Warmth that what someone wears adds to their nights, reckoned as a bed that keeps in as much.
fn worn(person: &Forager) -> i32 {
    person.worn_clo() * (LEAVES + SKINS) as i32 / crate::heat::BED_CLO as i32
}

impl Forager {
    /// How comfortable their last nights were, from 0 to [`FULL`], once they have slept.
    pub fn comfort(&self) -> Option<i64> {
        self.comfort.map(|felt| i64::from(felt) / 1_000)
    }

    pub fn set_comfort(&mut self, comfort: i64) {
        self.comfort = Some(comfort.clamp(0, FULL) as i32 * 1_000);
    }

    /// What is missing. Whoever has not slept yet misses nothing.
    pub(crate) fn discomfort(&self) -> i64 {
        FULL - self.comfort().unwrap_or(FULL)
    }
}

/// People who sleep in a shelter on a place of their own.
pub(crate) fn sleepers_in<'a>(
    state: &'a ValleyState,
    hut: &'a Hut,
) -> impl Iterator<Item = &'a Forager> {
    state.foragers.iter().filter(|p| {
        p.alive && p.hearth == hut.hearth && p.hut_id == Some(hut.id) && can_walk(&state.config, p)
    })
}

fn floor_each(config: &ValleyConfig, tier: Tier, places: i32, sleepers: i32) -> i32 {
    parts(config, tier, places).floor_dm2 / sleepers.max(1)
}

/// How `id` lies where they are now, after nights that cost them `rate` an hour.
fn rest_of(state: &ValleyState, id: usize, rate: i64) -> Rest {
    let (config, person) = (&state.config, &state.foragers[id]);
    let home = at_hearth(person);
    let hut = hut_over(state, id)
        .filter(|_| home)
        .map(|hut| &state.huts[hut]);
    let best = i64::from(person.nature.rates.sleep_kcal_per_hour.0);
    let worst = i64::from(person.nature.rates.cold_sleep_kcal_per_hour.0)
        + for_body(config, &person.nature, config.bare_ground_kcal_per_hour);
    let warmth = (worst - rate) * FULL / (worst - best).max(1);
    let (leaves, skins) = if home {
        bed_parts(state, id)
    } else {
        (PerMille(0), PerMille(0))
    };
    Rest {
        roof: hut.map(|hut| (hut.tier, cover_of(config, hut))),
        floor_dm2: hut.map(|hut| {
            let sleepers = sleepers_in(state, hut).count() as i32;
            floor_each(config, hut.tier, hut.sleeps, sleepers)
        }),
        warmth: PerMille((warmth.clamp(0, FULL) as i32 + worn(person)).min(FULL as i32)),
        leaves,
        skins,
    }
}

/// `id` wakes from `sleep`, and feels how it was.
pub(crate) fn feel_the_night(
    state: &mut ValleyState,
    id: usize,
    sleep: &TaskRecord,
    minute: Minute,
) {
    let slept = minute.0 - sleep.start_minute.0;
    if slept <= 0 {
        return;
    }
    let burnt = heat_made(sleep, minute);
    let felt = rest_of(state, id, burnt / slept).comfort() * 1_000;
    let person = &mut state.foragers[id];
    let before = person.comfort.map_or(felt, i64::from);
    let back = NIGHTS * NIGHT_MINUTES;
    person.comfort = Some((before + (felt - before) * slept.min(back) / back) as i32);
}

/// `id` sat up for `minutes`, on a log or on the bare ground. A log is as much better than the ground
/// as a bed of leaves is for as long.
pub(crate) fn feel_the_seat(state: &mut ValleyState, id: usize, minutes: i64, on_a_log: bool) {
    let person = &mut state.foragers[id];
    if let Some(felt) = person.comfort {
        let change = LEAVES * 1_000 * minutes / (2 * NIGHTS * NIGHT_MINUTES);
        let change = if on_a_log { change } else { -change };
        person.comfort = Some((i64::from(felt) + change).clamp(0, FULL * 1_000) as i32);
    }
}

/// What a log to sit on for `minutes` is worth to `person`, in thousandths of a minute of work.
pub(crate) fn of_a_seat(config: &ValleyConfig, person: &Forager, minutes: i64) -> i64 {
    worth(config, person, LEAVES * minutes / NIGHT_MINUTES)
}

/// Work a day, in thousandths of a minute, that `gain` more comfort is worth to someone. The less
/// they have, the more it is worth, and people high in neuroticism feel it more.
pub(crate) fn worth(config: &ValleyConfig, person: &Forager, gain: i64) -> i64 {
    worth_when(config, person, person.discomfort(), gain)
}

/// The same, were they to miss `discomfort`.
fn worth_when(config: &ValleyConfig, person: &Forager, discomfort: i64, gain: i64) -> i64 {
    let felt = trait_factor(config.neuroticism_rule, person.nature.traits.neuroticism);
    WORTH_MINUTES * gain * discomfort * i64::from(felt) / (FULL * 1_000)
}

/// What `kcal` an hour less lost to the cold is in comfort, for a grown body.
fn warmer(config: &ValleyConfig, kcal: Kcal) -> i64 {
    let range = config.cold_sleep_kcal_per_hour.0 + config.bare_ground_kcal_per_hour.0
        - config.sleep_kcal_per_hour.0;
    of_warmth(i64::from(kcal.0), i64::from(range))
}

/// What a whole shelter of this kind in place of the one over `id` is worth in comfort to all who
/// sleep there, as [`worth`] has it.
pub fn of_a_better_roof(state: &ValleyState, id: usize, tier: Tier) -> i64 {
    let config = &state.config;
    let Some(hut) = hut_over(state, id).map(|hut| &state.huts[hut]) else {
        return 0;
    };
    let sleepers = sleepers_in(state, hut).count() as i32;
    let part = |tier: Tier, cover: PerMille| {
        let floor = floor_each(config, tier, hut.sleeps, sleepers);
        roof_part(Some((tier, cover)), Some(floor))
    };
    let mut gain = part(tier, PerMille(1_000)) - part(hut.tier, cover_of(config, hut));
    // A camp's fire keeps them as warm under either.
    if tier.closed() && !hut.tier.closed() && state.foragers[id].group_id.is_none() {
        let felt = &state.felt;
        let less = felt.hut_sleep_kcal_per_hour.0 - felt.closed_sleep_kcal_per_hour.0;
        gain += warmer(config, Kcal(less));
    }
    sleepers_in(state, hut)
        .map(|p| worth(config, p, gain))
        .sum()
}

/// What it is worth in comfort to all who sleep under `hut` that it keeps out `gain` more of the
/// wind, as [`worth`] has it.
pub(crate) fn of_a_mended_roof(state: &ValleyState, hut: &Hut, gain: PerMille) -> i64 {
    let config = &state.config;
    let cover = roof_part(Some((hut.tier, gain)), Some(0));
    sleepers_in(state, hut)
        .map(|p| {
            let warm =
                warmer(config, wind_kcal_per_hour(&state.felt, p)) * i64::from(gain.0) / 1_000;
            worth(config, p, cover + warm)
        })
        .sum()
}

/// What a place under a whole lean-to for `places` is worth in comfort to someone who sleeps in the
/// open, where `wind` costs a grown body that much an hour, as [`worth`] has it.
pub(crate) fn of_a_first_roof(
    config: &ValleyConfig,
    person: &Forager,
    places: i32,
    wind: Kcal,
) -> i64 {
    let floor = floor_each(config, Tier::LeanTo, places, places);
    let gain = roof_part(Some((Tier::LeanTo, PerMille(1_000))), Some(floor))
        - roof_part(None, None)
        + warmer(config, wind);
    worth(config, person, gain)
}

/// What `person` would lose in comfort by leaving `hut` for a new shelter of the kind `next`, or for
/// a night in the open, where `wind` costs a grown body that much an hour, in thousandths of a minute
/// a day. It counts from how they would feel by then.
pub(crate) fn of_leaving(
    config: &ValleyConfig,
    person: &Forager,
    hut: &Hut,
    next: Option<Tier>,
    wind: Kcal,
) -> i64 {
    let floor = |tier| Some(floor_each(config, tier, hut.sleeps, hut.sleeps));
    let cover = cover_of(config, hut);
    let after = next.map_or_else(
        || roof_part(None, None),
        |tier| roof_part(Some((tier, PerMille(1_000))), floor(tier)),
    );
    let bared = if next.is_some() { 0 } else { cover.0 };
    let loss = roof_part(Some((hut.tier, cover)), floor(hut.tier)) - after
        + warmer(config, wind) * i64::from(bared) / 1_000;
    let loss = loss.max(0);
    let later = (person.comfort().unwrap_or(FULL) - loss).clamp(0, FULL);
    worth_when(config, person, FULL - later, loss)
}
