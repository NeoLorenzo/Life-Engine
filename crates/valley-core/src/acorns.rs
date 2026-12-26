//! Acorns are too bitter to eat. Whoever has worked out how pounds them beside water and rinses the
//! meal until it is sweet; then it keeps like nuts do.

use crate::bank_search::nearest_banks_scratch;
use crate::calendar::{dusk_minute, minute_of_day};
use crate::config::ValleyConfig;
use crate::cooking::with_cooking;
use crate::engine::{Forager, ValleyState};
use crate::food::{FoodKind, FoodLot};
use crate::forager::{ForagerView, TaskChoice, in_range, route_for_scratch};
use crate::geometry::distance_sq;
use crate::lore::Skill;
use crate::routes::{KnowledgeCache, SharedNavScratch, estimate_minutes};
use crate::tasks::{ActionReason, TaskKind};
use crate::units::{Kcal, Minute};
use crate::wading::wades;

/// Nobody walks to the water with acorns for less work than this before they have to go home.
const LEAST_MINUTES: i64 = 20;

/// Acorns made sweet in an hour.
pub(crate) const fn leached_per_hour(config: &ValleyConfig) -> i32 {
    config.wild.acorn_kcal_per_kg.0 * 60 / config.wild.leach_minutes_per_kg.0 as i32
}

/// What an hour of picking up acorns at `rate` is worth once the time to make them sweet is counted.
pub(crate) fn once_sweet(config: &ValleyConfig, rate: i32) -> i32 {
    with_cooking(rate, leached_per_hour(config))
}

/// Acorns that `person` picks up in an hour where they lie thickest, or none if they would not know
/// what to do with them. Whoever is quick at nuts is quick at this.
pub(crate) fn acorn_rate(config: &ValleyConfig, person: &Forager) -> i32 {
    if !person.knows(Skill::Leaching) {
        return 0;
    }
    let bare = i64::from(config.wild.acorn_kcal_per_hour.0) * i64::from(person.skills.nut_rate)
        / i64::from(config.nut_kcal_per_hour.0.max(1));
    person.finds_fallen(bare as i32)
}

/// Bitter acorns that someone carries.
pub(crate) fn bitter_kcal(person: &Forager) -> i64 {
    let acorns = person.carried.iter().filter(|l| l.food == FoodKind::Acorns);
    acorns.map(|lot| i64::from(lot.kcal.0)).sum()
}

/// Taking the acorns someone carries to the nearest water they know and making them sweet there, if
/// there is light enough left for it.
pub(crate) fn leaching(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    let acorns = bitter_kcal(person);
    if acorns == 0 || !person.knows(Skill::Leaching) {
        return None;
    }
    let light = dusk_minute(config, view.minute)
        - person.dusk_margin(config).0
        - minute_of_day(view.minute);
    let banks = nearest_banks_scratch(
        view.nav,
        config,
        person.position,
        &person.memory.knowledge,
        wades(&person.nature),
        &person.memory.known_banks,
        speed,
        3,
        None,
        kcache,
        shared,
    );
    let reach = i64::from(config.reach_cm.0);
    for bank in banks {
        let point = bank.bank.point;
        let back = estimate_minutes(config, point, person.hearth, speed, 0).0;
        if !in_range(person, point) || bank.minutes.0 + LEAST_MINUTES + back > light {
            continue;
        }
        let set_store_trip = !person.hungry;
        if distance_sq(person.position, point) <= (reach * reach) as u64 {
            return Some(TaskChoice {
                kind: TaskKind::Leach,
                production_per_hour: leached_per_hour(config),
                expected_stock: acorns as i32,
                set_store_trip,
                ..TaskChoice::rest(ActionReason::LeachingAcorns)
            });
        }
        let walk = route_for_scratch(
            config,
            view.nav,
            person,
            view.minute,
            point,
            true,
            kcache,
            shared,
        );
        if walk.is_some() {
            return Some(TaskChoice {
                walk,
                set_store_trip,
                ..TaskChoice::walk_to(point, ActionReason::TakingAcornsToTheWater)
            });
        }
    }
    None
}

/// Makes up to `kcal` of the acorns that `id` carries sweet.
pub(crate) fn leach(state: &mut ValleyState, id: usize, kcal: i64, minute: Minute) {
    let carried = &mut state.foragers[id].carried;
    let mut left = kcal;
    let mut done = 0;
    for lot in carried.iter_mut().filter(|l| l.food == FoodKind::Acorns) {
        let part = left.min(i64::from(lot.kcal.0)) as i32;
        lot.kcal.0 -= part;
        left -= i64::from(part);
        done += part;
    }
    carried.retain(|lot| lot.kcal.0 > 0);
    if done > 0 {
        carried.push(FoodLot::new(FoodKind::SweetAcorns, Kcal(done), minute));
    }
}
