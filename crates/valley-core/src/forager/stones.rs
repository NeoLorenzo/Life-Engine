//! What people decide about stones: whether they go for one or use what lies at home, how many they
//! take, and when they pick some up on their way.

use super::*;
use crate::stones::{LeftStones, lacking, to_bring};

/// Going for stones to the nearest they know or see, or home where those are nearer.
pub(super) fn fetch_stones(
    view: &ForagerView<'_>,
    reason: ActionReason,
    rate: i32,
    speed: i32,
) -> Option<TaskChoice> {
    let person = view.person;
    let away = |at: PointCm| distance(at, person.position).0;
    let known = nearest_stone(view, speed);
    let lies = known.map(|id| away(place_at(view, id)));
    let left = (view.left_stones).filter(|left| lies.is_none_or(|cm| away(left.at) < cm));
    let nearest = left.map(|left| away(left.at)).or(lies);
    let home = away(person.hearth);
    if person.stone_pile.stones > 0 && nearest.is_none_or(|cm| home <= cm) {
        return Some(TaskChoice::walk_to(person.hearth, reason));
    }
    let much = to_bring(view.config, person);
    left.map(|left| at_left(view, left, reason, rate, much))
        .or_else(|| known.map(|id| work_at(view, id, TaskKind::Gather, reason, rate, much)))
}

fn place_at(view: &ForagerView<'_>, id: usize) -> PointCm {
    PointCm::new(Cm(view.places.x[id]), Cm(view.places.y[id]))
}

/// Taking stones up from where somebody left them.
fn at_left(
    view: &ForagerView<'_>,
    left: LeftStones,
    reason: ActionReason,
    rate: i32,
    much: i32,
) -> TaskChoice {
    if view.person.position != left.at {
        return TaskChoice::walk_to(left.at, reason);
    }
    TaskChoice {
        kind: TaskKind::Gather,
        production_per_hour: rate,
        expected_stock: much.min(left.stones),
        ..TaskChoice::rest(reason)
    }
}

/// Whoever is about to walk home as `choice` says goes round by stones their household will use, where
/// that is less of a way than to go for them from home.
pub(crate) fn stones_on_the_way(view: &ForagerView<'_>, choice: &TaskChoice) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    let goes_home = choice.kind == TaskKind::Walk && choice.target == Some(person.hearth);
    let lacks = lacking(config, person);
    if !goes_home
        || at_hearth(person)
        || person.on_the_move
        || person.hungry
        || person.thirsty
        || view.feel.chilled
        || person.in_hand.is_some()
        || lacks == 0
    {
        return None;
    }
    let speed = walk_speed(config, person) * 60;
    let from_home = nearest_known(
        view.places,
        &person.memory,
        person.hearth,
        PlaceKind::StoneOutcrop,
        i64::from(person.nature.exploring_range_cm.0),
        |id, _| has_stones(view, id),
    )?;
    let trip = 2 * i64::from(from_home.1);
    let direct = i64::from(distance(person.position, person.hearth).0);
    let round = |id: usize| {
        let at = place_at(view, id);
        i64::from(distance(person.position, at).0) + i64::from(distance(at, person.hearth).0)
            - direct
    };
    let (more, id) = [Some(from_home.0), nearest_stone(view, speed)]
        .into_iter()
        .flatten()
        .map(|id| (round(id), id))
        .min()?;
    // The way round and a minute to stoop for each: they may never use them, and going later costs
    // nothing until they do.
    let costs = more + i64::from(lacks) * i64::from(speed);
    let light = dusk_minute(config, view.minute)
        - person.dusk_margin(config).0
        - minute_of_day(view.minute);
    if costs >= trip || (direct + costs) / i64::from(speed.max(1)) + 1 > light {
        return None;
    }
    let reason = ActionReason::PickingUpAStone;
    Some(work_at(view, id, TaskKind::Gather, reason, 60, lacks))
}
