//! The bucket of folded birch bark that a household keeps water in at home: what it saves, who
//! drinks from it, and what becomes of the water in it.
//!
//! It is part of the stock of the household, so whoever wakes up has it in hand like the food. On
//! the way to the water and back it is in the hand of whoever carries it.

use crate::body::water_thresholds;
use crate::calendar::{dusk_minute, is_daylight, minute_of_day, next_dawn};
use crate::config::ValleyConfig;
use crate::cooking::Structure;
use crate::cord::{Job, cut, gear_minutes, lose_ties};
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::forager::{TaskChoice, at_hearth, ceil_div, load_of_forager};
use crate::geometry::distance_sq;
use crate::household::members;
use crate::kin::{can_walk, carrier_of};
use crate::nursing::milk_only;
use crate::places::TreeKind;
use crate::tasks::{ActionReason, TaskKind, load_kg};
use crate::units::{MINUTES_PER_DAY, Minute, Ml, PointCm};
use crate::wake::address;

/// Water that weighs a kilogram, in ml.
const ML_PER_KG: i32 = 1_000;
/// Hours of frost with no fire by it after which the water in a bucket is ice.
const FREEZES_AFTER: i32 = 24;

/// A bucket of folded birch bark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bucket {
    pub made: Minute,
    pub water: Ml,
    pub frozen: bool,
    /// Hours it has stood in the frost with no fire by it.
    pub cold_hours: i32,
    /// The hearth it stands at.
    pub at: PointCm,
}

impl Bucket {
    pub const fn new(made: Minute, at: PointCm) -> Self {
        Self {
            made,
            water: Ml::ZERO,
            frozen: false,
            cold_hours: 0,
            at,
        }
    }
}

/// Minutes someone has walked from home for nothing but water and back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WaterWalks {
    /// So far on the walk they are on, if it is one for water.
    pub trip: Option<i64>,
    pub today: i64,
    /// On the last whole day.
    pub last_day: i64,
}

/// All the water that ever went through a bucket, in ml.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WaterTotals {
    pub poured: i64,
    pub drunk: i64,
    pub spilled: i64,
}

/// Water dipped out of a bucket, which somebody is drinking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dipped {
    pub ml: Ml,
    /// Whose bucket it came from.
    pub owner: usize,
    /// Who holds it for a child too small to walk.
    pub giver: Option<usize>,
}

/// Somebody filled a bucket or drank from one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VesselEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub news: VesselNews,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VesselNews {
    Filled {
        ml: Ml,
        body: i32,
    },
    Drank {
        ml: Ml,
        owner: usize,
        giver: Option<usize>,
    },
}

/// What someone knows of the water at home.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HomeWater {
    /// There is water here that they may drink.
    pub drink: bool,
    /// Their bucket stands here and has room for water.
    pub to_fill: bool,
    /// Their household has a bucket, or somebody else of it is at one.
    pub has_one: bool,
    /// The bucket is empty and a small child of theirs by it is thirsty.
    pub child_thirsts: bool,
}

/// The bucket at the hearth of `person`, if its water is no ice.
fn standing(person: &Forager) -> Option<&Bucket> {
    let bucket = person.bucket.as_ref();
    bucket.filter(|b| b.at == person.hearth && !b.frozen)
}

/// Water `person` can still pour into `bucket` and carry.
pub fn room_in(config: &ValleyConfig, person: &Forager, bucket: &Bucket) -> Ml {
    let mut load = load_of_forager(person);
    load.water = Ml::ZERO;
    let lifts = (person.nature.load_capacity_kg.0 - load_kg(config, &load).0).max(0);
    let full = config.bucket_ml.0.min(lifts * ML_PER_KG);
    Ml((full - bucket.water.0).max(0))
}

/// Whether `child` is too small to go to the water and drinks more than milk.
fn is_small(state: &ValleyState, child: &Forager, minute: Minute) -> bool {
    child.alive && !can_walk(&state.config, child) && !milk_only(&state.config, child, minute)
}

/// What `child` lacks now and will lose before dark, or by night before dawn.
fn needs_until_dark(config: &ValleyConfig, child: &Forager, minute: Minute) -> i32 {
    let until = if is_daylight(config, minute) {
        dusk_minute(config, minute) - minute_of_day(minute)
    } else {
        next_dawn(config, minute).0 - minute.0
    };
    let loses = i64::from(child.nature.water_base_ml_per_day.0) * until / MINUTES_PER_DAY;
    child.water_deficit_ml.0 + loses as i32
}

/// Water someone at home may dip out of a bucket: their own, or else that of others in their camp
/// who keep enough for their small children.
fn dips_from(state: &ValleyState, id: usize, minute: Minute) -> Option<Dipped> {
    let (config, person) = (&state.config, &state.foragers[id]);
    if !person.thirsty || !at_hearth(person) || milk_only(config, person, minute) {
        return None;
    }
    let wanted = person.water_deficit_ml.0.max(0);
    let helped = !can_walk(config, person);
    // Whoever is up by the fire holds the water for a small child.
    let giver = |home: usize| {
        let up = |p: &&Forager| {
            p.id != id
                && p.nature.work_per_mille.0 >= 1_000
                && at_hearth(p)
                && (p.task.as_ref()).is_none_or(|t| t.kind != TaskKind::Sleep)
        };
        members(state, home).find(up).map(|p| p.id)
    };
    let own = &state.foragers[person.household];
    if let Some(bucket) = standing(own).filter(|b| b.water.0 > 0) {
        return Some(Dipped {
            ml: Ml(wanted.min(bucket.water.0)),
            owner: own.id,
            giver: helped.then(|| giver(own.id)).flatten(),
        })
        .filter(|d| d.ml.0 > 0);
    }
    let talk = i64::from(config.talk_radius_cm.0).pow(2) as u64;
    let near = |o: &&Forager| {
        o.alive
            && person.group_id.is_some()
            && o.group_id == person.group_id
            && standing(o).is_some_and(|b| distance_sq(b.at, person.position) <= talk)
    };
    let spares = |o: &Forager| {
        let kept: i32 = members(state, o.id)
            .filter(|c| is_small(state, c, minute))
            .map(|c| needs_until_dark(config, c, minute))
            .sum();
        standing(o).map_or(0, |b| b.water.0) - kept
    };
    if wanted == 0 {
        return None;
    }
    let others = state.foragers.iter().filter(near);
    others
        .filter(|o| spares(o) >= wanted)
        .map(|o| (o.id, giver(o.id)))
        .find(|&(_, giver)| !helped || giver.is_some())
        .map(|(owner, giver)| Dipped {
            ml: Ml(wanted),
            owner,
            giver: giver.filter(|_| helped),
        })
}

/// Whether one of the household of `id` has a bucket, or another of them is making one.
fn has_one(state: &ValleyState, id: usize) -> bool {
    let what = Structure::Bucket;
    members(state, id).any(|p| {
        let makes = p.building.is_some_and(|b| b.what == what) || p.job == Some(Job::Build(what));
        p.bucket.is_some() || p.in_hand.is_some() || (p.id != id && makes)
    })
}

pub(crate) fn water_at_home(state: &ValleyState, id: usize, minute: Minute) -> HomeWater {
    let person = &state.foragers[id];
    let mut seen = HomeWater {
        has_one: has_one(state, id),
        ..HomeWater::default()
    };
    if !at_hearth(person) {
        return seen;
    }
    seen.drink = dips_from(state, id, minute).is_some();
    let Some(bucket) = standing(person) else {
        return seen;
    };
    seen.to_fill = room_in(&state.config, person, bucket).0 > 0;
    seen.child_thirsts = bucket.water.0 == 0
        && members(state, id).any(|c| {
            c.thirsty
                && at_hearth(c)
                && is_small(state, c, minute)
                && carrier_of(&state.config, &state.foragers, c) == Some(id)
        });
    seen
}

/// Drinking at home instead of going out for it.
pub(crate) fn drink_at_home(water: &HomeWater) -> Option<TaskChoice> {
    water.drink.then(|| TaskChoice {
        kind: TaskKind::Drink,
        ..TaskChoice::rest(ActionReason::DrinkingFromABucket)
    })
}

/// Whether a bucket saves more walking over its life than it takes to make. They go by the minutes
/// they walked for water on the last whole day, by day or night, with a child or without, there and
/// back. A walk with the bucket brings what several without it would.
pub fn bucket_pays(config: &ValleyConfig, person: &Forager, minute: Minute) -> bool {
    let drinks = water_thresholds(config, person.nature.weight_kg).thirsty.0;
    let spared = i64::from((config.bucket_ml.0 - drinks).max(0));
    let job = Job::Build(Structure::Bucket);
    person.water_walks.last_day * i64::from(config.bucket_days) * spared
        / i64::from(config.bucket_ml.0)
        > config.bucket_build_minutes.0 + gear_minutes(config, &person.gear, job, minute)
}

/// Whether `id`, about to set out on `choice` with `children`, leaves small children at home with
/// less water than they need until dark, or than could be fetched for them.
pub(crate) fn fills_first(
    state: &ValleyState,
    id: usize,
    minute: Minute,
    choice: &TaskChoice,
    children: &[usize],
) -> bool {
    let (config, person) = (&state.config, &state.foragers[id]);
    let leaves = choice.kind == TaskKind::Walk
        && at_hearth(person)
        && is_daylight(config, minute)
        && !person.thirsty
        && !matches!(
            choice.reason,
            ActionReason::FetchingWater | ActionReason::SeekingWater | ActionReason::MovingCamp
        );
    let Some(bucket) = standing(person).filter(|_| leaves) else {
        return false;
    };
    let left = members(state, id).filter(|c| {
        is_small(state, c, minute)
            && at_hearth(c)
            && !children.contains(&c.id)
            && carrier_of(config, &state.foragers, c) == Some(id)
    });
    let need: i32 = left.map(|c| needs_until_dark(config, c, minute)).sum();
    bucket.water.0 < need && room_in(config, person, bucket).0 > 0
}

/// `id` sets out for water with the bucket in hand and no child. Returns whether they do.
pub(crate) fn take_along(state: &mut ValleyState, id: usize) -> bool {
    let person = &mut state.foragers[id];
    if !at_hearth(person) || person.bucket.is_none() {
        return false;
    }
    person.in_hand = person.bucket.take();
    person.child_kg.0 = 0;
    true
}

/// Dips what `id` is about to drink out of a bucket. Returns it and the minutes that drinking takes.
pub(crate) fn dip(state: &mut ValleyState, id: usize, minute: Minute) -> Option<(Dipped, i64)> {
    let dipped = dips_from(state, id, minute)?;
    let bucket = state.foragers[dipped.owner].bucket.as_mut()?;
    bucket.water.0 -= dipped.ml.0;
    let per_minute = i128::from(state.config.drink_ml_per_second.0) * 60;
    let minutes = ceil_div(i128::from(dipped.ml.0), per_minute).max(1);
    Some((dipped, minutes))
}

/// `id` has drunk `drunk` of what they dipped, and what is left goes back.
pub(crate) fn drank(
    state: &mut ValleyState,
    id: usize,
    dipped: Dipped,
    drunk: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    state.totals.water.drunk += drunk;
    let left = i64::from(dipped.ml.0) - drunk;
    let home = state.foragers[dipped.owner].household;
    let full = i64::from(state.config.bucket_ml.0);
    let room = |b: &&mut Bucket| i64::from(b.water.0) + left <= full;
    match state.foragers[home].bucket.as_mut().filter(room) {
        Some(bucket) => bucket.water.0 += left as i32,
        None => state.totals.water.spilled += left,
    }
    if drunk > 0 {
        events.push(ValleyEvent::Vessel(VesselEvent {
            minute,
            forager_id: id,
            news: VesselNews::Drank {
                ml: Ml(drunk as i32),
                owner: dipped.owner,
                giver: dipped.giver,
            },
        }));
    }
}

/// Fills the bucket `id` holds at `bank`, as far as they can carry it.
pub(crate) fn fill(
    state: &mut ValleyState,
    id: usize,
    bank: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let person = &state.foragers[id];
    let bank = person.memory.known_banks.get_in(&state.nav, bank);
    let body = bank.expect("known bank must exist").body_id;
    let Some(mut bucket) = person.in_hand else {
        return;
    };
    let ml = room_in(&state.config, person, &bucket);
    bucket.water.0 += ml.0;
    state.foragers[id].in_hand = Some(bucket);
    *state.water_withdrawals.entry(body).or_insert(0) += i64::from(ml.0);
    state.totals.water.poured += i64::from(ml.0);
    events.push(ValleyEvent::Vessel(VesselEvent {
        minute,
        forager_id: id,
        news: VesselNews::Filled { ml, body },
    }));
}

/// At home: puts down the bucket they carried, for the thirsty children there to drink from.
pub(crate) fn set_down(state: &mut ValleyState, id: usize, minute: Minute) {
    let hearth = state.foragers[id].hearth;
    if let Some(mut bucket) = state.foragers[id].in_hand.take() {
        bucket.at = hearth;
        let water = bucket.water.0;
        join(state, id, bucket);
        let thirsty: Vec<usize> = members(state, id)
            .filter(|c| c.id != id && c.thirsty && at_hearth(c) && is_small(state, c, minute))
            .map(|c| c.id)
            .collect();
        for child in thirsty.into_iter().filter(|_| water > 0) {
            address(state, child, minute);
        }
    }
    if let Some(bucket) = &mut state.foragers[id].bucket
        && bucket.water.0 == 0
    {
        bucket.at = hearth;
    }
}

/// Gives `id` another bucket. A household keeps the newer of two.
pub(crate) fn join(state: &mut ValleyState, id: usize, bucket: Bucket) {
    let other = state.foragers[id].bucket.take();
    let kept = match other {
        Some(old) if old.made > bucket.made => {
            lose(state, bucket);
            old
        }
        Some(old) => {
            lose(state, old);
            bucket
        }
        None => bucket,
    };
    state.foragers[id].bucket = Some(kept);
}

fn lose(state: &mut ValleyState, bucket: Bucket) {
    state.totals.water.spilled += i64::from(bucket.water.0);
    lose_ties(state, Structure::Bucket);
}

/// What someone who has died had in their hand goes home empty to `heir`, or is lost with whatever
/// nobody is left to use.
pub(crate) fn pass_on_bucket(state: &mut ValleyState, id: usize, heir: Option<usize>) {
    let person = &mut state.foragers[id];
    let (held, stood) = (person.in_hand.take(), person.bucket.take());
    for mut bucket in held.into_iter().chain(stood) {
        let Some(heir) = heir else {
            lose(state, bucket);
            continue;
        };
        state.totals.water.spilled += i64::from(bucket.water.0);
        bucket.water = Ml::ZERO;
        bucket.at = state.foragers[heir].hearth;
        let home = state.foragers[heir].household;
        join(state, home, bucket);
    }
}

/// Midnight: old buckets give out, and the walks of the day are over.
pub(crate) fn wear_buckets(state: &mut ValleyState, minute: Minute) {
    let days = i64::from(state.config.bucket_days) * MINUTES_PER_DAY;
    for id in 0..state.foragers.len() {
        let person = &mut state.foragers[id];
        let walks = &mut person.water_walks;
        walks.last_day = std::mem::take(&mut walks.today);
        let worn = |b: &mut Bucket| minute.0 - b.made.0 >= days;
        let old = [person.bucket.take_if(worn), person.in_hand.take_if(worn)];
        for bucket in old.into_iter().flatten() {
            lose(state, bucket);
        }
    }
}

/// Every hour: whoever moves pours out the water, and what stands in the frost with no fire by it
/// turns to ice until there is one, or a thaw.
pub fn stand_in_the_cold(state: &mut ValleyState) {
    let frost = state.config.weather && state.sky.now.air <= 0;
    for id in 0..state.foragers.len() {
        let person = &state.foragers[id];
        let Some(mut bucket) = person.bucket else {
            continue;
        };
        if bucket.at != person.hearth {
            state.totals.water.spilled += i64::from(bucket.water.0);
            (bucket.water, bucket.frozen, bucket.cold_hours) = (Ml::ZERO, false, 0);
        } else {
            let fire = match person.group_id {
                Some(camp) => state.groups[camp].fire_lit,
                None => members(state, id).any(|p| p.warm),
            };
            bucket.cold_hours = if frost && !fire {
                (bucket.cold_hours + 1).min(FREEZES_AFTER)
            } else {
                0
            };
            bucket.frozen = bucket.water.0 > 0
                && (bucket.cold_hours == FREEZES_AFTER || (bucket.frozen && bucket.cold_hours > 0));
        }
        state.foragers[id].bucket = Some(bucket);
    }
}

/// Keeps count of the walk `id` has just ended, if they went out for water and do nothing else on
/// the way. Returns whether that brought them home again.
pub(crate) fn count_walk(state: &mut ValleyState, id: usize, minutes: i64) -> bool {
    let person = &mut state.foragers[id];
    let home = at_hearth(person);
    let walks = &mut person.water_walks;
    let Some(trip) = &mut walks.trip else {
        return false;
    };
    *trip += minutes;
    if home {
        walks.today += *trip;
        walks.trip = None;
    }
    home
}

/// Notes whether the task `id` sets about is part of a walk for water.
pub(crate) fn note_errand(person: &mut Forager, choice: &TaskChoice) {
    let for_water = matches!(
        choice.reason,
        ActionReason::SeekingWater | ActionReason::FetchingWater
    );
    let home = at_hearth(person);
    let walks = &mut person.water_walks;
    if for_water && home {
        walks.trip = Some(0);
        return;
    }
    let goes_on = for_water
        || matches!(choice.kind, TaskKind::Drink | TaskKind::Fill)
        || (choice.kind == TaskKind::Walk && choice.target == Some(person.hearth));
    if !goes_on {
        walks.trip = None;
    }
}

/// Bark in cm that can still come off `tree` for a bucket.
pub(crate) fn birch_left(state: &ValleyState, tree: usize) -> i32 {
    let bark = state.stocks.tree(&state.config, tree);
    if state.layout.places.tree_kind(tree) != TreeKind::Birch || bark.felled.is_some() {
        return 0;
    }
    (state.config.bark_cm_per_tree.0 - bark.bark_taken).max(0)
}

/// Peels up to `wanted` cm of bark in one sheet from the birches of `place`, the nearest first.
pub(crate) fn peel_birch(
    state: &mut ValleyState,
    id: usize,
    place: usize,
    wanted: i32,
    minutes: i64,
    minute: Minute,
) -> Option<usize> {
    cut(state, id, minutes);
    let (config, places) = (&state.config, &state.layout.places);
    let (mut taken, mut last) = (0, None);
    for tree in places.plants_from(place, state.foragers[id].position) {
        if taken >= wanted {
            break;
        }
        let some = birch_left(state, tree).min(wanted - taken);
        if some == 0 {
            continue;
        }
        let mut bark = state.stocks.tree(config, tree);
        bark.bark_taken += some;
        bark.peeled = Some(minute);
        state.stocks.set_tree(config, tree, bark);
        (taken, last) = (taken + some, Some(tree));
    }
    state.foragers[id].gear.birch.0 += taken;
    state.totals.cord.bark_cut += i64::from(taken);
    last
}

/// Bark and cord in all the buckets there are, in cm.
pub(crate) fn tied_in_buckets(state: &ValleyState) -> i64 {
    let each = Job::Build(Structure::Bucket).needs(&state.config).tied();
    buckets(state).count() as i64 * i64::from(each.0)
}

fn buckets(state: &ValleyState) -> impl Iterator<Item = &Bucket> {
    (state.foragers.iter()).flat_map(|p| p.bucket.iter().chain(p.in_hand.iter()))
}

/// The buckets and walks of one person for the fingerprint of a valley.
pub(crate) fn digest(person: &Forager, write: &mut impl FnMut(i64)) {
    for bucket in [person.bucket, person.in_hand] {
        write(i64::from(bucket.is_some()));
        if let Some(b) = bucket {
            write(b.made.0);
            write(i64::from(b.water.0));
            write(i64::from(b.frozen));
            write(i64::from(b.cold_hours));
        }
    }
    let walks = person.water_walks;
    for n in [walks.trip.unwrap_or(-1), walks.today, walks.last_day] {
        write(n);
    }
}

/// What does not add up in the water that went through buckets, as text for the invariants.
pub fn water_faults(state: &ValleyState) -> Vec<String> {
    let totals = &state.totals.water;
    let stands: i64 = buckets(state).map(|b| i64::from(b.water.0)).sum();
    let dipped: i64 = (state.foragers.iter())
        .filter_map(|p| p.task.as_ref()?.dipped)
        .map(|d| i64::from(d.ml.0))
        .sum();
    let from_lakes: i64 = state.water_withdrawals.values().sum();
    let drunk: i64 = state.foragers.iter().map(|p| p.water_drunk_ml).sum();
    let mut faults = Vec::new();
    let kept = totals.drunk + totals.spilled + stands + dipped;
    if totals.poured != kept {
        faults.push(format!(
            "water in buckets: {} ml poured, {kept} accounted for",
            totals.poured
        ));
    }
    if from_lakes - totals.poured + totals.drunk != drunk {
        faults.push(format!(
            "water drunk: {from_lakes} ml from the shores, {drunk} drunk, {totals:?}"
        ));
    }
    for p in &state.foragers {
        for bucket in p.bucket.iter().chain(p.in_hand.iter()) {
            if !(0..=state.config.bucket_ml.0).contains(&bucket.water.0) || !p.alive {
                faults.push(format!("person {} has {bucket:?}", p.id));
            }
        }
    }
    faults
}
