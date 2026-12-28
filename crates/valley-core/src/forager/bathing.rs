//! Going for a swim.

use super::*;
use crate::routes::BankMemory;
use crate::swimming::{Tempting, afloat};

/// Into the water they feel most like, if that beats sitting in the shade: at the nearest bank of a
/// lake they know with water deep enough off it, or where others are in it already.
pub(super) fn swim(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let person = view.person;
    if view.tempting.is_empty() || view.mourns {
        return None;
    }
    let deep_enough = |bank: &BankMemory| {
        let slot = usize::try_from(view.nav.bank_slot_by_halfedge[bank.id]);
        slot.is_ok_and(|slot| afloat(person.nature.height_cm, view.nav.off_banks[slot]))
    };
    let offer = |water: &Tempting, bank: &BankMemory| {
        let cm = i64::from(distance(bank.point, person.position).0);
        let there = water
            .at
            .map_or_else(|| deep_enough(bank), |at| at == bank.point);
        (water.body_id == bank.body_id && there).then(|| water.gain(cm))
    };
    let mut best: Option<(i64, BankMemory)> = None;
    person.memory.known_banks.for_each_in(view.nav, |bank| {
        let gain = view.tempting.iter().filter_map(|w| offer(w, bank)).max();
        // They come this far only for what is worth it, and take the first of two alike.
        if let Some(gain) = gain.filter(|&gain| gain > 0 || person.swims.began.is_some())
            && best.is_none_or(|(most, _)| gain > most)
        {
            best = Some((gain, *bank));
        }
    });
    let (_, bank) = best?;
    let reach = i64::from(view.config.reach_cm.0);
    if distance_sq(person.position, bank.point) <= (reach * reach) as u64 {
        return Some(work_at(
            view,
            bank.id,
            TaskKind::Swim,
            ActionReason::Swimming,
            0,
            0,
        ));
    }
    if !can_visit(view, bank.point, speed, &mut shared.height_cache) {
        return None;
    }
    let walk = route_for_scratch(
        view.config,
        view.nav,
        person,
        view.minute,
        bank.point,
        true,
        kcache,
        shared,
    )?;
    let mut choice = work_at(
        view,
        bank.id,
        TaskKind::Swim,
        ActionReason::GoingToSwim,
        0,
        0,
    );
    choice.walk = Some(walk);
    Some(choice)
}
