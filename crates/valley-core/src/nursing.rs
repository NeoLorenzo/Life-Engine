//! Nursing feeds and milk/water transfer between infants and whoever nurses them,
//! ported from `archive/ts-browser-life19:src/valley/nursing.ts`.

use crate::body::water_thresholds;
use crate::burial::knows_dead;
use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyState};
use crate::forager::next_hungry;
use crate::geometry::distance_sq;
use crate::lifecycle::age_of;
use crate::nature::Sex;
use crate::orphans::{turns_to, would_raise};
use crate::tasks::position_at_map;
use crate::units::{Kcal, MINUTES_PER_DAY, Minute, Ml};

/// Event emitted when a woman nurses a child: `mother_id` is hers whose milk it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FedEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub mother_id: usize,
    pub kcal: Kcal,
    pub water_ml: Ml,
}

/// Whether a person is under weaning age.
#[inline]
pub fn nursling(config: &ValleyConfig, person: &Forager, minute: Minute) -> bool {
    age_of(config, person, minute) < config.weaning_milli_years
}

/// Whether a person is under solid-food age: they neither eat a food lot nor drink at a bank.
#[inline]
pub fn milk_only(config: &ValleyConfig, person: &Forager, minute: Minute) -> bool {
    age_of(config, person, minute) < config.solid_food_milli_years
}

/// Whether `id` has milk: she bore a child or nursed one within the last day.
pub(crate) fn gives_milk(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let since = minute.0 - MINUTES_PER_DAY;
    state.foragers[id].nature.sex == Sex::Female
        && state.foragers.iter().any(|c| {
            c.alive
                && (c.nursed_by == Some(id) && c.last_fed_minute > since
                    || c.mother_id == Some(id) && c.birth_minute.0 > since)
        })
}

/// Who would nurse `child` at `minute`: their mother while she lives. A motherless baby gets milk
/// only from a woman who is nursing already: whoever took them in or that one's partner, or, for a
/// baby whose father has them, the campmate closest to them who knows and would take them in.
fn nurse_in_reach(state: &ValleyState, child: &Forager, minute: Minute) -> Option<usize> {
    let mother_id = child.mother_id?;
    let people = &state.foragers;
    let there = |&id: &usize| within_reach(state, id, child, minute);
    if people[mother_id].alive {
        return Some(mother_id).filter(there);
    }
    let nurses = |id: &usize| gives_milk(state, *id, minute) && there(id);
    if let Some(carer) = child.raised_by {
        let partner = people[carer].partner_id;
        let partner = partner.filter(|&p| people[p].hearth == child.hearth);
        return [Some(carer), partner].into_iter().flatten().find(nurses);
    }
    child.father_id.filter(|&f| people[f].alive)?;
    let camp = child.group_id?;
    people
        .iter()
        .filter(|o| o.alive && o.group_id == Some(camp) && knows_dead(state, o.id, mother_id))
        .map(|o| o.id)
        .filter(|id| nurses(id) && would_raise(state, *id, &[child.id], minute))
        .min_by_key(|&id| turns_to(state, child, id))
}

/// Whether `id` is within talking distance of `child`, and not on a walk.
fn within_reach(state: &ValleyState, id: usize, child: &Forager, minute: Minute) -> bool {
    let nurse = &state.foragers[id];
    if nurse
        .task
        .as_ref()
        .is_some_and(|t| t.kind == crate::tasks::TaskKind::Walk)
    {
        return false;
    }
    let a = position_at_map(
        &state.route_paths,
        nurse.position,
        nurse.task.as_ref(),
        minute,
    );
    let b = position_at_map(
        &state.route_paths,
        child.position,
        child.task.as_ref(),
        minute,
    );
    let talk = i64::from(state.config.talk_radius_cm.0);
    distance_sq(a, b) <= (talk * talk) as u64
}

/// Whether a child, their body paid at this wake-up, wants a feed and somebody can give it.
pub fn wants_feed(state: &ValleyState, child: &Forager, minute: Minute) -> bool {
    nurse_wanted(state, child, minute).is_some()
}

/// Whom a child, their body paid at this wake-up, wants a feed from: they are under weaning age,
/// hungry or thirsty, not yet fed this minute, and somebody who nurses them is within reach.
pub(crate) fn nurse_wanted(state: &ValleyState, child: &Forager, minute: Minute) -> Option<usize> {
    if child.last_fed_minute == minute.0 || !nursling(&state.config, child, minute) {
        return None;
    }
    let thirsty =
        child.water_deficit_ml >= water_thresholds(&state.config, child.nature.weight_kg).thirsty;
    let hungry = next_hungry(&child.nature, child.energy_kcal, child.hungry);
    if !hungry && !thirsty {
        return None;
    }
    nurse_in_reach(state, child, minute)
}

/// The kcal and ml of a feed: as much as brings the child to satiation, at most `feed_kcal` and
/// the mother's current energy reserve.
pub fn feed_amount(config: &ValleyConfig, mother: &Forager, child: &Forager) -> (Kcal, Ml) {
    let room = i64::from(child.nature.satiation_kcal.0) - i64::from(child.energy_kcal.0);
    let kcal = i64::from(config.feed_kcal.0)
        .min(room)
        .min(i64::from(mother.energy_kcal.0))
        .max(0);
    let milk_ml = (i128::from(kcal) * i128::from(config.milk_ml_per_thousand_kcal.0))
        .div_euclid(1_000) as i64;
    let ml = i64::from(child.water_deficit_ml.0).min(milk_ml).max(0);
    (Kcal(kcal as i32), Ml(ml as i32))
}

/// At the wake-up of whoever nurses (her body paid): feeds each child who woke this minute wanting
/// a feed from her and waits for it. Moves energy and water between their bodies and returns the feed
/// events and IDs of all waiting children to address again.
pub fn feed_children(
    state: &mut ValleyState,
    mother_id: usize,
    minute: Minute,
) -> (Vec<FedEvent>, Vec<usize>) {
    let mut events = Vec::new();
    let mut waiting = Vec::new();
    let count = state.foragers.len();
    for child_id in 0..count {
        let is_waiting = {
            let child = &state.foragers[child_id];
            // A motherless baby is woken again even if the milk it waits for has gone.
            child
                .mother_id
                .is_some_and(|m| m == mother_id || !state.foragers[m].alive)
                && child_id != mother_id
                && child.alive
                && child.task.is_none()
                && child.last_wake_minute == minute
                && child.last_fed_minute != minute.0
        };
        if !is_waiting {
            continue;
        }
        waiting.push(child_id);
        if nurse_wanted(state, &state.foragers[child_id], minute) != Some(mother_id) {
            continue;
        }
        let (kcal, ml) = feed_amount(
            &state.config,
            &state.foragers[mother_id],
            &state.foragers[child_id],
        );
        state.foragers[child_id].last_fed_minute = minute.0;
        state.foragers[child_id].nursed_by = Some(mother_id);
        state.foragers[mother_id].energy_kcal =
            Kcal(state.foragers[mother_id].energy_kcal.0 - kcal.0);
        state.foragers[child_id].energy_kcal =
            Kcal(state.foragers[child_id].energy_kcal.0 + kcal.0);
        state.foragers[child_id].water_deficit_ml =
            Ml(state.foragers[child_id].water_deficit_ml.0 - ml.0);
        state.foragers[mother_id].water_deficit_ml =
            Ml(state.foragers[mother_id].water_deficit_ml.0 + ml.0);
        state.today.nursed_kcal += i64::from(kcal.0);
        events.push(FedEvent {
            minute,
            forager_id: child_id,
            mother_id,
            kcal,
            water_ml: ml,
        });
    }
    (events, waiting)
}
