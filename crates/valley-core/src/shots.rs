//! Thrown spears and arrows. Each is worked out exactly, once, when it is let go: it leaves at its
//! own hundredth of a second, flies for as long as its speed says, and hits whatever is in its way
//! when it gets there. The animal is where its own plan has it at that moment, which may already be
//! on the run. Every shot is kept as a record that can be played back.

use crate::deer::{Deer, Doing, Pose};
use crate::engine::ValleyState;
use crate::geometry::{distance, distance_sq};
use crate::hares::between;
use crate::places::PATCH_CM;
use crate::rng::{RngStream, StreamKind};
use crate::units::{Cm, Minute, PointCm};
use crate::view::PlaceKind;

/// What a falling thing gains in cm/s every second.
const GRAVITY: i64 = 981;
/// The path is looked along in steps of this many cm.
const STEP_CM: i64 = 3;
/// Animals further off than this are never in the way.
const NEAR_CM: i64 = 6_000;
/// Half the thickness of a tree trunk and of the stems of a hazel, and of a berry bush and its height.
const TRUNK_CM: i64 = 22;
const STEMS_CM: i64 = 40;
const BUSH_CM: i64 = 50;
const BUSH_HIGH_CM: i64 = 80;
/// The thrower stands clear of the plants this close to them.
const CLEAR_CM: i64 = 150;
/// Most animals are startled by the noise or the movement of a shot, in percent, and some more by
/// where it lands.
const STARTLED: u32 = 85;
const STARTLED_BY_FALL: u32 = 95;
/// Sound goes this many cm in a hundredth of a second.
const SOUND: i64 = 343;
/// How far wrong people are about a distance, and about how fast a running animal goes: standard
/// deviations in thousandths. Estimates.
const RANGE_OFF: i64 = 60;
const LEAD_OFF: i64 = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missile {
    Spear,
    Arrow,
}

/// What somebody aims at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Deer(u32),
    Hare(u32),
    Place(PointCm),
}

/// Where a shot goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Heart and lungs.
    Chest,
    /// The big bones over the front of the chest, which stop a wooden point.
    Shoulder,
    Liver,
    Belly,
    Haunch,
    Neck,
    Head,
    Leg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Struck {
    Ground,
    Tree { at: PointCm },
    Animal { mark: Mark, part: Part },
}

/// Somebody lets go of a spear or an arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Release {
    pub who: usize,
    /// The hundredth of a second of the run.
    pub cs: i64,
    pub missile: Missile,
    pub from: PointCm,
    pub mark: Mark,
    /// How far off their aim is: the standard deviation in ten-thousandths of the distance.
    pub off: i64,
}

/// The record of a shot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shot {
    pub who: usize,
    pub missile: Missile,
    /// The hundredths of a second at which it was let go and at which it stopped.
    pub cs: i64,
    pub lands: i64,
    pub from: PointCm,
    pub to: PointCm,
    /// Height over the ground at either end.
    pub up: i64,
    pub end_up: i64,
    /// How fast it rose when it was let go, in cm/s.
    pub rise: i64,
    pub hit: Struck,
    /// Whether that broke the spear or arrow.
    pub broke: bool,
    /// What they aimed at, and how far off it was as they let go.
    pub mark: Mark,
    pub far: i64,
}

impl Missile {
    /// In cm/s.
    pub const fn speed(self) -> i64 {
        match self {
            Self::Spear => 1_600,
            Self::Arrow => 3_500,
        }
    }

    /// From how near people let it go if they can, and the farthest they still try as the animal
    /// leaves. Hunters of our time throw spears from 8 m on average. An arrow without feathers flies
    /// true for 10 m, poorly to 15, and not beyond 20.
    pub(crate) const fn reach(self) -> (i64, i64) {
        match self {
            Self::Spear => (800, 1_300),
            Self::Arrow => (1_200, 1_800),
        }
    }

    /// Height at which it is let go.
    const fn up(self) -> i64 {
        match self {
            Self::Spear => 170,
            Self::Arrow => 145,
        }
    }

    /// How far off the aim of somebody is who has let go of so many before.
    pub const fn off(self, practice: i64) -> i64 {
        match self {
            Self::Spear => 300 + 600 * 150 / (150 + practice),
            Self::Arrow => 80 + 240 * 300 / (300 + practice),
        }
    }

    /// How far to the side of its mark and how far over it a shot goes at `far` cm.
    pub fn miss(self, off: i64, far: i64, rng: &mut RngStream) -> (i64, i64) {
        // Without feathers an arrow begins to swing after some ten metres.
        let swing = match self {
            Self::Spear => 1_000,
            Self::Arrow => far.max(1_000),
        };
        let wide = |rng: &mut RngStream| normal(rng) * off * swing / 1_000 * far / 10_000_000;
        let (side, up) = (wide(rng), wide(rng));
        // Thought nearer than it is, the mark is undershot by as much as the shot falls there.
        let wrong = normal(rng) * RANGE_OFF * far / 1_000_000;
        let falls = GRAVITY * far / self.speed() * 1_000 / self.speed();
        (side, up + wrong * falls / 1_000)
    }
}

/// A draw from a bell curve with a standard deviation of 1,000.
fn normal(rng: &mut RngStream) -> i64 {
    (0..12).map(|_| i64::from(rng.int(1_001))).sum::<i64>() - 6_000
}

impl Shot {
    /// Height over the ground at a hundredth of a second of its flight.
    pub fn up_at(&self, cs: i64) -> i64 {
        height(self.up, self.rise, (cs - self.cs) * 10)
    }

    /// Where it is over the ground at a hundredth of a second of its flight.
    pub fn at(&self, cs: i64) -> PointCm {
        between(self.from, self.to, cs - self.cs, self.lands - self.cs)
    }
}

/// Height after `ms` thousandths of a second.
fn height(up: i64, rise: i64, ms: i64) -> i64 {
    up + (rise * ms * 2_000 - GRAVITY * ms * ms) / 2_000_000
}

/// The part of a deer at a place `ahead` of its middle, `side` of it and `up` from the ground, in
/// thousandths of its height at the shoulder.
fn part_of(doing: Doing, ahead: i64, side: i64, up: i64) -> Option<Part> {
    if doing == Doing::Dead {
        return None;
    }
    let lies = matches!(doing, Doing::Lying | Doing::Chewing);
    let up = if lies { up + 480 } else { up };
    let side = side.abs();
    let is_in = |a: (i64, i64), u: (i64, i64), s: i64| {
        (a.0..a.1).contains(&ahead) && (u.0..u.1).contains(&up) && side <= s
    };
    let low = matches!(doing, Doing::Feeding | Doing::Drinking);
    let (neck, head) = if low {
        (
            is_in((500, 830), (350, 850), 80),
            is_in((680, 900), (0, 350), 70),
        )
    } else {
        (
            is_in((480, 700), (800, 1_250), 80),
            is_in((600, 920), (1_200, 1_430), 70),
        )
    };
    if is_in((100, 480), (520, 980), 160) {
        // The shoulder blade and the upper leg lie outside the front of the chest.
        let bone = ahead > 330 && (560..860).contains(&up) && side > 90;
        Some(if bone { Part::Shoulder } else { Part::Chest })
    } else if is_in((20, 100), (520, 980), 165) {
        Some(Part::Liver)
    } else if is_in((-280, 20), (530, 980), 165) {
        Some(Part::Belly)
    } else if is_in((-560, -280), (450, 980), 150) {
        Some(Part::Haunch)
    } else if neck {
        Some(Part::Neck)
    } else if head {
        Some(Part::Head)
    } else if !lies
        && (is_in((290, 400), (0, 560), 130) || is_in((-500, -370), (0, 480), 130))
        && side > 50
    {
        Some(Part::Leg)
    } else {
        None
    }
}

/// The part of a deer in `pose` at a place `up` over the ground.
fn part_at(deer_mm: i64, pose: &Pose, at: PointCm, up: i64) -> Option<Part> {
    let (fx, fy) = (i64::from(pose.facing.0), i64::from(pose.facing.1));
    let long = (fx * fx + fy * fy).isqrt().max(1);
    let (dx, dy) = (
        i64::from(at.x.0 - pose.point.x.0),
        i64::from(at.y.0 - pose.point.y.0),
    );
    let ahead = (dx * fx + dy * fy) / long;
    let side = (dx * fy - dy * fx) / long;
    let share = |cm: i64| cm * 10_000 / deer_mm.max(1);
    part_of(pose.doing, share(ahead), share(side), share(up))
}

/// An animal that a shot may meet.
struct Body {
    mark: Mark,
    /// Its height at the shoulder in mm.
    tall: i64,
    /// How far from the thrower it was at the start.
    far: i64,
}

fn grown(deer: &Deer, state: &ValleyState, cs: i64) -> i64 {
    i64::from(deer.shoulder_mm(&state.config, Minute(cs.div_euclid(6_000))))
}

/// The animals near somebody at `from`.
fn bodies_near(state: &ValleyState, from: PointCm, cs: i64) -> Vec<Body> {
    let near = |p: PointCm| distance_sq(p, from) <= (NEAR_CM * NEAR_CM) as u64;
    let mut bodies = Vec::new();
    let second = cs.div_euclid(100);
    for herd in state.deer.herds_near(from, NEAR_CM, (second, second)) {
        if !near(state.deer.centre(herd, second)) {
            continue;
        }
        for deer in herd.members.iter().filter_map(|&m| state.deer.get(m)) {
            bodies.push(Body {
                mark: Mark::Deer(deer.id),
                tall: grown(deer, state, cs),
                far: i64::from(distance(state.deer.pose_cs(deer, cs).point, from).0),
            });
        }
    }
    let hares = &state.hares;
    for (hare, pose) in hares.poses_near(&state.config, second, from, NEAR_CM) {
        if near(pose.point) {
            bodies.push(Body {
                mark: Mark::Hare(hare.id),
                tall: 200,
                far: i64::from(distance(pose.point, from).0),
            });
        }
    }
    bodies
}

/// Whether what somebody wants to throw at is still there and alive.
pub(crate) fn is_there(state: &ValleyState, mark: Mark, cs: i64) -> bool {
    match mark {
        Mark::Place(_) => true,
        Mark::Hare(id) => state.hares.get(id).is_some(),
        Mark::Deer(id) => {
            let alive = |d: &Deer| d.wound.and_then(|w| w.dies).is_none_or(|dies| cs < dies);
            state.deer.get(id).is_some_and(alive)
        }
    }
}

/// Where a mark is at a moment, and the height of the part of it people aim at.
fn place_of(state: &ValleyState, mark: Mark, cs: i64) -> Option<(PointCm, i64)> {
    match mark {
        Mark::Place(p) => Some((p, 100)),
        Mark::Hare(id) => {
            let hare = state.hares.get(id)?;
            Some((state.hares.pose_cs(&state.config, hare, cs).point, 10))
        }
        Mark::Deer(id) => {
            let deer = state.deer.get(id)?;
            let pose = state.deer.pose_cs(deer, cs);
            let tall = grown(deer, state, cs) / 10;
            // Behind the shoulder.
            let (fx, fy) = (i64::from(pose.facing.0), i64::from(pose.facing.1));
            let long = (fx * fx + fy * fy).isqrt().max(1);
            let ahead = |v: i64| Cm((v * tall / 5 / long) as i32);
            let p = PointCm::new(pose.point.x + ahead(fx), pose.point.y + ahead(fy));
            let lies = matches!(pose.doing, Doing::Lying | Doing::Chewing);
            Some((p, tall * if lies { 26 } else { 74 } / 100))
        }
    }
}

fn startle(state: &mut ValleyState, mark: Mark, cs: i64, from: PointCm) {
    match mark {
        Mark::Deer(id) => state.deer.startle(&state.config, id, cs, from),
        Mark::Hare(id) => state.hares.startle(&state.config, id, cs),
        Mark::Place(_) => {}
    }
}

/// The plants that a shot from `from` towards `to` may stop in: the middle, the half width and the
/// height of each.
pub(crate) fn plants_ahead(
    state: &ValleyState,
    from: PointCm,
    to: PointCm,
) -> Vec<(PointCm, i64, i64)> {
    let places = &state.layout.places;
    let middle = between(from, to, 1, 2);
    let reach = distance(from, to).0 / 2 + PATCH_CM;
    let mut plants = Vec::new();
    places.for_each_patch_within(middle.x.0, middle.y.0, reach, |patch| {
        for id in places.places_in(patch) {
            let (wide, high) = match places.kind[id] {
                PlaceKind::WoodStand => (TRUNK_CM, i64::MAX),
                PlaceKind::HazelThicket => (STEMS_CM, i64::MAX),
                PlaceKind::BerryThicket => (BUSH_CM, BUSH_HIGH_CM),
                PlaceKind::StoneOutcrop => continue,
            };
            for plant in places.plants(id) {
                let p = places.plant_point(plant);
                let (off, along, _) = crate::hares::away_from_line(p, from, to);
                if off <= wide && along > CLEAR_CM {
                    plants.push((p, wide, high));
                }
            }
        }
    });
    plants
}

/// Works out what becomes of a shot, and startles what it is aimed at.
pub fn settle(state: &mut ValleyState, release: &Release) -> Shot {
    let &Release {
        who,
        cs,
        missile,
        from,
        mark,
        off,
    } = release;
    let mut rng = RngStream::for_substream(
        state.config.seed,
        StreamKind::Shot {
            cs,
            forager_id: who as u32,
        },
    );
    let speed = missile.speed();
    let (at, _) = place_of(state, mark, cs).unwrap_or((from, 0));
    let far = i64::from(distance(from, at).0);
    let nerves = rng.int(100);
    // They see the arm of a thrower, and hear a bow.
    let takes_in = match missile {
        Missile::Spear => 15 + i64::from(rng.int(11)),
        Missile::Arrow => far / SOUND + 8 + i64::from(rng.int(8)),
    };
    let startled = nerves < STARTLED;
    if startled {
        startle(state, mark, cs + takes_in, from);
    }
    let mark_far = far;

    // They aim ahead of what moves, as far as it will get by then.
    let flies = (far * 100 / speed).max(1);
    let (now, high) = place_of(state, mark, cs).unwrap_or((from, 0));
    let before = place_of(state, mark, cs - 20).map_or(now, |p| p.0);
    let lead = 1_000 + normal(&mut rng) * LEAD_OFF / 1_000;
    let ahead = |v: i32| i64::from(v) * flies / 20 * lead / 1_000;
    let (dx, dy) = (ahead(now.x.0 - before.x.0), ahead(now.y.0 - before.y.0));
    let aim = PointCm::new(Cm(now.x.0 + dx as i32), Cm(now.y.0 + dy as i32));
    let far = i64::from(distance(from, aim).0).max(1);
    let ms = far * 1_000 / speed;
    let (side, over) = missile.miss(off, far, &mut rng);
    let (ax, ay) = (i64::from(aim.x.0 - from.x.0), i64::from(aim.y.0 - from.y.0));
    let aim = PointCm::new(
        Cm(aim.x.0 - (ay * side / far) as i32),
        Cm(aim.y.0 + (ax * side / far) as i32),
    );
    let up = missile.up();
    let rise = (high + over - up) * 1_000 / ms.max(1) + GRAVITY * ms / 2_000;

    let whole = i64::from(distance(from, aim).0).max(1);
    let along = |s: i64| {
        let part = |a: i32, b: i32| Cm(a + (i64::from(b - a) * s / whole) as i32);
        PointCm::new(part(from.x.0, aim.x.0), part(from.y.0, aim.y.0))
    };
    let furthest = 2 * whole + 3_000;
    let plants = plants_ahead(state, from, along(furthest));
    let bodies = bodies_near(state, from, cs);
    let mut s = 0;
    let (to, end_up, hit) = loop {
        s += STEP_CM;
        let ms = s * 1_000 / speed;
        let (p, z) = (along(s), height(up, rise, ms));
        if z <= 0 || s >= furthest {
            break (p, z.max(0), Struck::Ground);
        }
        let near = |q: PointCm, r: i64| distance_sq(p, q) <= (r * r) as u64;
        if let Some(tree) = plants.iter().find(|t| z < t.2 && near(t.0, t.1)) {
            break (p, z, Struck::Tree { at: tree.0 });
        }
        let then = cs + ms / 10;
        let met = bodies.iter().find_map(|b| {
            if (b.far - s).abs() > 800 || z * 10 > b.tall * 3 / 2 {
                return None;
            }
            let part = match b.mark {
                Mark::Deer(id) => {
                    let pose = state.deer.pose_cs(state.deer.get(id)?, then);
                    part_at(b.tall, &pose, p, z)
                }
                Mark::Hare(id) => {
                    let hare = state.hares.get(id)?;
                    let at = state.hares.pose_cs(&state.config, hare, then).point;
                    (near(at, 14) && z <= 20).then_some(Part::Chest)
                }
                Mark::Place(_) => None,
            }?;
            Some(Struck::Animal { mark: b.mark, part })
        });
        if let Some(hit) = met {
            break (p, z, hit);
        }
    };
    let lands = cs + s * 100 / speed;
    if !startled && (nerves < STARTLED_BY_FALL || matches!(hit, Struck::Animal { .. })) {
        startle(state, mark, lands + 10, from);
    }
    Shot {
        who,
        missile,
        cs,
        lands,
        from,
        to,
        up,
        end_up,
        rise,
        hit,
        broke: false,
        mark,
        far: mark_far,
    }
}
