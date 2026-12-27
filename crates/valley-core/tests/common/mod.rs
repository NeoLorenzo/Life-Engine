//! What several tests set up. Not every one of them uses all of it.
#![allow(dead_code)]

use crate::shared_land::create_valley;
use valley_core::calendar::run_day_of;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    Forager, ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache,
};
use valley_core::food::{FoodKind, FoodLot, carried_kcal};
use valley_core::huts::{
    Hut, Tier, hut_leaves, hut_ties, hut_wood, parts, settle_places, stand_days,
};
use valley_core::invariants::check_valley_invariants;
use valley_core::leaves::Bed;
use valley_core::lore::{Lore, Skill, SkillSet};
use valley_core::nature::Sex;
use valley_core::shelter_ideas::notice_shelters;
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};
use valley_core::wear::Stuff;

/// A whole shelter at the hearth of `id`, who knows how to make one, with all its leaves.
pub fn give_shelter(s: &mut ValleyState, id: usize, sleeps: i32) -> usize {
    let hut = s.huts.len();
    let hearth = s.foragers[id].hearth;
    teach(&mut s.foragers[id], Skill::LeanTo);
    let (wood, ties) = (hut_wood(&s.config, sleeps), hut_ties(&s.config, sleeps));
    let leaves = hut_leaves(&s.config, sleeps);
    s.huts.push(Hut {
        id: hut,
        builder_id: id,
        hearth,
        position: hearth,
        sleeps,
        planned: sleeps,
        tier: Tier::LeanTo,
        becomes: Tier::LeanTo,
        bark: Cm(0),
        logs: 0,
        wood,
        ties,
        worked_minutes: 0,
        leaves,
        bracken: Kg(0),
        begun_minute: s.minute,
        abandoned_minute: None,
        worn: Stuff::default(),
        mending: None,
        renewed: Stuff::default(),
        fallen: None,
    });
    s.totals.initial_wood += i64::from(wood.0);
    s.totals.gathered_leaves += i64::from(leaves.0);
    s.totals.regrown_leaves += i64::from(leaves.0);
    s.totals.cord.bark_cut += i64::from(ties.0);
    s.totals.cord.bark_regrown += i64::from(ties.0);
    s.totals.cord.strips_tied += i64::from(ties.0);
    settle_places(s, hearth);
    hut
}

/// Makes `hut` a whole shelter of this kind.
pub fn make_it(s: &mut ValleyState, hut: usize, tier: Tier) {
    let whole = parts(&s.config, tier, s.huts[hut].sleeps);
    let h = &mut s.huts[hut];
    s.totals.initial_wood += i64::from(whole.wood.0 - h.wood.0);
    s.totals.initial_logs += i64::from(whole.logs - h.logs);
    let (ties, bark) = (
        i64::from(whole.ties.0 - h.ties.0),
        i64::from(whole.bark.0 - h.bark.0),
    );
    s.totals.cord.bark_cut += ties + bark;
    s.totals.cord.bark_regrown += ties + bark;
    s.totals.cord.strips_tied += ties;
    (h.tier, h.becomes) = (tier, tier);
    (h.wood, h.ties) = (whole.wood, whole.ties);
    (h.bark, h.logs) = (whole.bark, whole.logs);
}

/// Makes `hut` one that was begun `days` ago, and nobody mended since.
pub fn grow_old(s: &mut ValleyState, hut: usize, days: i64) {
    let whole = parts(&s.config, s.huts[hut].tier, s.huts[hut].sleeps);
    let lasts = i64::from(stand_days(&s.config, s.huts[hut].tier));
    let gone = |part: i32| (i64::from(part) * 500 * days / (1_000 * lasts)) as i32;
    s.huts[hut].begun_minute = Minute((s.minute.0 / MINUTES_PER_DAY - days) * MINUTES_PER_DAY);
    s.huts[hut].worn = Stuff {
        wood: Kg(gone(whole.wood.0)),
        ties: Cm(gone(whole.ties.0)),
        bark: Cm(gone(whole.bark.0)),
        logs: gone(whole.logs),
    };
}

pub const HOUR: i64 = 60;

/// A quarter into the year: the trees are in leaf and their bark peels.
pub fn spring() -> i64 {
    let config = ValleyConfig::flat_land();
    run_day_of(&config, 1, i64::from(config.days_per_year) / 4)
}

/// Grown people at their own hearths at seven in the morning, fed, with a bed, firewood and a store
/// for the winter, who know the land and all crafts but the better shelters, and are neither partners nor kin. In one camp, or each alone.
pub fn people(count: i32, day: i64, in_camp: bool) -> ValleyState {
    let start = Minute(day * MINUTES_PER_DAY + 7 * HOUR);
    let mut cfg = ValleyConfig::flat_land().skilled();
    cfg.founders = count;
    // Whatever they have fits, on the ground as well.
    (cfg.heap_litres, cfg.floor_litres, cfg.crib_litres) = (1_000, 1_000, 1_000);
    cfg.scattered = !in_camp;
    cfg.death_per_million_by_age = [0; 111];
    // There is no water on this land, so nobody gets thirsty for a day.
    cfg.thirst_body_per_mille = PerMille(80);
    cfg.urgent_thirst_body_per_mille = PerMille(90);
    // Nobody thinks of a better shelter unless a test has them do so.
    for shelter in [Skill::BarkHut, Skill::PostHouse] {
        cfg.skill_rules[shelter as usize].idea_per_million = 0;
    }
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = start;
    s.queue = WakeQueue::new();
    let bed = s.config.bed_leaves;
    let places = &s.layout.places;
    for p in &mut s.foragers {
        p.memory.own_knowledge().fill_all();
        for patch in 0..places.patches.pow(2) {
            p.memory.learn_patch(places, patch);
        }
        p.partner_id = None;
        forget(p, Skill::BarkHut);
        forget(p, Skill::PostHouse);
        p.nature.sex = Sex::Female;
        p.last_wake_minute = start;
        p.position = p.hearth;
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.wood = Kg(12);
        p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(500_000), start)];
        p.bed = Bed {
            at: p.hearth,
            leaves: bed,
            bracken: Kg(0),
        };
        s.queue.schedule(WakeEntry::new(
            start,
            WakePhase::Person,
            p.id as u32,
            WakeKind::End,
        ));
    }
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + HOUR),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.totals.gathered_leaves += i64::from(count * bed.0);
    s.totals.regrown_leaves += i64::from(count * bed.0);
    s.totals.initial_wood += 12 * i64::from(count);
    s.record_events = true;
    rebalance(&mut s);
    s
}

/// `person` knows how to do it, and what it takes to know that.
pub fn teach(person: &mut Forager, skill: Skill) {
    let known = person.lore.known_set();
    let known = skill
        .needs()
        .iter()
        .fold(known, |set, &need| set.with(need));
    person.lore = Lore::arriving_with(known.with(skill), Minute(0));
}

/// `person` never knew how to do it.
pub fn forget(person: &mut Forager, skill: Skill) {
    let known = person.lore.known_set().iter().filter(|&s| s != skill);
    let known = known.fold(SkillSet::default(), SkillSet::with);
    person.lore = Lore::arriving_with(known, Minute(0));
}

/// `id` goes along `way`, with an eye for the shelters there.
pub fn walk_past(s: &mut ValleyState, id: usize, way: &[(PointCm, i64)]) {
    let now = s.minute;
    notice_shelters(s, id, way, now, &mut Vec::new());
}

/// How often what suggests `skill` gives someone of average openness the idea.
pub fn idea(s: &mut ValleyState, skill: Skill, per_mille: PerMille) {
    s.config.skill_rules[skill as usize].idea_per_million = per_mille.0 * 1_000;
}

/// Lets the food placed by hand add up.
pub fn rebalance(s: &mut ValleyState) {
    let on_land: i64 = s.stocks.food_stock.iter().map(|&v| i64::from(v)).sum();
    let held: i64 = s
        .foragers
        .iter()
        .map(|p| i64::from(p.energy_kcal.0) + carried_kcal(&p.carried) + carried_kcal(&p.store))
        .sum();
    s.totals.initial_kcal = on_land + s.fish_kcal + held;
}

/// Everyone in `ids` gets the hearth of the first.
pub fn one_hearth(s: &mut ValleyState, ids: &[usize]) {
    let hearth = s.foragers[ids[0]].hearth;
    for &id in ids {
        let p = &mut s.foragers[id];
        p.hearth = hearth;
        p.store_at = hearth;
        p.position = hearth;
        p.bed.at = hearth;
    }
}

pub fn run(s: &mut ValleyState, minutes: i64) -> Vec<ValleyEvent> {
    let mut workspace = ValleyWorkspace::for_valley(s);
    let end = Minute(s.minute.0 + minutes);
    advance_valley_with_cache(s, end, &mut workspace);
    s.last_interval.clone()
}

/// `days` go by with nobody hungry, thirsty or short of firewood.
pub fn days(s: &mut ValleyState, days: i64) -> Vec<ValleyEvent> {
    let mut events = Vec::new();
    for _ in 0..days {
        for p in s.foragers.iter_mut().filter(|p| p.alive) {
            let more = (12 - p.wood.0).max(0);
            p.wood.0 += more;
            s.totals.initial_wood += i64::from(more);
            let (food, water) = (
                p.nature.reserve_max_kcal.0 - p.energy_kcal.0,
                p.water_deficit_ml.0,
            );
            s.totals.initial_kcal += i64::from(food);
            p.water_drunk_ml += i64::from(water);
            *s.water_withdrawals.entry(0).or_insert(0) += i64::from(water);
            p.energy_kcal.0 += food;
            p.water_deficit_ml.0 = 0;
            // What they are doing counts on from what they had when they began.
            if let Some(task) = &mut p.task {
                task.start_energy_kcal.0 += food;
                task.start_water_ml.0 -= water;
            }
        }
        events.extend(run(s, MINUTES_PER_DAY));
    }
    events
}

/// All stocks add up. (The bodies and characters [`people`] and [`middling`] give are not those
/// drawn for these founders.)
pub fn books_balance(s: &ValleyState) {
    let wrong: Vec<_> = check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .filter(|v| {
            [
                "adult_",
                "grown body differs",
                "Incorrect personal",
                "differs from experience",
            ]
            .iter()
            .all(|drawn| !v.message.contains(drawn))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}
