//! How big a store is. Food poured on the ground makes a heap, which the damp and the mice get at; to
//! keep more of it safe a household builds the store bigger, one tier after the other, once somebody
//! has hit on how. What does not fit lies on the ground beside it.
//!
//! A new kind of store is one more [`StoreTier`] with its size, its loss and what it is built of.

use crate::config::ValleyConfig;
use crate::cooking::Structure;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::food::{FoodKind, FoodLot, kcal_per_kg_of};
use crate::forager::at_hearth;
use crate::geometry::distance;
use crate::household::members;
use crate::lore::{How, ONE, Skill, learn, wonder};
use crate::units::{Minute, PerMille};

/// What a store lies in, the smallest first. Each is built onto the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum StoreTier {
    /// Poured on the bare ground.
    #[default]
    Heap,
    /// On sticks laid side by side.
    Floor,
    /// On a floor with low walls of stacked sticks round it.
    Crib,
}

impl StoreTier {
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Heap => Some(Self::Floor),
            Self::Floor => Some(Self::Crib),
            Self::Crib => None,
        }
    }

    /// The tier that `what` makes of a store, if it is part of one.
    pub const fn of(what: Structure) -> Option<Self> {
        match what {
            Structure::Floor => Some(Self::Floor),
            Structure::Crib => Some(Self::Crib),
            _ => None,
        }
    }

    /// What has to be built for it on top of the tier before.
    pub const fn step(self) -> Option<Structure> {
        match self {
            Self::Heap => None,
            Self::Floor => Some(Structure::Floor),
            Self::Crib => Some(Structure::Crib),
        }
    }

    /// This tier and all those it is built on.
    fn up_to(self) -> impl Iterator<Item = Self> {
        [Self::Heap, Self::Floor, Self::Crib]
            .into_iter()
            .filter(move |&tier| tier <= self)
    }

    /// Everything that has been built for it.
    pub fn parts(self) -> impl Iterator<Item = Structure> {
        self.up_to().filter_map(Self::step)
    }

    pub fn litres(self, config: &ValleyConfig) -> i64 {
        i64::from(match self {
            Self::Heap => config.heap_litres,
            Self::Floor => config.floor_litres,
            Self::Crib => config.crib_litres,
        })
    }

    /// Food lost in it each natural day to damp and mice: see [`crate::year`].
    pub const fn loss(self, config: &ValleyConfig) -> PerMille {
        match self {
            Self::Heap => config.ground_loss_per_mille,
            // Its walls are open to the air, and no mouse minds them.
            Self::Floor | Self::Crib => config.floor_loss_per_mille,
        }
    }
}

fn knows(person: &Forager, tier: StoreTier) -> bool {
    tier.step().is_none_or(|what| person.knows(Skill::of(what)))
}

/// The tier `person` could build their household's store up to next.
pub(crate) fn next_known(person: &Forager) -> Option<StoreTier> {
    let next = person.larder.tier_at(person.hearth).next();
    next.filter(|&tier| knows(person, tier))
}

/// Kcal in a cubic metre of `food`, loosely heaped.
fn kcal_per_m3(config: &ValleyConfig, food: FoodKind) -> i64 {
    let heaped = if food.is_dried() {
        config.dried_kg_per_m3
    } else {
        config.nut_kg_per_m3
    };
    i64::from(kcal_per_kg_of(config, food).0) * i64::from(heaped)
}

const MM3_PER_M3: i64 = 1_000_000_000;

fn store_mm3(config: &ValleyConfig, lots: &[FoodLot]) -> i64 {
    FoodKind::ALL
        .into_iter()
        .filter(|food| food.keeps())
        .map(|food| {
            let of = lots.iter().filter(|lot| lot.food == food);
            let kcal: i64 = of.map(|lot| i64::from(lot.kcal.0)).sum();
            kcal * MM3_PER_M3 / kcal_per_m3(config, food)
        })
        .sum()
}

/// The room `lots` take up, in millilitres.
pub fn store_ml(config: &ValleyConfig, lots: &[FoodLot]) -> i64 {
    store_mm3(config, lots) / 1_000
}

fn free_mm3(config: &ValleyConfig, tier: StoreTier, lots: &[FoodLot]) -> i64 {
    tier.litres(config) * 1_000_000 - store_mm3(config, lots)
}

/// What damp and mice take in a natural day of `lots` kept in a store of `tier`, in thousandths of a
/// kcal. What does not fit in it lies on the ground.
pub fn loss_milli(config: &ValleyConfig, tier: StoreTier, lots: &[FoodLot]) -> i64 {
    let kcal: i64 = lots.iter().map(|lot| i64::from(lot.kcal.0)).sum();
    let beside = kcal * ground_per_mille(config, tier, lots) / 1_000;
    let ground = i64::from(config.ground_loss_per_mille.0);
    (kcal - beside) * i64::from(tier.loss(config).0) + beside * ground
}

/// How much of `lots` lies on the ground beside a store of `tier`, for want of room in it.
pub fn ground_per_mille(config: &ValleyConfig, tier: StoreTier, lots: &[FoodLot]) -> i64 {
    let all = store_mm3(config, lots);
    (all - tier.litres(config) * 1_000_000).max(0) * 1_000 / all.max(1)
}

/// How much of `food` still fits with `lots` in a store of `tier`.
pub fn room_kcal(config: &ValleyConfig, tier: StoreTier, lots: &[FoodLot], food: FoodKind) -> i64 {
    free_mm3(config, tier, lots).max(0) * kcal_per_m3(config, food) / MM3_PER_M3
}

/// Whether there is not even room for what two hands bring home.
pub fn is_full(config: &ValleyConfig, tier: StoreTier, lots: &[FoodLot]) -> bool {
    let nuts = FoodKind::Nuts;
    let handful = i64::from(config.hands_food_kg.0) * i64::from(kcal_per_kg_of(config, nuts).0);
    room_kcal(config, tier, lots, nuts) < handful
}

/// A store this close does not escape anybody.
const SEEN_CM: i32 = 1_500;

/// A grown-up sees how the stores near them are built, and has it from someone who lives by one.
pub(crate) fn look_at_stores(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let person = &state.foragers[id];
    if person.nature.work_per_mille.0 < 1_000 || knows(person, StoreTier::Crib) {
        return;
    }
    let near = |p: &&Forager| distance(p.larder.at, person.position).0 <= SEEN_CM;
    let mut seen = Vec::new();
    for tier in [StoreTier::Floor, StoreTier::Crib] {
        if knows(person, tier) {
            continue;
        }
        let stands = |p: &&Forager| p.larder.tier >= tier;
        let from = state
            .foragers
            .iter()
            .filter(near)
            .filter(stands)
            .flat_map(|p| members(state, p.id))
            .find(|p| p.id != id && knows(p, tier));
        seen.extend(tier.step().zip(from.map(|p| p.id)));
    }
    for (what, from) in seen {
        let skill = Skill::of(what);
        learn(state, id, skill, How::Seen, Some(from), minute, events);
    }
}

/// On a night when the household of `id` loses food to the damp, or has a store as full as it gets,
/// each grown-up at home may hit on how to build a better one.
pub(crate) fn think_of_stores(
    state: &mut ValleyState,
    id: usize,
    lost: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let holder = &state.foragers[id];
    if !holder.alive || holder.household != id || holder.store.is_empty() {
        return;
    }
    let tier = holder.larder.tier_at(holder.hearth);
    let Some(next) = tier.next() else { return };
    let better = next.loss(&state.config) < tier.loss(&state.config);
    if !(better && lost > 0 || is_full(&state.config, tier, &holder.store)) {
        return;
    }
    let Some(what) = next.step() else { return };
    let home: Vec<usize> = members(state, id)
        .filter(|p| at_hearth(p))
        .map(|p| p.id)
        .collect();
    for by in home {
        wonder(state, by, Skill::of(what), ONE, minute, events);
    }
}
