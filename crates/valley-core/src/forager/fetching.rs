//! What people decide about the bucket of their household: when they take it to the water, fill it
//! and bring it home, and where they get the bark for one.

use super::*;
use crate::vessels::room_in;

/// Whoever goes from home to water they know takes the bucket, if it has room.
pub(super) fn with_the_bucket(view: &ForagerView<'_>, goal: TaskChoice) -> TaskChoice {
    let person = view.person;
    let has_it = person.in_hand.is_some() || (at_hearth(person) && view.water.to_fill);
    if goal.reason != ActionReason::SeekingWater || goal.place_id.is_none() || !has_it {
        return goal;
    }
    TaskChoice {
        reason: ActionReason::FetchingWater,
        ..goal
    }
}

/// Filling the bucket in their hand at the water, once they have drunk.
pub(super) fn fill_here(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let person = view.person;
    let bucket = person.in_hand.as_ref().filter(|_| !person.thirsty)?;
    if room_in(view.config, person, bucket).0 == 0 {
        return None;
    }
    let reach = i64::from(view.config.reach_cm.0);
    let mut here = None;
    person.memory.known_banks.for_each_in(view.nav, |bank| {
        if here.is_none() && distance_sq(person.position, bank.point) <= (reach * reach) as u64 {
            here = Some(bank.id);
        }
    });
    let reason = ActionReason::FillingABucket;
    here.map(|bank| work_at(view, bank, TaskKind::Fill, reason, 0, 0))
}

/// Whoever is out with the bucket fills it and takes the water straight home.
pub(super) fn goes_on(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let person = view.person;
    let bucket = person.in_hand.as_ref().filter(|_| !at_hearth(person))?;
    let home = TaskChoice::walk_to(person.hearth, ActionReason::TakingWaterHome);
    if bucket.water.0 > 0 || room_in(view.config, person, bucket).0 == 0 {
        return Some(home);
    }
    let goal = water_goal(view, false, speed, kcache, shared);
    Some(if goal.reason == ActionReason::FetchingWater {
        goal
    } else {
        home
    })
}

/// Going from home to water they know with the bucket, if there is a way by day.
pub(crate) fn water_from_home(
    view: &ForagerView<'_>,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let speed = walk_speed(view.config, view.person) * 60;
    Some(water_goal(view, false, speed, kcache, shared))
        .filter(|goal| goal.reason == ActionReason::FetchingWater)
}

/// Peeling `wanted` cm of bark in a sheet at the nearest wood where they expect a birch with some.
pub(super) fn cut_birch(
    view: &ForagerView<'_>,
    wanted: i32,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    let kind = PlaceKind::WoodStand;
    let grown = fibre_grown_since(config, kind, view.minute);
    let expected = |id: usize| {
        let seen = person.memory.checked_at(view.places, id);
        let gone = seen
            .filter(|seen| seen.minute >= grown.0)
            .map_or(0, |seen| seen.birch_gone);
        view.places.birches(id) * config.bark_cm_per_tree.0 - gone
    };
    nearest_stand(view, kind, speed, expected, kcache, shared, first_tri).map(|(id, _)| {
        work_at(
            view,
            id,
            TaskKind::Strip,
            ActionReason::PeelingBirch,
            config.strip_cm_per_minute.0 * 60,
            expected(id).min(wanted),
        )
    })
}
