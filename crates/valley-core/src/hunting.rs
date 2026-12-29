//! What people know of the deer around them, and how they get near enough to throw. They cross the
//! tracks of deer and wait hidden beside them, or see deer or hares and creep up. An animal they
//! hit they follow by its blood and tracks. What each hunt has cost and brought tells them whether
//! to go again.

use std::sync::Arc;

use crate::calendar::is_daylight;
use crate::carcass::Remains;
use crate::cord::hands_full;
use crate::deer::{Doing, Species, walk_past_quietly};
use crate::deer_land::DeerLand;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::forager::food_per_hour;
use crate::geometry::{distance, distance_sq};
use crate::hares::{self, SITS_CM, away_from_line, between, hash};
use crate::lore::{How, ONE, Skill, learn, wonder};
use crate::rng::{RngStream, StreamKind};
use crate::routes::Route;
use crate::routes::walkable_triangle;
use crate::shots::{Mark, Missile, Part, plants_ahead};
use crate::tasks::{ActionReason, TaskKind};
use crate::units::{Cm, MINUTES_PER_DAY, Minute, PerMille, PointCm};

/// How far people make out a deer in the open, and a hare that moves or sits.
const SEE_DEER_CM: i64 = 15_000;
const SEE_HARE_CM: i64 = 4_000;
/// How far off they still know the one they are after.
const KNOWN_HARE_CM: i64 = 10_000;
/// How far they look for a spear they threw.
const FETCH_CM: i64 = 15_000;
/// Hiding places they keep in mind, how long tracks tell them anything, and how far from the way
/// of the deer they hide.
const MAX_SIGHTS: usize = 8;
const SIGHT_MINUTES: i64 = MINUTES_PER_DAY;
const BESIDE_CM: i64 = 600;
const BESIDE_WITH_A_BOW_CM: i64 = 900;
/// How long they wait at one place, and how long before they try it again.
pub(crate) const WAITS_MINUTES: i64 = 180;
/// How much slower somebody creeps than they walk.
const CREEPS: i64 = 3;
/// How far they follow a trail before they look about, for how long it can be read, and how often
/// they look for it in vain.
const TRAIL_LEG_CM: i64 = 9_000;
const TRAIL_MINUTES: i64 = MINUTES_PER_DAY;
const MOST_MISSES: i32 = 3;
/// How near people have to be to talk and to look at each other's things.
pub(crate) const TALK_CM: i32 = 3_000;
/// How near home somebody still is who has just heard where the others of the camp went.
const TOLD_CM: i32 = 30_000;
/// How far behind the ground of the deer somebody goes who drives them.
const BEHIND_CM: i64 = 5_000;
/// How far to the side of the deer they go round.
const ROUND_CM: i64 = 15_000;
/// They see a carcass from here.
const FINDS_CM: i32 = 1_500;
/// What people expect of hunting before they have tried it: as much as from fishing, held as if
/// they had seen it over so many hours.
const HOPED_KCAL_PER_HOUR: i64 = 550;
const HOPED_HOURS: i64 = 40;
/// How much of what they have seen still counts after a day.
const REMEMBERS: (i64, i64) = (119, 120);

/// The trail of an animal somebody has hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trail {
    pub deer: u32,
    pub part: Part,
    /// The second of the hit.
    pub hit: i64,
    /// How far they have read it: the second at which the animal went by there, and where that is.
    pub upto: i64,
    pub at: PointCm,
    /// What they make for now.
    pub next: Option<(i64, PointCm)>,
    /// They have lost it here and look for it.
    pub lost: bool,
    /// Times they lost it and found nothing.
    pub misses: i32,
}

impl Trail {
    pub fn new(deer: u32, part: Part, cs: i64, at: PointCm) -> Self {
        Self {
            deer,
            part,
            hit: cs.div_euclid(100),
            upto: cs.div_euclid(100),
            at,
            next: None,
            lost: false,
            misses: 0,
        }
    }
}

/// A place to hide beside a way on which somebody has seen the tracks of deer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sight {
    pub at: PointCm,
    pub way: (u16, u16),
    /// When deer last went by, and how often in the day before somebody looked.
    pub minute: Minute,
    pub times: i64,
    /// When they last waited here in vain.
    pub sat: Option<Minute>,
}

/// What some way of hunting has cost somebody and brought them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ledger {
    pub minutes: i64,
    pub kcal: i64,
}

impl Ledger {
    /// The food in an hour that they expect, for somebody who hopes for `hope` of the usual.
    pub fn expected(self, hope: PerMille) -> i64 {
        let hoped = i64::from(hope.0) * HOPED_KCAL_PER_HOUR * HOPED_HOURS / 1_000;
        (self.kcal + hoped) * 60 / (self.minutes + HOPED_HOURS * 60)
    }
}

/// The ways of hunting that people keep apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Alone,
    Together,
    Hares,
}

/// What somebody has seen and done as a hunter, and the hunt they are on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hunting {
    pub trail: Option<Trail>,
    /// The hare they saw on their last walk.
    pub saw: Option<(Minute, u32)>,
    pub sights: Vec<Sight>,
    pub ledgers: [Ledger; 3],
    /// The same for hunting with a bow.
    pub with_bow: [Ledger; 3],
    /// Since when they have been out hunting.
    pub out: Option<Minute>,
    /// Minutes they have waited where they are.
    pub waited: i64,
    /// Places they could not get to today.
    pub gave_up: Vec<PointCm>,
    /// Who hunts with them, and who did when they last hit a deer.
    pub with: Option<usize>,
    pub hit_with: Option<usize>,
    /// Where they go to drive deer towards the other.
    pub legs: Vec<PointCm>,
    /// What they carry of deer besides meat, and what they have at home.
    pub bag: Remains,
    pub kept: Remains,
    /// Whether they cut meat off a deer and have not been home with it yet.
    pub brings_meat: bool,
}

impl Hunting {
    pub fn ledger(&mut self, missile: Missile, way: Way) -> &mut Ledger {
        match missile {
            Missile::Spear => &mut self.ledgers[way as usize],
            Missile::Arrow => &mut self.with_bow[way as usize],
        }
    }

    /// The food in an hour that somebody with so much hope expects of a way of hunting.
    pub(crate) fn expects(&self, missile: Missile, way: Way, hope: PerMille) -> i64 {
        let ledgers = match missile {
            Missile::Spear => &self.ledgers,
            Missile::Arrow => &self.with_bow,
        };
        ledgers[way as usize].expected(hope)
    }

    /// The way of hunting that a piece of work belongs to.
    fn way_of(&self, reason: ActionReason) -> Way {
        if matches!(
            reason,
            ActionReason::StalkingAHare | ActionReason::PickingUpAHare
        ) {
            Way::Hares
        } else if self.with.is_some() {
            Way::Together
        } else {
            Way::Alone
        }
    }
}

/// Something worth telling about hunting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HuntEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub news: HuntNews,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HuntNews {
    MadeASpear,
    MadeABow,
    MadeAnArrow,
    BrokeABow,
    /// A deer they hit has died, at once or after running off.
    Killed {
        species: Species,
        female: bool,
        missile: Missile,
        at: PointCm,
        /// Who hunted with them.
        with: Option<usize>,
    },
    /// They have come upon the deer they hit, dead.
    FoundADeer,
    LostTheTrail,
    /// They have cut meat off a deer.
    CutMeat {
        kcal: i64,
    },
}

/// What somebody with a spear sees and has in mind, for them to decide by.
#[derive(Debug, Clone, Default)]
pub struct HuntSeen {
    /// They can throw at this animal within the minute.
    pub can_throw: bool,
    /// The nearest animal in sight that has not taken fright, and where it is.
    pub game: Option<(Mark, PointCm)>,
    /// A spear or an arrow of theirs that lies close by.
    pub lying: Option<(PointCm, Missile)>,
    /// Where the trail they follow goes on.
    pub trail: Option<PointCm>,
    pub carcass: Option<CarcassSeen>,
    /// A hare they hit and have not picked up.
    pub hare: Option<PointCm>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarcassSeen {
    pub at: PointCm,
    pub kcal: i64,
}

/// A group of deer that somebody came near, and the second they first did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Met {
    pub herd: u32,
    pub second: i64,
    pub fled: bool,
}

/// How somebody goes about not being noticed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Quiet {
    Looking,
    Creeping,
    Hidden,
}

impl Quiet {
    pub(crate) const fn of(reason: ActionReason) -> Option<Self> {
        match reason {
            ActionReason::LookingForDeer
            | ActionReason::GoingToWaitForDeer
            | ActionReason::FollowingATrail => Some(Self::Looking),
            ActionReason::StalkingDeer | ActionReason::StalkingAHare => Some(Self::Creeping),
            ActionReason::WaitingForDeer | ActionReason::SearchingForATrail => Some(Self::Hidden),
            _ => None,
        }
    }

    /// At what part of the usual distance animals notice them, in thousandths. It is the same for
    /// one group and one person for two hours: the wind, the light and the ground decide it, and
    /// how well the person hunts.
    fn hush(self, seed: u32, id: usize, skill: i32, herd: u32, minute: Minute) -> i64 {
        let (low, high) = match self {
            Self::Looking => (500, 1_000),
            Self::Creeping => (50, 1_000),
            Self::Hidden => (40, 400),
        };
        let kind = StreamKind::Stalk {
            minute: Minute(minute.0.div_euclid(120) * 4_096 + i64::from(herd % 4_096)),
            forager_id: id as u32,
        };
        let usual = i64::from(low + RngStream::for_substream(seed, kind).int(high - low));
        (usual * 100 / i64::from(skill.max(1))).min(1_000)
    }
}

/// Whether somebody could go hunting now.
fn is_armed(state: &ValleyState, id: usize) -> bool {
    let p = &state.foragers[id];
    p.knows(Skill::Hunting) && p.is_armed() && p.nature.work_per_mille.0 >= 1_000
}

/// The first animal that somebody would throw at within a minute, and the hundredth of a second:
/// when it is close enough, or while it still can be hit if it is leaving.
pub(crate) fn aim(state: &ValleyState, id: usize, minute: Minute) -> Option<(Mark, i64)> {
    if !is_armed(state, id) {
        return None;
    }
    let here = state.foragers[id].position;
    let (good, most) = state.foragers[id].hunts_with().reach();
    let (start, end) = (minute.0 * 6_000 + 150, minute.0 * 6_000 + 5_000);
    let far = |p: PointCm| i64::from(distance(p, here).0);
    let second = minute.0 * 60;
    let s0 = start.div_euclid(100);
    let s1 = end.div_euclid(100) + 1;

    enum Target<'a> {
        Still(Mark, Option<PointCm>),
        Deer(Mark, &'a crate::deer::Deer, &'a crate::deer::Herd),
        Hare(Mark, &'a hares::Hare),
    }

    let mut targets: Vec<Target<'_>> = Vec::new();
    for herd in state.deer.herds_near(here, 12_000, (second, second)) {
        if far(state.deer.centre(herd, second)) < 12_000 {
            for &m in &herd.members {
                let Some(body) = state.deer.get(m) else {
                    continue;
                };
                if let Some(pose) = state.deer.constant_pose_in(herd, body, start, end) {
                    let pt = (pose.doing != Doing::Dead).then_some(pose.point);
                    targets.push(Target::Still(Mark::Deer(m), pt));
                } else {
                    targets.push(Target::Deer(Mark::Deer(m), body, herd));
                }
            }
        }
    }
    let hares = &state.hares;
    for (hare, pose) in hares.poses_near(&state.config, second, here, 2 * most) {
        if far(pose.point) < 2 * most {
            if let Some(const_pose) = hares.constant_pose_in(&state.config, hare, s0, s1) {
                let runs = const_pose.doing == hares::Doing::Running;
                let pt =
                    (!runs && const_pose.doing != hares::Doing::Caught).then_some(const_pose.point);
                targets.push(Target::Still(Mark::Hare(hare.id), pt));
            } else {
                targets.push(Target::Hare(Mark::Hare(hare.id), hare));
            }
        }
    }
    if targets.is_empty() {
        return None;
    }

    let mut moving: Vec<(usize, i64)> = Vec::new();
    for (i, target) in targets.iter().enumerate() {
        let (mark, pt, is_moving) = match *target {
            Target::Still(mark, pt) => (mark, pt, false),
            Target::Deer(mark, body, herd) => {
                let pose = state.deer.pose_cs_in_herd(herd, body, start);
                (
                    mark,
                    (pose.doing != Doing::Dead).then_some(pose.point),
                    true,
                )
            }
            Target::Hare(mark, hare) => {
                let pose = state.hares.pose_cs(&state.config, hare, start);
                let runs = pose.doing == hares::Doing::Running;
                (
                    mark,
                    (!runs && pose.doing != hares::Doing::Caught).then_some(pose.point),
                    true,
                )
            }
        };
        let mut before = i64::MAX;
        if let Some(p) = pt {
            let now = far(p);
            before = now;
            if now <= good
                && plants_ahead(state, here, p)
                    .iter()
                    .all(|plant| plant.2 < 150)
            {
                return Some((mark, start));
            }
        }
        if is_moving {
            moving.push((i, before));
        }
    }
    if moving.is_empty() {
        return None;
    }

    for cs in (start + 50..=end).step_by(50) {
        for &mut (idx, ref mut before) in &mut moving {
            let (mark, pt) = match targets[idx] {
                Target::Deer(mark, body, herd) => {
                    let pose = state.deer.pose_cs_in_herd(herd, body, cs);
                    (mark, (pose.doing != Doing::Dead).then_some(pose.point))
                }
                Target::Hare(mark, hare) => {
                    let pose = state.hares.pose_cs(&state.config, hare, cs);
                    let runs = pose.doing == hares::Doing::Running;
                    (
                        mark,
                        (!runs && pose.doing != hares::Doing::Caught).then_some(pose.point),
                    )
                }
                Target::Still(_, _) => unreachable!(),
            };
            let Some(p) = pt else { continue };
            let now = far(p);
            let leaves = *before <= most && now > *before;
            *before = now;
            if (now <= good || (leaves && now <= most))
                && plants_ahead(state, here, p)
                    .iter()
                    .all(|plant| plant.2 < 150)
            {
                return Some((mark, cs));
            }
        }
    }
    None
}

/// The nearest animal in sight that is not running from somebody.
fn game(state: &ValleyState, id: usize, minute: Minute) -> Option<(Mark, PointCm)> {
    let here = state.foragers[id].position;
    let second = minute.0 * 60;
    let far = |p: PointCm| i64::from(distance(p, here).0);
    let mut seen: Option<(i64, Mark, PointCm)> = None;
    let mut see = |far: i64, mark: Mark, p: PointCm| {
        if seen.is_none_or(|s| far < s.0) {
            seen = Some((far, mark, p));
        }
    };
    let deer = &state.deer;
    let saw = state.foragers[id].hunting.saw;
    for herd in deer.herds_near(here, SEE_DEER_CM, (second, second)) {
        let centre = deer.centre(herd, second);
        let away = far(centre);
        if away > SEE_DEER_CM
            || !herd.is_calm(&deer.land, second)
            || away
                > SEE_DEER_CM * deer.land.noticed_from(herd.species, centre, here, 0)
                    / herd.species.flight_cm()
        {
            continue;
        }
        for &m in &herd.members {
            let body = deer.get(m).expect("a member that lives");
            let pose = deer.pose(body, second);
            if pose.doing != Doing::Dead && body.hides.is_none() {
                see(far(pose.point), Mark::Deer(m), pose.point);
            }
        }
    }
    let hares = &state.hares;
    for (hare, pose) in hares.poses_near(&state.config, second, here, KNOWN_HARE_CM) {
        let reach = match pose.doing {
            hares::Doing::Feeding | hares::Doing::Hopping => SEE_HARE_CM,
            hares::Doing::Resting => SITS_CM,
            hares::Doing::Running | hares::Doing::Caught => continue,
        };
        let knows = saw.is_some_and(|s| {
            s.1 == hare.id && minute.0 - s.0.0 <= 3 && far(pose.point) <= KNOWN_HARE_CM
        });
        if knows || far(pose.point) <= reach {
            see(far(pose.point), Mark::Hare(hare.id), pose.point);
        }
    }
    seen.map(|s| (s.1, s.2))
}

/// How far along a trail somebody goes next, and when the animal went by there: as far as they see
/// ground that they can walk on.
fn trail_ahead(state: &ValleyState, id: usize, minute: Minute) -> Option<(i64, PointCm)> {
    let person = &state.foragers[id];
    let trail = person.hunting.trail?;
    let knowledge = Some(person.memory.knowledge.as_ref());
    let far = |p: PointCm| i64::from(distance(p, trail.at).0);
    let mut leg: Option<(i64, PointCm)> = None;
    // Whether that is far enough.
    let mut goes_by = |step: (i64, PointCm)| {
        let known =
            leg.is_none() || walkable_triangle(&state.nav.mesh, knowledge, step.1).is_some();
        if known {
            leg = Some(step);
        }
        far(step.1) >= TRAIL_LEG_CM
    };
    if let Some(c) = state.carcasses.list.iter().find(|c| c.deer == trail.deer) {
        let ahead = c.trail.iter().filter(|s| s.0 > trail.upto);
        let end = std::iter::once((trail.upto + 1, c.at));
        for step in ahead.copied().chain(end) {
            if goes_by(step) {
                break;
            }
        }
        return leg;
    }
    let deer = state.deer.get(trail.deer)?;
    let now = minute.0 * 60;
    let mut second = trail.upto;
    while second < now {
        second = (second + 5).min(now);
        let p = state.deer.pose(deer, second).point;
        if far(p) > 300 && goes_by((second, p)) {
            break;
        }
    }
    leg
}

/// What somebody who hunts, or who knows of a dead deer, has to decide by.
pub fn hunt_seen(state: &ValleyState, id: usize, minute: Minute) -> Option<HuntSeen> {
    let p = &state.foragers[id];
    if p.nature.work_per_mille.0 < 1_000 {
        return None;
    }
    let here = p.position;
    let known = |c: &&crate::carcass::Carcass| c.left.0 > 0 && c.known_to.contains(&id);
    let carcass = state
        .carcasses
        .list
        .iter()
        .filter(known)
        .filter(|c| !p.hunting.gave_up.contains(&c.at))
        .min_by_key(|c| (distance_sq(c.at, here), c.deer))
        .map(|c| CarcassSeen {
            at: c.at,
            kcal: i64::from(c.left.0),
        });
    // What fell into the water, or where they know no way, is left there.
    let knowledge = Some(p.memory.knowledge.as_ref());
    let reached = |q: PointCm| walkable_triangle(&state.nav.mesh, knowledge, q).is_some();
    let nearest = |points: &mut dyn Iterator<Item = PointCm>| {
        points
            .filter(|q| !p.hunting.gave_up.contains(q))
            .filter(|&q| distance_sq(q, here) <= (FETCH_CM * FETCH_CM) as u64)
            .filter(|&q| reached(q))
            .min_by_key(|&q| (distance_sq(q, here), q.x, q.y))
    };
    let arms = &state.arms;
    let theirs = |l: &&crate::weapons::Lying| l.owner == id && !l.hidden;
    let lying = nearest(&mut arms.lying.iter().filter(theirs).map(|l| l.stand)).and_then(|at| {
        let l = arms.lying.iter().filter(theirs).find(|l| l.stand == at)?;
        Some((at, l.missile))
    });
    let hare = nearest(&mut arms.hares.iter().filter(|h| h.owner == id).map(|h| h.at));
    let mut seen = HuntSeen {
        carcass,
        lying,
        hare,
        ..HuntSeen::default()
    };
    if let Some(trail) = &p.hunting.trail {
        seen.trail = if distance(trail.at, here).0 > 1_000 && trail.next.is_none() {
            Some(trail.at)
        } else {
            trail_ahead(state, id, minute).map(|t| t.1)
        }
        .filter(|q| !p.hunting.gave_up.contains(q));
    }
    // Nobody hunts in the dark.
    if is_armed(state, id) && is_daylight(&state.config, minute) {
        seen.can_throw = aim(state, id, minute).is_some();
        seen.game = game(state, id, minute);
    }
    let nothing = seen.carcass.is_none() && lying.is_none() && hare.is_none();
    (p.knows(Skill::Hunting) || !nothing).then_some(seen)
}

/// Where the line from `a` to `b` crosses that from `c` to `d`.
fn crossing(a: PointCm, b: PointCm, c: PointCm, d: PointCm) -> Option<PointCm> {
    let line = |p: PointCm, q: PointCm| {
        let (x, y) = (i64::from(q.x.0 - p.x.0), i64::from(q.y.0 - p.y.0));
        (x, y)
    };
    let ((rx, ry), (sx, sy), (qx, qy)) = (line(a, b), line(c, d), line(a, c));
    let whole = rx * sy - ry * sx;
    if whole == 0 {
        return None;
    }
    let (t, u) = (qx * sy - qy * sx, qx * ry - qy * rx);
    let (t, u, whole) = (t * whole.signum(), u * whole.signum(), whole.abs());
    let on = 0..=whole;
    if !on.contains(&t) || !on.contains(&u) {
        return None;
    }
    let at = |from: i32, along: i64| {
        from + (i128::from(along) * i128::from(t) / i128::from(whole)) as i32
    };
    Some(PointCm::new(Cm(at(a.x.0, rx)), Cm(at(a.y.0, ry))))
}

/// A place beside a way of the deer from `c` to `d`, near `p` on it: `off` cm to one side or, if that
/// is negative, to the other.
fn beside(land: &DeerLand, p: PointCm, c: PointCm, d: PointCm, off: i64) -> PointCm {
    let whole = i64::from(distance(c, d).0).max(1);
    let (x, y) = (i64::from(d.x.0 - c.x.0), i64::from(d.y.0 - c.y.0));
    let part = |v: i64| (v * off / whole) as i32;
    land.clear(PointCm::new(Cm(p.x.0 - part(y)), Cm(p.y.0 + part(x))))
}

/// Somebody who hunts notices where their way crosses the tracks of deer of the last day.
fn notice_tracks(state: &mut ValleyState, id: usize, minute: Minute, way: &[(PointCm, i64)]) {
    let land = Arc::clone(&state.deer.land);
    let person = &mut state.foragers[id];
    let far = match person.hunts_with() {
        Missile::Spear => BESIDE_CM,
        Missile::Arrow => BESIDE_WITH_A_BOW_CM,
    };
    let sights = &mut person.hunting.sights;
    sights.retain(|s| minute.0 - s.minute.0 < SIGHT_MINUTES);
    let (Some(&(first, _)), Some(&(last, _))) = (way.first(), way.last()) else {
        return;
    };
    let now = minute.0 * 60;
    let mut read: Vec<(u16, u16)> = Vec::new();
    let mut walk = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    for &(p, _) in way {
        walk[0] = walk[0].min(p.x.0);
        walk[1] = walk[1].min(p.y.0);
        walk[2] = walk[2].max(p.x.0);
        walk[3] = walk[3].max(p.y.0);
    }
    let walk_mid = between(first, last, 1, 2);
    let walk_bound = 2 * i64::from(distance(first, last).0) + 10_000;
    let pad = crate::deer::GROUND_RADIUS_CM;
    for herd in &state.deer.herds {
        if herd.roams.low.x.0 - pad > walk[2]
            || herd.roams.high.x.0 + pad < walk[0]
            || herd.roams.low.y.0 - pad > walk[3]
            || herd.roams.high.y.0 + pad < walk[1]
        {
            continue;
        }
        for (from, to, second) in herd.went(now - MINUTES_PER_DAY * 60, now) {
            let (c, d) = (land.node(from), land.node(to));
            if c.x.0.min(d.x.0) > walk[2]
                || c.x.0.max(d.x.0) < walk[0]
                || c.y.0.min(d.y.0) > walk[3]
                || c.y.0.max(d.y.0) < walk[1]
            {
                continue;
            }
            let (off, _, _) = away_from_line(walk_mid, c, d);
            if off > walk_bound {
                continue;
            }
            let Some(p) = way.windows(2).find_map(|w| crossing(w[0].0, w[1].0, c, d)) else {
                continue;
            };
            let pair = (from.min(to), from.max(to));
            let went = Minute(second.div_euclid(60));
            let sights = &mut state.foragers[id].hunting.sights;
            if let Some(s) = sights.iter_mut().find(|s| s.way == pair) {
                s.minute = s.minute.max(went);
                if !read.contains(&pair) {
                    read.push(pair);
                    s.times = 0;
                }
                s.times += 1;
                continue;
            }
            // Not on a ground: there the deer scatter.
            let on_a_ground = |n: u16| land.is_ground(n) && distance(land.node(n), p).0 < 3_000;
            if on_a_ground(from) || on_a_ground(to) {
                continue;
            }
            if sights.len() >= MAX_SIGHTS {
                let oldest = (0..sights.len()).min_by_key(|&i| sights[i].minute);
                sights.remove(oldest.expect("they have some"));
            }
            let off = if hash(id as u32, second, 41).is_multiple_of(2) {
                far
            } else {
                -far
            };
            read.push(pair);
            sights.push(Sight {
                times: 1,
                at: beside(&land, p, c, d, off),
                way: pair,
                minute: went,
                sat: None,
            });
        }
    }
}

/// The animals react to somebody who goes along `way`. Returns when a hunter who looks for deer
/// first sees some that have not seen them. Whoever has a spear may think of hunting them.
pub(crate) fn walk_among_deer(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    way: &[(PointCm, i64)],
    reason: ActionReason,
    events: &mut Vec<ValleyEvent>,
) -> Option<Minute> {
    let quiet = Quiet::of(reason);
    let seed = state.config.seed;
    let skill = state.foragers[id].skills.hunt_skill;
    let hush = |herd: u32| quiet.map_or(1_000, |q| q.hush(seed, id, skill, herd, minute));
    let met = walk_past_quietly(state, minute, way, &hush);
    let person = &state.foragers[id];
    if person.nature.work_per_mille.0 < 1_000 || !person.knows(Skill::Spear) {
        return None;
    }
    if !person.knows(Skill::Hunting) {
        if !met.is_empty() {
            wonder(state, id, Skill::Hunting, ONE, minute, events);
        }
        return None;
    }
    notice_tracks(state, id, minute, way);
    let looks = matches!(
        reason,
        ActionReason::LookingForDeer | ActionReason::GoingToWaitForDeer
    );
    let sees = met.iter().filter(|m| looks && !m.fled).map(|m| m.second);
    sees.min().map(|s| Minute(s.div_euclid(60)))
}

/// Makes a route as slow as creeping.
pub(crate) fn creep(route: &mut Route) {
    route.time_units = 0;
    for s in &mut route.segments {
        s.time_units *= CREEPS;
        route.time_units += s.time_units;
    }
    route.minutes = Minute(
        (route.time_units + crate::routes::TIME_UNITS_PER_MINUTE - 1)
            / crate::routes::TIME_UNITS_PER_MINUTE,
    );
}

/// The minute at which somebody who sits hidden from `minute` on gets something to throw at, or
/// `until`. Groups that notice them before leave.
pub(crate) fn watch(state: &mut ValleyState, id: usize, minute: Minute, until: Minute) -> Minute {
    let here = state.foragers[id].position;
    let armed = is_armed(state, id);
    let (good, _) = state.foragers[id].hunts_with().reach();
    let mut ends = until.0 * 60;
    let mut leave: Vec<(i64, u32)> = Vec::new();
    let whole = (minute.0 * 60, ends.max(minute.0 * 60));
    for herd in state.deer.herds_near(here, 8_000, whole) {
        let skill = state.foragers[id].skills.hunt_skill;
        let hush = Quiet::Hidden.hush(state.config.seed, id, skill, herd.id, minute);
        let flight_cm = herd.species.flight_cm();
        let members: Vec<&crate::deer::Deer> = herd
            .members
            .iter()
            .filter_map(|&m| state.deer.get(m))
            .collect();
        let mut cached_noticed: Option<(PointCm, i64)> = None;
        let mut second = minute.0 * 60;
        while second < ends {
            let centre = state.deer.centre(herd, second);
            let far = i64::from(distance(centre, here).0);
            if far > 8_000 {
                second += ((far - 8_000) / 300).max(5);
                continue;
            }
            let mut near = i64::MAX;
            for &body in &members {
                let pose = state.deer.pose_cs_in_herd(herd, body, second * 100);
                if pose.doing != Doing::Dead {
                    near = near.min(i64::from(distance(pose.point, here).0));
                }
            }
            if armed && near <= good {
                ends = second;
                break;
            }
            let least = near * 1_000 / hush;
            if least <= flight_cm && herd.is_calm(&state.deer.land, second) {
                let noticed = match cached_noticed {
                    Some((at, dist)) if at == centre => dist,
                    _ => {
                        let dist = state.deer.land.noticed_from(herd.species, centre, here, 0);
                        cached_noticed = Some((centre, dist));
                        dist
                    }
                };
                if least <= noticed {
                    leave.push((second, herd.id));
                    break;
                }
            }
            second += 2;
        }
    }
    for (second, herd) in leave.into_iter().filter(|l| l.0 < ends) {
        state.deer.take_fright(&state.config, herd, second, here);
    }
    Minute(ends.div_euclid(60).max(minute.0 + 1))
}

/// Whether somebody who walks for `reason` stops for a hare: they have a hand free and expect more
/// of it than of an hour's fishing.
pub(crate) fn looks_for_hares(
    state: &ValleyState,
    id: usize,
    minute: Minute,
    reason: ActionReason,
) -> bool {
    let person = &state.foragers[id];
    let hope = person.nature.expected_stock_per_mille;
    let hour = food_per_hour(&state.config, &person.skills, minute);
    is_armed(state, id)
        && person.knows(Skill::Hunting)
        && (!reason.is_hunting()
            || matches!(
                reason,
                ActionReason::LookingForDeer | ActionReason::GoingToWaitForDeer
            ))
        && !hands_full(&state.config, person)
        && person
            .hunting
            .expects(person.hunts_with(), Way::Hares, hope)
            >= i64::from(hour)
}

/// Somebody sees the dead deer that lie where they are. Whether there is one they did not know of.
pub(crate) fn notice_carcasses(state: &mut ValleyState, id: usize) -> bool {
    let person = &mut state.foragers[id];
    let mut news = false;
    for c in &mut state.carcasses.list {
        if distance(c.at, person.position).0 > FINDS_CM {
            continue;
        }
        if person.hunting.trail.is_some_and(|t| t.deer == c.deer) {
            person.hunting.trail = None;
        }
        if !c.known_to.contains(&id) {
            c.known_to.push(id);
            news = true;
        }
    }
    news
}

/// Somebody with a trail has got to the end of a piece of it, or has looked about for it.
pub(crate) fn read_trail(state: &mut ValleyState, id: usize, minute: Minute) -> Option<HuntNews> {
    let here = state.foragers[id].position;
    let trail = state.foragers[id].hunting.trail.as_mut()?;
    if minute.0 * 60 - trail.hit > TRAIL_MINUTES * 60 {
        state.foragers[id].hunting.trail = None;
        return Some(HuntNews::LostTheTrail);
    }
    if let Some((second, p)) = trail.next.filter(|n| distance(n.1, here).0 <= 500) {
        (trail.upto, trail.at, trail.next) = (second, p, None);
    } else if !trail.lost {
        trail.next = None;
        return None;
    }
    let deer = trail.deer;
    let by_blood = match trail.part {
        Part::Chest => 97,
        Part::Liver | Part::Haunch | Part::Neck | Part::Head => 90,
        Part::Shoulder | Part::Leg => 85,
        Part::Belly => 80,
    };
    let gone = state.deer.get(deer).is_none_or(|d| d.wound.is_none())
        && state.carcasses.list.iter().all(|c| c.deer != deer);
    let kind = StreamKind::Trail {
        minute,
        forager_id: id as u32,
    };
    let mut rng = RngStream::for_substream(state.config.seed, kind);
    let tracks_show = state.foragers[id].tracks_show();
    let skill = state.foragers[id].skills.hunt_skill.max(1) as u32;
    let loses = (100 - by_blood) * 100 / skill;
    let trail = state.foragers[id].hunting.trail.as_mut()?;
    trail.lost = rng.int(100) >= 100 - loses.min(100) && !tracks_show;
    trail.misses += i32::from(trail.lost);
    if gone || trail.misses > MOST_MISSES {
        state.foragers[id].hunting.trail = None;
        return Some(HuntNews::LostTheTrail);
    }
    None
}

/// Notes what somebody sets out to do, for the hunt they are on.
pub(crate) fn set_out(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    reason: ActionReason,
    target: Option<PointCm>,
) -> bool {
    if reason == ActionReason::FollowingATrail {
        let next = trail_ahead(state, id, minute).filter(|n| Some(n.1) == target);
        if let Some(t) = &mut state.foragers[id].hunting.trail {
            t.next = next;
        }
    }
    let hunting = &mut state.foragers[id].hunting;
    if reason.is_hunting() {
        let sets_out = hunting.out.is_none();
        hunting.out.get_or_insert(minute);
        let joins = matches!(
            reason,
            ActionReason::LookingForDeer | ActionReason::GoingToWaitForDeer
        );
        return sets_out && joins && join_a_hunter(state, id);
    } else if !matches!(
        reason,
        ActionReason::SeekingWater
            | ActionReason::FetchingWater
            | ActionReason::Drinking
            | ActionReason::DrinkingFromABucket
    ) {
        hunting.out = None;
        hunting.with = None;
        hunting.waited = 0;
        hunting.legs.clear();
    }
    false
}

/// Whoever leaves the camp says where they go. Somebody who sets out to hunt after another one of
/// their camp has gone to lie in wait drives the deer towards that one, if both expect at least as
/// much of that as of hunting alone: they go round behind the ground of the deer and through it.
fn join_a_hunter(state: &mut ValleyState, id: usize) -> bool {
    let rather = |p: &Forager| {
        let hope = p.nature.expected_stock_per_mille;
        let expects = |way: Way| p.hunting.expects(p.hunts_with(), way, hope);
        expects(Way::Together) >= expects(Way::Alone)
    };
    let me = &state.foragers[id];
    if distance(me.position, me.hearth).0 > TOLD_CM || !rather(me) {
        return false;
    }
    let land = &state.deer.land;
    let knowledge = Some(me.memory.knowledge.as_ref());
    let known = |p: &PointCm| walkable_triangle(&state.nav.mesh, knowledge, *p).is_some();
    // Where another one hides, and where the deer they wait for may be.
    let hides = |p: &Forager| {
        let task = p.task.as_ref()?;
        let at = match task.reason {
            ActionReason::WaitingForDeer => p.position,
            ActionReason::GoingToWaitForDeer => {
                let last = state.routes.get(&task.route_id?)?.segments.last()?;
                PointCm::new(Cm(last.x1), Cm(last.y1))
            }
            _ => return None,
        };
        let sight = p.hunting.sights.iter().find(|s| s.at == at)?;
        // Deer have more often gone from the ground that is farther from home.
        let far = |n: &u16| (land.is_ground(*n), distance_sq(land.node(*n), p.hearth));
        let ways = [sight.way.0, sight.way.1];
        Some((at, land.node(ways.into_iter().max_by_key(far)?)))
    };
    let found = state.foragers.iter().find_map(|p| {
        let free = p.id != id && p.alive && same_camp(p, me) && p.hunting.with.is_none();
        let (hide, ground) = hides(p).filter(|_| free && rather(p))?;
        let whole = i64::from(distance(hide, ground).0).max(1);
        let behind = [BEHIND_CM, BEHIND_CM / 2, 0].into_iter();
        let mut behind = behind.map(|far| land.clear(between(hide, ground, whole + far, whole)));
        let beyond = behind.find(known)?;
        // Well round the deer on one side or the other, if they know the ground there.
        let (x, y) = (ground.x.0 - hide.x.0, ground.y.0 - hide.y.0);
        let off = |v: i32, side: i64| (i64::from(v) * ROUND_CM * side / whole) as i32;
        let round = [1, -1].map(|side| {
            land.clear(PointCm::new(
                Cm(ground.x.0 - off(y, side)),
                Cm(ground.y.0 + off(x, side)),
            ))
        });
        let round = round.into_iter().find(known);
        let legs: Vec<PointCm> = round.into_iter().chain([beyond, hide]).collect();
        Some((p.id, legs))
    });
    let Some((other, legs)) = found else {
        return false;
    };
    let hunting = &mut state.foragers[id].hunting;
    (hunting.with, hunting.legs) = (Some(other), legs);
    state.foragers[other].hunting.with = Some(id);
    true
}

/// Counts what somebody has done of a hunt.
pub(crate) fn count_hunting(
    state: &mut ValleyState,
    id: usize,
    reason: ActionReason,
    minutes: i64,
    minute: Minute,
) {
    if !reason.is_hunting() {
        return;
    }
    let person = &mut state.foragers[id];
    let missile = person.hunts_with();
    let hunting = &mut person.hunting;
    let way = hunting.way_of(reason);
    hunting.ledger(missile, way).minutes += minutes;
    if reason == ActionReason::WaitingForDeer {
        hunting.waited += minutes;
        if hunting.waited >= WAITS_MINUTES {
            hunting.waited = 0;
            let here = state.foragers[id].position;
            let sights = &mut state.foragers[id].hunting.sights;
            if let Some(s) = sights.iter_mut().find(|s| s.at == here) {
                s.sat = Some(minute);
            }
        }
    }
}

/// At midnight what is long past counts for less, and people try again to get to places.
pub(crate) fn hunters_at_midnight(state: &mut ValleyState, minute: Minute) {
    for hunting in state.foragers.iter_mut().map(|p| &mut p.hunting) {
        hunting.gave_up.clear();
        hunting.trail = hunting
            .trail
            .filter(|t| minute.0 * 60 - t.hit <= TRAIL_MINUTES * 60);
        for l in hunting.ledgers.iter_mut().chain(&mut hunting.with_bow) {
            l.minutes = l.minutes * REMEMBERS.0 / REMEMBERS.1;
            l.kcal = l.kcal * REMEMBERS.0 / REMEMBERS.1;
        }
    }
}

/// Grown people at their hearth see that meat of a deer comes home, and hear where the rest lies.
pub(crate) fn tell_of_deer(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let knows = |c: &crate::carcass::Carcass| c.known_to.contains(&id);
    if !state.carcasses.list.iter().any(knows) {
        return;
    }
    let near: Vec<usize> = state
        .foragers
        .iter()
        .filter(|p| p.id != id && by_them(&state.foragers[id], p))
        .map(|p| p.id)
        .collect();
    if state.foragers[id].knows(Skill::Hunting) {
        for &other in &near {
            learn(
                state,
                other,
                Skill::Hunting,
                How::Seen,
                Some(id),
                minute,
                events,
            );
        }
    }
    for c in state.carcasses.list.iter_mut().filter(|c| knows(c)) {
        for &other in &near {
            if !c.known_to.contains(&other) {
                c.known_to.push(other);
            }
        }
    }
}

/// Whether two people have their fires in one camp.
pub(crate) fn same_camp(a: &Forager, b: &Forager) -> bool {
    a.hearth == b.hearth || (a.group_id.is_some() && a.group_id == b.group_id)
}

/// Whether `b` is an adult of the camp of `a` who is near enough to see what they have and hear
/// what they say.
pub(crate) fn by_them(a: &Forager, b: &Forager) -> bool {
    b.alive
        && b.nature.work_per_mille.0 >= 1_000
        && same_camp(a, b)
        && distance(a.position, b.position).0 <= TALK_CM
}

/// Those who sit hidden near a group that runs look up again.
pub(crate) fn waiters_near(state: &ValleyState, at: PointCm) -> Vec<usize> {
    let waits = |t: &crate::tasks::TaskRecord| t.kind == TaskKind::Wait;
    let reach = 50_000_i64;
    state
        .foragers
        .iter()
        .filter(|p| p.alive && p.task.as_ref().is_some_and(waits))
        .filter(|p| distance_sq(p.position, at) <= (reach * reach) as u64)
        .map(|p| p.id)
        .collect()
}
