//! Cooking at the fire. People eat fish and hare raw only when that costs them less. Otherwise
//! someone cooks them over burning wood, a few at a time on a stick in the hand or many at once on a
//! spit. Hare is richer than fish but in
//! thicker pieces, so a kcal of either takes as long.

use crate::config::ValleyConfig;
use crate::cord::{Job, lose_ties, tie_up};
use crate::drying::take_down;
use crate::engine::{FireTendEvent, Forager, ValleyEvent, ValleyState};
use crate::fire::{FireEvent, campfire_burn};
use crate::food::{FoodLot, add_lots, raw_kcal, take_raw};
use crate::forager::{at_hearth, next_hungry, walk_speed};
use crate::kin::{can_walk, parents_at_hearth};
use crate::lore::Skill;
use crate::nature::{PersonNature, Personality, trait_factor};
use crate::routes::estimate_minutes;
use crate::store_tiers::StoreTier;
use crate::tasks::TaskKind;
use crate::trade::wood_matters;
use crate::units::{Kcal, Kg, Minute, PointCm};
use crate::warming::fire_drowns;
use crate::work::tend_fire;

/// Longest someone sits cooking before they look at what else there is to do.
pub const COOK_MINUTES: i64 = 60;

/// Spits that fit round one fire and still leave a side to tend it from.
pub const SPITS_ROUND_A_FIRE: i32 = 3;

/// Something people build at home out of wood, bark and cord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Structure {
    /// Two forked sticks and a crossbar over the fire.
    Spit,
    /// A frame of poles and sticks by the fire to dry fish on.
    Rack,
    /// Sticks laid side by side to keep a store off the ground.
    Floor,
    /// Low walls of stacked sticks round such a floor, to pile more on it.
    Crib,
    /// The frame of a shelter. Its poles go in as they come: see `huts.rs`.
    Hut,
    /// A sheet of bark folded and tied at the corners to carry food in.
    Tray,
    /// Cord knotted into a sling to carry sticks on the back.
    Strap,
    /// A pole charred in the fire and scraped to a point.
    Spear,
    /// A stout stick treated the same way, to dig with.
    DiggingStick,
    /// A sheet of birch bark folded and tied into a bucket for water: see `vessels.rs`.
    Bucket,
}

impl Structure {
    /// Sticks that go into it.
    #[inline]
    pub const fn wood(self, config: &ValleyConfig) -> Kg {
        match self {
            Self::Spit => config.spit_wood,
            Self::Rack => config.rack_wood,
            Self::Floor => config.floor_wood,
            Self::Crib => config.crib_wood,
            Self::Spear => config.spear_wood,
            Self::DiggingStick => config.wild.stick_wood,
            Self::Hut | Self::Tray | Self::Strap | Self::Bucket => Kg::ZERO,
        }
    }

    /// Minutes of work it takes.
    #[inline]
    pub const fn minutes(self, config: &ValleyConfig) -> i64 {
        match self {
            Self::Spit => config.spit_build_minutes.0,
            Self::Rack => config.rack_build_minutes.0,
            Self::Floor => config.floor_build_minutes.0,
            Self::Crib => config.crib_build_minutes.0,
            Self::Hut => 0,
            Self::Tray => config.tray_build_minutes.0,
            Self::Strap => config.strap_build_minutes.0,
            Self::Spear => config.spear_make_minutes.0,
            Self::DiggingStick => config.wild.stick_make_minutes.0,
            Self::Bucket => config.bucket_build_minutes.0,
        }
    }

    /// Whether its end is charred, so that it takes a fire of one's own.
    #[inline]
    pub const fn is_charred(self) -> bool {
        matches!(self, Self::Spear | Self::DiggingStick)
    }
}

/// A structure someone is at work on. Its wood is already in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Building {
    pub what: Structure,
    pub at: PointCm,
    pub worked_minutes: i64,
}

/// Someone cooked fish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CookedEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub kcal: i64,
    pub on_spit: bool,
}

/// Someone finished building something at home.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub what: Structure,
    pub position: PointCm,
}

/// What someone knows of the fire at their home. Away from it, they go by what they last saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HomeFire {
    /// It burns, or there is wood to light it.
    pub ready: bool,
    /// Wood of their own and in the pile by the fire.
    pub wood: Kg,
    pub spits: i32,
    /// A spit nobody else is cooking on.
    pub spit_free: bool,
    /// Others of the camp who are up and by the fire, for someone there to see them.
    pub company: Option<i32>,
}

/// Share of the usual liking for company from which people wait for others to eat with.
const OUTGOING: i32 = 1_500;
/// Share of it below which they keep away from a busy fire.
pub(crate) const QUIET: i32 = 500;
/// Others at a fire that make it busy.
const CROWD: i32 = 3;

/// Fish cooked in an hour, in kcal, in batches of `kg`.
const fn per_hour(config: &ValleyConfig, kg: Kg) -> i32 {
    kg.0 * config.fish_kcal_per_kg.0 * 60 / config.cook_minutes.0 as i32
}

/// Fish one person cooks in an hour with a stick in the hand, in kcal.
#[inline]
pub const fn by_hand_per_hour(config: &ValleyConfig) -> i32 {
    per_hour(config, config.cook_hand_kg)
}

/// Fish one person cooks in an hour on a spit, in kcal.
#[inline]
pub const fn on_spit_per_hour(config: &ValleyConfig) -> i32 {
    per_hour(config, config.cook_spit_kg)
}

/// What an hour of fishing at `catch` brings once the time to cook the catch is counted.
#[inline]
pub fn with_cooking(catch: i32, cook: i32) -> i32 {
    let (catch, cook) = (i64::from(catch.max(0)), i64::from(cook.max(1)));
    (catch * cook).div_euclid(catch + cook) as i32
}

/// What someone burns, in kcal, walking home for `walk` minutes with `raw` kcal of fish and cooking
/// it, before they can eat any.
pub fn spent_before_eating(
    config: &ValleyConfig,
    nature: &PersonNature,
    raw: i64,
    walk: i64,
) -> i64 {
    let cook = (raw * 60).div_euclid(i64::from(by_hand_per_hour(config).max(1)));
    let rates = &nature.rates;
    (walk * i64::from(rates.steep_walk_kcal_per_hour.0)
        + cook * i64::from(rates.make_kcal_per_hour.0))
    .div_euclid(60)
        + 1
}

/// How much of the raw food they have with them `id` would eat there and then. The hungry do, up to
/// what stills their hunger, where that loses them less than what cooking it costs in effort, or
/// where they would not live to eat it cooked.
pub fn eats_raw(state: &ValleyState, id: usize, minute: Minute) -> i64 {
    let (config, person) = (&state.config, &state.foragers[id]);
    let raw = raw_kcal(&person.carried);
    if raw == 0 || !next_hungry(&person.nature, person.energy_kcal, person.hungry) {
        return 0;
    }
    let short = i64::from(person.nature.satiation_kcal.0 - person.energy_kcal.0).max(0);
    let share = i64::from(config.raw_yield_per_mille.0);
    let eaten = raw.min((short * 1_000 + share - 1).div_euclid(share));
    let fire = home_fire(state, id, minute);
    // Going for wood first costs about as much as raw food loses.
    if !fire.ready {
        return eaten;
    }
    let walk = if at_hearth(person) {
        0
    } else {
        let speed = walk_speed(config, person) * 60;
        estimate_minutes(config, person.position, person.hearth, speed, 0).0
    };
    let per_hour = if fire.spits > 0 && person.knows(Skill::Spit) {
        on_spit_per_hour(config)
    } else {
        by_hand_per_hour(config)
    };
    let cook = eaten * 60 / i64::from(per_hour.max(1));
    // With more than they eat they take the rest home in any case.
    let extra_walk = if eaten < raw { 0 } else { walk };
    let rates = &person.nature.rates;
    let effort = |rate: Kcal| i64::from(rate.0 - rates.rest_kcal_per_hour.0);
    let cost = (cook * effort(rates.make_kcal_per_hour)
        + extra_walk * effort(rates.walk_kcal_per_hour))
        / 60;
    let too_weak =
        i64::from(person.energy_kcal.0) <= spent_before_eating(config, &person.nature, eaten, walk);
    if too_weak || eaten * (1_000 - share) / 1_000 < cost {
        eaten
    } else {
        0
    }
}

/// Whether cooking `raw` kcal on a new spit is done sooner than by hand, counting the time to
/// gather its sticks and build it.
pub fn spit_pays(config: &ValleyConfig, raw: i64, wood_per_hour: i32) -> bool {
    let minutes = |rate: i32| (raw * 60).div_euclid(i64::from(rate.max(1)));
    let sticks = i64::from(config.spit_wood.0) * 60 / i64::from(wood_per_hour.max(1));
    minutes(by_hand_per_hour(config)) - minutes(on_spit_per_hour(config))
        > config.spit_build_minutes.0 + sticks
}

/// Whether someone is cooking right after `minute`.
#[inline]
pub fn cooks_at(person: &Forager, minute: Minute) -> bool {
    person.alive
        && person
            .task
            .as_ref()
            .is_some_and(|t| t.kind == TaskKind::Cook && t.end_minute > minute)
}

/// Spits an ungrouped person has standing at their present hearth.
#[inline]
fn own_spits(person: &Forager) -> i32 {
    if person.spits_at == person.hearth {
        person.spits
    } else {
        0
    }
}

/// `id` and the parents they share a fire with when they belong to no camp.
fn fire_keepers(state: &ValleyState, id: usize) -> Vec<usize> {
    let mut keepers = vec![id];
    keepers.extend(
        parents_at_hearth(&state.foragers, &state.foragers[id])
            .into_iter()
            .filter(|&pid| state.foragers[pid].group_id.is_none()),
    );
    keepers
}

fn burns_now(person: &Forager, minute: Minute) -> bool {
    person.warm && person.fire_hour == Some(minute.0.div_euclid(60))
}

/// Whether the fire at the hearth of `id` burns at `minute`.
pub(crate) fn burns_for(state: &ValleyState, id: usize, minute: Minute) -> bool {
    match state.foragers[id].group_id {
        Some(gid) => state.groups[gid].fire_lit,
        None => fire_keepers(state, id)
            .into_iter()
            .any(|k| burns_now(&state.foragers[k], minute)),
    }
}

/// Whether someone who is not hungry leaves the cooking for later in the day: the outgoing want
/// company at the fire, and the quiet wait until the crowd has gone. Both get on with their day while
/// they are away and cannot see who is there.
pub fn cooks_later(config: &ValleyConfig, traits: &Personality, company: Option<i32>) -> bool {
    let outgoing = trait_factor(config.extraversion_rule, traits.extraversion);
    if outgoing >= OUTGOING {
        company.is_none_or(|n| n == 0)
    } else {
        outgoing <= QUIET && company.is_none_or(|n| n >= CROWD)
    }
}

/// The fire `id` would cook at, as far as they know it.
pub fn home_fire(state: &ValleyState, id: usize, minute: Minute) -> HomeFire {
    let config = &state.config;
    let person = &state.foragers[id];
    let home = at_hearth(person);
    let free = !wood_matters(config);
    let drowned = fire_drowns(state, id);
    let on_spit = |o: &Forager| {
        o.id != id
            && cooks_at(o, minute)
            && o.task
                .as_ref()
                .is_some_and(|t| t.production_per_hour > by_hand_per_hour(config))
    };
    if let Some(gid) = person.group_id {
        let group = &state.groups[gid];
        let pile = if home {
            group.fire_wood
        } else {
            person.fire_seen
        };
        let burn = campfire_burn(config).0;
        let wood = Kg(pile.0 + person.wood.0);
        let mut used = 0i32;
        let mut company = 0i32;
        if home {
            let need_spit = group.spits > 0;
            for o in &state.foragers {
                if o.id == id || !o.alive || o.group_id != Some(gid) {
                    continue;
                }
                if need_spit && on_spit(o) {
                    used += 1;
                }
                if at_hearth(o)
                    && can_walk(config, o)
                    && o.task.as_ref().is_some_and(|t| t.kind != TaskKind::Sleep)
                {
                    company += 1;
                }
            }
        }
        return HomeFire {
            ready: free || (!drowned && ((home && group.fire_lit) || wood.0 >= burn)),
            wood,
            spits: group.spits,
            spit_free: group.spits > 0 && home && used < group.spits,
            company: home.then_some(company),
        };
    }
    let keepers = fire_keepers(state, id);
    let burn = config.fire_wood_per_hour.0;
    let spits: i32 = keepers.iter().map(|&k| own_spits(&state.foragers[k])).sum();
    let used = || {
        state
            .foragers
            .iter()
            .filter(|o| o.group_id.is_none() && o.hearth == person.hearth && on_spit(o))
            .count() as i32
    };
    HomeFire {
        ready: free
            || keepers.iter().any(|&k| {
                let keeper = &state.foragers[k];
                (k == id || home) && (keeper.wood.0 >= burn || burns_now(keeper, minute))
            })
            || (!home && person.fire_seen.0 >= burn),
        wood: person.wood,
        spits,
        spit_free: spits > 0 && home && used() < spits,
        company: None,
    }
}

/// Lights the fire `id` cooks at if it is out, burning the wood of its first hour. Returns whether
/// it burns.
pub(crate) fn light_fire(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> bool {
    if !wood_matters(&state.config) {
        return true;
    }
    if fire_drowns(state, id) {
        return false;
    }
    crate::household::take_up(state, id, minute);
    if let Some(gid) = state.foragers[id].group_id {
        let burn = campfire_burn(&state.config);
        let group = &mut state.groups[gid];
        if group.fire_lit {
            return true;
        }
        let person = &mut state.foragers[id];
        let own = Kg((burn.0 - group.fire_wood.0).max(0));
        if person.wood.0 < own.0 {
            return false;
        }
        if own.0 > 0 {
            person.wood = Kg(person.wood.0 - own.0);
            person.fire_given += i64::from(own.0);
            state.today.fire_given_by_id[id] += i64::from(own.0);
            if let Some(slot) = group.members.iter().position(|&m| m == id) {
                group.given[slot] += i64::from(own.0);
            }
        }
        group.fire_wood = Kg(group.fire_wood.0 + own.0 - burn.0);
        group.fire_burned += i64::from(burn.0);
        group.fire_lit = true;
        state.totals.burned_wood += i64::from(burn.0);
        state.today.burned_wood += i64::from(burn.0);
        events.push(ValleyEvent::Fire(FireEvent {
            minute,
            group_id: gid,
            burned: burn,
            lit: true,
            fire_wood_after: group.fire_wood,
        }));
        crate::damp::burn_wet(state, id, own, Some(gid));
        return true;
    }
    let keepers = fire_keepers(state, id);
    if keepers
        .iter()
        .any(|&k| burns_now(&state.foragers[k], minute))
    {
        return true;
    }
    let burn = state.config.fire_wood_per_hour.0;
    let Some(keeper) = keepers
        .into_iter()
        .find(|&k| state.foragers[k].wood.0 >= burn)
    else {
        return false;
    };
    let person = &mut state.foragers[keeper];
    // It may have gone out earlier in this same hour for want of wood.
    person.fire_hour = None;
    let burned = tend_fire(
        &state.config,
        &mut person.wood,
        &mut person.fire_hour,
        &mut person.warm,
        minute,
    );
    state.totals.burned_wood += i64::from(burned.0);
    state.today.burned_wood += i64::from(burned.0);
    events.push(ValleyEvent::FireTend(FireTendEvent {
        minute,
        forager_id: keeper,
        burned,
        lit: true,
    }));
    crate::damp::burn_wet(state, keeper, burned, None);
    true
}

/// What `id` sees at home of the wood others put by for the fire they share.
pub(crate) fn wood_seen(state: &ValleyState, id: usize) -> Kg {
    match state.foragers[id].group_id {
        Some(gid) => state.groups[gid].fire_wood,
        None => fire_keepers(state, id)
            .into_iter()
            .map(|k| state.foragers[k].household)
            .filter(|&home| home != state.foragers[id].household)
            .map(|home| state.foragers[home].wood)
            .max()
            .unwrap_or(Kg::ZERO),
    }
}

/// Whoever is left alone keeps the spits of the camp that was.
pub(crate) fn inherit_spits(state: &mut ValleyState, gid: usize, survivor: Option<usize>) {
    let Some(id) = survivor else { return };
    let spits = std::mem::replace(&mut state.groups[gid].spits, 0);
    if spits > 0 {
        leave_old_spits(state, id);
        state.foragers[id].spits += spits;
    }
}

/// Gives up the spits `id` has at any hearth but their present one.
fn leave_old_spits(state: &mut ValleyState, id: usize) {
    let person = &mut state.foragers[id];
    if person.spits_at != person.hearth {
        state.totals.left_wood += i64::from(person.spits) * i64::from(state.config.spit_wood.0);
        person.spits = 0;
        person.spits_at = person.hearth;
    }
}

/// Gives up what `id` has begun to build. Returns the wood in it.
pub(crate) fn drop_building(state: &mut ValleyState, id: usize) -> i64 {
    let Some(begun) = state.foragers[id].building.take() else {
        return 0;
    };
    lose_ties(state, begun.what);
    i64::from(begun.what.wood(&state.config).0)
}

/// Gives up what `id` has built or begun at home before moving away, and returns the fish that hung
/// there.
pub(crate) fn abandon_building(state: &mut ValleyState, id: usize, minute: Minute) -> Vec<FoodLot> {
    let begun = drop_building(state, id);
    let spits = i64::from(std::mem::replace(&mut state.foragers[id].spits, 0));
    state.totals.left_wood += begun + spits * i64::from(state.config.spit_wood.0);
    take_down(state, id, minute)
}

/// Cooks up to `kcal` of the raw fish and hare `id` holds, the oldest first. Returns how much was
/// cooked.
pub(crate) fn cook_carried(state: &mut ValleyState, id: usize, kcal: i64, minute: Minute) -> i64 {
    let person = &mut state.foragers[id];
    let cooked = kcal.min(raw_kcal(&person.carried));
    if cooked <= 0 {
        return 0;
    }
    let done: Vec<FoodLot> = take_raw(&mut person.carried, cooked)
        .into_iter()
        .map(|(food, kcal)| FoodLot::new(food.cooked(), kcal, minute))
        .collect();
    person.carried = add_lots(&person.carried, &done);
    state.totals.cooked_kcal += cooked;
    state.today.cooked_kcal += cooked;
    cooked
}

/// Puts the wood for `what` together at the hearth of `id`, out of their own and the pile by the
/// fire, and cuts and ties what holds it, unless they have already begun it.
pub(crate) fn begin_building(state: &mut ValleyState, id: usize, what: Structure) {
    let person = &state.foragers[id];
    if person
        .building
        .is_some_and(|begun| begun.what == what && begun.at == person.hearth)
    {
        return;
    }
    // Sticks left where they no longer live.
    state.totals.left_wood += drop_building(state, id);
    tie_up(state, id, Job::Build(what));
    let person = &mut state.foragers[id];
    let wood = what.wood(&state.config).0;
    let own = person.wood.0.min(wood);
    if let Some(gid) = person.group_id {
        let pile = &mut state.groups[gid].fire_wood;
        *pile = Kg(pile.0 - (wood - own));
    }
    person.wood = Kg(person.wood.0 - own);
    person.building = Some(Building {
        what,
        at: person.hearth,
        worked_minutes: 0,
    });
}

/// Minutes it takes to do `work` minutes' worth of building at `pace` in a hundred.
pub(crate) fn at_pace(work: i64, pace: i32) -> i64 {
    let pace = i64::from(pace.max(1));
    ((work * 100 + pace - 1) / pace).max(1)
}

/// How many minutes' worth of building is done from `since` until `now` at `pace` in a hundred.
/// Counted from the clock, so that however often the work is broken off, nothing of it is lost.
pub fn done_at(since: Minute, now: Minute, pace: i32) -> i64 {
    let by = |minute: Minute| (minute.0 * i64::from(pace)).div_euclid(100);
    by(now) - by(since)
}

/// Credits `minutes` of work on what `id` is building, and puts it up once that is enough.
pub(crate) fn work_on_building(
    state: &mut ValleyState,
    id: usize,
    minutes: i64,
    minute: Minute,
) -> Option<BuiltEvent> {
    let person = &mut state.foragers[id];
    let mut building = person.building?;
    let since = Minute(minute.0 - minutes);
    building.worked_minutes += done_at(since, minute, person.skills.build_pace);
    if building.worked_minutes < building.what.minutes(&state.config) {
        person.building = Some(building);
        return None;
    }
    person.building = None;
    match (building.what, person.group_id) {
        (Structure::Spit, Some(gid)) => state.groups[gid].spits += 1,
        (Structure::Spit, None) => {
            leave_old_spits(state, id);
            state.foragers[id].spits += 1;
        }
        (Structure::Rack, _) => person.larder.racks += 1,
        (Structure::Floor, _) => person.larder.tier = StoreTier::Floor,
        (Structure::Crib, _) => person.larder.tier = StoreTier::Crib,
        // Nobody works on one here: many hands put up a shelter.
        (Structure::Hut, _) => {}
        (Structure::Tray, _) => {
            if person.gear.tray.replace(minute).is_some() {
                lose_ties(state, Structure::Tray);
            }
        }
        (Structure::Strap, _) => {
            if person.gear.strap.replace(minute).is_some() {
                lose_ties(state, Structure::Strap);
            }
        }
        (Structure::Spear, _) => crate::spear::finish(state, id, minute),
        (Structure::DiggingStick, _) => crate::digging::finish(state, id, minute),
        (Structure::Bucket, _) => {
            let bucket = crate::vessels::Bucket::new(minute, building.at);
            crate::vessels::join(state, id, bucket);
        }
    }
    Some(BuiltEvent {
        minute,
        forager_id: id,
        what: building.what,
        position: building.at,
    })
}

/// Sticks standing or lying in everything people have built or begun.
pub fn built_wood(state: &ValleyState) -> i64 {
    let spit = i64::from(state.config.spit_wood.0);
    let camps: i64 = state.groups.iter().map(|g| i64::from(g.spits) * spit).sum();
    let people: i64 = state
        .foragers
        .iter()
        .map(|p| {
            i64::from(p.spits) * spit
                + p.larder.wood(&state.config)
                + p.building
                    .map_or(0, |b| i64::from(b.what.wood(&state.config).0))
        })
        .sum();
    let traps = state.traps.list.len() as i64 * i64::from(state.config.trap_wood.0);
    let spears = crate::spear::spear_wood(&state.config, &state.foragers);
    let huts: i64 = state.huts.iter().map(|h| i64::from(h.wood.0)).sum();
    let sticks = crate::digging::stick_wood(&state.config, &state.foragers);
    camps + people + traps + spears + sticks + huts + crate::camp_care::log_wood(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooking_time_counts_against_a_catch() {
        let c = ValleyConfig::flat_land();
        assert_eq!(by_hand_per_hour(&c), 1_200);
        assert_eq!(on_spit_per_hour(&c), 6_000);
        // An hour's catch of 600 kcal takes half an hour to cook by hand.
        assert_eq!(with_cooking(600, by_hand_per_hour(&c)), 400);
        assert_eq!(with_cooking(0, by_hand_per_hour(&c)), 0);
    }

    #[test]
    fn a_spit_pays_for_a_big_catch_only() {
        let c = ValleyConfig::flat_land();
        let wood = c.wood_per_hour.0;
        // A tenth of a kilogram cooks in three minutes by hand, as long as the spit takes to build.
        assert!(!spit_pays(&c, 60, wood));
        assert!(spit_pays(&c, 2_400, wood));
        // Where sticks are hard to find it takes a bigger catch.
        assert!(!spit_pays(&c, 300, 15));
    }
}
