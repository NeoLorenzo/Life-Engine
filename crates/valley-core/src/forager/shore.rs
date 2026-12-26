//! What people decide about the baskets, nets and nooses they set at the water's edge.

use super::*;
use crate::ducks;
use crate::nets::{OwnSet, SetKind, Spot, day_worth, is_free};

/// Days between two looks at one that somebody counts with before they make it.
const LOOK_DAYS: i64 = 2;

fn minutes_between(view: &ForagerView<'_>, a: PointCm, b: PointCm, speed: i32) -> i64 {
    estimate_minutes(view.config, a, b, speed, 0).0
}

fn tend(reason: ActionReason) -> TaskChoice {
    TaskChoice {
        kind: TaskKind::Tend,
        ..TaskChoice::rest(reason)
    }
}

/// Taking out the catch, or setting what they have brought, where they stand.
pub(super) fn at_the_water(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let person = view.person;
    let here = person.position;
    if !hands_full(view.config, person)
        && let Some(set) = view.sets.iter().find(|s| s.at == here && s.days > 0)
    {
        return Some(tend(ActionReason::Emptying(set.kind)));
    }
    let mut spots = person.setting.spots.iter();
    let spot = spots.find(|s| s.at == here && is_open(view, s))?;
    let to_set = SetKind::ALL
        .into_iter()
        .find(|&kind| is_ready(view, kind) && is_free(spot, kind, &view.sets))?;
    Some(tend(ActionReason::Setting(to_set)))
}

/// Whether they take the water at `spot` to be free of ice.
fn is_open(view: &ForagerView<'_>, spot: &Spot) -> bool {
    !view.person.thinks_frozen(spot.body_id, view.minute)
}

fn is_ready(view: &ForagerView<'_>, kind: SetKind) -> bool {
    view.person.setting.ready[kind as usize] >= view.config.nets.least(kind)
}

/// Days of catch in one that are still good to eat when they get there.
fn good_days(view: &ForagerView<'_>, kind: SetKind) -> i64 {
    let config = view.config;
    let food = if kind.is_for_fish() {
        FoodKind::Fish
    } else {
        FoodKind::Duck
    };
    match shelf_life_of(config, food) {
        // A live fish keeps, and so do the days until a basket is full.
        _ if kind == SetKind::Basket => 7,
        hours => (i64::from(hours) / 24).max(1),
    }
}

/// Going round what they have in the water, once they expect more food in it than the time is worth
/// to them: `hour` kcal an hour.
pub(super) fn round(
    view: &ForagerView<'_>,
    hour: i32,
    speed: i32,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    if hands_full(config, person) {
        return None;
    }
    let mut due: Vec<&OwnSet> = view.sets.iter().filter(|s| s.days > 0).collect();
    let home = minutes_between(view, person.position, person.hearth, speed);
    let (mut here, mut minutes, mut food) = (person.position, 0, 0);
    let mut first = None;
    while let Some(i) = (0..due.len()).min_by_key(|&i| (distance_sq(due[i].at, here), i)) {
        let set = due.swap_remove(i);
        minutes += minutes_between(view, here, set.at, speed) + config.nets.tend_minutes;
        let days = set.days.min(good_days(view, set.kind));
        let mut caught = days * day_worth(config, person, set.kind, set.m2, set.body_id);
        if set.kind == SetKind::Basket {
            caught = caught.min(i64::from(config.nets.basket_holds.0) * 1_000);
        }
        food += caught;
        here = set.at;
        let first = *first.get_or_insert(set.at);
        let back = minutes_between(view, here, person.hearth, speed);
        if food * 60 > (minutes + back - home) * i64::from(hour) * 1_000 {
            return can_visit(view, first, speed, &mut shared.height_cache)
                .then(|| TaskChoice::walk_to(first, ActionReason::CheckingSets));
        }
    }
    None
}

/// The nearest to home of the spots they know where one of `kind` could still go.
fn spot_for<'a>(view: &ForagerView<'a>, kind: SetKind) -> Option<&'a Spot> {
    let person = view.person;
    // Everybody can see whether there are ducks about.
    if kind == SetKind::Nooses && !ducks::are_here(view.config, view.minute) {
        return None;
    }
    let free = person.setting.spots.iter();
    free.filter(|spot| is_open(view, spot) && is_free(spot, kind, &view.sets))
        .min_by_key(|spot| {
            (
                distance_sq(spot.at, person.hearth),
                spot.at.x.0,
                spot.at.y.0,
            )
        })
}

/// What they would make next: the one that brings most for the time it takes, if they still want for
/// food and it brings more than `hour` kcal an hour.
fn wanted(view: &ForagerView<'_>, hour: i32, speed: i32) -> Option<(SetKind, PointCm)> {
    let (config, person) = (view.config, view.person);
    let rules = &config.nets;
    let day = |s: &OwnSet| day_worth(config, person, s.kind, s.m2, s.body_id);
    if view.sets.iter().map(day).sum::<i64>() >= view.household_day_kcal * 1_000 {
        return None;
    }
    let pays = |kind: SetKind| {
        let needs = kind.job().needs(config);
        if !person.knows(kind.skill()) || (needs.cord.0 > 0 && !person.knows(Skill::Cord)) {
            return None;
        }
        // More of a net they have already goes in where it has torn.
        let torn = view
            .sets
            .iter()
            .find(|s| s.kind == kind && s.m2 < rules.most(kind));
        let (at, body_id) = match torn {
            Some(set) => (set.at, set.body_id),
            None => spot_for(view, kind).map(|spot| (spot.at, spot.body_id))?,
        };
        let days = i64::from(rules.lasts_days(kind));
        let cord = i64::from(needs.cord.0) * 60 / i64::from(cord_per_hour(config, person).max(1));
        let trip = 2 * minutes_between(view, person.hearth, at, speed) + rules.tend_minutes;
        // Every look is at all of a net.
        let looks = days / LOOK_DAYS * trip / i64::from(rules.most(kind));
        let work = rules.make_minutes(kind) - person.setting.work[kind as usize] + cord + looks;
        let food = days * day_worth(config, person, kind, 1, body_id);
        let an_hour = food * 60 / work.max(1);
        (an_hour > i64::from(hour) * 1_000).then_some((an_hour, kind, at))
    };
    let best = SetKind::ALL
        .into_iter()
        .filter_map(pays)
        .max_by_key(|p| p.0);
    best.map(|(_, kind, at)| (kind, at))
}

/// Whether somebody could be at such work at all.
fn can_make(view: &ForagerView<'_>) -> bool {
    let person = view.person;
    person.nature.work_per_mille.0 >= 1_000
        && SetKind::ALL.into_iter().any(|k| person.knows(k.skill()))
}

/// Taking what they have made to the water, or the next step towards making more.
pub(super) fn making(
    view: &ForagerView<'_>,
    hour: i32,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    if !can_make(view) {
        return None;
    }
    for kind in SetKind::ALL {
        if is_ready(view, kind)
            && let Some(spot) = spot_for(view, kind)
            && can_visit(view, spot.at, speed, &mut shared.height_cache)
        {
            return Some(TaskChoice::walk_to(spot.at, ActionReason::GoingToSet(kind)));
        }
    }
    let (kind, _) = wanted(view, hour, speed)?;
    match gear_step(view, kind.job(), speed, kcache, shared, first_tri) {
        GearStep::Ready => {}
        GearStep::Do(step) => return Some(*step),
        GearStep::Cannot => return None,
    }
    let make = ActionReason::Making(kind);
    if kind == SetKind::Basket {
        // Hazel has the long straight rods for it.
        let (id, _) = nearest_stand(
            view,
            PlaceKind::HazelThicket,
            speed,
            |_| 1,
            kcache,
            shared,
            first_tri,
        )?;
        return Some(work_at(view, id, TaskKind::Tend, make, 1, 1));
    }
    if hands_full(config, person) || at_hearth(person) {
        return at_hearth(person).then(|| tend(make));
    }
    Some(TaskChoice::walk_to(person.hearth, ActionReason::GoingHome))
}

/// Knotting by the light of the fire, with the cord they have.
pub(super) fn by_the_fire(view: &ForagerView<'_>, speed: i32) -> Option<TaskChoice> {
    let person = view.person;
    if !can_make(view) || !at_hearth(person) {
        return None;
    }
    // An evening costs them only what they burn by not resting.
    let rates = &person.nature.rates;
    let spare_hour = rates.walk_kcal_per_hour.0 - rates.rest_kcal_per_hour.0;
    let (kind, _) = wanted(view, spare_hour, speed)?;
    let has_cord = person.gear.lacks(kind.job().needs(view.config)).nothing();
    (kind != SetKind::Basket && has_cord).then(|| tend(ActionReason::Making(kind)))
}
