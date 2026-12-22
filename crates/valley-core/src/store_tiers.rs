//! How big a store is. Food poured on the ground makes a small heap; to keep more of it a household
//! builds the store bigger, one tier after the other, once somebody has hit on how.
//!
//! A new kind of store is one more [`StoreTier`] with its size, its loss and what it is built of.

use crate::config::ValleyConfig;
use crate::cooking::Structure;
use crate::cord::food_room_kcal;
use crate::engine::{Forager, ValleyState};
use crate::food::{FoodKind, FoodLot, add_lots, kcal_per_kg_of};
use crate::forager::at_hearth;
use crate::geometry::distance;
use crate::household::members;
use crate::rng::{RngStream, StreamKind};
use crate::units::{Kcal, PerMille};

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

    /// Food lost in it each day to damp and mice.
    pub const fn loss(self, config: &ValleyConfig) -> PerMille {
        match self {
            Self::Heap => config.ground_loss_per_mille,
            // Its walls are open to the air, and no mouse minds them.
            Self::Floor | Self::Crib => config.floor_loss_per_mille,
        }
    }
}

/// What a person knows of building stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Storing {
    pub floor: bool,
    pub crib: bool,
}

/// Whether `person` knows that food keeps better on a floor of sticks.
pub fn knows_floor(person: &Forager) -> bool {
    person.storing.floor
}

/// Whether `person` knows how to wall a floor in to pile more on it.
pub fn knows_crib(person: &Forager) -> bool {
    person.storing.crib
}

fn knows(person: &Forager, tier: StoreTier) -> bool {
    match tier {
        StoreTier::Heap => true,
        StoreTier::Floor => knows_floor(person),
        StoreTier::Crib => knows_crib(person),
    }
}

fn learn(person: &mut Forager, tier: StoreTier) {
    match tier {
        StoreTier::Heap => {}
        StoreTier::Floor => person.storing.floor = true,
        StoreTier::Crib => person.storing.crib = true,
    }
}

/// The tier `person` could build their household's store up to next.
pub(crate) fn next_known(person: &Forager) -> Option<StoreTier> {
    let next = person.larder.tier_at(person.hearth).next();
    next.filter(|&tier| knows(person, tier))
}

/// Foods that are kept in a store.
const KEPT: [FoodKind; 3] = [FoodKind::Nuts, FoodKind::DriedFish, FoodKind::DriedHare];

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
    KEPT.iter()
        .map(|&food| {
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

/// Whether `lots` are more than fits in a store of `tier`.
pub fn overfull(config: &ValleyConfig, tier: StoreTier, lots: &[FoodLot]) -> bool {
    free_mm3(config, tier, lots) < 0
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

/// Takes what does not fit out of the store of `id`, the oldest first.
pub(crate) fn take_excess(state: &mut ValleyState, id: usize) -> Vec<FoodLot> {
    let config = &state.config;
    let person = &mut state.foragers[id];
    let tier = person.larder.tier_at(person.hearth);
    let mut out = Vec::new();
    while !person.store.is_empty() {
        let over = -free_mm3(config, tier, &person.store);
        if over <= 0 {
            break;
        }
        let lot = &mut person.store[0];
        let per_m3 = kcal_per_m3(config, lot.food);
        let part = (over * per_m3 / MM3_PER_M3 + 1).min(i64::from(lot.kcal.0));
        out.push(FoodLot {
            kcal: Kcal(part as i32),
            ..*lot
        });
        lot.kcal.0 -= part as i32;
        if lot.kcal.0 == 0 {
            person.store.remove(0);
        }
    }
    out
}

/// What does not fit in the store of `id` goes into the hands of those of the household who are at
/// home, and the rest is lost on the ground.
pub(crate) fn spill(state: &mut ValleyState, id: usize) {
    let mut over = take_excess(state, id);
    if over.is_empty() {
        return;
    }
    let grown = |p: &&Forager| p.nature.work_per_mille.0 >= 1_000 && at_hearth(p);
    let hands: Vec<usize> = members(state, id).filter(grown).map(|p| p.id).collect();
    for by in hands {
        for lot in &mut over {
            let person = &mut state.foragers[by];
            let fits = food_room_kcal(&state.config, person, lot.food);
            let part = Kcal(fits.min(i64::from(lot.kcal.0)) as i32);
            if part.0 > 0 {
                person.carried = add_lots(&person.carried, &[FoodLot { kcal: part, ..*lot }]);
                lot.kcal.0 -= part.0;
            }
        }
    }
    let lost: i64 = over.iter().map(|lot| i64::from(lot.kcal.0)).sum();
    state.totals.spoiled_kcal += lost;
    state.today.spoiled_kcal += lost;
}

/// Whoever has a new hearth has only a heap there: what they built is where they lived.
pub(crate) fn leave_stores_behind(state: &mut ValleyState) {
    for id in 0..state.foragers.len() {
        let p = &state.foragers[id];
        if p.alive && p.larder.at != p.hearth {
            spill(state, id);
        }
    }
}

/// A store this close does not escape anybody.
const SEEN_CM: i32 = 1_500;

/// A grown-up sees how the stores near them are built.
pub(crate) fn look_at_stores(state: &mut ValleyState, id: usize) {
    let person = &state.foragers[id];
    if person.nature.work_per_mille.0 < 1_000 || person.storing.floor && person.storing.crib {
        return;
    }
    let near = |p: &&Forager| distance(p.larder.at, person.position).0 <= SEEN_CM;
    let seen = state.foragers.iter().filter(near).map(|p| p.larder.tier);
    for tier in seen.max().unwrap_or_default().up_to() {
        learn(&mut state.foragers[id], tier);
    }
}

/// On a night when the household of `id` loses food to the damp, or has a store as full as it gets,
/// each grown-up at home may hit on how to build a better one.
pub(crate) fn think_of_stores(state: &mut ValleyState, id: usize, lost: i64, day: i64) {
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
    let grown = |p: &&Forager| p.nature.work_per_mille.0 >= 1_000 && at_hearth(p);
    let wonder: Vec<usize> = members(state, id)
        .filter(grown)
        .filter(|p| !knows(p, next))
        .map(|p| p.id)
        .collect();
    for by in wonder {
        let person = &mut state.foragers[by];
        let chance = i64::from(state.config.store_idea_per_mille.0)
            * i64::from(person.nature.openness_invent.0);
        let kind = StreamKind::StoreIdea {
            day: day as u32,
            forager_id: by as u32,
        };
        let mut rng = RngStream::for_substream(state.config.seed, kind);
        if rng.chance_in(chance.max(0) as u64, 1_000_000) {
            learn(person, next);
        }
    }
}
