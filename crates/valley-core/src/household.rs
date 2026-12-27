//! One stock for each household: the food, firewood, racks and floor of a couple and the children
//! at their hearth.
//!
//! The stock lies in the fields of one person, whom [`Forager::household`] names for everybody of
//! the household. Whoever wakes up takes it in hand and it goes back when they are done, so everyone
//! has the use of it wherever the others are.

use std::collections::{BTreeMap, BTreeSet};

use crate::cooking::{Structure, drop_building};
use crate::damp::Kept;
use crate::drying::{Larder, add_larder};
use crate::engine::{Forager, ValleyState};
use crate::food::FoodLot;
use crate::forager::at_hearth;
use crate::growth::{age_milli, day_need};
use crate::left_food::{LeftFood, add_heap};
use crate::stones::StonePile;
use crate::store_tiers::StoreTier;
use crate::stores::{DependentChild, day_kcal, family_day_kcal, store_kcal, store_target};
use crate::tasks::ActionReason;
use crate::units::{Kcal, Kg, Minute, PerMille, PointCm};
use crate::vessels::{Bucket, join};
use crate::warming::more_wood_for_the_cold;

/// What a household keeps at its hearth.
struct Stock {
    store: Vec<FoodLot>,
    store_at: PointCm,
    larder: Larder,
    left_food: Vec<LeftFood>,
    wood: Kg,
    stacked: Kg,
    bucket: Option<Bucket>,
    stones: StonePile,
    kept: Kept,
}

impl Stock {
    fn is_empty(&self) -> bool {
        self.store.is_empty()
            && self.larder.is_bare()
            && self.left_food.is_empty()
            && self.wood.0 == 0
            && self.bucket.is_none()
            && self.stones.is_bare()
    }
}

/// Firewood of `person` that is at home and not in their arms.
pub fn home_wood(person: &Forager) -> Kg {
    Kg((person.wood.0 - person.trip_wood.0).max(0))
}

/// Whether `person` holds anything that belongs to a household.
pub(crate) fn holds_stock(person: &Forager) -> bool {
    !person.store.is_empty()
        || !person.larder.is_bare()
        || !person.left_food.is_empty()
        || home_wood(person).0 > 0
        || person.bucket.is_some()
        || !person.stone_pile.is_bare()
}

fn lift(person: &mut Forager) -> Stock {
    let wood = home_wood(person);
    person.wood.0 -= wood.0;
    Stock {
        store: std::mem::take(&mut person.store),
        store_at: person.store_at,
        larder: std::mem::replace(&mut person.larder, Larder::none(person.hearth)),
        left_food: std::mem::take(&mut person.left_food),
        wood,
        stacked: std::mem::replace(&mut person.stacked, Kg::ZERO).min(wood),
        bucket: person.bucket.take(),
        stones: std::mem::take(&mut person.stone_pile),
        kept: std::mem::take(&mut person.kept),
    }
}

/// Puts `stock` with what `id` has.
fn add_stock(state: &mut ValleyState, id: usize, mut stock: Stock, minute: Minute) {
    if stock.is_empty() {
        return;
    }
    let person = &mut state.foragers[id];
    person.wood.0 += stock.wood.0;
    person.stacked.0 += stock.stacked.0;
    person.kept.add(stock.kept);
    for heap in stock.left_food {
        add_heap(&mut person.left_food, heap);
    }
    // What does not lie at their hearth stays where it is.
    let hearth = person.hearth;
    let stores = [
        (person.store_at, &mut person.store),
        (stock.store_at, &mut stock.store),
    ];
    let mut left = Vec::new();
    let piles = [&mut person.stone_pile, &mut stock.stones];
    for ((at, store), pile) in stores.into_iter().zip(piles) {
        if at != hearth {
            let lots = std::mem::take(store);
            add_heap(&mut person.left_food, LeftFood { at, lots });
            left.push((at, std::mem::take(&mut pile.stones)));
        }
    }
    person.stone_pile.add(&stock.stones);
    person.store_at = hearth;
    if person.store.is_empty() {
        person.store = stock.store;
    } else {
        person.store.extend(stock.store);
        person.store.sort_by_key(|lot| lot.harvest_tick);
    }
    for (at, stones) in left {
        crate::stones::leave(state, at, stones);
    }
    add_larder(state, id, stock.larder, minute);
    if let Some(bucket) = stock.bucket {
        join(state, id, bucket);
    }
}

/// Everybody of the household of `id`, in ID order.
pub fn members(state: &ValleyState, id: usize) -> impl Iterator<Item = &Forager> {
    let home = state.foragers[id].household;
    state
        .foragers
        .iter()
        .filter(move |p| p.alive && p.household == home)
}

/// The even share `id` has of the food their household keeps.
pub fn share_kcal(state: &ValleyState, id: usize) -> i64 {
    let p = &state.foragers[id];
    if !p.alive {
        return store_kcal(&p.store);
    }
    let stored = store_kcal(&state.foragers[p.household].store);
    let n = members(state, id).count().max(1) as i64;
    // What does not divide counts for whoever keeps it.
    stored / n + if p.household == id { stored % n } else { 0 }
}

/// Whose household `id` belongs to: their own and their partner's, else that of a parent at their
/// hearth. Orphans belong to whoever took them in, and until somebody has, to the eldest of them.
fn keeper(state: &ValleyState, id: usize) -> usize {
    let people = &state.foragers;
    let mut at = id;
    // Every step leads to somebody older, or to the grown-up who raises an orphan.
    for _ in 0..people.len() {
        let p = &people[at];
        let here = |&o: &usize| people[o].alive && people[o].hearth == p.hearth;
        if let Some(partner) = p.partner_id.filter(here) {
            return at.min(partner);
        }
        if let Some(carer) = p.raised_by.filter(here) {
            at = carer;
            continue;
        }
        let parents = [p.mother_id, p.father_id];
        if parents == [None, None] {
            return at;
        }
        let next = parents.into_iter().flatten().find(here).or_else(|| {
            let shares = |a: Option<usize>, b: Option<usize>| a.is_some() && a == b;
            let mut best_sib: Option<(Minute, usize)> = None;
            for o in people {
                if o.alive
                    && o.hearth == p.hearth
                    && o.raised_by.is_none()
                    && (o.birth_minute, o.id) < (p.birth_minute, p.id)
                    && (shares(o.mother_id, p.mother_id) || shares(o.father_id, p.father_id))
                    && best_sib.is_none_or(|b| (o.birth_minute, o.id) < b)
                {
                    best_sib = Some((o.birth_minute, o.id));
                }
            }
            best_sib.map(|(_, oid)| oid)
        });
        match next {
            Some(next) => at = next,
            None => return at,
        }
    }
    at
}

/// Joins the stocks of people who have come to live together, divides those of people who have
/// parted, and puts each with whoever keeps it for their household.
pub(crate) fn settle(state: &mut ValleyState, minute: Minute) {
    // Fast scan: check whether everything is already settled, or whether exactly one household
    // simply hands its whole stock back to a single keeper (the common case after `take_up`).
    let mut stray_stock = false;
    let mut single_change: Option<(usize, usize)> = None;
    let mut multi_change = false;
    for p in &state.foragers {
        if !p.alive {
            continue;
        }
        let k = keeper(state, p.id);
        if p.household != p.id && holds_stock(p) {
            stray_stock = true;
        }
        if p.household != k {
            match single_change {
                None => single_change = Some((p.household, k)),
                Some((old, new)) if old == p.household && new == k => {}
                _ => multi_change = true,
            }
        }
    }
    if !stray_stock && single_change.is_none() {
        return;
    }
    if !stray_stock
        && !multi_change
        && let Some((old_home, new_home)) = single_change
    {
        // Confirm every living member of `old_home` moves to `new_home` (no split).
        let all_same = state
            .foragers
            .iter()
            .filter(|p| p.alive && p.household == old_home)
            .all(|p| keeper(state, p.id) == new_home);
        if all_same {
            let stock = lift(&mut state.foragers[old_home]);
            for p in &mut state.foragers {
                if p.alive && p.household == old_home {
                    p.household = new_home;
                }
            }
            add_stock(state, new_home, stock, minute);
            return;
        }
    }
    // Whatever came into somebody's hands for home belongs with the rest.
    for id in 0..state.foragers.len() {
        let p = &mut state.foragers[id];
        if p.alive && p.household != id && holds_stock(p) {
            let home = p.household;
            let stock = lift(p);
            add_stock(state, home, stock, minute);
        }
    }
    let wanted: Vec<usize> = (0..state.foragers.len())
        .map(|id| keeper(state, id))
        .collect();
    let changed: BTreeSet<usize> = state
        .foragers
        .iter()
        .filter(|p| p.alive && p.household != wanted[p.id])
        .map(|p| p.household)
        .collect();
    let mut shares = Vec::new();
    for &home in &changed {
        let mut sides: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for p in members(state, home) {
            sides.entry(wanted[p.id]).or_default().push(p.id);
        }
        let stock = lift(&mut state.foragers[home]);
        shares.push(divide(state, stock, sides));
    }
    for p in state.foragers.iter_mut().filter(|p| p.alive) {
        p.household = wanted[p.id];
    }
    for mut sides in shares {
        let (stays, stock) = sides.pop().expect("somebody lived there");
        for (to, share) in sides {
            add_stock(state, to, share, minute);
        }
        add_stock(state, stays, stock, minute);
    }
}

/// Shares `stock` out by what each side eats in a day. Racks, floor and bucket go with the side that lives
/// where they stand, or with the eldest. That side comes last.
fn divide(
    state: &ValleyState,
    mut stock: Stock,
    sides: BTreeMap<usize, Vec<usize>>,
) -> Vec<(usize, Stock)> {
    if let (1, Some((&only, _))) = (sides.len(), sides.first_key_value()) {
        return vec![(only, stock)];
    }
    let stays = sides
        .iter()
        .min_by_key(|(_, people)| {
            people
                .iter()
                .map(|&id| {
                    let p = &state.foragers[id];
                    (p.hearth != stock.larder.at, p.birth_minute, id)
                })
                .min()
        })
        .map(|(&side, _)| side);
    let need = |people: &[usize]| people.iter().map(|&id| need_kcal(state, id)).sum::<i64>();
    let all = sides
        .values()
        .map(|people| need(people))
        .sum::<i64>()
        .max(1);
    let mut before = 0;
    let mut out = Vec::new();
    for (&side, people) in &sides {
        let upto = before + need(people);
        let part = |amount: i32| {
            let amount = i64::from(amount);
            (amount * upto / all - amount * before / all) as i32
        };
        let share = |lots: &[FoodLot]| -> Vec<FoodLot> {
            let lots = lots.iter().map(|lot| FoodLot {
                kcal: Kcal(part(lot.kcal.0)),
                ..*lot
            });
            lots.filter(|lot| lot.kcal.0 > 0).collect()
        };
        let hearth = state.foragers[side].hearth;
        let mut left_food = Vec::new();
        for heap in &stock.left_food {
            let lots = share(&heap.lots);
            add_heap(&mut left_food, LeftFood { at: heap.at, lots });
        }
        let wood = Kg(part(stock.wood.0));
        out.push((
            side,
            Stock {
                store: share(&stock.store),
                store_at: stock.store_at,
                left_food,
                larder: if Some(side) == stays {
                    std::mem::replace(&mut stock.larder, Larder::none(hearth))
                } else {
                    Larder::none(hearth)
                },
                wood,
                stacked: Kg(part(stock.stacked.0)).min(wood),
                bucket: stock.bucket.take_if(|_| Some(side) == stays),
                stones: if Some(side) == stays {
                    std::mem::take(&mut stock.stones)
                } else {
                    StonePile::default()
                },
                kept: stock.kept.part(|v| v * upto / all - v * before / all),
            },
        ));
        before = upto;
    }
    out.sort_by_key(|&(side, _)| Some(side) == stays);
    out
}

/// `id` takes the stock of their household in hand.
pub(crate) fn take_up(state: &mut ValleyState, id: usize, minute: Minute) {
    let home = state.foragers[id].household;
    if home == id {
        return;
    }
    let stock = lift(&mut state.foragers[home]);
    for p in &mut state.foragers {
        if p.alive && p.household == home {
            p.household = id;
        }
    }
    add_stock(state, id, stock, minute);
}

/// Lets one person of each other household among `near` speak for it, with its stock in hand: someone
/// at home if they can. Returns those who leave it to another, among them everyone `id` lives with.
pub(crate) fn speakers(
    state: &mut ValleyState,
    id: usize,
    near: &[usize],
    minute: Minute,
) -> Vec<usize> {
    let people = &state.foragers;
    let mut speaker: BTreeMap<usize, (bool, bool, usize)> = BTreeMap::new();
    for &o in near.iter().filter(|&&o| o != id && people[o].alive) {
        let p = &people[o];
        if p.household != people[id].household {
            let key = (!at_hearth(p), p.household != o, o);
            let best = speaker.entry(p.household).or_insert(key);
            *best = key.min(*best);
        }
    }
    let speak: Vec<usize> = speaker.values().map(|&(_, _, o)| o).collect();
    for &o in &speak {
        take_up(state, o, minute);
    }
    near.iter()
        .copied()
        .filter(|&o| o != id && state.foragers[o].alive && !speak.contains(&o))
        .collect()
}

/// Leaves the stock of a household to those of it who do not move, less the share of `leavers`,
/// which is returned for them to carry.
pub(crate) fn part_with(
    state: &mut ValleyState,
    leavers: &[usize],
    stayers: &[usize],
    minute: Minute,
) -> Vec<FoodLot> {
    let (first, left) = (leavers[0], stayers[0]);
    let home = state.foragers[first].household;
    let mut stock = lift(&mut state.foragers[home]);
    let need = |people: &[usize]| people.iter().map(|&id| need_kcal(state, id)).sum::<i64>();
    let (theirs, others) = (need(leavers), need(stayers));
    let mut taken = Vec::new();
    for lot in &mut stock.store {
        let part = Kcal((i64::from(lot.kcal.0) * theirs / (theirs + others).max(1)) as i32);
        lot.kcal.0 -= part.0;
        if part.0 > 0 {
            taken.push(FoodLot { kcal: part, ..*lot });
        }
    }
    stock.store.retain(|lot| lot.kcal.0 > 0);
    for &id in leavers {
        state.foragers[id].household = first;
    }
    for &id in stayers {
        state.foragers[id].household = left;
    }
    add_stock(state, left, stock, minute);
    taken
}

/// What `id` eats in a day, with an unborn child.
pub(crate) fn need_kcal(state: &ValleyState, id: usize) -> i64 {
    let (config, p) = (&state.config, &state.foragers[id]);
    if p.nature.work_per_mille.0 < 1_000 {
        let age = age_milli(config, p.birth_minute, state.minute);
        return i64::from(day_need(config, p.nature.weight_kg, age).0);
    }
    let unborn = if p.nature.pregnant {
        i64::from(config.pregnancy_kcal_per_day.0)
    } else {
        0
    };
    day_kcal(config, p.nature.weight_kg) + unborn
}

/// What the household of `id` eats in a day.
pub fn day_need_kcal(state: &ValleyState, id: usize) -> i64 {
    members(state, id).map(|p| need_kcal(state, p.id)).sum()
}

/// What the children of the household and an unborn one eat in a day.
pub(crate) fn children_day_kcal(state: &ValleyState, id: usize, minute: Minute) -> i64 {
    let young = |p: &&Forager| p.nature.work_per_mille.0 < 1_000;
    let children: Vec<DependentChild> = members(state, id)
        .filter(young)
        .map(|c| DependentChild {
            birth_minute: c.birth_minute,
            weight_kg: c.nature.weight_kg,
            work_per_mille: PerMille(0),
        })
        .collect();
    let unborn: i64 = members(state, id)
        .map(|p| family_day_kcal(&state.config, p.nature.pregnant, &[], minute, true, true))
        .sum();
    unborn + family_day_kcal(&state.config, false, &children, minute, true, true)
}

/// The food the household of `id` means to have in store. Each grown-up plans by their own character
/// for themselves and an equal part of what the children need.
pub(crate) fn winter_target(state: &ValleyState, id: usize, minute: Minute) -> i64 {
    let config = &state.config;
    let plan = |p: &Forager, children: i64| {
        store_target(
            config,
            p.nature.weight_kg,
            &p.nature.traits,
            minute,
            children,
        )
    };
    let grown = |p: &&Forager| p.nature.work_per_mille.0 >= 1_000;
    let hands = members(state, id).filter(grown).count() as i64;
    if hands == 0 {
        return members(state, id).map(|p| plan(p, 0)).sum();
    }
    let share = children_day_kcal(state, id, minute) / hands;
    members(state, id)
        .filter(grown)
        .map(|p| plan(p, share))
        .sum()
}

/// The firewood the household of `id` means to have at home: enough for whoever of its grown-ups wants
/// most, as they would go and fetch what the others think too much.
pub(crate) fn wood_target(state: &ValleyState, id: usize) -> Kg {
    members(state, id)
        .map(|p| {
            (
                p.nature.work_per_mille.0 >= 1_000,
                p.nature.wood_stock_target,
            )
        })
        .max()
        .map_or(Kg::ZERO, |(_, target)| {
            more_wood_for_the_cold(state, target)
        })
}

/// Everything [`ValleyState::local_view_of`] needs about a person's household, gathered in one pass.
pub(crate) struct HouseholdSummary {
    pub(crate) winter_target: i64,
    pub(crate) day_need_kcal: i64,
    pub(crate) wood_target: Kg,
    pub(crate) others_build: [bool; 2],
}

/// Computes `winter_target`, `day_need_kcal`, `wood_target`, and `others_build` without heap
/// allocation or repeated scans over `state.foragers`.
pub(crate) fn view_summary(state: &ValleyState, id: usize, minute: Minute) -> HouseholdSummary {
    let config = &state.config;
    let home = state.foragers[id].household;
    let mut hands = 0i64;
    let mut children_kcal = 0i64;
    let mut day_need_total = 0i64;
    let mut best_wood: Option<(bool, Kg)> = None;
    let mut others_store = false;
    let mut others_rack = false;

    for p in &state.foragers {
        if !p.alive || p.household != home {
            continue;
        }
        let is_grown = p.nature.work_per_mille.0 >= 1_000;
        if is_grown {
            hands += 1;
            let unborn = if p.nature.pregnant {
                i64::from(config.pregnancy_kcal_per_day.0)
            } else {
                0
            };
            day_need_total += day_kcal(config, p.nature.weight_kg) + unborn;
            children_kcal += unborn;
        } else {
            let age_now = age_milli(config, p.birth_minute, state.minute);
            day_need_total += i64::from(day_need(config, p.nature.weight_kg, age_now).0);
            let age_at = if minute == state.minute {
                age_now
            } else {
                age_milli(config, p.birth_minute, minute)
            };
            children_kcal += i64::from(day_need(config, p.nature.weight_kg, age_at).0);
            if p.nature.pregnant {
                children_kcal += i64::from(config.pregnancy_kcal_per_day.0);
            }
        }
        let cand_wood = (is_grown, p.nature.wood_stock_target);
        if best_wood.is_none_or(|b| cand_wood > b) {
            best_wood = Some(cand_wood);
        }
        if p.id != id {
            let check = |what: Structure| {
                p.building
                    .is_some_and(|b| b.what == what && b.at == p.hearth)
                    || p.job == Some(crate::cord::Job::Build(what))
                    || p.task.as_ref().is_some_and(|t| {
                        matches!(
                            t.reason,
                            ActionReason::Building(w)
                                | ActionReason::GoingHomeToBuild(w)
                                | ActionReason::FetchingWoodToBuild(w)
                                if w == what
                        )
                    })
            };
            if !others_store && (check(Structure::Floor) || check(Structure::Crib)) {
                others_store = true;
            }
            if !others_rack && check(Structure::Rack) {
                others_rack = true;
            }
        }
    }

    let winter_target = if hands == 0 {
        state
            .foragers
            .iter()
            .filter(|p| p.alive && p.household == home)
            .map(|p| store_target(config, p.nature.weight_kg, &p.nature.traits, minute, 0))
            .sum()
    } else {
        let share = children_kcal / hands;
        state
            .foragers
            .iter()
            .filter(|p| p.alive && p.household == home && p.nature.work_per_mille.0 >= 1_000)
            .map(|p| store_target(config, p.nature.weight_kg, &p.nature.traits, minute, share))
            .sum()
    };

    HouseholdSummary {
        winter_target,
        day_need_kcal: day_need_total,
        wood_target: best_wood.map_or(Kg::ZERO, |(_, target)| target),
        others_build: [others_store, others_rack],
    }
}

/// Gives up what `id` has begun of a store once it no longer goes on top of the one there is.
pub(crate) fn drop_second_store(state: &mut ValleyState, id: usize) {
    let p = &state.foragers[id];
    let begun = p.building.and_then(|b| StoreTier::of(b.what));
    if begun.is_some() && begun != p.larder.tier_at(p.hearth).next() {
        state.totals.left_wood += drop_building(state, id);
    }
}
