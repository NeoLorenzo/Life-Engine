//! The dead: they lie where they died until someone who knows of them buries them, each of whom
//! decides alone whether they would do that much for this person.

use crate::axes::Axe;
use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::geometry::{distance, distance_sq};
use crate::huts::wood_for_tonight;
use crate::kin::closeness;
use crate::mesh::circle_walkable;
use crate::tasks::{ActionReason, TaskRecord};
use crate::ties::{NO_TIE, Tie, goodwill_covers};
use crate::units::{Cm, Kg, MINUTES_PER_DAY, Minute, PointCm};

/// So near, somebody sees a body or a grave.
const SEEN_CM: i32 = 1_500;
/// They take a body as far as this to where others they know of lie.
const TO_OTHERS_CM: i32 = 20_000;
/// Room for a grave, and between two of them.
const GRAVE_ROOM_CM: i32 = 200;
/// People dig as long as this before they look up.
const SPELL_MINUTES: i64 = 30;
/// Whoever would do a whole day's work for someone mourns them.
const DAY_OF_WORK: i64 = 480;
/// Weight of a grown body, for whom `grave_minutes` is meant.
const GROWN_KG: i64 = 60;

/// How a body is buried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// A shallow pit, filled in again.
    Pit,
    /// Branches and earth heaped over it.
    Cover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offering {
    Antler,
    Axe(Axe),
}

/// Someone who died, and what others did for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dead {
    pub person: usize,
    pub died: Minute,
    /// Who they lived with as a partner.
    pub partner: Option<usize>,
    /// Where they lie.
    pub at: PointCm,
    /// Who knows, and since when.
    pub known_to: Vec<(usize, Minute)>,
    /// Who carries them to their grave now.
    pub carrier: Option<usize>,
    /// Where they are to be buried, once somebody has begun.
    pub site: Option<PointCm>,
    pub way: Option<Way>,
    /// Work done on the grave, in thousandths of a minute with an antler.
    pub worked: i64,
    /// Those who worked on it, and for how many minutes.
    pub hands: Vec<(usize, i64)>,
    /// Branches laid over them.
    pub wood: Kg,
    /// What was laid in with them, and by whom.
    pub gifts: Vec<(usize, Offering)>,
    /// Those who stood at the grave.
    pub stood: Vec<usize>,
    /// Those who found no way to them.
    pub gave_up: Vec<usize>,
    pub buried: Option<Minute>,
}

/// Someone was laid in their grave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuriedEvent {
    pub minute: Minute,
    pub person: usize,
    /// Those who worked on the grave, the first to begin first.
    pub by: Vec<usize>,
    pub way: Way,
    pub gifts: Vec<(usize, Offering)>,
}

/// What someone means to do next for one of the dead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Duty {
    pub at: PointCm,
    pub reason: ActionReason,
    /// Whether it is a walk to `at`, or something to do there.
    pub walk: bool,
}

impl Dead {
    fn known_since(&self, id: usize) -> Option<Minute> {
        self.known_to.iter().find(|k| k.0 == id).map(|k| k.1)
    }

    /// Work on the grave from beginning to end, in thousandths of a minute with an antler.
    pub fn work(&self, config: &ValleyConfig, weight: Kg, way: Way) -> i64 {
        let share = (i64::from(weight.0) * 1_000 / GROWN_KG).clamp(250, 1_250);
        share
            * match way {
                Way::Pit => i64::from(config.grave_minutes),
                Way::Cover => i64::from(config.grave_cover_minutes),
            }
    }
}

const fn antlers(person: &Forager) -> i32 {
    person.hunting.bag.antlers + person.hunting.kept.antlers
}

/// Thousandths of a minute that a minute of `person` counts for.
fn pace(config: &ValleyConfig, person: &Forager, way: Way) -> i64 {
    if way == Way::Cover || antlers(person) > 0 {
        1_000
    } else {
        1_000_000 / i64::from(config.grave_bare_hands_per_mille.0.max(1))
    }
}

/// Whether `id` would do `minutes` of work for this one of the dead, and ask nothing for it.
fn cares(state: &ValleyState, id: usize, dead: &Dead, minutes: i64) -> bool {
    let person = &state.foragers[id];
    let held = person.ties.get(&dead.person).copied().unwrap_or(NO_TIE);
    let close = if dead.partner == Some(id) {
        500
    } else {
        closeness(&state.foragers, person, &state.foragers[dead.person])
    };
    let tie = Tie {
        credit: held.credit + minutes,
        ..held
    };
    goodwill_covers(
        &state.config,
        person.nature.give_goodwill_per_mille,
        tie,
        close,
    )
}

/// Whether `id` knows that `person` has died.
pub(crate) fn knows_dead(state: &ValleyState, id: usize, person: usize) -> bool {
    (state.dead.iter()).any(|d| d.person == person && d.known_since(id).is_some())
}

/// Everyone who is there sees that `id` has died.
pub(crate) fn dies(state: &mut ValleyState, id: usize, partner: Option<usize>, minute: Minute) {
    let at = state.foragers[id].position;
    let known_to = state
        .foragers
        .iter()
        .filter(|p| p.alive && distance(p.position, at).0 <= SEEN_CM)
        .map(|p| (p.id, minute))
        .collect();
    state.dead.push(Dead {
        person: id,
        died: minute,
        partner,
        at,
        known_to,
        carrier: None,
        site: None,
        way: None,
        worked: 0,
        hands: Vec::new(),
        wood: Kg::ZERO,
        gifts: Vec::new(),
        stood: Vec::new(),
        gave_up: Vec::new(),
        buried: None,
    });
}

/// `id` sees the dead and the graves around them, and tells those of their camp of the ones they
/// know. A body they carried lies where they are now.
pub(crate) fn look_and_tell(state: &mut ValleyState, id: usize, minute: Minute) {
    let ValleyState {
        dead,
        foragers,
        config,
        ..
    } = state;
    let person = &foragers[id];
    let talk = config.talk_radius_cm;
    for d in dead.iter_mut() {
        if d.carrier == Some(id) {
            (d.carrier, d.at) = (None, person.position);
        }
        if d.known_since(id).is_none() {
            if distance(d.at, person.position).0 > SEEN_CM {
                continue;
            }
            d.known_to.push((id, minute));
        }
        let hears = |p: &&Forager| {
            p.alive
                && (p.hearth == person.hearth
                    || (p.group_id.is_some() && p.group_id == person.group_id))
                && distance(p.position, person.position).0 <= talk.0
        };
        for other in foragers.iter().filter(hears) {
            if d.known_since(other.id).is_none() {
                d.known_to.push((other.id, minute));
            }
        }
    }
}

/// Whether a grave at `p` leaves room to the others and to where people live.
fn clear(state: &ValleyState, p: PointCm) -> bool {
    let room = i64::from(GRAVE_ROOM_CM - 10);
    let away = i64::from(state.config.grave_away_cm.0) * 9 / 10;
    let far = |a: PointCm, cm: i64| distance_sq(a, p) as i64 >= cm * cm;
    let limit = state.config.valley_size_cm.0 - GRAVE_ROOM_CM;
    p.x.0.min(p.y.0) >= GRAVE_ROOM_CM
        && p.x.0.max(p.y.0) <= limit
        && state
            .foragers
            .iter()
            .all(|o| !o.alive || far(o.hearth, away))
        && state
            .dead
            .iter()
            .all(|d| d.site.is_none_or(|site| far(site, room)))
        && circle_walkable(&state.nav.mesh, p, Cm(GRAVE_ROOM_CM / 2))
        && state.layout.places.is_clear(p, GRAVE_ROOM_CM / 2)
}

/// The nearest to `from` of the spots `away` from `middle` with room for a grave.
fn spot_round(state: &ValleyState, middle: PointCm, away: i32, from: PointCm) -> Option<PointCm> {
    let slant = away * 71 / 100;
    [
        (away, 0),
        (0, away),
        (-away, 0),
        (0, -away),
        (slant, slant),
        (-slant, slant),
        (-slant, -slant),
        (slant, -slant),
    ]
    .into_iter()
    .map(|(x, y)| PointCm::new(Cm(middle.x.0 + x), Cm(middle.y.0 + y)))
    .filter(|&p| clear(state, p))
    .min_by_key(|&p| distance_sq(p, from))
}

/// Where `id` would bury `dead`: beside a grave they know, or a short way off from where people
/// live, or where the body lies.
fn site_of(state: &ValleyState, id: usize, dead: &Dead) -> PointCm {
    let grave = |d: &&Dead| {
        d.buried.is_some()
            && d.known_since(id).is_some()
            && distance(d.at, dead.at).0 <= TO_OTHERS_CM
    };
    let beside = state
        .dead
        .iter()
        .filter(grave)
        .min_by_key(|d| (distance_sq(d.at, dead.at), d.person))
        .and_then(|d| spot_round(state, d.at, GRAVE_ROOM_CM, dead.at));
    if let Some(site) = beside {
        return site;
    }
    let away = state.config.grave_away_cm.0;
    let nearest = state
        .foragers
        .iter()
        .filter(|p| p.alive)
        .map(|p| p.hearth)
        .min_by_key(|&h| (distance_sq(h, dead.at), h.x.0, h.y.0));
    match nearest {
        Some(hearth) if distance(hearth, dead.at).0 < away => [away, away * 3 / 2, away * 2]
            .into_iter()
            .find_map(|away| spot_round(state, hearth, away, dead.at))
            .unwrap_or(dead.at),
        _ => dead.at,
    }
}

/// Branches `id` could lay over a body and still have a fire tonight.
fn spare_branches(state: &ValleyState, id: usize) -> i32 {
    let person = &state.foragers[id];
    person.wood.0 - person.trip_wood.0 - wood_for_tonight(&state.config, person).0
}

/// The way that takes `id` least work, and the minutes it takes.
fn way_of(state: &ValleyState, id: usize, dead: &Dead) -> (Way, i64) {
    let config = &state.config;
    let person = &state.foragers[id];
    let weight = state.foragers[dead.person].nature.weight_kg;
    let minutes = |way| {
        (dead.work(config, weight, way) - dead.worked).max(0) / pace(config, person, way).max(1)
    };
    if let Some(way) = dead.way {
        return (way, minutes(way));
    }
    let pit = (Way::Pit, minutes(Way::Pit));
    let near = distance(person.hearth, dead.at).0 <= config.body_near_cm.0;
    if !near || spare_branches(state, id) < config.grave_cover_wood.0 {
        return pit;
    }
    // They have to gather the wood again.
    let wood =
        i64::from(config.grave_cover_wood.0) * 60 / i64::from(person.skills.wood_rate.max(1));
    let cover = minutes(Way::Cover);
    if cover + wood < pit.1 {
        (Way::Cover, cover)
    } else {
        pit
    }
}

/// What `id` means to do next for the dead they know of, if anything.
pub(crate) fn duty_of(state: &ValleyState, id: usize, minute: Minute) -> Option<Duty> {
    let config = &state.config;
    let person = &state.foragers[id];
    if person.nature.work_per_mille.0 < 1_000 {
        return None;
    }
    let mut mine: Vec<&Dead> = state
        .dead
        .iter()
        .filter(|d| d.known_since(id).is_some() && !d.gave_up.contains(&id))
        .collect();
    mine.sort_by_key(|d| (distance_sq(d.at, person.position), d.person));
    let duty = |at: PointCm, there: ActionReason, going: ActionReason| {
        let walk = person.position != at;
        Duty {
            at,
            reason: if walk { going } else { there },
            walk,
        }
    };
    let bury = mine.iter().filter(|d| d.buried.is_none()).find_map(|d| {
        let (way, minutes) = way_of(state, id, d);
        // Nobody wants to live beside a body.
        let bothers = distance(person.hearth, d.at).0 <= config.body_near_cm.0
            && i64::from(config.body_minutes_per_day) * i64::from(config.home_outlook_days)
                > minutes;
        if !bothers && !cares(state, id, d, minutes) {
            return None;
        }
        let site = d.site.unwrap_or_else(|| site_of(state, id, d));
        let going = ActionReason::GoingToBuryTheDead;
        if d.at != site && d.carrier.is_none() {
            let lift = duty(d.at, ActionReason::CarryingTheDead, going);
            return Some(if lift.walk {
                lift
            } else {
                Duty {
                    at: site,
                    walk: true,
                    ..lift
                }
            });
        }
        let work = match way {
            Way::Pit => ActionReason::DiggingAGrave,
            Way::Cover => ActionReason::CoveringTheDead,
        };
        Some(duty(site, work, going))
    });
    bury.or_else(|| {
        let days = i64::from(config.mourning_days) * MINUTES_PER_DAY;
        mine.iter()
            .filter(|d| {
                d.buried.is_some_and(|m| minute.0 - m.0 < days)
                    && config.graveside_minutes > 0
                    && !d.stood.contains(&id)
                    && cares(state, id, d, i64::from(config.graveside_minutes))
            })
            .map(|d| {
                duty(
                    d.at,
                    ActionReason::StandingAtAGrave,
                    ActionReason::GoingToAGrave,
                )
            })
            .next()
    })
}

/// Whether `id` keeps to themselves because someone close to them died not long ago.
pub fn mourns(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let days = i64::from(state.config.mourning_days) * MINUTES_PER_DAY;
    state.dead.iter().any(|d| {
        d.known_since(id).is_some_and(|m| minute.0 - m.0 < days) && cares(state, id, d, DAY_OF_WORK)
    })
}

/// How many of the dead that `id` knows of lie unburied so near `place` that it is bad to live there.
pub(crate) fn bodies_near(state: &ValleyState, id: usize, place: PointCm) -> i64 {
    let near = |d: &&Dead| {
        d.buried.is_none()
            && d.known_since(id).is_some()
            && distance(d.at, place).0 <= state.config.body_near_cm.0
    };
    state.dead.iter().filter(near).count() as i64
}

/// `id` takes up the body where they stand, to carry it to `site`.
pub(crate) fn take_up_the_dead(state: &mut ValleyState, id: usize, site: PointCm) {
    let at = state.foragers[id].position;
    let lies = |d: &&mut Dead| d.buried.is_none() && d.carrier.is_none() && d.at == at;
    if let Some(d) = state.dead.iter_mut().find(lies) {
        (d.carrier, d.site) = (Some(id), Some(site));
    }
}

/// `id` found no way to the body or the grave at `at`.
pub(crate) fn give_up(state: &mut ValleyState, id: usize, at: PointCm) {
    for d in &mut state.dead {
        if (d.at == at || d.site == Some(at)) && !d.gave_up.contains(&id) {
            d.gave_up.push(id);
        }
    }
}

/// The body that is being buried where `id` stands.
fn beside(state: &ValleyState, id: usize) -> Option<usize> {
    let at = state.foragers[id].position;
    let here = |d: &Dead| d.buried.is_none() && d.carrier.is_none() && d.at == at;
    state.dead.iter().position(here)
}

/// `id` sets to work on the grave where they stand. Returns the minutes until they look up.
pub(crate) fn begin_grave(state: &mut ValleyState, id: usize) -> i64 {
    let Some(i) = beside(state, id) else {
        return 1;
    };
    let (way, minutes) = way_of(state, id, &state.dead[i]);
    if state.dead[i].way.is_none() {
        if way == Way::Cover {
            let wood = state.config.grave_cover_wood;
            state.foragers[id].wood.0 -= wood.0;
            state.totals.left_wood += i64::from(wood.0);
            state.dead[i].wood = wood;
        }
        let dead = &mut state.dead[i];
        (dead.way, dead.site) = (Some(way), Some(dead.at));
    }
    minutes.clamp(1, SPELL_MINUTES)
}

/// `id` worked on the grave where they stand, or stood at it. Returns those to tell that it is done.
pub(crate) fn work_at_grave(
    state: &mut ValleyState,
    id: usize,
    task: &TaskRecord,
    elapsed: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> Vec<usize> {
    if task.reason == ActionReason::StandingAtAGrave {
        let at = state.foragers[id].position;
        let here = |d: &&mut Dead| d.buried.is_some() && d.at == at && !d.stood.contains(&id);
        state
            .dead
            .iter_mut()
            .filter(here)
            .for_each(|d| d.stood.push(id));
        return Vec::new();
    }
    let Some(i) = beside(state, id) else {
        return Vec::new();
    };
    let Some(way) = state.dead[i].way else {
        return Vec::new();
    };
    let person = &state.foragers[id];
    let done = elapsed * pace(&state.config, person, way);
    let weight = state.foragers[state.dead[i].person].nature.weight_kg;
    let dead = &mut state.dead[i];
    dead.worked += done;
    match dead.hands.iter_mut().find(|h| h.0 == id) {
        Some(hand) => hand.1 += elapsed,
        None => dead.hands.push((id, elapsed)),
    }
    if dead.worked < dead.work(&state.config, weight, way) {
        return Vec::new();
    }
    let by: Vec<usize> = dead.hands.iter().map(|h| h.0).collect();
    let at = dead.at;
    let there: Vec<usize> = state
        .foragers
        .iter()
        .filter(|p| p.alive && distance(p.position, at).0 <= SEEN_CM)
        .map(|p| p.id)
        .collect();
    for &giver in &there {
        lay_in(state, giver, i);
    }
    let dead = &mut state.dead[i];
    dead.buried = Some(minute);
    events.push(ValleyEvent::Buried(BuriedEvent {
        minute,
        person: dead.person,
        by: by.clone(),
        way,
        gifts: dead.gifts.clone(),
    }));
    let digs = |t: &TaskRecord| t.reason.is_burial();
    by.into_iter()
        .filter(|&other| {
            let p = &state.foragers[other];
            other != id && p.alive && p.position == at && p.task.as_ref().is_some_and(digs)
        })
        .collect()
}

/// `giver` lays something of their own in the grave, if they would have given that much.
fn lay_in(state: &mut ValleyState, giver: usize, i: usize) {
    let config = &state.config;
    let person = &state.foragers[giver];
    if person.nature.work_per_mille.0 < 1_000 {
        return;
    }
    let worked = state.dead[i].hands.iter().find(|h| h.0 == giver);
    let worked = worked.map_or(0, |h| h.1);
    // An antler is worth the work it saves the next time they dig, an axe that of making one.
    let bare = i64::from(config.grave_bare_hands_per_mille.0);
    let antler = i64::from(config.grave_minutes) * (bare - 1_000) / 1_000;
    let gives = |worth: i64| cares(state, giver, &state.dead[i], worked + worth);
    let gift = if antlers(person) > 0 && gives(antler) {
        Offering::Antler
    } else if let Some(axe) = person.spare_axe.filter(|_| !person.promised)
        && gives(axe_minutes(config, person, &axe))
    {
        Offering::Axe(axe)
    } else {
        return;
    };
    let person = &mut state.foragers[giver];
    match gift {
        Offering::Antler => {
            let hunting = &mut person.hunting;
            let from = if hunting.kept.antlers > 0 {
                &mut hunting.kept
            } else {
                &mut hunting.bag
            };
            from.antlers -= 1;
        }
        Offering::Axe(_) => person.spare_axe = None,
    }
    state.dead[i].gifts.push((giver, gift));
}

fn axe_minutes(config: &ValleyConfig, person: &Forager, axe: &Axe) -> i64 {
    let skill = person.skills.proficiency[axe.technique];
    crate::axes::make_seconds(config, axe.technique, skill) / 60
}

/// Antlers that lie in graves.
pub(crate) fn antlers_in_graves(state: &ValleyState) -> i64 {
    let gifts = state.dead.iter().flat_map(|d| &d.gifts);
    gifts.filter(|g| g.1 == Offering::Antler).count() as i64
}

/// What is wrong with the records of the dead.
pub(crate) fn faults(state: &ValleyState) -> Vec<String> {
    let mut faults = Vec::new();
    for (i, d) in state.dead.iter().enumerate() {
        if state.foragers[d.person].alive {
            faults.push(format!("{} is alive and among the dead", d.person));
        }
        if state.dead[..i].iter().any(|other| other.person == d.person) {
            faults.push(format!("{} died twice", d.person));
        }
        if d.buried.is_some() && (d.hands.is_empty() || d.site != Some(d.at)) {
            faults.push(format!("nobody buried {}", d.person));
        }
        if d.carrier.is_some_and(|c| !state.foragers[c].alive) {
            faults.push(format!("the dead carry {}", d.person));
        }
    }
    faults
}

pub(crate) fn digest(state: &ValleyState, write: &mut impl FnMut(i64)) {
    for d in &state.dead {
        for v in [d.person as i64, d.died.0, d.worked, i64::from(d.wood.0)] {
            write(v);
        }
        write(i64::from(d.at.x.0));
        write(i64::from(d.at.y.0));
        write(d.buried.map_or(-1, |m| m.0));
        write(d.carrier.map_or(-1, |c| c as i64));
        for (id, minutes) in &d.hands {
            write(*id as i64);
            write(*minutes);
        }
        write(d.known_to.len() as i64);
        write(d.gifts.len() as i64);
        write(d.stood.len() as i64);
    }
}
