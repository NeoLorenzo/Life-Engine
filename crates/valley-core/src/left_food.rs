//! Food left where people lived before. Hands hold a few pounds of nuts and a winter's store is some
//! two hundred, so whoever moves takes one load along and goes back for the rest.

use crate::cord::food_room_kcal;
use crate::engine::{Forager, ValleyState};
use crate::food::{FoodLot, add_lots, take_oldest};
use crate::household::members;
use crate::stores::{spoil_store, store_kcal};
use crate::units::{Kcal, Minute, PointCm};
use crate::year::daily_loss;

/// Food of a household that lies where they lived before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftFood {
    pub at: PointCm,
    pub lots: Vec<FoodLot>,
}

/// The food `person` has lying where they lived before.
pub fn left_kcal(person: &Forager) -> i64 {
    person.left_food.iter().map(|l| store_kcal(&l.lots)).sum()
}

/// Leaves `lots` of the household of `id` lying at `at`. Only what keeps in a store lasts there.
pub(crate) fn leave(state: &mut ValleyState, id: usize, at: PointCm, lots: Vec<FoodLot>) {
    let (keeps, lost): (Vec<_>, Vec<_>) = lots.into_iter().partition(|lot| lot.food.keeps());
    let lost = store_kcal(&lost);
    state.totals.spoiled_kcal += lost;
    state.today.spoiled_kcal += lost;
    add_heap(
        &mut state.foragers[id].left_food,
        LeftFood { at, lots: keeps },
    );
}

/// Puts `heap` with others, on top of one that lies at the same spot.
pub(crate) fn add_heap(heaps: &mut Vec<LeftFood>, heap: LeftFood) {
    if heap.lots.is_empty() {
        return;
    }
    match heaps.iter_mut().find(|h| h.at == heap.at) {
        Some(there) => {
            there.lots.extend(heap.lots);
            there.lots.sort_by_key(|lot| lot.harvest_tick);
        }
        None => heaps.push(heap),
    }
}

/// Fills the hands of `person` out of `lots`, the freshest first, as that keeps longest.
fn fill_hands(state: &mut ValleyState, id: usize, lots: &mut Vec<FoodLot>) -> i64 {
    let mut taken = 0;
    while let Some(lot) = lots.last_mut() {
        let person = &mut state.foragers[id];
        let fits = food_room_kcal(&state.config, person, lot.food).min(i64::from(lot.kcal.0));
        if fits <= 0 {
            break;
        }
        let kcal = Kcal(fits as i32);
        person.carried = add_lots(&person.carried, &[FoodLot { kcal, ..*lot }]);
        lot.kcal.0 -= kcal.0;
        taken += fits;
        if lot.kcal.0 == 0 {
            lots.pop();
        }
    }
    taken
}

/// Somebody who stands where their household left food takes up all they can carry.
pub(crate) fn load_up(state: &mut ValleyState, id: usize) {
    let here = state.foragers[id].position;
    let Some(slot) = (state.foragers[id].left_food.iter()).position(|l| l.at == here) else {
        return;
    };
    let mut heap = state.foragers[id].left_food.swap_remove(slot);
    if fill_hands(state, id, &mut heap.lots) > 0 {
        state.foragers[id].store_trip = true;
    }
    add_heap(&mut state.foragers[id].left_food, heap);
}

/// Whoever has a new hearth has nothing there yet. Their food lies where they lived, but for what
/// those who are still there take along.
pub(crate) fn leave_stores_behind(state: &mut ValleyState) {
    for id in 0..state.foragers.len() {
        let p = &mut state.foragers[id];
        if !p.alive || p.store_at == p.hearth {
            continue;
        }
        let at = std::mem::replace(&mut p.store_at, p.hearth);
        let mut lots = std::mem::take(&mut p.store);
        let stones = std::mem::take(&mut p.stone_pile.stones);
        crate::stones::leave(state, at, stones);
        let there = |p: &&Forager| p.nature.work_per_mille.0 >= 1_000 && p.position == at;
        let hands: Vec<usize> = members(state, id).filter(there).map(|p| p.id).collect();
        for by in hands {
            if fill_hands(state, by, &mut lots) > 0 {
                state.foragers[by].store_trip = true;
            }
        }
        leave(state, id, at, lots);
    }
}

/// Food that lies where `id` lives again is their store.
pub(crate) fn take_back(person: &mut Forager) {
    let hearth = person.hearth;
    if let Some(slot) = person.left_food.iter().position(|l| l.at == hearth) {
        let heap = person.left_food.swap_remove(slot);
        person.store.extend(heap.lots);
        person.store.sort_by_key(|lot| lot.harvest_tick);
    }
}

/// What damp and mice take of it in a night, and what is too old to eat.
pub(crate) fn rot(state: &mut ValleyState, id: usize, minute: Minute) -> i64 {
    let config = &state.config;
    let share = daily_loss(
        config,
        minute,
        i64::from(config.ground_loss_per_mille.0) * 1_000,
    );
    let mut gone = 0;
    for heap in &mut state.foragers[id].left_food {
        let lost = store_kcal(&heap.lots) * share / 1_000_000;
        if lost > 0 {
            heap.lots = take_oldest(&heap.lots, lost).rest;
        }
        gone += lost + spoil_store(config, &mut heap.lots, minute);
    }
    state.foragers[id].left_food.retain(|h| !h.lots.is_empty());
    gone
}
