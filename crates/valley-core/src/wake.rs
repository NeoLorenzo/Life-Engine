//! Individual wake-up settlement, task scheduling, exchange, carrying, and chunk arrivals
//! ported from `archive/ts-browser-life19:src/valley/wake.ts`.

use crate::asking::{
    Host, Plea, PleaEvent, PleaNews, ask_for_a_place, turned_away_lately, waits_until, work_off,
};
use crate::axes::{
    AxeExchangeEvent, begin_axe, cut_at, exchange_axes, log_cut, nearest_known, work_axe,
};
use crate::body::{energy_at_map, water_at_map, water_thresholds};
use crate::bracken::bracken_of_a_clump;
use crate::burial::{begin_grave, dies, give_up, look_and_tell, take_up_the_dead, work_at_grave};
use crate::calendar::{dusk_minute, is_daylight, minute_of_day, next_dawn};
use crate::camp_care::{care_for, drop_leavings, is_care};
use crate::carcass::{cut_up, cutting_left};
use crate::clock::{WakeEntry, WakeKind, WakePhase};
use crate::clothes;
use crate::comfort::feel_the_night;
use crate::config::ValleyConfig;
use crate::cooking::{
    COOK_MINUTES, CookedEvent, Structure, at_pace, begin_building, by_hand_per_hour, cook_carried,
    eats_raw, inherit_spits, light_fire, spent_before_eating, wood_seen, work_on_building,
};
use crate::cord::{
    ask_for_gear, bind_axe, cut, food_room_kcal, knap, pass_on_gear, stick_load, strip, twist,
    unbind_axe,
};
use crate::couples::move_in_with_partner;
use crate::drying::{HungEvent, hang_carried, pass_on, put_by};
use crate::ducks::{Sight, forget_nest, notice_nest, pass_by, take_nest};
use crate::engine::{
    AxeRequestEvent, CarriedEvent, DeathCause, DeathEvent, DrinkEvent, ExchangeEvent,
    FireTendEvent, FishMemory, Forager, MeetEvent, Paid, Produced, TaskEndEvent, TaskStartEvent,
    ValleyEvent, ValleyState, ValleyWorkspace, Visit, WalkEvent, measure_task,
    release_route_if_unused,
};
use crate::evenings::{finish_tale, fire_away_burns, leave_talks, settle_evening, sits_at};
use crate::fire::{campfire_burn, feed_fire, fire_care};
use crate::food::{
    FoodKind, FoodLot, add_lots, carried_kcal, count_eaten, eat_carried, raw_kcal, ready_kcal,
    spoil, take_oldest, take_raw,
};
use crate::forager::{
    TaskChoice, VISIT_MINUTES, at_hearth, decide_task_with_workspace, forager_load_kg, next_hungry,
    nut_room_kcal, route_for_scratch, stones_on_the_way, walk_speed, water_from_home,
};
use crate::gathering::{from_water, landed_by, landings, settle_on_fruit, settle_picked};
use crate::geometry::distance_sq;
use crate::hares::{flush_cm, pass_quietly};
use crate::heat::{feel_the_air, look_ahead};
use crate::hides::{SkinEvent, skin_work_left, skin_work_of, work_on_skin};
use crate::homes::{set_off, spot_cost, weigh_home};
use crate::household::{
    children_day_kcal, drop_second_store, need_kcal, settle, speakers, take_up, winter_target,
    wood_target,
};
use crate::hunting::{
    HuntEvent, HuntNews, count_hunting, creep, looks_for_hares, notice_carcasses, read_trail,
    set_out, tell_of_deer, walk_among_deer, watch,
};
use crate::huts::{
    Tier, ask_for_help, begin_work, drop_help, drop_parts, hut_over, lay_parts, leave_places,
    looks_for_an_axe, share_a_roof, work_on_frame,
};
use crate::influence::come_home;
use crate::kin::{
    are_kin_foragers, can_walk, carrier_of, children_at_home, closeness, fire_warms, is_carried,
    lives_with_parent, needs_raising,
};
use crate::leaves::{bedding_of, drop_leaves, lay_leaves, leaf_load, leaves_of_a_tree, night_rate};
use crate::left_food::{leave_stores_behind, load_up, take_back};
use crate::lifecycle::{age_of, birth_due, deliver};
use crate::lore::{self, AXES, How, learn};
use crate::mushrooms::{dies_of_it, eat_mushrooms};
use crate::nets::{
    fished_at, look_at_spot, notice_sets, pass_on_sets, saw_ducks, spell_minutes, work_on_sets,
};
use crate::nursing::{feed_children, milk_only, nurse_wanted};
use crate::orphans::ask_to_be_raised;
use crate::perception::{
    GroupFlag, ObservationContext, for_each_person_in_chunk, observe_at_scratch,
    schedule_arrivals_scratch,
};
use crate::routes::{chunk_of, estimate_minutes, nearest_frontier_scratch, route_triangle};
use crate::shelter_ideas::{
    look_round_at_home, notice_shelters, wake_with_an_idea, work_gives_an_idea,
};
use crate::skills::{
    BUILD, FISH, FORAGE, HUNT, InventTarget, TRAP, WOOD, invent_after, practice_budget,
};
use crate::sleep::{next_change, pressure_now, sleepy};
use crate::social::{GroupEvent, MeetHooks, dissolve_if_alone, meet};
use crate::spear::{pass_on_spear, wear};
use crate::stones::lacking;
use crate::store_tiers::look_at_stores;
use crate::stores::{day_kcal, store_kcal, take_from_store};
use crate::taking_apart::{apart_minutes, lay_aside, old_shelter, take_apart};
use crate::tales::{Happening, after_asking, live_through, regard_for, seen_by_all_near};
use crate::tasks::{
    ActionReason, StartTaskParams, TaskKind, TaskRecord, position_at_map, start_task,
};
use crate::tidy::{settle_stack, stack_wood};
use crate::ties::{
    GiftEvent, GiftGood, TieContext, TieEvent, ask, count_together, give, lack_of, needs_food,
    needs_wood, offer, pair_at, tie_of,
};
use crate::trade::{known_terms, next_short_of_wood, swap};
use crate::traps::{look_at_traps, notice_signs, show_catch, work_left, work_on_trap};
use crate::trunks::{beside_tree, round_trunks};
use crate::underfoot::see_the_ice;
use crate::units::{Cm, Kcal, Kg, Minute, Ml, PointCm};
use crate::vessels::{
    dip, drank, fill, fills_first, note_errand, pass_on_bucket, peel_birch, set_down, take_along,
};
use crate::view::PlaceKind;
use crate::wading::{CLOSED, in_water, nearest_shore, wades};
use crate::warming::fire_drowns;
use crate::ways::remember_walk;
use crate::weapons::{
    Craft, edge_lasts, make_weapon, making_left, pass_on_weapons, pick_up, show_weapons, skin_hare,
    throw,
};
use crate::wild_foods::food_of;
use crate::work::{tend_fire, warmth_at};

#[inline]
const fn ceil_div(num: i128, den: i128) -> i64 {
    if num <= 0 {
        0
    } else if den > 0 && num + den <= i64::MAX as i128 {
        (num as i64 + den as i64 - 1) / den as i64
    } else {
        ((num + den - 1).div_euclid(den)) as i64
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Charge {
    spent: i64,
    loss: i64,
    drink: i64,
}

fn body_wake(state: &mut ValleyState, id: usize, minute: Minute) -> Charge {
    let Some(task) = state.foragers[id].task.as_ref() else {
        return Charge::default();
    };
    let energy = energy_at_map(task, minute, Some(&state.body_routes));
    let water = water_at_map(task, minute, Some(&state.body_routes));
    let clamped_energy = energy.kcal.0.max(0);
    let pressure = pressure_now(&state.config, &state.foragers[id], minute);
    let person = &mut state.foragers[id];
    let spent = i64::from(person.energy_kcal.0) - i64::from(clamped_energy);
    person.energy_kcal = Kcal(clamped_energy);
    person.energy_remainder = energy.remainder;
    person.energy_time_remainder = energy.time_remainder;
    person.sleep_pressure = pressure;
    person.water_deficit_ml = water.ml;
    person.water_base_remainder = water.remainder;
    person.water_activity_remainder = water.activity_remainder;
    person.water_time_remainder = water.time_remainder;
    person.water_lost_ml += i64::from(water.loss.0);
    person.water_drunk_ml += i64::from(water.drink.0);
    state.totals.metabolized_kcal += spent;
    Charge {
        spent,
        loss: i64::from(water.loss.0),
        drink: i64::from(water.drink.0),
    }
}

fn habitual_target(state: &ValleyState, person: &Forager, choice: &TaskChoice) -> bool {
    let Some(target) = choice.target else {
        return false;
    };
    if target == person.hearth {
        return true;
    }
    let Some(place_id) = choice.place_id else {
        return false;
    };
    if let Some(bank) = person.memory.known_banks.get_in(&state.nav, place_id)
        && bank.point == target
    {
        return true;
    }
    place_id < state.layout.places.count
        && state.layout.places.x[place_id] == target.x.0
        && state.layout.places.y[place_id] == target.y.0
}

/// Someone at home with food ready to eat offers it to the hungry in their camp before they ask:
/// first to close kin, then to those they owe most, then to those they have seen bring home most.
fn offer_food(
    state: &mut ValleyState,
    id: usize,
    seen: &[usize],
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let person = &state.foragers[id];
    if !at_hearth(person) || person.hungry || ready_kcal(&person.carried) == 0 {
        return;
    }
    let mut guests: Vec<usize> = seen
        .iter()
        .copied()
        .filter(|&o| {
            let other = &state.foragers[o];
            other.alive
                && other.hungry
                && ready_kcal(&other.carried) == 0
                && person.group_id.is_some()
                && other.group_id == person.group_id
                && at_hearth(other)
                && other
                    .task
                    .as_ref()
                    .is_some_and(|t| t.kind != TaskKind::Sleep)
                && other.nature.age_milli >= state.config.solid_food_milli_years
        })
        .collect();
    guests.sort_by_cached_key(|&o| {
        let kin = closeness(&state.foragers, person, &state.foragers[o]);
        let tie = tie_of(&person.ties, o);
        std::cmp::Reverse((kin, (-tie.credit).max(0), tie.seen))
    });
    for guest in guests {
        let mut pair = vec![
            state.foragers[id].tie_person(),
            state.foragers[guest].tie_person(),
        ];
        pair[0].regards_asker = regard_for(&state.config, &state.foragers[id], guest);
        let kin = closeness(&state.foragers, &state.foragers[id], &state.foragers[guest]);
        let mut tie_day = state.tie_day_totals();
        let mut ctx = TieContext {
            config: &state.config,
            day_totals: &mut tie_day,
            routes: None,
            routes_map: Some(&state.body_routes),
        };
        let Some(gift) = offer(&mut ctx, &mut pair, minute, kin) else {
            continue;
        };
        state.apply_tie_day_totals(tie_day);
        for person in pair {
            let pid = person.id;
            state.foragers[pid].apply_tie_person(person);
        }
        after_asking(state, &TieEvent::Gift(gift), minute);
        events.push(ValleyEvent::Gift(gift));
        address(state, guest, minute);
    }
}

/// Someone about to eat gives the hungry children they feed, awake beside them, their part of the
/// meal, by what each of them eats in a day. Food enough at home is there for the children to eat.
fn share_meal(state: &mut ValleyState, id: usize, minute: Minute, events: &mut Vec<ValleyEvent>) {
    let person = &state.foragers[id];
    let meal = ready_kcal(&person.carried);
    if meal == 0 {
        return;
    }
    let reach = i64::from(state.config.perception_radius_cm.0);
    let mut children = state.provided_children(id, minute);
    children.retain(|&c| {
        let child = &state.foragers[c];
        let still = |t: &TaskRecord| !matches!(t.kind, TaskKind::Sleep | TaskKind::Walk);
        child.hungry
            && ready_kcal(&child.carried) == 0
            && child.task.as_ref().is_none_or(still)
            && distance_sq(child.position, person.position) <= (reach * reach) as u64
    });
    let at_home = store_kcal(&person.store) + state.shared_store_kcal(id);
    if children.is_empty() || at_home >= state.family_need(id, minute).0 {
        return;
    }
    let eaters = children.iter().chain([&id]);
    let day: i64 = eaters.map(|&o| need_kcal(state, o)).sum();
    for child in children {
        let part = meal * need_kcal(state, child) / day.max(1);
        let mut pair = vec![
            state.foragers[id].tie_person(),
            state.foragers[child].tie_person(),
        ];
        if part.min(lack_of(&pair[1], GiftGood::Food)) < 1 {
            continue;
        }
        let held = take_oldest(&pair[0].carried, part);
        pair[0].carried = held.taken;
        (pair[0].feeds_asker, pair[0].asker_first) = (true, true);
        let kin = closeness(&state.foragers, &state.foragers[id], &state.foragers[child]);
        let mut tie_day = state.tie_day_totals();
        let mut ctx = TieContext {
            config: &state.config,
            day_totals: &mut tie_day,
            routes: None,
            routes_map: Some(&state.body_routes),
        };
        let event = give(&mut ctx, &mut pair, 0, 1, GiftGood::Food, minute, kin);
        pair[0].carried = add_lots(&held.rest, &pair[0].carried);
        state.apply_tie_day_totals(tie_day);
        for person in pair {
            let pid = person.id;
            state.foragers[pid].apply_tie_person(person);
        }
        if let TieEvent::Gift(gift) = event {
            events.push(ValleyEvent::Gift(GiftEvent {
                offered: true,
                ..gift
            }));
        }
        address(state, child, minute);
    }
}

/// Minutes someone at home can work on for: until dusk, or by firelight until they are sleepy or
/// the day begins.
fn light_left(config: &ValleyConfig, person: &Forager, minute: Minute) -> i64 {
    if is_daylight(config, minute) {
        dusk_minute(config, minute) - person.dusk_margin(config).0 - minute_of_day(minute)
    } else {
        next_change(config, person, minute, false)
            .min(next_dawn(config, minute))
            .0
            - minute.0
    }
}

/// Least length of a stretch of a walk, in the search for the hares and signs along it.
const STRETCH_CM: u64 = 300;

/// The walk to the bank for someone stopped halfway through a ford, or `None` on land.
fn ashore(state: &ValleyState, id: usize) -> Option<TaskChoice> {
    let person = &state.foragers[id];
    if !can_walk(&state.config, person) || !in_water(&state.nav, person.position) {
        return None;
    }
    let (nav, known) = (&state.nav, &person.memory.knowledge);
    let shore = nearest_shore(nav, known, wades(&person.nature), person.position)
        .or_else(|| nearest_shore(nav, known, CLOSED, person.position))?;
    Some(TaskChoice::walk_to(shore, ActionReason::WadingAshore))
}

fn schedule_task(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    children: &mut Vec<usize>,
    workspace: &mut ValleyWorkspace,
) -> Vec<ValleyEvent> {
    let record = state.record_events;
    if !sleepy(&state.config, &state.foragers[id], minute) {
        state.foragers[id].short_of_sleep = false;
    }
    if at_hearth(&state.foragers[id]) {
        state.foragers[id].fire_seen = wood_seen(state, id);
    }
    see_the_ice(state, id, minute);
    let mut choice = {
        let view = state.local_view_of(id, minute);
        decide_task_with_workspace(&view, &mut workspace.persons[id], &mut workspace.nav)
    };
    if fills_first(state, id, minute, &choice, children) {
        let view = state.local_view_of(id, minute);
        let workspace = (&mut workspace.persons[id], &mut workspace.nav);
        if let Some(fetch) = water_from_home(&view, workspace.0, workspace.1) {
            choice = fetch;
        }
    }
    let person = &state.foragers[id];
    if choice.target == Some(person.hearth)
        && lacking(&state.config, person) > 0
        && let Some(by) = stones_on_the_way(&state.local_view_of(id, minute), &choice)
    {
        choice = by;
    }
    if choice.kind != TaskKind::Walk
        && let Some(out) = ashore(state, id)
    {
        choice = out;
    }
    if choice.reason == ActionReason::FetchingWater && take_along(state, id) && !children.is_empty()
    {
        // Without the children, who stay by the fire, they walk faster.
        children.clear();
        choice.walk = None;
    }
    if choice.reason == ActionReason::FetchingAChild && at_hearth(&state.foragers[id]) {
        stay_home(state, id, choice.target, children);
    }
    if choice.promote_spare_axe
        && state.foragers[id].axe.is_none()
        && let Some(spare) = state.foragers[id].spare_axe.take()
    {
        state.foragers[id].axe = Some(spare);
    }
    state.foragers[id].under = crate::staying_dry::goes_under(state, id, &choice, minute);
    if let Some(trip) = choice.set_trip {
        state.foragers[id].trip = trip;
    }
    if choice.set_store_trip {
        state.foragers[id].store_trip = true;
    }
    if choice.job.is_some() {
        state.foragers[id].job = choice.job;
    }

    let mut looks_up: Option<Minute> = None;
    let mut route_id: Option<usize> = None;
    let mut found: Option<(crate::ways::WalkPlan, bool, Option<u64>)> = None;
    let mut end = minute.0 + 60;
    let mut before_events = Vec::new();

    if choice.kind == TaskKind::Walk
        && let Some(target) = choice.target
    {
        let mut to_look = choice.place_id.is_none()
            && matches!(
                choice.reason,
                ActionReason::Exploring
                    | ActionReason::SeekingWater
                    | ActionReason::SeekingFood
                    | ActionReason::SeekingWood
                    | ActionReason::OutForAWalk
                    | ActionReason::LookingForDeer
                    | ActionReason::StalkingDeer
                    | ActionReason::StalkingAHare
                    | ActionReason::PractisingThrows
                    | ActionReason::PractisingShooting
            );
        let habitual = habitual_target(state, &state.foragers[id], &choice);
        let mut walk = choice.walk.take().or_else(|| {
            route_for_scratch(
                &state.config,
                &state.nav,
                &state.foragers[id],
                minute,
                target,
                habitual,
                &mut workspace.persons[id],
                &mut workspace.nav,
            )
        });
        if walk.is_none()
            && let Some(frontier) = nearest_frontier_scratch(
                &state.nav,
                &state.foragers[id].memory.knowledge,
                wades(&state.foragers[id].nature),
                state.foragers[id].position,
                &mut workspace.persons[id],
                &mut workspace.nav,
            )
        {
            walk = route_for_scratch(
                &state.config,
                &state.nav,
                &state.foragers[id],
                minute,
                frontier,
                false,
                &mut workspace.persons[id],
                &mut workspace.nav,
            );
            choice.target = Some(frontier);
            choice.place_id = None;
            to_look = true;
        }
        // They do not try again today to get to where no way leads.
        let stuck = walk.as_ref().is_none_or(|w| w.route.segments.is_empty());
        if choice.reason.is_hunting() && (stuck || choice.target != Some(target)) {
            let hunting = &mut state.foragers[id].hunting;
            hunting.gave_up.push(target);
            if choice.reason == ActionReason::FollowingATrail {
                hunting.trail = None;
                if record {
                    before_events.push(hunt_news(minute, id, HuntNews::LostTheTrail));
                }
            }
        }
        if choice.reason.is_burial() {
            if stuck || choice.target != Some(target) {
                give_up(state, id, target);
            } else if choice.reason == ActionReason::CarryingTheDead {
                take_up_the_dead(state, id, target);
            }
        }
        if walk.is_none()
            && let Some(out) = ashore(state, id)
        {
            choice = out;
            walk = choice.target.and_then(|shore| {
                route_for_scratch(
                    &state.config,
                    &state.nav,
                    &state.foragers[id],
                    minute,
                    shore,
                    false,
                    &mut workspace.persons[id],
                    &mut workspace.nav,
                )
            });
        }
        if let Some(mut w) = walk
            && !w.route.segments.is_empty()
        {
            let person = &state.foragers[id];
            if let Some(bent) = round_trunks(
                &state.nav,
                &state.config,
                &state.layout.places,
                &state.stocks,
                &person.nature,
                &person.memory.knowledge,
                forager_load_kg(&state.config, person),
                to_look,
                &w.route,
            ) {
                w.route = bent;
            }
            let rev = state.foragers[id].memory.knowledge.revision;
            remember_walk(&state.config, rev, &mut state.foragers[id].ways, &w, minute);
            if choice.reason == ActionReason::OutForAWalk {
                state.foragers[id].leisure_minute = minute.0;
            }
            if let Some(group_id) = choice.visit_group {
                state.foragers[id].visit_minute = minute.0;
                state.foragers[id].visiting = Some(Visit {
                    group_id,
                    until: Minute(minute.0 + w.route.minutes.0 + VISIT_MINUTES),
                });
            }
            if let Some((host, at)) = choice.plea {
                state.foragers[id].plea = Some(Plea {
                    host,
                    at,
                    since: minute,
                });
                before_events.push(ValleyEvent::Plea(PleaEvent {
                    minute,
                    forager_id: id,
                    group_id: match host {
                        Host::Camp(gid) => Some(gid),
                        Host::Person(_) => None,
                    },
                    news: if state.foragers[id].nature.work_per_mille.0 >= 1_000 {
                        PleaNews::SetOut
                    } else {
                        PleaNews::SetOutAlone
                    },
                }));
            }
            if matches!(
                choice.reason,
                ActionReason::StalkingAHare | ActionReason::StalkingDeer
            ) {
                creep(&mut w.route);
            }
            let rid = state.next_route_id;
            state.next_route_id += 1;
            end = minute.0 + w.route.minutes.0;
            state.body_routes.insert(rid, w.route.to_body_route());
            state.route_paths.insert(rid, w.route.to_route_path());
            let mut way = vec![(state.foragers[id].position, 0)];
            // What someone passes is found by the stretch, and the short steps round a tree make none.
            let mut spent = 0;
            for (i, s) in w.route.segments.iter().enumerate() {
                spent += s.time_units;
                let at = PointCm::new(Cm(s.x1), Cm(s.y1));
                if i + 1 == w.route.segments.len()
                    || distance_sq(way[way.len() - 1].0, at) >= STRETCH_CM * STRETCH_CM
                {
                    way.push((at, spent));
                }
            }
            let walk_meta = (w.plan, w.rechecked, w.way_id);
            state.routes.insert(rid, w.route);
            let hushed = matches!(
                choice.reason,
                ActionReason::StalkingAHare | ActionReason::StalkingDeer
            );
            let looks = looks_for_hares(state, id, minute, choice.reason);
            let flush = flush_cm(state.config.seed, id, minute, hushed || looks);
            let hare = pass_quietly(state, minute, &way, flush, looks);
            let reason = choice.reason;
            let sees = walk_among_deer(state, id, minute, &way, reason, &mut before_events);
            state.foragers[id].hunting.saw = hare;
            let birds = pass_by(state, Some(id), minute, &way);
            let nest = if reason.is_hunting() || reason == ActionReason::TakingEggs {
                None
            } else {
                notice_nest(state, id, &birds)
            };
            looks_up = sees
                .into_iter()
                .chain(hare.map(|h| h.0))
                .chain(nest)
                .min()
                .filter(|s| (minute.0 + 1..end).contains(&s.0));
            for sight in &birds {
                if let Sight::Ducks { stretch, .. } = *sight {
                    let shore = &state.ducks.land.stretches[usize::from(stretch)];
                    let (at, body) = (shore.bank, shore.body_id);
                    saw_ducks(state, id, at, body, minute, &mut before_events);
                }
            }
            notice_sets(state, id, minute, &way, &mut before_events);
            notice_signs(state, id, minute, &way, &mut before_events);
            lore::on_the_way(state, id, minute, &way, &mut before_events);
            notice_shelters(state, id, &way, minute, &mut before_events);
            route_id = Some(rid);
            found = Some(walk_meta);
        } else {
            if choice.reason.is_hunting() {
                end = minute.0 + 5;
            }
            choice = TaskChoice::rest(ActionReason::NoKnownRoute);
        }
    }

    if set_out(state, id, minute, choice.reason, choice.target) {
        looks_up = Some(Minute(minute.0 + 1));
    }

    let mod_min = minute_of_day(minute);
    let dusk_min = dusk_minute(&state.config, minute);
    let light = is_daylight(&state.config, minute);
    if choice.kind == TaskKind::Sleep {
        state.foragers[id].short_of_sleep = true;
        end = next_change(&state.config, &state.foragers[id], minute, true).0;
    }
    if choice.kind == TaskKind::Rest {
        // Someone resting drops off when their body asks for it, not on the hour.
        let sleep = next_change(&state.config, &state.foragers[id], minute, false).0;
        end = if light {
            end.min(sleep).min(minute.0 - mod_min + dusk_min)
        } else {
            sleep.min(next_dawn(&state.config, minute).0)
        };
        if choice.reason == ActionReason::AskingForHelp {
            end = end
                .min(waits_until(&state.config, minute))
                .max(minute.0 + 1);
        }
    }
    if choice.kind == TaskKind::Drink {
        let num = (i64::from(state.foragers[id].water_deficit_ml.0)
            - i64::from(state.config.drink_stop_ml.0))
        .max(0) as i128
            * 1_440;
        let den = i128::from(state.config.drink_ml_per_second.0) * 60 * 1_440
            - i128::from(state.foragers[id].nature.water_base_ml_per_day.0);
        end = minute.0 + ceil_div(num, den.max(1)).max(1);
    }
    let dipped = (choice.reason == ActionReason::DrinkingFromABucket)
        .then(|| dip(state, id, minute))
        .flatten();
    if let Some((_, minutes)) = dipped {
        end = minute.0 + minutes;
    }
    if choice.kind == TaskKind::Fill {
        end = minute.0 + 1;
    }
    if choice.kind == TaskKind::Swim {
        end = minute.0 + crate::swimming::SPELL;
    }
    note_errand(&mut state.foragers[id], &choice);
    if matches!(
        choice.kind,
        TaskKind::Pick
            | TaskKind::Nuts
            | TaskKind::Fish
            | TaskKind::Gather
            | TaskKind::Leaves
            | TaskKind::Store
    ) {
        let person = &state.foragers[id];
        let rate = i128::from(choice.production_per_hour);
        let stock = i128::from(choice.expected_stock);
        let home = if at_hearth(person) {
            0
        } else {
            estimate_minutes(
                &state.config,
                person.position,
                person.hearth,
                walk_speed(&state.config, person) * 60,
                0,
            )
            .0
        };
        let to_cook =
            choice.kind == TaskKind::Fish || digs_roots(state, choice.kind, choice.place_id);
        let room = match choice.kind {
            // Enough to cook a catch, not a whole load.
            TaskKind::Gather if choice.reason == ActionReason::FetchingWoodToCook => i128::from(
                (stick_load(&state.config, person).0 - person.trip_wood.0)
                    .min(state.config.spit_wood.0 + 2 * campfire_burn(&state.config).0)
                    .max(1),
            ),
            TaskKind::Gather => {
                i128::from((stick_load(&state.config, person).0 - person.trip_wood.0).max(0))
            }
            TaskKind::Leaves => {
                i128::from((leaf_load(&state.config, &person.nature).0 - person.leaves.0).max(0))
            }
            TaskKind::Store => i128::from(nut_room_kcal(&state.config, person)),
            TaskKind::Fish if choice.reason == ActionReason::FishingToDry => i128::from(
                (choice.desired_carried_kcal.unwrap_or(0) - raw_kcal(&person.carried)).max(0),
            ),
            _ if state.family_need(id, minute).1 => i128::from(
                (choice.desired_carried_kcal.unwrap_or(0) - carried_kcal(&person.carried)).max(0),
            ),
            _ => {
                let room = (i64::from(person.nature.reserve_max_kcal.0)
                    - i64::from(person.energy_kcal.0)
                    - carried_kcal(&person.carried)
                    + choice.desired_carried_kcal.unwrap_or(0))
                .max(0);
                i128::from(if to_cook {
                    room + spent_before_eating(&state.config, &person.nature, room, home)
                } else {
                    room
                })
            }
        };
        // Nobody picks or catches more than they eat there and then and can carry away. Fish and
        // roots have to be cooked first.
        let carry = |food| i128::from(food_room_kcal(&state.config, person, food));
        let eats = i128::from(if state.family_need(id, minute).1 {
            0
        } else {
            (person.nature.reserve_max_kcal.0 - person.energy_kcal.0).max(0)
        });
        let room = match choice.kind {
            TaskKind::Pick if to_cook => room.min(carry(FoodKind::Roots)).max(1),
            TaskKind::Pick if choice.reason == ActionReason::PickingMushrooms => {
                room.min(eats + carry(FoodKind::Mushrooms))
            }
            TaskKind::Pick => room.min(eats + carry(FoodKind::Berries)),
            TaskKind::Nuts => room.min(eats + carry(FoodKind::Nuts)),
            TaskKind::Fish => room.min(carry(FoodKind::Fish)).max(1),
            _ => room,
        };
        let net = match choice.kind {
            TaskKind::Gather | TaskKind::Leaves | TaskKind::Store => rate,
            TaskKind::Fish if choice.reason == ActionReason::FishingToDry => rate,
            _ => rate - i128::from(person.nature.rates.pick_kcal_per_hour.0),
        };
        // Nobody gives it less time than a fish takes to come.
        let least = i128::from(match choice.kind {
            TaskKind::Fish => state.config.mean_fish_kcal(),
            _ => 0,
        });
        let duration =
            ceil_div(stock * 60, rate.max(1)).min(ceil_div(room.max(least) * 60, net.max(1)));
        let left = dusk_min - person.dusk_margin(&state.config).0 - mod_min - home;
        end = minute.0 + duration.min(left).max(1);
        if choice.kind == TaskKind::Fish {
            // They stop with the fish that makes it enough, however big it is.
            let rate = choice.production_per_hour;
            let fish = landings(&state.config, id, rate, minute, Minute(end));
            let mut caught = 0;
            end = from_water(fish, stock as i64)
                .find(|fish| {
                    caught += i128::from(fish.kcal.0);
                    caught >= room
                })
                .map_or(end, |fish| fish.minute.0);
        }
    }
    if choice.kind == TaskKind::EatStore {
        let person = &state.foragers[id];
        let rate = i128::from(state.config.store_kcal_per_hour.0);
        let room = (i64::from(person.nature.reserve_max_kcal.0)
            - i64::from(person.energy_kcal.0)
            - ready_kcal(&person.carried))
        .max(0) as i128;
        let stored = i128::from(store_kcal(&person.store) + state.shared_store_kcal(id));
        let net = (rate - i128::from(person.nature.rates.rest_kcal_per_hour.0)).max(1);
        end = minute.0
            + ceil_div(stored * 60, rate.max(1))
                .min(ceil_div(room * 60, net))
                .max(1);
    }

    if choice.kind == TaskKind::Trap {
        end = minute.0 + work_left(state, id);
    }
    if choice.kind == TaskKind::Tend {
        end = minute.0
            + match choice.reason {
                ActionReason::TakingEggs => state.config.ducks.take_eggs_minutes,
                ActionReason::Making(_) => spell_minutes(state, id, choice.reason)
                    .min(light_left(&state.config, &state.foragers[id], minute))
                    .max(1),
                _ => spell_minutes(state, id, choice.reason),
            };
    }
    if let Some(work) = skin_work_of(choice.reason) {
        end = minute.0 + skin_work_left(&state.config, &state.foragers[id].skins, work);
    }
    if let Some(making) = clothes::making_of(choice.reason) {
        end = minute.0 + clothes::making_left(state, id, making);
    }
    if choice.kind == TaskKind::Cook {
        let burns = light_fire(state, id, minute, &mut before_events);
        assert!(burns, "a cook has a fire or the wood for one");
        let rate = i128::from(choice.production_per_hour.max(1));
        end = minute.0
            + ceil_div(i128::from(choice.expected_stock) * 60, rate).clamp(1, COOK_MINUTES);
    }
    if matches!(choice.kind, TaskKind::Hang | TaskKind::Lay | TaskKind::Tidy) {
        let rate = i128::from(choice.production_per_hour.max(1));
        end = minute.0 + ceil_div(i128::from(choice.expected_stock) * 60, rate).max(1);
        if choice.kind == TaskKind::Hang {
            // Until the last flake is blunt.
            let edge = state.foragers[id].gear.edge_minutes(&state.config);
            end = end.min(minute.0 + edge.max(1));
        }
    }
    if choice.kind == TaskKind::Knap {
        end = minute.0 + state.config.flake_minutes.0;
    }
    if choice.kind == TaskKind::Strip {
        let person = &state.foragers[id];
        let rate = i128::from(choice.production_per_hour.max(1));
        let speed = walk_speed(&state.config, person) * 60;
        let home = estimate_minutes(&state.config, person.position, person.hearth, speed, 0).0;
        let left = dusk_min - person.dusk_margin(&state.config).0 - mod_min - home;
        end = minute.0
            + ceil_div(i128::from(choice.expected_stock) * 60, rate)
                .min(person.gear.edge_minutes(&state.config))
                .min(left)
                .max(1);
    }
    if choice.kind == TaskKind::Leach {
        let person = &state.foragers[id];
        let rate = i128::from(choice.production_per_hour.max(1));
        let speed = walk_speed(&state.config, person) * 60;
        let home = estimate_minutes(&state.config, person.position, person.hearth, speed, 0).0;
        let left = dusk_min - person.dusk_margin(&state.config).0 - mod_min - home;
        end = minute.0
            + ceil_div(i128::from(choice.expected_stock) * 60, rate)
                .min(left)
                .max(1);
    }
    if choice.kind == TaskKind::Twist {
        let rate = i128::from(choice.production_per_hour.max(1));
        end = minute.0
            + ceil_div(i128::from(choice.expected_stock) * 60, rate)
                .min(light_left(&state.config, &state.foragers[id], minute))
                .max(1);
    }
    if matches!(choice.kind, TaskKind::Wait | TaskKind::Butcher) {
        let person = &state.foragers[id];
        let speed = walk_speed(&state.config, person) * 60;
        let home = estimate_minutes(&state.config, person.position, person.hearth, speed, 0).0;
        let light = dusk_min - person.dusk_margin(&state.config).0 - mod_min - home;
        let edge = person.gear.edge_minutes(&state.config);
        let left = match choice.reason {
            ActionReason::CuttingUpADeer => cutting_left(state, id).min(edge),
            ActionReason::SearchingForATrail => 10,
            ActionReason::WaitingForDeer => 30,
            _ => state.config.skin_hare_minutes.0,
        };
        end = minute.0 + left.min(light).max(1);
        if choice.kind == TaskKind::Wait {
            end = watch(state, id, minute, Minute(end)).0;
        }
    }
    if choice.kind == TaskKind::Throw {
        end = minute.0 + 1;
        let news = throw(state, id, minute, choice.reason, &mut before_events);
        before_events.extend(news.map(|n| hunt_news(minute, id, n)));
    }
    if let Some(craft) = Craft::of(choice.reason) {
        if craft.takes_fire() {
            let burns = light_fire(state, id, minute, &mut before_events);
            assert!(burns, "they have a fire or the wood for one");
        }
        let edge = edge_lasts(state, id, craft);
        let light = light_left(&state.config, &state.foragers[id], minute);
        let left = making_left(state, id, craft);
        end = minute.0 + left.min(edge).min(light).max(1);
    }
    let mut frame = None;
    if matches!(
        choice.reason,
        ActionReason::Building(Structure::Hut)
            | ActionReason::ImprovingAShelter(_)
            | ActionReason::MendingAShelter(_)
    ) {
        let mends = matches!(choice.reason, ActionReason::MendingAShelter(_));
        let work = begin_work(state, id, minute, mends);
        end = minute.0 + work.map_or(1, |(_, minutes)| minutes);
        frame = work.map(|(hut, _)| hut);
    } else if takes_apart(choice.kind, choice.reason, choice.place_id) {
        end = minute.0 + old_shelter(state, id).map_or(1, |old| apart_minutes(state, id, &old));
    } else if matches!(
        choice.reason,
        ActionReason::DiggingAGrave | ActionReason::CoveringTheDead
    ) {
        end = minute.0 + begin_grave(state, id);
    } else if choice.reason == ActionReason::StandingAtAGrave {
        end = minute.0 + i64::from(state.config.graveside_minutes);
    } else if let ActionReason::Building(what) = choice.reason {
        if what.is_charred() {
            let burns = light_fire(state, id, minute, &mut before_events);
            assert!(burns, "a point is hardened in a fire");
        }
        begin_building(state, id, what);
        let worked = state.foragers[id].building.map_or(0, |b| b.worked_minutes);
        let left = what.minutes(&state.config) - worked;
        end = minute.0 + at_pace(left, state.foragers[id].skills.build_pace);
    }
    if choice.kind == TaskKind::Make {
        if state.foragers[id].making.is_none() {
            bind_axe(state, id);
            let mut book = state.axe_book();
            let mut actor = state.foragers[id].axe_actor();
            // What they promised someone comes before an axe for themselves.
            actor.needs_axe = !choice.practice && !actor.promised;
            actor.nearest_stone_cm = nearest_known(
                &state.layout.places,
                &state.foragers[id].memory,
                actor.hearth,
                PlaceKind::StoneOutcrop,
                i64::from(i32::MAX),
                |pid, _| {
                    let seen = state.foragers[id]
                        .memory
                        .checked_at(&state.layout.places, pid);
                    seen.is_none_or(|c| c.stock > 0)
                },
            )
            .map(|(_, cm)| cm);
            begin_axe(
                &state.config,
                &mut book,
                &mut actor,
                minute,
                choice.practice,
            );
            state.apply_axe_book(book);
            state.foragers[id].apply_axe_actor(actor);
        }
        let making = state.foragers[id].making.unwrap();
        let target_secs = if making.break_at >= 0 {
            making.break_at
        } else {
            making.needed
        };
        let left_secs = (target_secs - making.worked).max(0);
        let light_left = light_left(&state.config, &state.foragers[id], minute);
        let practice_left = if choice.practice {
            practice_budget(
                &state.config,
                state.foragers[id].nature.conscientiousness_practice,
            ) - state.foragers[id].practiced_today
        } else {
            i64::MAX
        };
        end = minute.0
            + ceil_div(i128::from(left_secs), 60)
                .min(light_left)
                .min(practice_left)
                .max(1);
    }
    if choice.kind == TaskKind::Cut {
        let person = &state.foragers[id];
        let axe_q = i128::from(person.axe.expect("cut requires an axe").quality.max(1));
        let cut_left = i128::from((log_cut(&state.config) - person.chop_remainder).max(0));
        let home = estimate_minutes(
            &state.config,
            person.position,
            person.hearth,
            walk_speed(&state.config, person) * 60,
            0,
        )
        .0;
        let dusk_left = dusk_min - person.dusk_margin(&state.config).0 - mod_min - home;
        end = minute.0 + ceil_div(cut_left, axe_q * 60).min(dusk_left).max(1);
    }
    if choice.kind == TaskKind::Gather
        && let Some(lying) = crate::stones::lying(state, id, choice.reason, choice.place_id)
    {
        end = minute.0 + i64::from(choice.expected_stock.min(lying)).max(1);
    }
    let cold = choice.kind == TaskKind::Sleep
        || choice.reason.sits_up()
        || choice.reason == ActionReason::WarmingUp;
    let guest = |p: &Forager| fire_away_burns(&state.foragers, &state.groups, p).is_some();
    let guest = !at_hearth(&state.foragers[id]) && guest(&state.foragers[id]);
    if cold && !light && !fire_drowns(state, id) && state.foragers[id].group_id.is_none() && !guest
    {
        let person = &mut state.foragers[id];
        let burned = tend_fire(
            &state.config,
            &mut person.wood,
            &mut person.fire_hour,
            &mut person.warm,
            minute,
        );
        if burned.0 > 0 {
            state.totals.burned_wood += i64::from(burned.0);
            state.today.burned_wood += i64::from(burned.0);
            if record {
                before_events.push(ValleyEvent::FireTend(FireTendEvent {
                    minute,
                    forager_id: id,
                    burned,
                    lit: person.warm,
                }));
            }
            crate::damp::burn_wet(state, id, burned, None);
        }
    }

    let fire = fire_warms(&state.foragers, &state.groups, &state.foragers[id])
        && choice.reason != ActionReason::RestingAtHome;
    let sheltered = state.sheltered_at(id);
    let warmth = warmth_at(light, fire, sheltered);
    let mut task = {
        let actor = state.foragers[id].task_actor();
        start_task(
            &state.config,
            &actor,
            StartTaskParams {
                kind: choice.kind,
                minute,
                end_minute: Minute(end.max(minute.0 + 1)),
                place_id: if choice.kind == TaskKind::Walk {
                    None
                } else {
                    choice.place_id
                },
                route_id,
                reason: choice.reason,
                warmth,
            },
        )
        .expect("task end minute must exceed start minute")
    };
    if task.feels_the_cold() {
        task.energy_per_hour = night_rate(state, id, task.kind, light, fire);
    }
    task.group_id = state.foragers[id].group_id;
    task.whole_hut = Some(sheltered);
    task.hut = frame;
    task.dipped = dipped.map(|(dipped, _)| dipped);
    task.production_per_hour = choice.production_per_hour;
    if choice.kind == TaskKind::Store {
        let fam = children_day_kcal(state, id, minute);
        let target = winter_target(state, id, minute);
        let person = &state.foragers[id];
        task.family_kcal = Some(Kcal(fam as i32));
        task.store_target = Some(Kcal(target as i32));
        task.store_kcal = Some(Kcal(store_kcal(&person.store) as i32));
        task.room_kcal = Some(Kcal(nut_room_kcal(&state.config, person) as i32));
    }
    if choice.kind == TaskKind::Make {
        task.technique = state.foragers[id].making.map(|m| m.technique);
        task.practice = Some(choice.practice);
    }
    settle_on_fruit(state, id, &mut task);

    state.queue.schedule(WakeEntry::new(
        task.end_minute,
        WakePhase::Person,
        id as u32,
        WakeKind::End,
    ));
    state.foragers[id].task = Some(task);
    feel_the_air(state, id, minute);
    look_ahead(state, id, minute);

    let pos = state.foragers[id].position;
    let task_snapshot = record.then(|| state.foragers[id].task.clone()).flatten();

    let mut events = before_events;
    if let Some(snap) = task_snapshot {
        events.push(ValleyEvent::TaskStart(TaskStartEvent {
            minute,
            forager_id: id,
            task: snap,
            position: pos,
            reserve_per_mille: state.foragers[id].reserve_per_mille(),
            ate_kcal: None,
            spoiled_kcal: None,
        }));
    }

    if choice.kind == TaskKind::Walk
        && let (Some(rid), Some((plan, rechecked, way_id))) = (route_id, found)
    {
        if record {
            events.push(ValleyEvent::Walk(WalkEvent {
                minute,
                forager_id: id,
                route_id: rid,
                plan,
                rechecked,
                way_id,
            }));
        }
        let mut queue = std::mem::take(&mut state.queue);
        let presences = state.presences();
        schedule_arrivals_scratch(
            &mut queue,
            &state.nav,
            &state.people_index,
            &presences,
            id,
            Some(rid),
            &state.routes[&rid],
            minute,
            &mut workspace.nav,
        );
        state.queue = queue;
        // They stop where they first see deer.
        if let Some(sees) = looks_up {
            address(state, id, sees);
        }
    }
    if let Some(hut) = frame {
        call_for_help(state, id, hut, minute, &mut events);
    }

    events
}

/// Someone who sets to work on their own shelter asks the people of their camp around them to help.
fn call_for_help(
    state: &mut ValleyState,
    id: usize,
    hut: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let owner = &state.foragers[id];
    if owner.group_id.is_none() || owner.helps.is_some_and(|help| help.hut == hut) {
        return;
    }
    let talk_sq = i64::from(state.config.talk_radius_cm.0).pow(2) as u64;
    let near: Vec<usize> = state
        .foragers
        .iter()
        .filter(|o| o.alive && o.id != id && o.group_id == owner.group_id)
        .filter(|o| {
            let at = position_at_map(&state.route_paths, o.position, o.task.as_ref(), minute);
            distance_sq(at, owner.position) <= talk_sq
        })
        .map(|o| o.id)
        .collect();
    for other in near {
        if ask_for_help(state, id, other, hut, minute, events) {
            address(state, other, minute);
        }
    }
}

fn hunt_news(minute: Minute, forager_id: usize, news: HuntNews) -> ValleyEvent {
    ValleyEvent::Hunt(HuntEvent {
        minute,
        forager_id,
        news,
    })
}

/// Whether someone at such a task digs up roots, whoever it is that they are for.
fn digs_roots(state: &ValleyState, kind: TaskKind, place: Option<usize>) -> bool {
    kind == TaskKind::Pick && place.is_some_and(|id| state.layout.places.kind[id].is_root())
}

/// The kind of work somebody gets better at with such a task. Gathering wood and making axes are
/// counted where they are done.
const fn practises(kind: TaskKind, reason: ActionReason) -> Option<usize> {
    if reason.is_hunting() {
        return Some(HUNT);
    }
    match kind {
        TaskKind::Pick | TaskKind::Nuts | TaskKind::Store => Some(FORAGE),
        TaskKind::Tend if matches!(reason, ActionReason::TakingEggs) => Some(FORAGE),
        TaskKind::Tend if !matches!(reason, ActionReason::Making(_)) => Some(FISH),
        TaskKind::Fish => Some(FISH),
        TaskKind::Trap => Some(TRAP),
        TaskKind::Build
            if !reason.is_burial() && !matches!(reason, ActionReason::TakingApartAShelter) =>
        {
            Some(BUILD)
        }
        _ => None,
    }
}

fn credit_task(
    state: &mut ValleyState,
    id: usize,
    task: &crate::tasks::TaskRecord,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> Produced {
    measure_task(state, id, minute);
    let elapsed = minute.0 - task.start_minute.0;
    let mut produced = Produced::default();
    let mut worked_at: Option<usize> = None;

    if matches!(
        task.kind,
        TaskKind::Pick | TaskKind::Nuts | TaskKind::Fish | TaskKind::Store
    ) {
        let mut got: Vec<FoodLot> = Vec::new();
        if task.kind == TaskKind::Fish {
            let pid = task.place_id.expect("fish requires bank id");
            let body_id = state.foragers[id]
                .memory
                .known_banks
                .get_in(&state.nav, pid)
                .expect("known bank must exist")
                .body_id;
            // One lot for each, so that a fish stays one fish until it is eaten.
            got = (landed_by(state, id, task, minute).into_iter())
                .map(|fish| FoodLot::new(FoodKind::Fish, fish.kcal, fish.minute))
                .collect();
            let caught = carried_kcal(&got);
            let fish = state
                .fish
                .iter_mut()
                .find(|b| b.body_id == body_id)
                .expect("fish body must exist");
            fish.stock -= caught;
            fish.caught += caught;
            state.fish_kcal -= caught;
            let fstock = fish.stock as i32;
            let fcap = fish.capacity as i32;
            state.foragers[id].fish_memory.insert(
                body_id,
                FishMemory {
                    stock: fstock,
                    capacity: fcap,
                    minute,
                },
            );
            *state.today.fish_catch_by_body.entry(body_id).or_insert(0) += caught;
            if caught > 0 {
                fished_at(state, id, state.foragers[id].position, body_id, minute);
            }
            produced.kcal = caught;
            let fished = Happening::Fished {
                body_id,
                at: state.foragers[id].position,
                kcal: caught,
                stock: fstock,
                capacity: fcap,
            };
            live_through(state, id, id, fished, minute);
        } else {
            let taken = settle_picked(state, id, minute);
            worked_at = taken.last;
            produced.kcal = i64::from(taken.amount);
            let place = task.place_id.expect("picking happens at a place");
            let picked = Happening::Picked {
                place,
                kcal: produced.kcal,
                left: state.stocks.food_stock[place],
            };
            live_through(state, id, id, picked, minute);
            let food = if state.layout.places.is_harmful(place) {
                FoodKind::BadMushrooms
            } else {
                food_of(state.layout.places.kind[place]).expect("food grows there")
            };
            if taken.amount > 0 {
                got.push(FoodLot::new(food, Kcal(taken.amount), minute));
            }
        }
        if !got.is_empty() {
            state.foragers[id].carried = add_lots(&state.foragers[id].carried, &got);
        }
        state.totals.gathered_kcal += produced.kcal;
        state.today.gathered_kcal += produced.kcal;
        match task.kind {
            TaskKind::Pick if digs_roots(state, task.kind, task.place_id) => {
                state.today.gathered_roots_kcal += produced.kcal;
                let place = task.place_id.expect("digging happens at a place");
                if state.layout.places.kind[place] == PlaceKind::Burdock {
                    crate::digging::wear(state, id, elapsed);
                }
            }
            TaskKind::Pick if task.reason == ActionReason::PickingMushrooms => {
                state.today.gathered_mushrooms_kcal += produced.kcal;
            }
            TaskKind::Pick => state.today.gathered_berries_kcal += produced.kcal,
            TaskKind::Store if task.reason == ActionReason::GatheringAcorns => {
                state.today.gathered_acorns_kcal += produced.kcal;
            }
            TaskKind::Nuts | TaskKind::Store => state.today.gathered_nuts_kcal += produced.kcal,
            TaskKind::Fish => {
                state.today.gathered_fish_kcal += produced.kcal;
                wear(state, id, elapsed);
            }
            _ => {}
        }
    }

    if task.kind == TaskKind::EatStore {
        let wanted = (i64::from(state.config.store_kcal_per_hour.0) * elapsed).div_euclid(60);
        let mut eaten = 0i64;
        for source in std::iter::once(id).chain(state.store_sharers(id)) {
            let taken = take_from_store(&mut state.foragers[source].store, wanted - eaten);
            if taken.kcal > 0 {
                eaten += taken.kcal;
                let added = add_lots(&state.foragers[id].carried, &taken.lots);
                state.foragers[id].carried = added;
            }
        }
        if eaten > 0 {
            events.push(ValleyEvent::FromStore {
                minute,
                forager_id: id,
                kcal: eaten,
            });
        }
    }

    if task.kind == TaskKind::Cook {
        let rate = i64::from(task.production_per_hour);
        let kcal = cook_carried(state, id, (rate * elapsed).div_euclid(60), minute);
        if kcal > 0 {
            events.push(ValleyEvent::Cooked(CookedEvent {
                minute,
                forager_id: id,
                kcal,
                on_spit: rate > i64::from(by_hand_per_hour(&state.config)),
            }));
            // Supper is ready.
            for child in state.provided_children(id, minute) {
                let child = &state.foragers[child];
                let asleep = child
                    .task
                    .as_ref()
                    .is_some_and(|t| t.kind == TaskKind::Sleep);
                if child.hungry && !asleep && at_hearth(child) {
                    address(state, child.id, minute);
                }
            }
        }
    }
    if task.kind == TaskKind::Hang {
        let rate = i64::from(task.production_per_hour);
        let kcal = hang_carried(state, id, (rate * elapsed).div_euclid(60));
        cut(state, id, elapsed);
        if kcal > 0 {
            events.push(ValleyEvent::Hung(HungEvent {
                minute,
                forager_id: id,
                kcal,
            }));
        }
    }
    if task.kind == TaskKind::Lay {
        let rate = i64::from(task.production_per_hour);
        lay_leaves(state, id, (rate * elapsed).div_euclid(60) as i32);
    }
    if is_care(task.reason) {
        care_for(state, id, task, elapsed, minute, events);
    } else if task.kind == TaskKind::Tidy {
        let rate = i64::from(task.production_per_hour);
        let kg = (rate * elapsed).div_euclid(60) as i32;
        if task.reason == ActionReason::BringingThingsIn {
            crate::damp::carry_in(state, id, kg);
        } else {
            stack_wood(state, id, kg);
        }
    }
    if task.kind == TaskKind::Leaves
        && let Some(pid) = task.place_id
    {
        let rate = i64::from(task.production_per_hour);
        let person = &state.foragers[id];
        let room = (leaf_load(&state.config, &person.nature).0 - person.leaves.0).max(0);
        let (config, places, from) = (&state.config, &state.layout.places, person.position);
        let wanted = ((rate * elapsed).div_euclid(60) as i32).min(room);
        let ferns = places.kind[pid] == PlaceKind::Bracken;
        let picked = if ferns {
            let per_clump = bracken_of_a_clump(config, minute);
            (state.stocks).take_bracken(places, pid, wanted, from, per_clump)
        } else {
            let per_tree = leaves_of_a_tree(config, minute);
            (state.stocks).take_leaves(config, places, pid, wanted, from, per_tree)
        };
        worked_at = picked.last;
        state.foragers[id].leaves.0 += picked.amount;
        if ferns {
            state.foragers[id].bracken.0 += picked.amount;
            state.totals.gathered_bracken += i64::from(picked.amount);
        }
        state.totals.gathered_leaves += i64::from(picked.amount);
    }
    if task.kind == TaskKind::Sleep {
        feel_the_night(state, id, task, minute);
        wake_with_an_idea(state, id, minute, events);
    }
    if task.kind == TaskKind::Trap {
        produced = work_on_trap(state, id, elapsed, minute, events);
    }
    if task.kind == TaskKind::Tend {
        if task.reason != ActionReason::TakingEggs {
            produced = work_on_sets(state, id, task, elapsed, minute, events);
        } else if elapsed >= state.config.ducks.take_eggs_minutes {
            produced.kcal = take_nest(state, id, minute, events);
        }
    }
    if let Some(work) = skin_work_of(task.reason)
        && work_on_skin(state, id, work, elapsed, minute)
    {
        events.push(ValleyEvent::Skin(SkinEvent {
            minute,
            forager_id: id,
            work,
        }));
    }
    if let Some(making) = clothes::making_of(task.reason)
        && let Some(news) = clothes::work_on_clothes(state, id, making, elapsed)
    {
        events.push(ValleyEvent::Clothes(clothes::ClothesEvent {
            minute,
            forager_id: id,
            news,
        }));
    }
    if task.reason == ActionReason::CuttingUpADeer && elapsed > 0 {
        produced.kcal = cut_up(state, id, elapsed);
        let kcal = produced.kcal;
        events.push(hunt_news(minute, id, HuntNews::CutMeat { kcal }));
        if kcal > 0 {
            live_through(state, id, id, Happening::CutMeat { kcal }, minute);
        }
    }
    if task.kind == TaskKind::Butcher
        && task.reason == ActionReason::SkinningAHare
        && elapsed >= state.config.skin_hare_minutes.0
    {
        produced.kcal = skin_hare(state, id, minute);
    }
    if let Some(news) = Craft::of(task.reason).and_then(|c| make_weapon(state, id, c, elapsed)) {
        events.push(hunt_news(minute, id, news));
    }
    count_hunting(state, id, task.reason, elapsed, minute);
    if let Some(slot) = practises(task.kind, task.reason) {
        state.foragers[id].has_worked(slot, elapsed);
    }
    if task.kind == TaskKind::Knap && elapsed > 0 {
        knap(state, id);
    }
    if task.kind == TaskKind::Strip
        && let Some(pid) = task.place_id
    {
        let wanted = (i64::from(task.production_per_hour) * elapsed).div_euclid(60) as i32;
        let sheets = task.reason == ActionReason::PeelingSheets;
        worked_at = if task.reason == ActionReason::PeelingBirch {
            peel_birch(state, id, pid, wanted, elapsed, minute)
        } else {
            strip(state, id, pid, wanted, sheets, elapsed, minute)
        };
        if state.layout.places.kind[pid] == PlaceKind::WoodStand {
            work_gives_an_idea(state, id, Tier::BarkHut, minute, events);
        }
    }
    if matches!(task.kind, TaskKind::Make | TaskKind::Cut) {
        work_gives_an_idea(state, id, Tier::PostHouse, minute, events);
    }
    if task.kind == TaskKind::Twist {
        let made = (i64::from(task.production_per_hour) * elapsed).div_euclid(60) as i32;
        twist(state, id, Cm(made));
    }
    if task.kind == TaskKind::Leach {
        let kcal = (i64::from(task.production_per_hour) * elapsed).div_euclid(60);
        crate::acorns::leach(state, id, kcal, minute);
    }
    if let Some(hut) = task.hut {
        for other in work_on_frame(state, id, hut, elapsed, minute, events) {
            address(state, other, minute);
        }
    } else if task.reason.is_burial() {
        if task.kind != TaskKind::Walk {
            for other in work_at_grave(state, id, task, elapsed, minute, events) {
                address(state, other, minute);
            }
        }
    } else if task.kind == TaskKind::Build
        && task.reason != ActionReason::Building(Structure::Hut)
        && task.reason != ActionReason::TakingApartAShelter
        && let Some(built) = work_on_building(state, id, elapsed, minute)
    {
        events.push(ValleyEvent::Built(built));
    }

    if task.kind == TaskKind::Make && state.foragers[id].making.is_some() {
        let mut book = state.axe_book();
        let mut actor = state.foragers[id].axe_actor();
        let result = work_axe(&state.config, &mut book, &mut actor, elapsed * 60, minute);
        state.apply_axe_book(book);
        state.foragers[id].apply_axe_actor(actor);
        if task.practice == Some(true) {
            state.foragers[id].practiced_today += elapsed;
        }
        if let Some(made) = result.made {
            events.push(ValleyEvent::Made(made));
            state.today.axes_made += 1;
            if made.for_sale {
                state.today.axes_made_for_sale += 1;
            }
            state.today.axes_made_by_id[id] += 1;
            state.today.axes_made_by_technique[made.axe.technique] += 1;
        }
        if result.broke.is_some() || result.dismantled.is_some() {
            unbind_axe(state, id);
        }
        if let Some(broke) = result.broke {
            events.push(ValleyEvent::Broke(broke));
        }
        if let Some(dismantled) = result.dismantled {
            events.push(ValleyEvent::Dismantled(dismantled));
        }
        if let Some(learnt) = result.learnt {
            events.push(ValleyEvent::Learnt(learnt));
            lore::master(state, id, AXES[learnt.technique], minute, events);
        }
        let ideas_events = {
            let p = &mut state.foragers[id];
            let (mut ideas, known) = (p.ideas(), p.known());
            invent_after(
                &state.config,
                InventTarget {
                    forager_id: id,
                    openness_invent: p.nature.openness_invent,
                    ideas: &mut ideas,
                    known,
                    experience: &p.experience,
                    proficiency: &mut p.skills.proficiency,
                },
                result.worked,
                minute,
            )
        };
        for ev in ideas_events {
            let axe = AXES[ev.technique];
            learn(state, id, axe, How::Invented, None, minute, events);
            events.push(ValleyEvent::Idea(ev));
        }
    }

    if task.kind == TaskKind::Cut {
        let pid = task.place_id.expect("cut requires stand id");
        let mut world_totals = state.axe_world_totals();
        let mut actor = state.foragers[id].axe_actor();
        let result = cut_at(
            &state.config,
            &state.layout.places,
            &mut state.stocks,
            &mut world_totals,
            &mut actor,
            pid,
            elapsed * 60,
            minute,
        );
        state.apply_axe_world_totals(world_totals);
        state.foragers[id].apply_axe_actor(actor);
        if let Some(cut) = result.cut {
            produced.logs = 1;
            worked_at = Some(cut.tree_id);
            events.push(ValleyEvent::Cut(cut));
        }
        if let Some(worn) = result.worn {
            events.push(ValleyEvent::Worn(worn));
        }
    }

    if task.kind == TaskKind::Gather
        && let Some(pid) = task.place_id
    {
        if state.layout.places.kind[pid] == PlaceKind::StoneOutcrop {
            for _ in 0..elapsed {
                let from = state.foragers[id].position;
                let taken = state.stocks.take_stone(&state.layout.places, pid, from);
                produced.stones += taken.amount;
                state.foragers[id].stone += taken.amount;
                stand_at(state, id, taken.last, minute);
            }
            return produced;
        }
        let owed =
            state.foragers[id].gather_remainder + i64::from(task.production_per_hour) * elapsed;
        let load = stick_load(&state.config, &state.foragers[id]).0;
        let room = (load - state.foragers[id].trip_wood.0).max(0);
        let gathered = state.stocks.take_wood(
            &state.config,
            &state.layout.places,
            pid,
            (owed.div_euclid(60) as i32).min(room),
            state.foragers[id].position,
        );
        worked_at = gathered.last;
        let taken = gathered.amount;
        state.foragers[id].gather_remainder = if state.stocks.wood_stock[pid] > 0 {
            owed.rem_euclid(60)
        } else {
            0
        };
        produced.wood = taken;
        settle_stack(&mut state.foragers[id]);
        state.foragers[id].wood = Kg(state.foragers[id].wood.0 + taken);
        state.foragers[id].trip_wood = Kg(state.foragers[id].trip_wood.0 + taken);
        state.totals.gathered_wood += i64::from(taken);
        state.today.gathered_wood += i64::from(taken);
        state.today.gathered_wood_by_id[id] += i64::from(taken);
        state.foragers[id].has_worked(WOOD, elapsed);
    }

    if crate::stones::from_a_pile(task.kind, task.reason, task.place_id) {
        let at = state.foragers[id].position;
        produced.stones = crate::stones::take_left(state, at, elapsed as i32);
        state.foragers[id].stone += produced.stones;
    }
    if takes_apart(task.kind, task.reason, task.place_id) {
        produced.wood = take_apart(state, id, elapsed, minute, events);
    }

    stand_at(state, id, worked_at, minute);
    produced
}

/// Whether someone takes parts out of a shelter nobody uses, or off the heap it left.
fn takes_apart(kind: TaskKind, reason: ActionReason, place: Option<usize>) -> bool {
    match kind {
        TaskKind::Build => reason == ActionReason::TakingApartAShelter,
        TaskKind::Gather => place.is_none() && !crate::stones::from_a_pile(kind, reason, place),
        _ => false,
    }
}

/// Leaves a worker beside the plant they ended at, with the small children they have with them.
fn stand_at(state: &mut ValleyState, id: usize, plant: Option<usize>, minute: Minute) {
    let Some(plant) = plant else {
        return;
    };
    let places = &state.layout.places;
    let person = &state.foragers[id];
    let knowledge = &person.memory.knowledge;
    let point = if plant >= places.first_tree
        && places.kind[places.place_of(plant)] != PlaceKind::Bracken
    {
        let from = person.position;
        beside_tree(&state.nav, &state.config, places, knowledge, plant, from)
    } else {
        let point = places.plant_point(plant);
        route_triangle(&state.nav, knowledge, point, None).map(|_| point)
    };
    let Some(point) = point else {
        return;
    };
    for child in carried_by(state, id, minute) {
        state.foragers[child].position = point;
    }
    state.foragers[id].position = point;
}

fn exchange(state: &mut ValleyState, id: usize, minute: Minute, events: &mut Vec<ValleyEvent>) {
    let group_id = state.foragers[id].group_id;
    let at = position_at_map(
        &state.route_paths,
        state.foragers[id].position,
        state.foragers[id].task.as_ref(),
        minute,
    );
    let talk_sq = (i64::from(state.config.talk_radius_cm.0)
        * i64::from(state.config.talk_radius_cm.0)) as u64;

    // Only materialize traders and axe actors for `id` and living same-group people within talking range.
    let mut participants: Vec<(usize, PointCm)> = Vec::new();
    let mut has_other = false;
    for other in &state.foragers {
        if other.group_id != group_id {
            continue;
        }
        if other.id == id {
            participants.push((other.id, at));
            continue;
        }
        if !other.alive {
            continue;
        }
        let point = position_at_map(
            &state.route_paths,
            other.position,
            other.task.as_ref(),
            minute,
        );
        if distance_sq(point, at) <= talk_sq {
            has_other = true;
            participants.push((other.id, point));
        }
    }
    if !has_other {
        return;
    }

    let near: Vec<usize> = participants.iter().map(|&(oid, _)| oid).collect();
    let silent = speakers(state, id, &near, minute);
    let mut local_idx = 0usize;
    let mut traders = Vec::with_capacity(participants.len());
    let deals_in_axes = {
        let person = &state.foragers[id];
        person.spare_axe.is_some()
            || person.promised
            || person.heard_ask.is_some()
            || (person.axe.is_none()
                && person.making.is_none()
                && (person.wants_an_axe() || looks_for_an_axe(state, id)))
    };
    let mut axe_actors = Vec::new();
    for (idx, &(oid, point)) in participants.iter().enumerate() {
        if oid == id {
            local_idx = idx;
        }
        let other = &state.foragers[oid];
        let energy = match &other.task {
            Some(task) => Kcal(
                energy_at_map(task, minute, Some(&state.body_routes))
                    .kcal
                    .0
                    .max(0),
            ),
            None => other.energy_kcal,
        };
        let water = match &other.task {
            Some(task) => water_at_map(task, minute, Some(&state.body_routes)).ml,
            None => other.water_deficit_ml,
        };
        let fatal = water_thresholds(&state.config, other.nature.weight_kg).fatal;
        let alive_now = other.alive && energy > Kcal::ZERO && water < fatal;
        let mut t = other.trader_state();
        t.position = point;
        t.energy_kcal = energy;
        t.alive = alive_now;
        t.wood_stock_target = wood_target(state, oid);
        if silent.contains(&oid) {
            // Another speaks for their woodpile, so they neither sell nor buy.
            t.wood = t.wood_stock_target;
        }
        traders.push(t);
        if deals_in_axes {
            let mut a = other.axe_actor();
            a.position = point;
            a.energy_kcal = energy;
            a.alive = alive_now;
            a.needs_axe |= looks_for_an_axe(state, oid);
            axe_actors.push(a);
        }
    }

    let exchanged = swap(&state.config, local_idx, &mut traders, minute);
    if state.record_events {
        for q in exchanged.quotes {
            events.push(ValleyEvent::Quote(q));
        }
    }
    let mut to_address = Vec::new();
    for tr in exchanged.swaps {
        if state.record_events {
            events.push(ValleyEvent::Exchange(ExchangeEvent(tr)));
        }
        state.totals.swapped_wood += i64::from(tr.wood.0);
        state.totals.swapped_kcal += tr.kcal;
        state.today.swaps += 1;
        state.today.swapped_wood += i64::from(tr.wood.0);
        state.today.swapped_kcal += tr.kcal;
        state.totals.first_swap_minute.get_or_insert(minute);
        to_address.push(if tr.seller_id == id {
            tr.buyer_id
        } else {
            tr.seller_id
        });
    }

    // Keep axe actors aligned with carried food/wood updated by swaps.
    for (idx, actor) in axe_actors.iter_mut().enumerate() {
        actor.carried = traders[idx].carried.clone();
        actor.wood = if silent.contains(&near[idx]) {
            state.foragers[state.foragers[near[idx]].household].wood
        } else {
            traders[idx].wood
        };
    }

    let axe_events = if deals_in_axes {
        let mut world_totals = state.axe_world_totals();
        let axe_events = exchange_axes(
            &state.config,
            &mut world_totals,
            &mut axe_actors,
            local_idx,
            minute,
        );
        state.apply_axe_world_totals(world_totals);
        axe_events
    } else {
        Vec::new()
    };
    let mut ideas = Vec::new();
    for ev in axe_events {
        match ev {
            AxeExchangeEvent::Promise(p) => {
                if state.record_events {
                    events.push(ValleyEvent::Promise(p));
                    events.push(ValleyEvent::AxeRequest(AxeRequestEvent {
                        minute,
                        forager_id: p.asker_id,
                        other_id: p.promiser_id,
                    }));
                }
                to_address.push(p.promiser_id);
            }
            AxeExchangeEvent::Sale(s) => {
                if state.record_events {
                    events.push(ValleyEvent::Sale(s));
                }
                state.today.axes_sold += 1;
                state.today.axes_sold_by_id[s.seller_id] += 1;
                state.today.axes_bought_by_id[s.buyer_id] += 1;
                to_address.push(if s.seller_id == id {
                    s.buyer_id
                } else {
                    s.seller_id
                });
            }
            AxeExchangeEvent::Idea(ie) => {
                ideas.push(ie);
                if state.record_events {
                    events.push(ValleyEvent::Idea(ie));
                }
            }
        }
    }

    for (idx, &(oid, _)) in participants.iter().enumerate() {
        let owner = &mut state.foragers[oid];
        owner.swap_totals = traders[idx].swap_totals;
        owner.heard_terms = traders[idx].heard_terms;
        if !deals_in_axes {
            owner.carried = std::mem::take(&mut traders[idx].carried);
            if !silent.contains(&oid) {
                owner.wood = traders[idx].wood;
            }
            continue;
        }
        // Take carried/wood from axe_actors (which includes both swap and axe-sale updates).
        owner.carried = std::mem::take(&mut axe_actors[idx].carried);
        if !silent.contains(&oid) {
            owner.wood = axe_actors[idx].wood;
        }
        owner.axe = axe_actors[idx].axe;
        owner.spare_axe = axe_actors[idx].spare_axe;
        owner.heard_ask = axe_actors[idx].heard_ask;
        owner.promised = axe_actors[idx].promised;
        owner.axe_totals = axe_actors[idx].axe_totals;
    }

    for ie in ideas {
        let axe = AXES[ie.technique];
        learn(
            state,
            ie.forager_id,
            axe,
            How::Seen,
            ie.from_id,
            minute,
            events,
        );
    }

    let mut given = Vec::new();
    ask_for_gear(state, id, &near, minute, &mut given);
    for &owner in near.iter().filter(|&&owner| owner != id) {
        let builder = &state.foragers[owner];
        if let Some(hut) = builder.task.as_ref().and_then(|t| t.hut)
            && builder.helps.is_none_or(|help| help.hut != hut)
        {
            ask_for_help(state, owner, id, hut, minute, &mut given);
        }
    }
    if state.record_events {
        events.append(&mut given);
    }

    for other_id in to_address {
        address(state, other_id, minute);
    }
}

/// The skins of someone who has died stay with the family at their hearth: their partner, else their
/// eldest child there. The stock stays with their household, or if they were the last of it, goes to
/// the same heir.
fn leave_home_to_family(
    state: &mut ValleyState,
    id: usize,
    partner: Option<usize>,
    minute: Minute,
) {
    let hearth = state.foragers[id].hearth;
    let heir = partner
        .filter(|&pid| state.foragers[pid].alive && state.foragers[pid].hearth == hearth)
        .or_else(|| {
            children_at_home(&state.foragers, &state.foragers[id])
                .into_iter()
                .min_by_key(|&cid| (state.foragers[cid].birth_minute, cid))
        });
    settle(state, minute);
    pass_on(
        state,
        id,
        heir.map(|heir| state.foragers[heir].household),
        minute,
    );
    pass_on_gear(state, id, heir);
    pass_on_bucket(state, id, heir);
    crate::stones::pass_on(state, id, heir);
    pass_on_sets(state, id, heir);
    pass_on_spear(state, id, heir);
    crate::digging::pass_on(state, id, heir);
    pass_on_weapons(state, id, heir);
    clothes::pass_on_clothes(state, id, heir);
    drop_leaves(state, id);
    drop_parts(state, id);
    let Some(heir) = heir else { return };
    let skins = std::mem::take(&mut state.foragers[id].skins);
    let held = &mut state.foragers[heir];
    held.skins.add(skins);
}

/// Settles one person's wake-up at `minute`. `fate` is supplied only by the midnight lifecycle
/// when the `fate:<day>` draw falls below the person's illness hazard.
pub fn person_wake(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    kind: WakeKind,
    fate: Option<u32>,
) -> Vec<ValleyEvent> {
    let mut workspace = ValleyWorkspace::for_valley(state);
    person_wake_with_workspace(state, id, minute, kind, fate, &mut workspace)
}

pub(crate) fn person_wake_with_workspace(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    _kind: WakeKind,
    fate: Option<u32>,
    workspace: &mut ValleyWorkspace,
) -> Vec<ValleyEvent> {
    if !state.foragers[id].alive {
        return Vec::new();
    }
    settle(state, minute);
    take_up(state, id, minute);
    drop_second_store(state, id);
    let mut events = Vec::new();
    look_at_stores(state, id, minute, &mut events);
    events.extend(wake_up(state, id, minute, fate, workspace));
    settle(state, minute);
    events
}

/// Whether `id` has food with them that would give them some strength.
fn could_eat(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let person = &state.foragers[id];
    let left = spoil(&state.config, &person.carried, minute).lots;
    let raw = raw_kcal(&left) * i64::from(state.config.raw_yield_per_mille.0) / 1_000;
    !milk_only(&state.config, person, minute) && ready_kcal(&left) + raw > 0
}

/// What `id` does on waking, with the stock of their household in hand.
fn wake_up(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    fate: Option<u32>,
    workspace: &mut ValleyWorkspace,
) -> Vec<ValleyEvent> {
    let record = state.record_events;
    state.queue.cancel_person(id as u32, None);
    let mut events = Vec::new();
    let sat_at = sits_at(state, id);
    let swam_in = crate::swimming::swims_in(state, &state.foragers[id]);
    finish_tale(state, id, minute, &mut events);
    let ended_task = state.foragers[id].task.take();
    let mut ended_index: Option<usize> = None;
    let mut finished_route_id: Option<usize> = None;

    if let Some(task) = ended_task.as_ref() {
        // Put task back briefly so `body_wake`, `measure_task`, and `credit_task` see exact state.
        state.foragers[id].task = Some(task.clone());
        let charge = body_wake(state, id, minute);
        if let Some(dipped) = task.dipped {
            drank(state, id, dipped, charge.drink, minute, &mut events);
        } else if task.kind == TaskKind::Drink && charge.drink > 0 {
            let pid = task.place_id.expect("drink requires bank id");
            let bank = state.foragers[id]
                .memory
                .known_banks
                .get_in(&state.nav, pid)
                .expect("known bank must exist");
            *state.water_withdrawals.entry(bank.body_id).or_insert(0) += charge.drink;
            if record {
                events.push(ValleyEvent::Drink(DrinkEvent {
                    minute,
                    forager_id: id,
                    bank_id: bank.id,
                    body_id: bank.body_id,
                    seconds: (minute.0 - task.start_minute.0) * 60,
                    volume_ml: Ml(charge.drink as i32),
                    deficit_before_ml: task.start_water_ml,
                    deficit_after_ml: state.foragers[id].water_deficit_ml,
                    loss_ml: Ml(charge.loss as i32),
                }));
            }
        }
        if task.kind == TaskKind::Fill
            && minute >= task.end_minute
            && let Some(bank) = task.place_id
        {
            fill(state, id, bank, minute, &mut events);
        }
        let produced = credit_task(state, id, task, minute, &mut events);
        state.foragers[id].catch += produced.kcal;
        let point = position_at_map(
            &state.route_paths,
            state.foragers[id].position,
            Some(task),
            minute,
        );
        state.foragers[id].position = point;
        forget_nest(state, id, minute);
        if record {
            ended_index = Some(events.len());
            events.push(ValleyEvent::TaskEnd(TaskEndEvent {
                minute,
                forager_id: id,
                task: task.clone(),
                position: point,
                produced,
                paid: Paid {
                    kcal: charge.spent,
                    water_loss_ml: charge.loss,
                    drank_ml: charge.drink,
                },
                ate_kcal: None,
                spoiled_kcal: None,
            }));
        }
        if task.kind == TaskKind::Walk {
            for &child_id in &task.carried_ids {
                address(state, child_id, minute);
            }
        }
        if task.kind == TaskKind::Carried {
            state.today.carried_minutes += minute.0 - task.start_minute.0;
        }
        if matches!(task.kind, TaskKind::Walk | TaskKind::Carried) {
            finished_route_id = task.route_id;
        }
    }

    state.foragers[id].task = None;
    if let Some(rid) = finished_route_id {
        release_route_if_unused(state, rid);
    }
    state.foragers[id].last_wake_minute = minute;
    load_up(state, id);
    state.totals.wake_ups += 1;
    state.today.wake_ups_by_id[id] += 1;

    if birth_due(&state.config, &state.foragers[id], minute) {
        let born = deliver(state, id, minute);
        seen_by_all_near(state, born.forager_id, Happening::Born, minute);
        events.push(ValleyEvent::Born(born));
    }

    look_and_tell(state, id, minute);

    // At the end of their strength they eat what they have with them.
    let spent = state.foragers[id].energy_kcal <= Kcal::ZERO;
    let starved = spent && !could_eat(state, id, minute);
    let parched = state.foragers[id].water_deficit_ml
        >= water_thresholds(&state.config, state.foragers[id].nature.weight_kg).fatal;
    let poisoned = dies_of_it(&state.foragers[id], minute);
    let frozen = state.foragers[id].frozen(&state.config);
    if starved || parched || poisoned || frozen || fate.is_some() {
        let illness = !starved && !parched && !frozen;
        state.today.deaths += 1;
        if starved {
            state.today.starvation_deaths += 1;
        }
        if parched {
            state.today.dehydration_deaths += 1;
        }
        if frozen {
            state.today.cold_deaths += 1;
        }
        if illness {
            state.today.illness_deaths += 1;
        }
        let mut causes = Vec::new();
        if starved {
            causes.push(DeathCause::Starvation);
        }
        if parched {
            causes.push(DeathCause::Dehydration);
        }
        if frozen {
            causes.push(DeathCause::Cold);
        }
        let age_m = age_of(&state.config, &state.foragers[id], minute);
        let cause = if illness && poisoned {
            DeathCause::Poisoning
        } else if illness {
            DeathCause::Illness
        } else if frozen {
            DeathCause::Cold
        } else if starved && parched {
            DeathCause::StarvationAndDehydration
        } else if starved {
            DeathCause::Starvation
        } else {
            DeathCause::Dehydration
        };
        let partner = state.foragers[id].partner_id;
        let group_id = state.foragers[id].group_id;
        {
            let person = &mut state.foragers[id];
            person.alive = false;
            person.death_minute = Some(minute);
            person.death_second = Some(0);
            person.death_causes = causes;
            person.partner_id = None;
            person.pregnancy = None;
        }
        leave_talks(state, id, None);
        seen_by_all_near(state, id, Happening::Died, minute);
        if let Some(pid) = partner {
            state.foragers[pid].partner_id = None;
        }
        leave_home_to_family(state, id, partner, minute);
        for child in &mut state.foragers {
            child.raised_by = child.raised_by.filter(|&by| by != id);
        }
        dies(state, id, partner, minute);
        leave_places(state, minute, &mut events);
        events.push(ValleyEvent::Death(DeathEvent {
            minute,
            forager_id: id,
            second: 0,
            cause,
            draw: if illness && !poisoned { fate } else { None },
            age_milli: age_m,
        }));
        let waiting_children: Vec<usize> = state
            .foragers
            .iter()
            .filter(|c| {
                // Whoever nurses a motherless baby may be the one who died.
                c.mother_id.is_some_and(|m| !state.foragers[m].alive)
                    && c.alive
                    && c.task.is_none()
                    && c.last_wake_minute == minute
            })
            .map(|c| c.id)
            .collect();
        for child_id in waiting_children {
            address(state, child_id, minute);
        }
        if let Some(gid) = group_id {
            let mut members = state.social_members();
            let dissolved = dissolve_if_alone(&mut state.groups, &mut members, gid, minute);
            state.apply_social_members(members);
            if let Some(d) = dissolved {
                inherit_spits(state, gid, d.survivor_id);
                state.today.dissolutions += 1;
                events.push(ValleyEvent::GroupDissolved(d));
                if let Some(survivor) = d.survivor_id {
                    address(state, survivor, minute);
                }
            }
        }
        state.locate_people_in_place(minute);
        return events;
    }

    if let Some(task) = ended_task.as_ref() {
        if task.reason == ActionReason::Visiting
            && task.kind == TaskKind::Rest
            && let Some(visit) = state.foragers[id].visiting
        {
            let group_id = visit.group_id;
            live_through(state, id, id, Happening::Visited { group_id }, minute);
        }
        lore::after_task(state, id, task, minute, &mut events);
        lore::beside_others(state, id, task, minute, &mut events);
    }
    let fish = |lots: &[FoodLot]| -> i64 {
        let fish = |l: &&FoodLot| matches!(l.food, FoodKind::Fish | FoodKind::CookedFish);
        lots.iter().filter(fish).map(|l| i64::from(l.kcal.0)).sum()
    };
    let spoiled = spoil(&state.config, &state.foragers[id].carried, minute);
    let rotted = fish(&state.foragers[id].carried) > fish(&spoiled.lots);
    state.foragers[id].carried = spoiled.lots;
    state.totals.spoiled_kcal += spoiled.spoiled_kcal;
    state.today.spoiled_kcal += spoiled.spoiled_kcal;
    come_home(state, id, minute);

    let keeps_food = milk_only(&state.config, &state.foragers[id], minute)
        || (!spent && !state.foragers[id].carried.is_empty() && state.family_need(id, minute).1);
    if !keeps_food && !spent {
        share_meal(state, id, minute, &mut events);
    }
    let (eaten_kcal, eaten_lots) = if keeps_food {
        (0, Vec::new())
    } else {
        let room = i64::from(state.foragers[id].nature.reserve_max_kcal.0)
            - i64::from(state.foragers[id].energy_kcal.0);
        let eaten = eat_carried(&state.foragers[id].carried, room);
        state.foragers[id].carried = eaten.rest;
        state.foragers[id].energy_kcal =
            Kcal(state.foragers[id].energy_kcal.0 + eaten.taken_kcal as i32);
        (eaten.taken_kcal, eaten.taken)
    };
    count_eaten(&mut state.today.eaten, &eaten_lots);
    drop_leavings(state, id, &eaten_lots, minute);
    // Nuts for the store are still in their shells, those picked to eat are not.
    if state.foragers[id].store_trip
        && (ended_task.as_ref()).is_none_or(|t| t.kind != TaskKind::Nuts)
    {
        let nuts = |l: &&FoodLot| l.food == FoodKind::Nuts && !l.from_store;
        let nuts = eaten_lots.iter().filter(nuts);
        state.foragers[id].to_crack += nuts.map(|l| i64::from(l.kcal.0)).sum::<i64>();
    }
    let raw = if keeps_food {
        0
    } else {
        eats_raw(state, id, minute)
    };
    let mut eaten_kcal = eaten_kcal;
    if raw > 0 {
        let taken: Vec<FoodLot> = take_raw(&mut state.foragers[id].carried, raw)
            .into_iter()
            .map(|(food, kcal)| FoodLot::new(food, kcal, minute))
            .collect();
        count_eaten(&mut state.today.eaten, &taken);
        let gained = raw * i64::from(state.config.raw_yield_per_mille.0) / 1_000;
        state.foragers[id].energy_kcal.0 += gained as i32;
        state.totals.undigested_kcal += raw - gained;
        eaten_kcal += gained;
    }
    lore::after_eating(state, id, &eaten_lots, rotted, minute, &mut events);
    eat_mushrooms(state, id, &eaten_lots, minute, &mut events);

    if ended_task
        .as_ref()
        .is_some_and(|t| t.kind == TaskKind::Walk)
    {
        pick_up(state, id);
        if notice_carcasses(state, id) && record {
            events.push(hunt_news(minute, id, HuntNews::FoundADeer));
        }
        let here = state.foragers[id].position;
        let legs = &mut state.foragers[id].hunting.legs;
        if legs.first() == Some(&here) {
            legs.remove(0);
        }
        look_at_traps(state, id, minute);
        look_at_spot(state, id, minute);
    }
    let reads = |t: &crate::tasks::TaskRecord| {
        matches!(
            t.reason,
            ActionReason::FollowingATrail | ActionReason::SearchingForATrail
        )
    };
    if ended_task.as_ref().is_some_and(reads)
        && let Some(news) = read_trail(state, id, minute)
        && record
    {
        events.push(hunt_news(minute, id, news));
    }
    if at_hearth(&state.foragers[id]) {
        show_catch(state, id, minute, &mut events);
        look_round_at_home(state, id, minute, &mut events);
        show_weapons(state, id, minute, &mut events);
        tell_of_deer(state, id, minute, &mut events);
        let hunting = &mut state.foragers[id].hunting;
        hunting.kept = hunting.kept.plus(std::mem::take(&mut hunting.bag));
        hunting.brings_meat = false;
        take_back(&mut state.foragers[id]);
        put_by(state, id, minute, &mut events);
        set_down(state, id, minute);
        crate::stones::put_down(state, id);
        if state.foragers[id].leaves.0 > 0 && bedding_of(state, id).next.is_none() {
            drop_leaves(state, id);
        }
        if state.foragers[id].bark.0 > 0 || state.foragers[id].log > 0 {
            // They leave it by the shelter it is for, whatever they do next.
            if let Some(hut) = hut_over(state, id).filter(|&hut| state.huts[hut].unfinished()) {
                lay_parts(state, id, hut);
            }
            lay_aside(state, id, minute);
            drop_parts(state, id);
        }
        let person = &mut state.foragers[id];
        person.store_trip = false;
        person.on_the_move = false;
    }

    if let Some(idx) = ended_index
        && let ValleyEvent::TaskEnd(end_ev) = &mut events[idx]
    {
        end_ev.ate_kcal = Some(eaten_kcal);
        end_ev.spoiled_kcal = Some(spoiled.spoiled_kcal);
    }

    let was_hungry = state.foragers[id].hungry;
    let was_thirsty = state.foragers[id].thirsty;
    let set_flags = |p: &mut Forager, config: &ValleyConfig| {
        p.hungry = next_hungry(&p.nature, p.energy_kcal, was_hungry);
        let mut t = was_thirsty;
        if p.water_deficit_ml >= water_thresholds(config, p.nature.weight_kg).thirsty {
            t = true;
        } else if p.water_deficit_ml <= config.drink_stop_ml {
            t = false;
        }
        p.thirsty = t;
    };
    set_flags(&mut state.foragers[id], &state.config);
    state.foragers[id].short_of_wood = next_short_of_wood(
        &state.config,
        state.foragers[id].wood,
        state.foragers[id].short_of_wood,
        wood_target(state, id),
    );
    if at_hearth(&state.foragers[id]) {
        state.foragers[id].trip_wood = Kg::ZERO;
    }

    if let Some(nurse) = nurse_wanted(state, &state.foragers[id], minute) {
        address(state, nurse, minute);
        state.foragers[id].hungry = was_hungry;
        state.foragers[id].thirsty = was_thirsty;
        return events;
    }

    let (fed_events, waiting) = feed_children(state, id, minute);
    let did_feed = !fed_events.is_empty();
    if record {
        for fe in fed_events {
            events.push(ValleyEvent::Fed(fe));
        }
    }
    for child_id in waiting {
        address(state, child_id, minute);
    }
    if did_feed {
        set_flags(&mut state.foragers[id], &state.config);
    }

    state.locate_people_in_place(minute);
    let observation = {
        workspace.scratch_group_flags.clear();
        workspace
            .scratch_group_flags
            .extend(state.groups.iter().map(|g| GroupFlag {
                id: g.id,
                flag: g.flag,
                dissolved: g.dissolved_minute.is_some(),
            }));
        let pos = state.foragers[id].position;
        let placeholder = workspace
            .scratch_memory
            .take()
            .unwrap_or_else(|| crate::perception::PersonMemory::new(0, 0, 0, 0));
        let mut memory = std::mem::replace(&mut state.foragers[id].memory, placeholder);
        let presences = state.presences();
        let ctx = ObservationContext {
            config: &state.config,
            nav: &state.nav,
            places: &state.layout.places,
            stocks: &state.stocks,
            people_index: &state.people_index,
            people: &presences,
            routes: &[],
            routes_map: Some(&state.route_paths),
            groups: &workspace.scratch_group_flags,
        };
        let ev = observe_at_scratch(
            &ctx,
            &mut memory,
            pos,
            minute,
            &mut workspace.persons[id],
            &mut workspace.nav,
            record,
        );
        workspace.scratch_memory = Some(std::mem::replace(&mut state.foragers[id].memory, memory));
        ev
    };
    let seen_people = if record {
        let p = observation.people.clone();
        events.push(ValleyEvent::Observation(observation));
        p
    } else {
        observation.people
    };

    // Social meeting / founding / joining (only ungrouped people can found or join).
    // Someone who has come to ask waits for an answer.
    let asks_first = {
        let p = &state.foragers[id];
        p.plea.is_some() || turned_away_lately(&state.config, p, minute)
    };
    let meeting =
        if state.foragers[id].group_id.is_none() && !state.foragers[id].settled && !asks_first {
            let mut members = state.social_members();
            let mut groups = state.groups.clone();
            // Orphans nobody raises neither found nor join a camp: they ask to be taken in, and
            // brothers and sisters stay at one hearth until then.
            let lives_fn = |pid: usize| {
                let person = &state.foragers[pid];
                lives_with_parent(&state.foragers, person) || needs_raising(&state.foragers, person)
            };
            let children_fn = |pid: usize| children_at_home(&state.foragers, &state.foragers[pid]);
            let ws_cell = core::cell::RefCell::new(&mut *workspace);
            let route_fn = |pid: usize, target: PointCm| {
                let mut ws = ws_cell.borrow_mut();
                ws.ensure_people(pid + 1);
                let ValleyWorkspace { nav, persons, .. } = &mut **ws;
                route_for_scratch(
                    &state.config,
                    &state.nav,
                    &state.foragers[pid],
                    minute,
                    target,
                    false,
                    &mut persons[pid],
                    nav,
                )
                .is_some()
            };
            let leaving_fn = |pid: usize| {
                let person = &state.foragers[pid];
                person.settled && person.on_the_move
            };
            let spot_fn = |pid: usize, flag: PointCm| spot_cost(state, pid, flag);
            let hooks = MeetHooks {
                lives_with_parent: &lives_fn,
                leaving: &leaving_fn,
                children_at_home: &children_fn,
                can_route: &route_fn,
                places: &state.layout.places,
                huts: &state.huts,
                spot_cost: &spot_fn,
            };
            let ev = meet(
                &state.config,
                &state.nav,
                &mut groups,
                &mut members,
                id,
                minute,
                &hooks,
            );
            state.groups = groups;
            state.apply_social_members(members);
            ev
        } else {
            None
        };
    let mut rehomed = meeting.is_some();
    if let Some(ev) = meeting {
        match &ev {
            GroupEvent::Found(f) => {
                state.today.foundings += 1;
                let mut wake_ids = f.founder_ids.to_vec();
                wake_ids.extend(f.children.iter().copied());
                events.push(ValleyEvent::GroupFounded(f.clone()));
                for oid in wake_ids {
                    if oid != id {
                        address(state, oid, minute);
                    }
                }
            }
            GroupEvent::Join(j) => {
                state.today.joinings += 1;
                let mut wake_ids = vec![j.met_id];
                wake_ids.extend(j.children.iter().copied());
                events.push(ValleyEvent::GroupJoined(j.clone()));
                for oid in wake_ids {
                    if oid != id {
                        address(state, oid, minute);
                    }
                }
            }
            GroupEvent::Dissolve(_) => {}
        }
    }

    rehomed |= ask_to_be_raised(state, id, minute, &seen_people, &mut events);
    let place = ask_for_a_place(state, id, minute, &seen_people, workspace, &mut events);
    rehomed |= place.rehomed;
    rehomed |= move_in_with_partner(state, id, minute);
    if rehomed {
        settle(state, minute);
        take_up(state, id, minute);
        leave_stores_behind(state);
    }

    weigh_home(state, id, minute, workspace, &mut events);
    let went = set_off(state, id, minute, workspace, &mut events);
    if !went.is_empty() {
        settle(state, minute);
        take_up(state, id, minute);
    }
    for other_id in went {
        if other_id != id {
            address(state, other_id, minute);
        }
    }

    leave_places(state, minute, &mut events);
    let moved = share_a_roof(state, id, minute);
    if !moved.is_empty() {
        leave_stores_behind(state);
    }
    for other_id in moved {
        if other_id != id {
            address(state, other_id, minute);
        }
    }
    drop_help(state, id);

    for &other_id in &seen_people {
        if record {
            events.push(ValleyEvent::Meet(MeetEvent {
                minute,
                forager_id: id,
                other_id,
            }));
        }
        let point = position_at_map(
            &state.route_paths,
            state.foragers[other_id].position,
            state.foragers[other_id].task.as_ref(),
            minute,
        );
        state.foragers[other_id].position = point;
        if state.foragers[other_id].last_wake_minute != minute {
            address(state, other_id, minute);
        }
    }

    // Ties: time together, pairing (skip completely when neither overlap nor pairing is possible).
    let can_count = ended_task
        .as_ref()
        .is_some_and(|t| t.kind != TaskKind::Walk);
    let can_pair = {
        let p = &state.foragers[id];
        p.partner_id.is_none()
            && crate::growth::age_milli(&state.config, p.birth_minute, minute)
                >= state.config.pair_from_years * 1_000
            && seen_people.iter().any(|&oid| {
                let o = &state.foragers[oid];
                o.alive
                    && o.partner_id.is_none()
                    && o.nature.sex != p.nature.sex
                    && crate::growth::age_milli(&state.config, o.birth_minute, minute)
                        >= state.config.pair_from_years * 1_000
                    && {
                        let extra = if can_count {
                            ended_task
                                .as_ref()
                                .map_or(0, |t| (minute.0 - t.start_minute.0).max(0))
                        } else {
                            0
                        };
                        p.ties.get(&oid).map_or(0, |t| t.familiarity) + extra
                            >= state.config.pair_familiarity_minutes.0
                    }
            })
    };
    if !seen_people.is_empty() && (can_count || can_pair) {
        let mut ids = Vec::with_capacity(1 + seen_people.len());
        ids.push(id);
        if can_pair {
            ids.extend_from_slice(&seen_people);
            for &tid in state.foragers[id].ties.keys() {
                ids.push(tid);
            }
            for &pid in &seen_people {
                if state.foragers[pid].partner_id.is_none() {
                    for &tid in state.foragers[pid].ties.keys() {
                        ids.push(tid);
                    }
                }
            }
        } else {
            for &pid in &seen_people {
                let o = &state.foragers[pid];
                if o.alive && o.task.as_ref().is_some_and(|t| t.kind != TaskKind::Walk) {
                    ids.push(pid);
                }
            }
            if ids.len() == 1 {
                // No standing living neighbours to overlap with and pairing is ineligible.
                ids.clear();
            }
        }
        if !ids.is_empty() {
            ids.sort_unstable();
            ids.dedup();
            let local_id = ids.binary_search(&id).expect("id present");
            let mut tie_people: Vec<crate::ties::TiePerson> = ids
                .iter()
                .map(|&pid| state.foragers[pid].take_tie_person())
                .collect();
            if can_count {
                let together = count_together(
                    &state.config,
                    &mut tie_people,
                    local_id,
                    ended_task.as_ref(),
                    &seen_people,
                    minute,
                );
                if record {
                    for ev in together {
                        events.push(ValleyEvent::Together(ev));
                    }
                }
            }
            if can_pair {
                let mut tie_day = state.take_tie_day_totals();
                let paired = pair_at(
                    &state.config,
                    &mut tie_day,
                    &mut tie_people,
                    local_id,
                    &seen_people,
                    minute,
                    |a, b| {
                        are_kin_foragers(&state.foragers, &state.foragers[a], &state.foragers[b])
                    },
                );
                state.apply_tie_day_totals(tie_day);
                // Whoever has a partner is nobody's child any more.
                for ev in &paired {
                    for who in [ev.forager_id, ev.other_id] {
                        state.foragers[who].raised_by = None;
                    }
                }
                if record {
                    for ev in paired {
                        events.push(ValleyEvent::Paired(ev));
                    }
                }
            }
            for (pid, tp) in ids.into_iter().zip(tie_people) {
                state.foragers[pid].apply_tie_person(tp);
            }
        }
    }

    if let Some(gid) = state.foragers[id].group_id
        && state
            .foragers
            .iter()
            .any(|o| o.id != id && o.alive && o.group_id == Some(gid))
    {
        exchange(state, id, minute, &mut events);
    }

    let lwp = lives_with_parent(&state.foragers, &state.foragers[id]);
    let asks = {
        let p = &state.foragers[id];
        (p.hungry && needs_food(&state.config, &p.carried, p.birth_minute, minute))
            || needs_wood(&state.config, p.wood, lwp)
    };
    let (asked_ate, given) = if seen_people.is_empty() || !asks {
        (0, Vec::new())
    } else {
        let mut ids = Vec::with_capacity(1 + seen_people.len());
        ids.push(id);
        ids.extend_from_slice(&seen_people);
        ids.sort_unstable();
        ids.dedup();
        let local_id = ids.binary_search(&id).expect("id present");
        let silent = speakers(state, id, &ids, minute);
        // Compute read-only fields before moving `carried`/`store`/`ties` out via `take_tie_person`.
        let regards: Vec<(i64, i64)> = ids
            .iter()
            .map(|&pid| {
                let (asker, giver) = (&state.foragers[id], &state.foragers[pid]);
                if pid == id {
                    return (0, 0);
                }
                (
                    regard_for(&state.config, giver, id),
                    regard_for(&state.config, asker, pid),
                )
            })
            .collect();
        let extra_fields: Vec<(Kg, i64, bool, bool, i64, bool)> = ids
            .iter()
            .map(|&pid| {
                let wt = wood_target(state, pid);
                if pid != id {
                    let spare = state.spare_store_kcal(pid, id);
                    let feeds = state.provided_children(pid, minute).contains(&id);
                    let first = feeds && state.family_need(pid, minute).1;
                    (wt, spare, feeds, first, 0, false)
                } else {
                    let p = &state.foragers[id];
                    let store_ask = if (place.asks || p.asks_for_stored_food(&state.config))
                        && store_kcal(&p.store) + state.shared_store_kcal(id) == 0
                    {
                        day_kcal(&state.config, p.nature.weight_kg)
                            * i64::from(state.config.store_gift_days)
                    } else {
                        0
                    };
                    let strangers = place.asks || p.hunger_per_mille(&state.config) >= 1_000;
                    (wt, 0, false, false, store_ask, strangers)
                }
            })
            .collect();
        let mut tie_people: Vec<crate::ties::TiePerson> = ids
            .iter()
            .zip(extra_fields)
            .zip(regards)
            .map(|((&pid, extra), (of_asker, by_asker))| {
                let (wt, spare, feeds, first, store_ask, strangers) = extra;
                let mut tp = state.foragers[pid].take_tie_person();
                tp.wood_stock_target = wt;
                if pid != id {
                    if silent.contains(&pid) {
                        // Another speaks for their woodpile.
                        tp.wood = Kg::ZERO;
                    }
                    tp.store_spare_kcal = spare;
                    tp.feeds_asker = feeds;
                    tp.asker_first = first;
                    (tp.regards_asker, tp.regarded_by_asker) = (of_asker, by_asker);
                } else {
                    tp.store_ask_kcal = store_ask;
                    tp.asks_strangers = strangers;
                }
                tp
            })
            .collect();
        let mut tie_day = state.take_tie_day_totals();
        let mut ctx = TieContext {
            config: &state.config,
            day_totals: &mut tie_day,
            routes: None,
            routes_map: Some(&state.body_routes),
        };
        let asked = ask(
            &mut ctx,
            &mut tie_people,
            local_id,
            &seen_people,
            minute,
            lwp,
            |a, b| closeness(&state.foragers, &state.foragers[a], &state.foragers[b]),
        );
        state.apply_tie_day_totals(tie_day);
        for (pid, mut tp) in ids.into_iter().zip(tie_people) {
            if silent.contains(&pid) {
                tp.wood = state.foragers[pid].wood;
            }
            state.foragers[pid].apply_tie_person(tp);
        }
        for event in &asked.events {
            after_asking(state, event, minute);
        }
        if record {
            for ev in asked.events {
                match ev {
                    TieEvent::Together(t) => events.push(ValleyEvent::Together(t)),
                    TieEvent::Gift(g) => events.push(ValleyEvent::Gift(g)),
                    TieEvent::Refusal(r) => events.push(ValleyEvent::Refusal(r)),
                }
            }
        }
        (asked.ate_kcal, asked.ate)
    };
    eat_mushrooms(state, id, &given, minute, &mut events);
    if let Some(idx) = ended_index
        && let ValleyEvent::TaskEnd(end_ev) = &mut events[idx]
    {
        end_ev.ate_kcal = Some(end_ev.ate_kcal.unwrap_or(0) + asked_ate);
    }
    offer_food(state, id, &seen_people, minute, &mut events);

    if let Some(gid) = state.foragers[id].group_id
        && (at_hearth(&state.foragers[id])
            || (state.foragers[id].position == state.groups[gid].flag && sat_at.is_some()))
    {
        let target = wood_target(state, id);
        let p = &mut state.foragers[id];
        // The hungry keep what they could sell for food.
        let sells = p.hungry && known_terms(&state.config, p.heard_terms, minute).is_some();
        let target = if sells { p.wood.max(target) } else { target };
        if let Some(fed) = feed_fire(
            &state.config,
            &mut state.groups[gid],
            id,
            &mut p.wood,
            &mut p.fire_given,
            target,
            fire_care(&state.config, &p.nature.traits),
            minute,
        ) {
            state.today.fire_given_by_id[id] += i64::from(fed.wood.0);
            work_off(state, id, fed.wood);
            crate::damp::burn_wet(state, id, fed.wood, Some(gid));
            if record {
                events.push(ValleyEvent::FeedFire(fed));
            }
        }
    }

    state.foragers[id].hungry = next_hungry(
        &state.foragers[id].nature,
        state.foragers[id].energy_kcal,
        state.foragers[id].hungry,
    );
    state.foragers[id].short_of_wood = next_short_of_wood(
        &state.config,
        state.foragers[id].wood,
        state.foragers[id].short_of_wood,
        wood_target(state, id),
    );

    let started = match carrying(state, id, minute) {
        Some(carrier_id) => carried(state, id, carrier_id, minute),
        None => carry_and_schedule(state, id, minute, workspace),
    };
    let mut started = started;
    if ended_index.is_none()
        && let Some(ValleyEvent::TaskStart(first)) = started
            .iter_mut()
            .find(|e| matches!(e, ValleyEvent::TaskStart(_)))
    {
        first.ate_kcal = Some(eaten_kcal + asked_ate);
        first.spoiled_kcal = Some(spoiled.spoiled_kcal);
    }
    events.extend(started);
    settle_evening(state, id, sat_at, minute);
    crate::swimming::settle_swim(state, id, swam_in, minute, &mut events);
    events
}

/// Validates and fans out a route chunk arrival wake-up.
pub fn arrival(state: &mut ValleyState, entry: WakeEntry) -> bool {
    let Some(walker_id_u32) = entry.walker_id else {
        return true;
    };
    let walker_id = walker_id_u32 as usize;
    let valid = {
        let walker = &state.foragers[walker_id];
        walker.alive
            && walker.task.as_ref().is_some_and(|t| {
                t.kind == TaskKind::Walk
                    && t.route_id.map(|r| r as u32) == entry.route_id
                    && Some(t.start_minute) == entry.walk_start_minute
            })
    };
    if !valid {
        return false;
    }
    let id = entry.id as usize;
    let chunk = entry.chunk.expect("arrival has chunk") as usize;
    if id == walker_id {
        state.locate_people_in_place(entry.minute);
        let mut to_schedule = Vec::new();
        for_each_person_in_chunk(&state.people_index, chunk, |other_id| {
            if other_id == id {
                return;
            }
            let other = &state.foragers[other_id];
            if !other.alive {
                return;
            }
            if other
                .task
                .as_ref()
                .is_some_and(|t| t.kind == TaskKind::Sleep)
            {
                let ml = water_at_map(
                    other.task.as_ref().unwrap(),
                    entry.minute,
                    Some(&state.body_routes),
                )
                .ml;
                if ml < water_thresholds(&state.config, other.nature.weight_kg).urgent {
                    return;
                }
            }
            if other.arrival_from[walker_id] == entry.minute.0 {
                return;
            }
            to_schedule.push(other_id);
        });
        for other_id in to_schedule {
            let mut next = entry;
            next.id = other_id as u32;
            state.queue.schedule(next);
        }
        return false;
    }

    let pos = position_at_map(
        &state.route_paths,
        state.foragers[id].position,
        state.foragers[id].task.as_ref(),
        entry.minute,
    );
    if chunk_of(&state.nav, pos) != chunk {
        return false;
    }
    if state.foragers[id].arrival_from[walker_id] == entry.minute.0 {
        return false;
    }
    state.foragers[id].arrival_from[walker_id] = entry.minute.0;
    let person = &state.foragers[id];
    if let Some(task) = &person.task
        && task.kind == TaskKind::Sleep
    {
        let ml = water_at_map(task, entry.minute, Some(&state.body_routes)).ml;
        return ml >= water_thresholds(&state.config, person.nature.weight_kg).urgent;
    }
    true
}

fn carrying(state: &ValleyState, id: usize, minute: Minute) -> Option<usize> {
    if !is_carried(&state.config, &state.foragers[id]) {
        return None;
    }
    let carrier_id = carrier_of(&state.config, &state.foragers, &state.foragers[id])?;
    let task = state.foragers[carrier_id].task.as_ref()?;
    if task.kind == TaskKind::Walk && task.carried_ids.contains(&id) && task.end_minute > minute {
        Some(carrier_id)
    } else {
        None
    }
}

fn carried(
    state: &mut ValleyState,
    id: usize,
    carrier_id: usize,
    minute: Minute,
) -> Vec<ValleyEvent> {
    let walk = state.foragers[carrier_id]
        .task
        .as_ref()
        .expect("carrier must be walking");
    let end_minute = walk.end_minute;
    let route_id = walk.route_id;
    let walk_start = walk.start_minute;
    state.foragers[id].child_kg = Kg::ZERO;
    let sheltered = state.sheltered_at(id);
    let mut task = {
        let actor = state.foragers[id].task_actor();
        start_task(
            &state.config,
            &actor,
            StartTaskParams {
                kind: TaskKind::Carried,
                minute,
                end_minute,
                place_id: None,
                route_id,
                reason: ActionReason::Carried,
                warmth: crate::tasks::Warmth::Cold,
            },
        )
        .expect("carried task end minute must exceed start minute")
    };
    task.carrier_id = Some(carrier_id);
    task.walk_start_minute = Some(walk_start);
    task.group_id = state.foragers[id].group_id;
    task.whole_hut = Some(sheltered);

    state.queue.schedule(WakeEntry::new(
        end_minute,
        WakePhase::Person,
        id as u32,
        WakeKind::End,
    ));
    let task_snapshot = task.clone();
    state.foragers[id].task = Some(task);
    feel_the_air(state, id, minute);
    look_ahead(state, id, minute);

    let pos = state.foragers[id].position;
    vec![
        ValleyEvent::Carried(CarriedEvent {
            minute,
            forager_id: id,
            carrier_id,
            end_minute,
        }),
        ValleyEvent::TaskStart(TaskStartEvent {
            minute,
            forager_id: id,
            task: task_snapshot,
            position: pos,
            reserve_per_mille: state.foragers[id].reserve_per_mille(),
            ate_kcal: None,
            spoiled_kcal: None,
        }),
    ]
}

fn carry_and_schedule(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    workspace: &mut ValleyWorkspace,
) -> Vec<ValleyEvent> {
    let mut children = carried_by(state, id, minute);
    state.foragers[id].child_kg = weight_of(state, &children);
    let mut started = schedule_task(state, id, minute, &mut children, workspace);
    let child_kg = state.foragers[id].child_kg;
    if !children.is_empty()
        && let Some(task) = state.foragers[id].task.as_mut()
        && task.kind == TaskKind::Walk
    {
        task.carried_ids = children.clone();
        task.child_kg = Some(child_kg);
        let carried_ids = task.carried_ids.clone();
        for ev in &mut started {
            if let ValleyEvent::TaskStart(ts) = ev
                && ts.forager_id == id
                && ts.minute == minute
            {
                ts.task.carried_ids = carried_ids.clone();
                ts.task.child_kg = Some(child_kg);
            }
        }
        for child_id in children {
            address(state, child_id, minute);
        }
    }
    started
}

fn weight_of(state: &ValleyState, children: &[usize]) -> Kg {
    let kg = |&c: &usize| state.foragers[c].nature.weight_kg.0;
    Kg(children.iter().map(kg).sum())
}

/// Of `children`, whom `id` has with them at home, those stay there who would leave no arms free for
/// the one lying at `target`.
fn stay_home(
    state: &mut ValleyState,
    id: usize,
    target: Option<PointCm>,
    children: &mut Vec<usize>,
) {
    let lies_there = |c: &&Forager| {
        Some(c.position) == target && c.alive && !can_walk(&state.config, c) && c.id != id
    };
    let fetched = (state.foragers.iter().filter(lies_there))
        .map(|c| c.nature.weight_kg.0)
        .max();
    let most = state.foragers[id].nature.load_capacity_kg.0 - fetched.unwrap_or(0);
    while weight_of(state, children).0 > most && children.pop().is_some() {}
    state.foragers[id].child_kg = weight_of(state, children);
}

/// The children `id` takes along, as many as they can lift: the thirstiest first.
fn carried_by(state: &ValleyState, id: usize, minute: Minute) -> Vec<usize> {
    let person = &state.foragers[id];
    if !can_walk(&state.config, person) {
        return Vec::new();
    }
    let talk_sq = (i64::from(state.config.talk_radius_cm.0)
        * i64::from(state.config.talk_radius_cm.0)) as u64;
    let mut children = Vec::new();
    let mut kg = 0i32;
    // Those who cannot walk at all come before those who could go round by themselves.
    let small = |walks: bool| {
        let of = move |c: &&Forager| {
            c.alive && is_carried(&state.config, c) && can_walk(&state.config, c) == walks
        };
        let mut of: Vec<&Forager> = state.foragers.iter().filter(of).collect();
        of.sort_by_key(|c| -(c.water_deficit_ml.0 / c.nature.weight_kg.0.max(1)));
        of
    };
    let mut all = small(false);
    if person.on_the_move {
        all.extend(small(true));
    }
    for child in all {
        if child.id == id {
            continue;
        }
        let at = position_at_map(
            &state.route_paths,
            child.position,
            child.task.as_ref(),
            minute,
        );
        if distance_sq(at, person.position) > talk_sq {
            continue;
        }
        if carrier_of(&state.config, &state.foragers, child) != Some(id) {
            continue;
        }
        if kg + child.nature.weight_kg.0 > person.nature.load_capacity_kg.0 {
            continue;
        }
        kg += child.nature.weight_kg.0;
        children.push(child.id);
    }
    children
}

pub fn address(state: &mut ValleyState, id: usize, minute: Minute) {
    if !state.foragers[id].alive {
        return;
    }
    state
        .queue
        .cancel_person(id as u32, Some(WakeKind::Address));
    state.queue.schedule(WakeEntry::new(
        minute,
        WakePhase::Person,
        id as u32,
        WakeKind::Address,
    ));
}
