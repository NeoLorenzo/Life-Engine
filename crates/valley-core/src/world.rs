//! Hourly and midnight world ticks: store spoilage, skills, tie fading, hut weathering,
//! seasonal crops, fish growth, lifecycle events, campfires, and mid-sleep rate updates
//! ported from `archive/ts-browser-life19:src/valley/world.ts`.

use crate::body::first_threshold_minute_for_nature_map;
use crate::calendar::{day_of_year, is_daylight, minute_of_day, year_of};
use crate::carcass::age_carcasses;
use crate::clock::{WakeEntry, WakeKind, WakePhase};
use crate::clothes::wear;
use crate::cooking::{cooks_at, light_fire};
use crate::cord::wear_gear;
use crate::damp::{burn_wet, wet_and_dry};
use crate::deer::deer_look_about;
use crate::deer_year::deer_at_midnight;
use crate::drying::{dry_racks, lose_to_the_ground};
use crate::ducks::ducks_at_midnight;
use crate::engine::{
    FireTendEvent, FishRegrowthEvent, HarvestEvent, RateChangeEvent, RegrowthEvent,
    StoreSpoiledEvent, ValleyEvent, ValleyState, ValleyWorkspace,
};
use crate::fire::burn_fires;
use crate::fish::grow_lake;
use crate::forager::at_hearth;
use crate::hares::hares_at_midnight;
use crate::heat::feel_the_air;
use crate::hides::age_skins;
use crate::household::{settle, take_up};
use crate::hunting::hunters_at_midnight;
use crate::huts::weather_huts;
use crate::influence::fade_own;
use crate::kin::fire_warms;
use crate::leaves::{crush_beds_and_covers, night_rate};
use crate::left_food::rot;
use crate::lifecycle::lifecycle;
use crate::nets::age_sets;
use crate::places::{harvest_of, regrow_places};
use crate::skills::skill_day;
use crate::staying_dry::look_at_the_sky;
use crate::store_tiers::think_of_stores;
use crate::stores::spoil_store;
use crate::tasks::{ActionReason, RateChange};
use crate::tidy::lose_damp_wood;
use crate::ties::fade_ties;
use crate::traps::{age_traps, catch_ahead};
use crate::units::Minute;
use crate::vessels::{stand_in_the_cold, wear_buckets};
use crate::wake::{address, person_wake_with_workspace};
use crate::warming::{
    driven_in, drowned_groups, fire_drowns, shivers_sitting_up, wakes_from_cold, wants_a_day_fire,
};
use crate::weapons::age_arms;
use crate::weather::SkyEvent;
use crate::work::{tend_fire, warmth_at};

/// Advances the world at hourly boundaries (and midnight maintenance when `minute % 1440 == 0`).
pub fn world_wake(state: &mut ValleyState, minute: Minute) -> Vec<ValleyEvent> {
    let mut workspace = ValleyWorkspace::for_valley(state);
    world_wake_with_workspace(state, minute, &mut workspace)
}

pub(crate) fn world_wake_with_workspace(
    state: &mut ValleyState,
    minute: Minute,
    workspace: &mut ValleyWorkspace,
) -> Vec<ValleyEvent> {
    let record = state.record_events;
    let mut events = if record {
        vec![ValleyEvent::World { minute }]
    } else {
        Vec::new()
    };

    if state.config.weather {
        state
            .sky
            .next_hour(&state.config, state.config.seed, minute);
        state.today.weather.hour(&state.sky);
        if minute_of_day(minute) == 0 {
            let past = state.days.iter().rev().map(|day| day.weather);
            if let [day, before] = past.take(2).collect::<Vec<_>>()[..] {
                let news = day.news(&before).into_iter();
                events.extend(news.map(|news| ValleyEvent::Sky(SkyEvent { minute, news })));
            }
        }
        if is_daylight(&state.config, minute) {
            if !is_daylight(&state.config, Minute(minute.0 - 60)) {
                state.felt = state.nights.prices(&state.config);
            }
        } else {
            state.nights.hour(state.sky.now.air, state.sky.now.wind);
        }
    }
    deer_look_about(state, minute);
    age_traps(state, minute);
    state.hares.go_out(minute);
    age_sets(state, minute);
    age_arms(state, minute);
    age_carcasses(state, minute);
    wear(state, minute, &mut events);
    wet_and_dry(state, minute);
    age_skins(state, minute);
    stand_in_the_cold(state);
    if minute_of_day(minute) == 0 {
        // Stored lots spoil first, owners alive or dead.
        for id in 0..state.foragers.len() {
            let lost = lose_to_the_ground(state, id, minute);
            state.totals.spoiled_kcal += lost;
            state.today.store_spoiled_kcal += lost;
            think_of_stores(state, id, lost, minute, &mut events);
            let rotted = rot(state, id, minute);
            state.totals.spoiled_kcal += rotted;
            state.today.store_spoiled_kcal += rotted;
            let kcal = spoil_store(&state.config, &mut state.foragers[id].store, minute);
            if kcal == 0 {
                continue;
            }
            state.totals.spoiled_kcal += kcal;
            state.today.store_spoiled_kcal += kcal;
            events.push(ValleyEvent::StoreSpoiled(StoreSpoiledEvent {
                minute,
                forager_id: id,
                kcal,
            }));
        }

        // Daily skill fading and experience gain for living people.
        for id in 0..state.foragers.len() {
            if !state.foragers[id].alive {
                continue;
            }
            let mut ss = state.foragers[id].skill_state();
            let ev = skill_day(&state.config, &mut ss, minute);
            state.foragers[id].apply_skill_state(ss);
            events.push(ValleyEvent::Skills(ev));
        }

        // Daily tie fading.
        {
            let mut tie_people = state.tie_people();
            fade_ties(&state.config, &mut tie_people);
            state.apply_tie_people(tie_people);
            fade_own(state);
        }

        weather_huts(state, minute, &mut events);
        crush_beds_and_covers(state, minute);
        lose_damp_wood(state);
        crate::camp_care::age_grounds(state, minute);
        wear_gear(state, minute);
        wear_buckets(state, minute);
        crate::stones::turn_the_day(state);

        // New year's harvest draw.
        if day_of_year(&state.config, minute) == 0 {
            let harvest = harvest_of(&state.config, year_of(&state.config, minute));
            state.harvest = harvest;
            events.push(ValleyEvent::Harvest(HarvestEvent { minute, harvest }));
        }

        // Seasonal plant regrowth.
        let mut regrowth_events = Vec::new();
        let grown = regrow_places(
            &state.config,
            &state.layout.places,
            &mut state.stocks,
            minute,
            Some(&mut |place_id, g| {
                if state.record_events && (g.kcal != 0 || g.lost != 0 || g.wood != 0 || g.logs != 0)
                {
                    regrowth_events.push(ValleyEvent::Regrowth(RegrowthEvent {
                        minute,
                        place_id,
                        kcal: g.kcal,
                        lost: g.lost,
                        wood: g.wood,
                        logs: g.logs,
                    }));
                }
            }),
        );
        events.extend(regrowth_events);

        state.totals.regrown_kcal += grown.kcal;
        state.totals.lost_kcal += grown.lost.iter().sum::<i64>();
        state.totals.regrown_wood += grown.wood;
        state.totals.regrown_logs += grown.logs;
        state.totals.regrown_leaves += grown.leaves;
        state.totals.regrown_bracken += grown.bracken;
        state.totals.cord.bark_regrown += grown.bark;
        state.today.crop_berries_kcal += grown.crop[0];
        state.today.crop_nuts_kcal += grown.crop[1];
        state.today.lost_berries_kcal += grown.lost[0];
        state.today.lost_nuts_kcal += grown.lost[1];
        state.today.overflow_berries_kcal += grown.overflow[0];
        state.today.overflow_nuts_kcal += grown.overflow[1];

        for fish in &mut state.fish {
            let grown = grow_lake(&state.config, fish, minute);
            state.fish_kcal += grown;
            state.totals.fish_grown_kcal += grown;
            state.today.fish_grown_kcal += grown;
            events.push(ValleyEvent::FishRegrowth(FishRegrowthEvent {
                minute,
                body_id: fish.body_id,
                kcal: grown,
                remainder: fish.remainder,
            }));
        }

        hares_at_midnight(state, minute);
        deer_at_midnight(state, minute);
        ducks_at_midnight(state, minute);
        hunters_at_midnight(state, minute);

        // Midnight lifecycle: growth, illness deaths, births due, conceptions.
        let lc_events = lifecycle(
            state,
            minute,
            |st, id, fate| {
                workspace.ensure_people(id + 1);
                person_wake_with_workspace(st, id, minute, WakeKind::Address, fate, workspace)
            },
            |st, id| address(st, id, minute),
        );
        if record {
            events.extend(lc_events);
        }
    }

    // Shared group campfires.
    let drowned = drowned_groups(state);
    let dark: Vec<usize> = state
        .groups
        .iter()
        .filter(|g| !g.fire_lit)
        .map(|g| g.id)
        .collect();
    let fires = burn_fires(&state.config, &mut state.groups, minute, &drowned);
    for fire in fires {
        if fire.lit && dark.contains(&fire.group_id) {
            // Whoever sits up sees that there is a fire to go to.
            for id in 0..state.foragers.len() {
                let p = &state.foragers[id];
                let up = (p.task.as_ref()).is_some_and(|t| t.reason.sits_up());
                if p.group_id == Some(fire.group_id) && up {
                    address(state, id, minute);
                }
            }
        }
        state.totals.burned_wood += i64::from(fire.burned.0);
        state.today.burned_wood += i64::from(fire.burned.0);
        events.push(ValleyEvent::Fire(fire));
    }

    let daylight = is_daylight(&state.config, minute);
    let count = state.foragers.len();
    // By day a fire burns only for whoever cooks at it or is cold.
    for id in 0..count {
        if daylight || fire_drowns(state, id) {
            state.foragers[id].warm = false;
        }
    }
    for id in 0..count {
        if cooks_at(&state.foragers[id], minute) && !light_fire(state, id, minute, &mut events) {
            address(state, id, minute);
        }
    }

    if daylight {
        for id in 0..count {
            if wants_a_day_fire(state, id, minute) {
                light_fire(state, id, minute, &mut events);
            }
        }
    }

    // Personal fires and sleep rate updates.
    for id in 0..count {
        if !state.foragers[id].alive
            || state.foragers[id].task.as_ref().is_none_or(|t| {
                let warms = !daylight && t.reason == ActionReason::WarmingUp;
                !(t.feels_the_cold() || warms)
            })
        {
            continue;
        }
        if !daylight
            && !fire_drowns(state, id)
            && state.foragers[id].group_id.is_none()
            && at_hearth(&state.foragers[id])
        {
            take_up(state, id, minute);
            let p = &mut state.foragers[id];
            let burned = tend_fire(
                &state.config,
                &mut p.wood,
                &mut p.fire_hour,
                &mut p.warm,
                minute,
            );
            state.totals.burned_wood += i64::from(burned.0);
            state.today.burned_wood += i64::from(burned.0);
            events.push(ValleyEvent::FireTend(FireTendEvent {
                minute,
                forager_id: id,
                burned,
                lit: p.warm,
            }));
            burn_wet(state, id, burned, None);
        }
        if state.foragers[id].nature_minute == minute {
            continue;
        }
        let burns = fire_warms(&state.foragers, &state.groups, &state.foragers[id]);
        let sheltered = state.sheltered_at(id);
        let task = state.foragers[id].task.as_ref().unwrap();
        let fire = burns && task.reason != ActionReason::RestingAtHome;
        let apart = state.foragers[id].group_id.is_some() && at_hearth(&state.foragers[id]);
        if task.reason.sits_up() && burns != (task.reason == ActionReason::ByTheFire) && !apart {
            // The fire went out, or somebody lit one.
            address(state, id, minute);
        }
        let task = state.foragers[id].task.as_ref().unwrap();
        let rate = night_rate(state, id, task.kind, daylight, fire);
        let previous = task
            .rate_changes
            .last()
            .map_or_else(|| task.energy_per_hour, |c| c.energy_per_hour);
        let warmth = warmth_at(daylight, fire, sheltered);
        let felt = task.rate_changes.last().map_or(task.warmth, |c| c.warmth);
        if rate != previous || (state.config.weather && warmth != felt) {
            let task = state.foragers[id].task.as_mut().unwrap();
            task.rate_changes.push(RateChange {
                minute,
                energy_per_hour: rate,
                warmth,
            });
            events.push(ValleyEvent::RateChange(RateChangeEvent {
                minute,
                forager_id: id,
                energy_per_hour: rate,
            }));
            let end_minute = task.end_minute;
            let threshold = first_threshold_minute_for_nature_map(
                &state.config,
                &state.foragers[id].nature,
                state.foragers[id].task.as_ref().unwrap(),
                Some(&state.body_routes),
            );
            state
                .queue
                .cancel_person(id as u32, Some(WakeKind::Threshold));
            if let Some(t) = threshold
                && t.minute < end_minute
            {
                state.queue.schedule(WakeEntry::new(
                    minute.max(t.minute),
                    WakePhase::Person,
                    id as u32,
                    WakeKind::Threshold,
                ));
            }
        }
    }
    if state.config.weather {
        for id in 0..count {
            feel_the_air(state, id, minute);
            let driven = daylight && driven_in(state, id, minute)
                || wakes_from_cold(state, id)
                || !daylight && shivers_sitting_up(state, id);
            if state.foragers[id].alive && driven {
                address(state, id, minute);
            }
            if state.foragers[id].alive && state.foragers[id].frozen(&state.config) {
                workspace.ensure_people(id + 1);
                let kind = WakeKind::Address;
                events.extend(person_wake_with_workspace(
                    state, id, minute, kind, None, workspace,
                ));
            }
        }
    }
    look_at_the_sky(state, minute);
    settle(state, minute);
    dry_racks(state, minute);
    catch_ahead(state, minute);

    events
}
