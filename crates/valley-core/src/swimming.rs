//! Swimming for fun: who feels like it, for how long, and what they make of it.
//!
//! People go in when they are hot and the water is not too cold, more gladly with others they like,
//! and until they have had enough or begin to shiver. It is never a way across: they go in and come
//! out at the same bank. Sources and estimates are in `docs/CALIBRATION.md`.

use crate::calendar::is_daylight;
use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::evenings::worth_of;
use crate::geometry::distance;
use crate::heat::sun_glow;
use crate::kin::can_walk;
use crate::lore::WATCHING;
use crate::mesh::{GroundMesh, plane_height, triangle_at};
use crate::nature::trait_factor;
use crate::rng::{RngStream, StreamKind};
use crate::routes::BankMemory;
use crate::tasks::{ActionReason, TaskKind, TaskRecord};
use crate::terrain::{Terrain, height_at};
use crate::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};
use crate::wake::address;

/// All the pleasure that water on a hot day can give, in the thousandths that company is counted in.
const FULL: i64 = 1_000;
/// Air and sun together from which people wish to cool down, and at which they wish it most, in
/// hundredths of a degree.
const WARM: i64 = 2_000;
const HOT: i64 = 3_000;
/// Water that nobody goes into for fun, and water that puts nobody off.
const COLD_WATER: i64 = 1_400;
const MILD_WATER: i64 = 2_200;
/// How far the inside of the body cools before people come out, in hundredths of a degree.
const SHIVERS_BELOW: i32 = 3_650;
/// What sitting in the shade is worth instead, what undressing and drying takes away, and what a
/// kilometre there does.
const SHADE: i64 = 300;
const UNDRESSING: i64 = 100;
const WALK_PER_KM: i64 = 1_000;
/// Minutes in the water after which people have had their fill of it.
const FILL_MINUTES: i64 = 60;
/// How far out from the bank people go, in cm, and how closely the bed is looked at there.
const OUT_CM: i32 = 1_000;
const BED_STEP_CM: usize = 200;
/// Water that somebody grown can swim in, in percent of their height.
const AFLOAT_PERCENT: i32 = 40;
/// How long they stay in before they think again.
pub(crate) const SPELL: i64 = 10;

/// The deepest water that people get to from each of `banks`, in cm.
pub(crate) fn off_banks(terrain: &Terrain, mesh: &GroundMesh, banks: &[BankMemory]) -> Vec<u8> {
    let steps = || (-OUT_CM..=OUT_CM).step_by(BED_STEP_CM);
    let deepest = |bank: &BankMemory| {
        let depth = |(dx, dy): (i32, i32)| {
            let (x, y) = (bank.point.x.0 + dx, bank.point.y.0 + dy);
            let t = triangle_at(mesh, x, y)?;
            let body = terrain
                .water
                .bodies
                .get(usize::try_from(mesh.body[t]).ok()?)?;
            (body.id == bank.body_id)
                .then(|| plane_height(mesh, t, x, y, false) - height_at(terrain, x, y))
        };
        (steps().flat_map(|dx| steps().map(move |dy| (dx, dy))))
            .filter(|(dx, dy)| dx * dx + dy * dy <= OUT_CM * OUT_CM)
            .filter_map(depth)
            .max()
            .map_or(0, |cm| cm.clamp(0, i32::from(u8::MAX)) as u8)
    };
    banks.iter().map(deepest).collect()
}

/// Whether somebody this tall can swim in water that gets `deep` cm deep.
pub(crate) const fn afloat(height: Cm, deep: u8) -> bool {
    deep as i32 * 100 >= height.0 * AFLOAT_PERCENT
}

/// When somebody was in the water for fun.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Swims {
    /// Since when they have been in, if they are.
    pub began: Option<Minute>,
    /// When they last came out.
    pub last: Option<Minute>,
    /// Who has been in with them this time.
    pub with: Vec<usize>,
}

/// Somebody has come out of the water.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwamEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub began: Minute,
    pub body_id: i32,
    /// Of the air and of the water, in hundredths of a degree.
    pub air: i32,
    pub water: i32,
    pub with: Vec<usize>,
}

/// A water somebody feels like going into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tempting {
    pub body_id: i32,
    /// Where others are in it already, if this counts their company.
    pub at: Option<PointCm>,
    /// What it is worth, in thousandths, before the way there.
    pub worth: i64,
}

impl Tempting {
    /// What is left of it over a rest in the shade, `cm` away.
    pub(crate) fn gain(&self, cm: i64) -> i64 {
        self.worth - cm * WALK_PER_KM / 100_000 - UNDRESSING - SHADE
    }
}

/// How `of` lies between `low` and `high`, in thousandths.
fn between(of: i64, low: i64, high: i64) -> i64 {
    ((of - low) * FULL / (high - low)).clamp(0, FULL)
}

/// Whether `person` is in the water for fun.
pub fn swims(person: &Forager) -> bool {
    person.alive && person.task.as_ref().is_some_and(in_for_fun)
}

fn in_for_fun(task: &TaskRecord) -> bool {
    task.kind == TaskKind::Swim
}

/// The water `person` swims in, if they do.
pub fn swims_in(state: &ValleyState, person: &Forager) -> Option<i32> {
    let bank = person.task.as_ref().filter(|t| in_for_fun(t))?.place_id?;
    let bank = person.memory.known_banks.get_in(&state.nav, bank)?;
    Some(bank.body_id)
}

/// How warm the water of that lake is, in hundredths of a degree.
fn water_of(state: &ValleyState, body_id: i32) -> Option<i64> {
    let lake = state.sky.lakes.iter().find(|l| l.body_id == body_id)?;
    Some(i64::from(lake.water))
}

/// How warm the water round `person` is, if they swim.
pub(crate) fn water_round(state: &ValleyState, person: &Forager) -> Option<i64> {
    water_of(state, swims_in(state, person)?)
}

/// How much they feel like it again since the last time: all of it after a day.
fn freshness(swims: &Swims, minute: Minute) -> i64 {
    match (swims.began, swims.last) {
        (Some(began), _) => FULL - between(minute.0 - began.0, 0, FILL_MINUTES),
        (None, Some(last)) => between(minute.0 - last.0, 0, MINUTES_PER_DAY),
        (None, None) => FULL,
    }
}

/// Whether somebody grown is awake and stays near `at`.
fn watched(state: &ValleyState, at: PointCm) -> bool {
    state.foragers.iter().any(|o| {
        o.alive
            && is_grown(o)
            && distance(o.position, at) <= WATCHING
            && o.task.as_ref().is_some_and(|t| {
                !matches!(t.kind, TaskKind::Walk | TaskKind::Carried | TaskKind::Sleep)
            })
    })
}

const fn is_grown(person: &Forager) -> bool {
    person.nature.work_per_mille.0 >= 1_000
}

/// How much someone feels like a swim today, whatever the weather: outgoing people more. Seeking
/// fun and excitement is a part of that trait.
fn keenness(config: &ValleyConfig, person: &Forager, minute: Minute) -> i64 {
    let day = minute.day() as u32;
    let forager_id = person.id as u32;
    let mut rng = RngStream::for_substream(config.seed, StreamKind::Swim { day, forager_id });
    let mood = 500 + i64::from(rng.int(1_001));
    let rule = config.extraversion_rule;
    mood * i64::from(trait_factor(rule, person.nature.traits.extraversion)) / 1_000
}

/// The waters that `id` feels like going into at `minute`, or the one they are in if they feel like
/// staying in it.
pub(crate) fn tempting(state: &ValleyState, id: usize, minute: Minute) -> Vec<Tempting> {
    let (config, person) = (&state.config, &state.foragers[id]);
    let ready = config.weather
        && is_daylight(config, minute)
        && can_walk(config, person)
        && person.ill_until.is_none_or(|until| until <= minute);
    if !ready {
        return Vec::new();
    }
    let hot = between(
        i64::from(state.sky.now.air) + sun_glow(state, minute),
        WARM,
        HOT,
    );
    if hot == 0 {
        return Vec::new();
    }
    let inside = person.swims.began.is_some();
    let warm_enough = if inside {
        person.core(config) > SHIVERS_BELOW
    } else {
        person.heat.owed == 0
    };
    let fresh = freshness(&person.swims, minute);
    if !warm_enough || fresh == 0 {
        return Vec::new();
    }
    let keen = keenness(config, person, minute) * fresh / FULL;
    let worth = |body_id: i32, company: i64| {
        let water = between(
            water_of(state, body_id).unwrap_or(0),
            COLD_WATER,
            MILD_WATER,
        );
        hot * water / FULL * (FULL + company) / FULL * keen / FULL
    };
    let company_at = |body_id: i32, at: PointCm| {
        FULL - (state.foragers.iter())
            .filter(|o| o.id != id && swims_in(state, o) == Some(body_id))
            .filter(|o| distance(o.position, at) <= WATCHING)
            .fold(FULL, |alone, o| {
                alone * (FULL - worth_of(state, person, o)) / FULL
            })
    };
    let here = person.position;
    if inside {
        // They were in it a moment ago, so their task has ended and only the place is left.
        let Some(body_id) = body_at(state, person) else {
            return Vec::new();
        };
        let worth = worth(body_id, company_at(body_id, here));
        let stays = worth > SHADE && (is_grown(person) || watched(state, here));
        let water = Tempting {
            body_id,
            at: Some(here),
            worth,
        };
        return stays.then_some(water).into_iter().collect();
    }
    let known = person.memory.known_banks.known_body_set();
    let alone = (state.sky.lakes.iter())
        .filter(|lake| is_grown(person) && known.contains(&lake.body_id))
        .map(|lake| (lake.body_id, None, worth(lake.body_id, 0)));
    let joining = (state.foragers.iter())
        .filter(|o| distance(o.position, here) <= config.earshot_cm)
        .filter(|o| is_grown(person) || watched(state, o.position))
        .filter_map(|o| Some((swims_in(state, o)?, o.position)))
        .map(|(body_id, at)| (body_id, Some(at), worth(body_id, company_at(body_id, at))));
    alone
        .chain(joining)
        .map(|(body_id, at, worth)| Tempting { body_id, at, worth })
        .filter(|water| water.gain(0) > 0)
        .collect()
}

/// The lake at whose bank `person` stands.
fn body_at(state: &ValleyState, person: &Forager) -> Option<i32> {
    let mut body = None;
    person.memory.known_banks.for_each_in(&state.nav, |bank| {
        if bank.point == person.position && water_of(state, bank.body_id).is_some() {
            body = Some(bank.body_id);
        }
    });
    body
}

/// `id` has turned to something, after being in the water of `was` or not. Whoever goes in counts
/// those they meet there, and calls to those who sit about; whoever comes out has swum; and children
/// come out with the last grown-up near them.
pub(crate) fn settle_swim(
    state: &mut ValleyState,
    id: usize,
    was: Option<i32>,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let now = swims_in(state, &state.foragers[id]);
    if let Some(body_id) = now {
        let here = state.foragers[id].position;
        let there: Vec<usize> = (state.foragers.iter())
            .filter(|o| o.id != id && swims_in(state, o) == now)
            .filter(|o| distance(o.position, here) <= WATCHING)
            .map(|o| o.id)
            .collect();
        for &other in &there {
            meet(&mut state.foragers[other].swims.with, id);
            meet(&mut state.foragers[id].swims.with, other);
        }
        if state.foragers[id].swims.began.is_none() {
            state.foragers[id].swims.began = Some(minute);
            call(state, id, body_id, minute);
        }
    } else if let Some(began) = state.foragers[id].swims.began.take() {
        let swims = &mut state.foragers[id].swims;
        swims.last = Some(minute);
        let with = std::mem::take(&mut swims.with);
        if let Some(body_id) = was
            && state.record_events
        {
            events.push(ValleyEvent::Swam(SwamEvent {
                minute,
                forager_id: id,
                began,
                body_id,
                air: state.sky.now.air,
                water: water_of(state, body_id).unwrap_or(0) as i32,
                with,
            }));
        }
    }
    let alone: Vec<usize> = (state.foragers.iter())
        .filter(|o| o.id != id && swims(o) && !is_grown(o) && !watched(state, o.position))
        .map(|o| o.id)
        .collect();
    for child in alone {
        address(state, child, minute);
    }
}

fn meet(met: &mut Vec<usize>, other: usize) {
    if let Err(at) = met.binary_search(&other) {
        met.insert(at, other);
    }
}

/// Those who sit about by day within earshot look up when `id` goes in.
fn call(state: &mut ValleyState, id: usize, body_id: i32, minute: Minute) {
    let here = state.foragers[id].position;
    let idle: Vec<usize> = (state.foragers.iter())
        .filter(|o| o.alive && o.id != id && can_walk(&state.config, o))
        .filter(|o| distance(o.position, here) <= state.config.earshot_cm)
        .filter(|o| o.memory.known_banks.known_body_set().contains(&body_id))
        .filter(|o| {
            let sits =
                |t: &TaskRecord| t.kind == TaskKind::Rest && t.reason == ActionReason::Satiated;
            o.task.as_ref().is_some_and(sits)
        })
        .map(|o| o.id)
        .collect();
    for other in idle {
        let next = minute.max(Minute(state.foragers[other].last_wake_minute.0 + 1));
        address(state, other, next);
    }
}

/// What is wrong with what `state` says about who swims.
pub(crate) fn swim_violations(state: &ValleyState) -> Vec<String> {
    let mut wrong = Vec::new();
    for p in state.foragers.iter().filter(|p| p.alive) {
        if swims(p) != p.swims.began.is_some() {
            wrong.push(format!("in the water or not: person {}", p.id));
        }
        if swims(p)
            && swims_in(state, p)
                .and_then(|body| water_of(state, body))
                .is_none()
        {
            wrong.push(format!("swims in no lake: person {}", p.id));
        }
        if swims(p) && !can_walk(&state.config, p) {
            wrong.push(format!("swims before they can walk: person {}", p.id));
        }
    }
    wrong
}
