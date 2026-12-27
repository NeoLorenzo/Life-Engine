//! What people do about the weather they feel: they sit out a downpour, go home when they are chilled
//! through, and keep a fire by day when it is cold.
//!
//! They go by their own skin and by what they know of home. Nobody knows what the weather will do.

use crate::clothes::{Making, cape_work};
use crate::config::ValleyConfig;
use crate::cooking::home_fire;
use crate::engine::{Forager, ValleyState};
use crate::fire::{campfire_burn, day_hours_left, fire_care, night_hours_left};
use crate::forager::{TaskChoice, at_hearth};
use crate::heat::{a_fire_saves, fire_is_warm_enough, leaf_shelter, nights_freeze};
use crate::household::home_wood;
use crate::kin::can_walk;
use crate::leaves::bed_share;
use crate::nature::trait_factor;
use crate::staying_dry::dry_roof;
use crate::tasks::{ActionReason, TaskKind};
use crate::units::{Kg, Minute};

/// Rain, in thousandths of a mm an hour, that people of middling nerves would rather sit out.
const DOWNPOUR: i64 = 1_000;
/// Rain that drowns an open fire.
const DROWNS: i32 = 3_000;

/// What someone feels of the weather, and what they have at home against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Feel {
    /// Cold to the core.
    pub chilled: bool,
    /// Colder than they were, and shivering.
    pub shivering: bool,
    /// They would go on cooling out of doors, however they moved.
    pub bitter: bool,
    /// More rain than they like to be out in.
    pub pouring: bool,
    /// The tree they stand by keeps off most of it.
    pub tree: bool,
    /// Their place at home is under a roof, and has a fire or the wood for one.
    pub roof: bool,
    pub fire: bool,
    /// They have a bed there to creep into.
    pub bed: bool,
    /// Lying at home they go on cooling faster than they would at work out of doors.
    pub warmer_at_work: bool,
    /// The nights are colder than they can bear without a fire, and they have fat enough to see to
    /// that before they eat.
    pub freezing_nights: bool,
    /// The wood at home would not keep a fire in from now until dawn.
    pub fire_dies: bool,
    /// Wood they would have to bring for that, and food that each hour of fire in the night saves them.
    pub fire_lacks: i64,
    pub fire_saves: i64,
    /// Wood their fire burns in an hour.
    pub fire_burns: i64,
    /// They have no fire at home and nothing to burn, and fat enough to go and fetch some.
    pub wood_first: bool,
    /// What they could do at home now towards a cape, if such nights are ahead.
    pub cape: Option<Making>,
    /// They can sit up at work by the fire where they are without cooling.
    pub warm_by_the_fire: bool,
}

/// Part of a whole bed, in per mille, that covers someone who creeps into it.
pub(crate) const COVERS: i64 = 500;

/// Whether it rains too hard for a fire in the open.
fn pours(state: &ValleyState) -> bool {
    state.config.weather && state.sky.now.rain(state.sky.now.air) >= DROWNS
}

/// Whether rain keeps `id` from having a fire at home: it pours, and nobody who shares the fire has a
/// roof to light it under.
pub(crate) fn fire_drowns(state: &ValleyState, id: usize) -> bool {
    pours(state)
        && match state.foragers[id].group_id {
            Some(gid) => group_drowns(state, gid),
            None => dry_roof(state, id).is_none(),
        }
}

fn group_drowns(state: &ValleyState, gid: usize) -> bool {
    !state
        .foragers
        .iter()
        .any(|p| p.alive && p.group_id == Some(gid) && dry_roof(state, p.id).is_some())
}

/// The groups whose fire the rain has put out.
pub(crate) fn drowned_groups(state: &ValleyState) -> Vec<usize> {
    if !pours(state) {
        return Vec::new();
    }
    let groups = 0..state.groups.len();
    groups.filter(|&gid| group_drowns(state, gid)).collect()
}

/// What `id` feels at `minute`.
pub fn feel_of(state: &ValleyState, id: usize, minute: Minute) -> Feel {
    let config = &state.config;
    if !config.weather {
        return Feel::default();
    }
    let person = &state.foragers[id];
    let air = state.sky.now.air;
    let at_work = i64::from(person.nature.rates.gather_kcal_per_hour.0);
    let nerves = trait_factor(config.neuroticism_rule, person.nature.traits.neuroticism);
    let rain = i64::from(state.sky.now.rain(air)) * i64::from(nerves) / 1_000;
    let strong = i64::from(person.energy_kcal.0) * 4 > i64::from(person.nature.reserve_max_kcal.0);
    let fire = home_fire(state, id, minute).ready;
    let wood = wood_for_the_fire(state, id, minute);
    let freezing_nights = strong && nights_freeze(state, id);
    let cape = freezing_nights.then(|| cape_work(state, id)).flatten();
    let fire_lacks = (burn_until_dark(state, id, minute) + burn_until_dawn(state, id, minute))
        * i64::from(fire_care(config, &person.nature.traits).0)
        / 1_000
        - wood;
    Feel {
        chilled: person.chilled(config),
        shivering: person.heat.owed > 0,
        bitter: person.heat.open > at_work,
        pouring: rain >= DOWNPOUR,
        tree: leaf_shelter(state, person.position, minute),
        roof: dry_roof(state, id).is_some(),
        fire,
        bed: bed_share(state, id) >= COVERS,
        warmer_at_work: at_hearth(person)
            && person
                .task
                .as_ref()
                .is_some_and(|task| task.reason == ActionReason::WarmingUp)
            && person.heat.need - person.heat.made > (person.heat.open - at_work).max(0),
        freezing_nights,
        fire_dies: fire_lacks > 0,
        fire_lacks,
        fire_saves: a_fire_saves(state, id),
        fire_burns: fire_burn(state, id),
        // Rain would put out whatever they lit.
        wood_first: strong && !fire && wood < fire_burn(state, id) && !fire_drowns(state, id),
        cape,
        warm_by_the_fire: cape.is_some() && fire_is_warm_enough(state, id, minute),
    }
}

/// Wood that the fire of `id` burns in an hour.
fn fire_burn(state: &ValleyState, id: usize) -> i64 {
    let config = &state.config;
    i64::from(match state.foragers[id].group_id {
        Some(_) => campfire_burn(config).0,
        None => config.fire_wood_per_hour.0,
    })
}

/// Wood that the fire of `id` burns in the hours left of this night, or in all of the coming one.
fn burn_until_dawn(state: &ValleyState, id: usize, minute: Minute) -> i64 {
    fire_burn(state, id) * night_hours_left(&state.config, minute)
}

/// Wood that it burns before that, if they keep it in for the rest of the day.
fn burn_until_dark(state: &ValleyState, id: usize, minute: Minute) -> i64 {
    fire_burn(state, id) * day_hours_left(&state.config, minute)
}

/// Wood that `id` knows of for the fire at home: what lies by it, their own, and what the others who
/// share it have brought home.
fn wood_for_the_fire(state: &ValleyState, id: usize, minute: Minute) -> i64 {
    let person = &state.foragers[id];
    let others: i64 = match person.group_id {
        Some(_) => state
            .foragers
            .iter()
            .filter(|p| p.alive && p.id != id && p.group_id == person.group_id)
            .map(|p| i64::from(home_wood(p).0))
            .sum(),
        None => i64::from(person.fire_seen.0),
    };
    i64::from(home_fire(state, id, minute).wood.0) + others
}

/// Whether it is too cold to leave bed and fire behind and carry everything to another camp.
pub(crate) fn too_cold_to_move(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let feel = feel_of(state, id, minute);
    feel.chilled || feel.bitter
}

/// What someone sitting up at home in the dark does when they shiver: they creep into their
/// bed until they are warm again.
pub fn back_to_bed(feel: &Feel) -> Option<TaskChoice> {
    (feel.shivering && feel.bed).then(|| TaskChoice::rest(ActionReason::WarmingUp))
}

/// What the weather makes someone do by day before anything else, if it makes them do anything. Whoever
/// has a roof but no wood does better to go for some: work warms them, and so will the fire.
/// Hunger and thirst drive people out in the rain, but nobody can go on once they are chilled.
pub fn away_from_the_weather(person: &Forager, feel: &Feel) -> Option<TaskChoice> {
    let home = at_hearth(person);
    let driven = person.hungry || person.thirsty;
    if feel.warmer_at_work {
        return None;
    }
    if feel.chilled && (feel.fire || feel.bed || (feel.roof && !person.short_of_wood)) {
        return Some(if home {
            TaskChoice::rest(ActionReason::WarmingUp)
        } else {
            TaskChoice::walk_to(person.hearth, ActionReason::GoingHomeToWarmUp)
        });
    }
    if driven {
        return None;
    }
    if feel.pouring {
        if home && feel.roof {
            return Some(TaskChoice::rest(ActionReason::OutOfTheRain));
        }
        // Sitting still under a tree is no way to get warm.
        if feel.tree && !feel.shivering {
            return Some(TaskChoice::rest(ActionReason::OutOfTheRain));
        }
    }
    // Wood is worth going out for in any cold.
    let needs_wood = person.short_of_wood || (feel.freezing_nights && feel.fire_dies);
    (feel.bitter && home && (feel.fire || feel.bed) && !needs_wood)
        .then(|| TaskChoice::rest(ActionReason::WarmingUp))
}

/// Whether the weather gives `id` a reason to stop what they are at and think again.
pub(crate) fn driven_in(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let person = &state.foragers[id];
    let Some(task) = person.task.as_ref() else {
        return false;
    };
    if task.kind == TaskKind::Carried || task.feels_the_cold() || is_shelter(task.reason) {
        return false;
    }
    let choice = away_from_the_weather(person, &feel_of(state, id, minute));
    choice.is_some()
}

/// Whether `id` sleeps and is so cold that it wakes them.
pub(crate) fn wakes_from_cold(state: &ValleyState, id: usize) -> bool {
    let person = &state.foragers[id];
    let asleep = (person.task.as_ref()).is_some_and(|task| task.kind == TaskKind::Sleep);
    asleep && can_walk(&state.config, person) && person.chilled(&state.config)
}

/// Whether `id` sits up at home and has begun to shiver there.
pub(crate) fn shivers_sitting_up(state: &ValleyState, id: usize) -> bool {
    let person = &state.foragers[id];
    let sits = (person.task.as_ref())
        .is_some_and(|task| task.reason.sits_up() || task.reason == ActionReason::OutOfTheRain);
    sits && person.heat.owed > 0 && at_hearth(person) && can_walk(&state.config, person)
}

/// Whether they are at it because of the weather already.
const fn is_shelter(reason: ActionReason) -> bool {
    matches!(
        reason,
        ActionReason::WarmingUp | ActionReason::GoingHomeToWarmUp | ActionReason::OutOfTheRain
    )
}

/// Whether `id`, at home by day, is cold enough to have a fire and has the wood: more than the coming
/// night takes, unless they are chilled through.
pub(crate) fn wants_a_day_fire(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let config = &state.config;
    let person = &state.foragers[id];
    let still = |kind| !matches!(kind, TaskKind::Walk | TaskKind::Carried);
    if !config.weather
        || !person.alive
        || !at_hearth(person)
        || person.task.as_ref().is_none_or(|task| !still(task.kind))
    {
        return false;
    }
    let work = person.task.as_ref().map_or(0, |t| t.energy_per_hour.0);
    if person.heat.unwarmed <= i64::from(work) && person.heat.wet == 0 && person.heat.owed == 0 {
        return false;
    }
    let wood = i64::from(home_fire(state, id, minute).wood.0);
    person.chilled(config) || wood > burn_until_dawn(state, id, minute)
}

/// `target` for people who have been cold lately: up to twice the wood, by what the last nights in the
/// open would have cost them against a night of the usual cold.
pub(crate) fn more_wood_for_the_cold(state: &ValleyState, target: Kg) -> Kg {
    let cold = |config: &ValleyConfig| {
        i64::from(config.cold_sleep_kcal_per_hour.0 - config.sleep_kcal_per_hour.0)
    };
    let usual = cold(&state.config).max(1);
    let share = (cold(&state.felt) * 1_000 / usual).clamp(1_000, 2_000);
    Kg((i64::from(target.0) * share / 1_000) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{advance_valley, create_valley};
    use crate::forager::decide_task;
    use crate::heat::{Nights, feel_the_air, heat_need, place_of};
    use crate::lore::{How, Skill, learn};
    use crate::units::{Cm, Kcal, PerMille, PointCm};

    /// A camp sitting at home before its first dawn, with so much wood for each.
    fn camp(wood: i32) -> ValleyState {
        let config = ValleyConfig {
            weather: true,
            ..ValleyConfig::flat_land()
        };
        let mut state = create_valley(config).expect("test land");
        advance_valley(&mut state, Minute(3 * 60));
        for person in &mut state.foragers {
            person.wood = Kg(wood);
            (person.heat.owed, person.heat.wet, person.heat.unwarmed) = (0, 0, 0);
        }
        state
    }

    #[test]
    fn people_keep_a_fire_by_day_only_when_they_are_cold_and_have_wood_to_spare() {
        let noon = Minute(12 * 60);
        let mut state = camp(1_000);
        assert!(!wants_a_day_fire(&state, 0, noon), "warm");
        state.foragers[0].heat.unwarmed = 300;
        assert!(wants_a_day_fire(&state, 0, noon), "cold");
        let mut state = camp(1);
        state.foragers[0].heat.unwarmed = 300;
        assert!(!wants_a_day_fire(&state, 0, noon), "wood for the night");
    }

    #[test]
    fn who_shivers_creeps_into_bed_and_is_warmer_there_than_sitting_up() {
        let mut state = camp(0);
        (state.sky.now.air, state.sky.now.wind) = (-500, 500);
        let person = &mut state.foragers[0];
        person.bed.at = person.hearth;
        person.bed.leaves = state.config.bed_leaves;
        assert!(
            back_to_bed(&feel_of(&state, 0, state.minute)).is_none(),
            "warm"
        );
        state.foragers[0].heat.owed = 60;
        let choice = back_to_bed(&feel_of(&state, 0, state.minute)).expect("shivers");
        let mut need = |reason| {
            let task = state.foragers[0].task.as_mut().expect("at something");
            (task.kind, task.reason) = (TaskKind::Rest, reason);
            heat_need(&place_of(&state, 0, state.minute))
        };
        assert!(need(choice.reason) * 4 < need(ActionReason::ByTheFire) * 3);
    }

    #[test]
    fn who_shivers_at_home_in_the_dark_without_a_bed_does_the_warmest_thing_there() {
        let night = |lit: bool, owed: i64| {
            let mut state = camp(40);
            (state.sky.now.air, state.sky.now.wind) = (-500, 500);
            let (at, minute) = (state.foragers[0].hearth, Minute(21 * 60));
            state.groups.push(crate::social::new_group(0, at, minute));
            state.groups[0].fire_lit = lit;
            for person in &mut state.foragers {
                (person.group_id, person.hearth, person.position) = (Some(0), at, at);
                person.wood = Kg(if lit { 40 } else { 0 });
                person.bed.leaves = Kg(0);
                person.heat.owed = owed;
            }
            let choice = decide_task(&state.local_view_of(0, minute));
            let mut need = |reason| {
                let task = state.foragers[0].task.as_mut().expect("at something");
                (task.kind, task.reason) = (TaskKind::Rest, reason);
                heat_need(&place_of(&state, 0, minute))
            };
            let sitting = need(ActionReason::RestingAtHome);
            (choice.reason, need(choice.reason), sitting)
        };
        assert_eq!(night(true, 0).0, ActionReason::RestingAtHome, "warm");
        for lit in [true, false] {
            let (reason, need, sitting) = night(lit, 600);
            assert_eq!(reason, ActionReason::WarmingUp, "fire {lit}");
            assert!(need < sitting, "fire {lit}: {need} against {sitting}");
        }
        let (by_fire, without) = (night(true, 600).1, night(false, 600).1);
        assert!(by_fire < without, "the fire reaches them");
    }

    #[test]
    fn rain_keeps_nobody_who_shivers_from_their_own_fire() {
        let mut state = camp(40);
        let minute = Minute(21 * 60);
        (state.sky.now.air, state.sky.now.wind, state.sky.now.fall) = (300, 900, 1_500);
        state.foragers[0].position = state.foragers[0].hearth;
        state.foragers[0].heat.owed = 600;
        let at = state.foragers[0].hearth;
        let hut = None;
        let view = state.local_view_of(0, minute);
        let view = view.with_rain(Some(crate::staying_dry::Refuge { at, hut }), None);
        assert_eq!(decide_task(&view).reason, ActionReason::WarmingUp);
        let task = state.foragers[0].task.as_mut().expect("at something");
        (task.kind, task.reason) = (TaskKind::Rest, ActionReason::OutOfTheRain);
        assert!(shivers_sitting_up(&state, 0), "they think again");
    }

    #[test]
    fn the_ill_creep_into_bed_too_when_they_shiver() {
        let mut state = camp(0);
        let noon = Minute(12 * 60);
        let person = &mut state.foragers[0];
        person.ill_until = Some(Minute(2 * 1_440));
        person.bed.at = person.hearth;
        person.bed.leaves = state.config.bed_leaves;
        let reason = |state: &ValleyState| decide_task(&state.local_view_of(0, noon)).reason;
        assert_eq!(reason(&state), ActionReason::BeingIll);
        state.foragers[0].heat.owed = 60;
        assert_eq!(reason(&state), ActionReason::WarmingUp);
    }

    #[test]
    fn the_colder_the_nights_the_more_a_bed_and_a_roof_are_worth() {
        let config = ValleyConfig::default();
        let worth = |air| {
            let felt = Nights { air, wind: 900 }.prices(&config);
            let roof = felt.cold_sleep_kcal_per_hour.0 - felt.hut_sleep_kcal_per_hour.0;
            (felt.bare_ground_kcal_per_hour.0, roof)
        };
        let nights = [1_000, 0, -500, -1_000].map(worth);
        assert!(
            nights
                .windows(2)
                .all(|w| w[0].0 < w[1].0 && w[0].1 <= w[1].1),
            "{nights:?}"
        );
    }

    #[test]
    fn frost_makes_a_bare_sleeper_see_to_their_bed_and_a_bed_makes_it_bearable() {
        let mut state = camp(0);
        let at = state.foragers[0].hearth;
        state.nights = Nights { air: 0, wind: 500 };
        assert!(feel_of(&state, 0, state.minute).freezing_nights);
        state.foragers[0].bed = crate::leaves::Bed {
            at,
            leaves: state.config.bed_leaves,
            bracken: Kg(0),
        };
        assert!(!feel_of(&state, 0, state.minute).freezing_nights);
        state.foragers[0].bed.leaves = Kg(0);
        state.nights.air = 1_800;
        assert!(!feel_of(&state, 0, state.minute).freezing_nights, "mild");
    }

    #[test]
    fn the_soaked_see_that_a_night_they_could_bear_dry_is_too_cold_for_them() {
        let mut state = camp(0);
        (state.sky.now.air, state.sky.now.wind) = (2_000, 0);
        state.nights = Nights {
            air: 2_000,
            wind: 700,
        };
        let freezing = |state: &ValleyState| feel_of(state, 0, state.minute).freezing_nights;
        while !freezing(&state) {
            state.nights.air -= 10;
        }
        // Half a degree warmer than the first night that they could not bear.
        state.nights.air += 50;
        assert!(!freezing(&state), "dry");
        state.foragers[0].heat.wet = 100 * 60;
        assert!(freezing(&state), "soaked");
    }

    #[test]
    fn who_feels_frost_by_day_does_not_expect_a_night_as_mild_as_the_last_ones() {
        let mut state = camp(0);
        state.nights = Nights {
            air: 1_800,
            wind: 500,
        };
        let freezing = |state: &ValleyState| feel_of(state, 0, state.minute).freezing_nights;
        (state.sky.now.air, state.sky.now.wind) = (1_800, 500);
        assert!(!freezing(&state), "mild");
        (state.sky.now.air, state.sky.now.wind) = (-100, 900);
        assert!(freezing(&state), "a cold spell has come");
    }

    #[test]
    fn who_has_too_little_wood_for_a_deadly_night_goes_for_some_before_anything_else() {
        let noon = Minute(12 * 60);
        // Bitter cold, warm by a lit fire, with more than an ordinary night's wood.
        let choice = |wood: i32, change: fn(&mut ValleyState)| {
            let mut state = camp(0);
            (state.sky.now.air, state.sky.now.wind) = (-900, 600);
            let person = &mut state.foragers[0];
            person.task = None;
            person.position = person.hearth;
            person.bed.at = person.hearth;
            person.bed.leaves = Kg(state.config.bed_leaves.0 / 2);
            person.wood = Kg(wood);
            person.short_of_wood = false;
            person.warm = true;
            person.heat.open = 400;
            change(&mut state);
            decide_task(&state.local_view_of(0, noon))
        };
        assert_eq!(choice(200, |_| ()).reason, ActionReason::WarmingUp);
        let place = choice(15, |_| ()).place_id.expect("a place to go to");
        let kind = |id: usize| camp(0).layout.places.kind[id];
        assert_eq!(kind(place), crate::view::PlaceKind::WoodStand, "bitter");
        // A trap that has stood for some nights is no reason to put it off.
        let with_trap = |state: &mut ValleyState| {
            for skill in [Skill::Flakes, Skill::Traps] {
                learn(
                    state,
                    0,
                    skill,
                    How::Invented,
                    None,
                    Minute(0),
                    &mut Vec::new(),
                );
            }
            let person = &mut state.foragers[0];
            person.gear.flakes = 1;
            person.heat.open = 0;
            let at = PointCm::new(Cm(person.hearth.x.0 + 5_000), person.hearth.y);
            state.traps.list.push(crate::traps::Trap {
                id: 0,
                owner: 0,
                at,
                run: (0, 1),
                checked: Minute(-3 * 1_440),
                set: true,
                holds: None,
            });
        };
        assert_eq!(choice(200, with_trap).reason, ActionReason::CheckingTraps);
        let place = choice(15, with_trap).place_id.expect("a place to go to");
        assert_eq!(kind(place), crate::view::PlaceKind::WoodStand, "traps");
    }

    #[test]
    fn who_shares_a_fire_counts_the_wood_that_the_others_have_brought_home() {
        let mut state = camp(0);
        let noon = Minute(12 * 60);
        state.foragers[0].nature.traits = Default::default();
        let dies = |state: &ValleyState| feel_of(state, 0, noon).fire_dies;
        assert!(dies(&state), "no wood");
        state.foragers[1].wood = Kg(100);
        assert_eq!(state.foragers[0].group_id, None);
        assert!(dies(&state), "their neighbours' own");
        let at = state.foragers[0].hearth;
        state.groups.push(crate::social::new_group(0, at, noon));
        for person in &mut state.foragers {
            (person.group_id, person.hearth) = (Some(0), at);
        }
        assert!(!dies(&state), "for the fire they share");
        state.foragers[1].trip_wood = Kg(100);
        assert!(dies(&state), "still out with it");
    }

    #[test]
    fn a_newborn_against_the_skin_stays_warm_in_a_cool_wind_but_not_in_frost() {
        let cools = |air| {
            let mut state = camp(0);
            (state.sky.now.air, state.sky.now.wind) = (air, 600);
            state.foragers[0].nature.weight_kg = Kg(4);
            state.foragers[0].nature.walk_per_mille = PerMille(0);
            state.foragers[0].task.as_mut().unwrap().energy_per_hour = Kcal(8);
            let minute = state.minute;
            feel_the_air(&mut state, 0, minute);
            let heat = &state.foragers[0].heat;
            heat.need > heat.made
        };
        assert!(!cools(800));
        assert!(cools(-2_000));
    }

    #[test]
    fn people_who_lie_side_by_side_keep_each_other_warm() {
        let mut state = camp(0);
        (state.sky.now.air, state.sky.now.wind) = (-500, 500);
        let (at, hearth) = (state.foragers[0].position, state.foragers[0].hearth);
        let mut need_among = |others: usize| {
            for person in &mut state.foragers {
                if person.id <= others {
                    (person.position, person.hearth) = (at, hearth);
                    person.task.as_mut().expect("at something").kind = TaskKind::Sleep;
                } else {
                    person.hearth = PointCm::new(Cm(0), Cm(0));
                }
            }
            heat_need(&place_of(&state, 0, state.minute))
        };
        let (alone, two, three, many) =
            (need_among(0), need_among(1), need_among(2), need_among(5));
        assert!(two < alone && three < two);
        assert_eq!(many, three, "nobody has more than two sides");
    }

    #[test]
    fn nobody_moves_camp_in_bitter_cold() {
        let mut state = camp(0);
        state.foragers[0].heat.open = 100;
        assert!(!too_cold_to_move(&state, 0, state.minute));
        state.foragers[0].heat.open = 400;
        assert!(too_cold_to_move(&state, 0, state.minute));
    }

    #[test]
    fn cold_nights_make_people_want_more_wood_and_mild_ones_do_not() {
        let mut state = camp(0);
        let after_nights_of = |state: &mut ValleyState, air| {
            let nights = Nights { air, wind: 500 };
            state.felt = nights.prices(&state.config);
            more_wood_for_the_cold(state, Kg(100)).0
        };
        assert_eq!(after_nights_of(&mut state, 2_000), 100);
        assert!(after_nights_of(&mut state, -500) > 120);
    }
}
