//! Red deer and roe deer. A group has a plan: bouts of feeding, lying and drinking, and the ways
//! between them. Where each of its deer is at any second follows from that plan, so deer cost
//! nothing between decisions. They stand and look when somebody comes near, and run from them.
//! What happens to them from day to day is in [`crate::deer_year`].

use std::collections::VecDeque;
use std::sync::Arc;

use crate::calendar::{day_of_year, is_daylight, is_warm_half};
use crate::config::ValleyConfig;
use crate::deer_land::{Bank, DeerLand, Shut};
pub use crate::deer_land::{GROUND_RADIUS_CM, SHORE_RADIUS_CM};
use crate::engine::ValleyState;
use crate::geometry::{distance, is_far};
use crate::hares::{away_from_line, between, hash, seconds_for};
use crate::hunting::{Met, waiters_near};
use crate::layout::ValleyLayout;
use crate::routes::NavMap;
use crate::tasks::{TaskKind, TaskRecord};
use crate::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};
use crate::wake::address;
use crate::wounds::Wound;

const WALK: i64 = 125;
/// A feeding deer steps on a metre or two this often, at this pace.
const TURN_SECONDS: i64 = 50;
const STEP: i64 = 45;
/// A frightened deer gallops this far and trots the rest of the way.
const GALLOP: i64 = 1_100;
const GALLOP_CM: i64 = 25_000;
const TROT: i64 = 400;
/// It gathers speed at 8 m/s each second, so it is at a gallop after this many hundredths of a
/// second and this many cm.
const SPEEDS_UP: i64 = 137;
const SPEEDS_UP_CM: i64 = SPEEDS_UP * SPEEDS_UP / 25;
/// Deer that find somebody close set off within this many hundredths of a second of each other, and
/// those startled by a shot within this many.
const ONE_BY_ONE: i64 = 200;
const AT_ONCE: i64 = 25;
/// Deer that set off together pass the edge of their ground after this long, one behind another.
const GATHER_SECONDS: i64 = 50;
const FILE_SECONDS: i64 = 3;
/// Deer of a group lie down and get up within this long of each other.
const SPREAD_SECONDS: i64 = 240;
/// One deer's turn at the water.
const DRINK_SECONDS: i64 = 240;
/// After a flight they stand and look back.
const CALM_SECONDS: i64 = 600;
/// A group keeps off a ground it was frightened from. Estimate.
const WARY_SECONDS: i64 = 5 * 86_400;
/// Fastest that somebody and a group can come towards each other.
const CLOSING: i64 = 300;
const DAY_SECONDS: i64 = MINUTES_PER_DAY * 60;

/// Where the deer of a group stand round its middle: evenly spread, about 6.5 m apart.
const SLOTS: [(i32, i32); 24] = [
    (0, 0),
    (-288, 263),
    (48, -549),
    (411, 536),
    (-768, -136),
    (736, -468),
    (-248, 923),
    (-476, -916),
    (1036, 378),
    (-1081, 446),
    (523, -1117),
    (387, 1234),
    (-1169, -677),
    (1373, -302),
    (-839, 1194),
    (-194, -1498),
    (1193, 1005),
    (-1607, 66),
    (1173, -1167),
    (-79, 1698),
    (-1117, -1339),
    (1771, 238),
    (-1502, 1045),
    (411, -1825),
];
/// Where a calf keeps beside its mother.
const BESIDE: [(i32, i32); 8] = [
    (170, 0),
    (120, 120),
    (0, 170),
    (-120, 120),
    (-170, 0),
    (-120, -120),
    (0, -170),
    (120, -120),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Species {
    Red,
    Roe,
}

impl Species {
    pub const ALL: [Self; 2] = [Self::Red, Self::Roe];

    /// How close somebody may come over open land before they run. They look up at twice that.
    pub const fn flight_cm(self) -> i64 {
        match self {
            Self::Red => 10_000,
            Self::Roe => 5_500,
        }
    }

    /// The deepest water they walk through, up to the chest. They can swim, but do not here.
    pub const fn wades_cm(self) -> i32 {
        match self {
            Self::Red => 80,
            Self::Roe => 40,
        }
    }

    /// How far from the middle of its range a group feeds.
    pub(crate) const fn range_cm(self) -> i32 {
        match self {
            Self::Red => 150_000,
            Self::Roe => 50_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Feeding,
    Walking,
    Standing,
    /// Head up, looking at somebody.
    Watching,
    Lying,
    /// Lying down, head up, chewing the cud.
    Chewing,
    Drinking,
    Trotting,
    Running,
    Dead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Antlers {
    None,
    /// Growing under the skin, per mille of their full size.
    Velvet {
        grown: i32,
    },
    Hard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pose {
    pub point: PointCm,
    pub doing: Doing,
    /// Which way its body points.
    pub facing: (i32, i32),
    /// What it looks at, where that is not simply ahead.
    pub look: Option<PointCm>,
}

/// One deer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deer {
    pub id: u32,
    pub species: Species,
    pub female: bool,
    pub birth: Minute,
    pub mother: Option<u32>,
    pub herd: u32,
    /// Fat and strength, out of about 1,000. It dies when they are gone.
    pub reserves: i32,
    /// When her young are due.
    pub due: Option<Minute>,
    /// Where a newborn lies hidden, and until when at least.
    pub hides: Option<(PointCm, Minute)>,
    /// A male with females in the rut hardly feeds.
    pub rutting: bool,
    /// Its place among the others of its group.
    pub(crate) slot: u8,
    /// Where somebody hit it.
    pub wound: Option<Wound>,
    /// Where it was when its group last changed its plan, and the second of that.
    pub(crate) moved: Option<(i64, PointCm)>,
    /// Whether it is settled how far from its mother it goes to live.
    pub(crate) chose: bool,
}

impl Deer {
    /// Age in thousandths of a year of the calendar.
    pub fn age_per_mille(&self, config: &ValleyConfig, minute: Minute) -> i32 {
        ((minute.0 - self.birth.0) * 1_000 / (i64::from(config.days_per_year) * MINUTES_PER_DAY))
            as i32
    }

    /// Whether it still keeps beside its mother.
    pub fn is_calf(&self, config: &ValleyConfig, minute: Minute) -> bool {
        self.age_per_mille(config, minute) < 900
    }

    /// Height at the shoulder.
    pub fn shoulder_mm(&self, config: &ValleyConfig, minute: Minute) -> i32 {
        shoulder_mm(
            self.species,
            self.female,
            self.age_per_mille(config, minute),
        )
    }

    pub fn antlers(&self, config: &ValleyConfig, minute: Minute) -> Antlers {
        if self.female || self.age_per_mille(config, minute) < 800 {
            return Antlers::None;
        }
        // Cast, and clean of velvet, in thousandths of the year from the spring equinox.
        let (cast, clean) = match self.species {
            Species::Red => (30, 440),
            Species::Roe => (670, 1_080),
        };
        // Old males cast first.
        let cast = cast + (hash(self.id, 0, 11) % 40) as i32;
        let now = year_part(config, minute);
        let grown = (now - cast).rem_euclid(1_000) * 1_000 / (clean - cast);
        if grown < 60 {
            Antlers::None
        } else if grown < 1_000 {
            Antlers::Velvet { grown }
        } else {
            Antlers::Hard
        }
    }
}

/// Height at the shoulder of a deer that is so many thousandths of a year old.
pub fn shoulder_mm(species: Species, female: bool, age: i32) -> i32 {
    // Thousandths of its full height at ages in thousandths of a year.
    let (full, steps): (i32, &[(i32, i32)]) = match species {
        Species::Red => (
            if female { 1_130 } else { 1_240 },
            &[
                (0, 520),
                (500, 780),
                (1_000, 860),
                (2_000, 940),
                (3_500, 990),
                (5_000, 1_000),
            ],
        ),
        Species::Roe => (
            if female { 650 } else { 670 },
            &[(0, 460), (500, 840), (1_000, 940), (2_000, 1_000)],
        ),
    };
    let after = steps.partition_point(|s| s.0 <= age).max(1);
    let a = steps[after - 1];
    let share = steps.get(after).map_or(a.1, |b| {
        a.1 + (b.1 - a.1) * (age - a.0).max(0) / (b.0 - a.0)
    });
    full * share / 1_000
}

/// Thousandths of the year gone since the spring equinox.
pub(crate) fn year_part(config: &ValleyConfig, minute: Minute) -> i32 {
    (day_of_year(config, minute) * 1_000 / i64::from(config.days_per_year)) as i32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum What {
    Feed,
    Lie,
    Drink,
    Stand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gait {
    Walk,
    Flee,
}

/// A time at one ground or drinking place, and the way there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stay {
    /// When the group sets off for it.
    pub from: i64,
    pub node: u16,
    /// Where it comes from, or nothing if it was there already.
    pub came: Option<(u16, Gait)>,
    /// The hundredth of a second at which a flight begins, and within how many more all are off.
    pub flight: (i64, i64),
    /// Where the middle of the group was at `from`.
    pub start: PointCm,
    /// What it does there, each from its second on.
    pub doing: Vec<(i64, What)>,
}

/// Somebody the group looks at for a while.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Alarm {
    from: i64,
    pub until: i64,
    at: PointCm,
}

/// A box round some places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Around {
    pub(crate) low: PointCm,
    pub(crate) high: PointCm,
}

impl Around {
    fn of(points: impl IntoIterator<Item = PointCm>) -> Option<Self> {
        let mut points = points.into_iter();
        let first = points.next()?;
        let mut all = Self {
            low: first,
            high: first,
        };
        points.for_each(|p| all.take_in(p));
        Some(all)
    }

    fn take_in(&mut self, p: PointCm) {
        self.low = PointCm::new(self.low.x.min(p.x), self.low.y.min(p.y));
        self.high = PointCm::new(self.high.x.max(p.x), self.high.y.max(p.y));
    }

    fn is_within(&self, reach: i64, other: &Self) -> bool {
        let gap = |a: Cm, b: Cm, c: Cm, d: Cm| i64::from((c.0 - b.0).max(a.0 - d.0).max(0));
        let x = gap(self.low.x, self.high.x, other.low.x, other.high.x);
        let y = gap(self.low.y, self.high.y, other.low.y, other.high.y);
        x * x + y * y <= reach * reach
    }
}

/// Deer that keep together. The first of its members is the one the others follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Herd {
    pub id: u32,
    pub species: Species,
    pub members: Vec<u32>,
    /// The ground in the middle of its range.
    pub home: u16,
    pub(crate) plan: Vec<Stay>,
    /// Round where each stay of the plan starts and its ground or drinking place.
    pub(crate) roams: Around,
    /// When the last bout of the plan ends.
    pub(crate) planned_to: i64,
    /// Grounds it goes to one after another before it does anything else.
    pub(crate) going: VecDeque<u16>,
    /// It stays where `going` ends, to meet another group.
    pub(crate) waits: bool,
    /// Where it means to leave the valley.
    pub leaves: Option<u16>,
    /// The ground where young of the group lie hidden.
    pub(crate) nursery: Option<u16>,
    pub(crate) wary: Vec<(u16, i64)>,
    pub(crate) alarms: Vec<Alarm>,
    /// The second it last drank.
    pub(crate) drank: i64,
}

/// All deer of the valley. Deer and groups are both in order of id.
#[derive(Debug, Clone)]
pub struct Deers {
    pub land: Arc<DeerLand>,
    pub list: Vec<Deer>,
    pub herds: Vec<Herd>,
    /// Grams of food on each ground, for each species.
    pub(crate) food: [Vec<i32>; 2],
    pub(crate) shut: Shut,
    /// The hearths and huts that `shut` keeps them away from.
    camps: [Vec<PointCm>; 2],
    pub(crate) next_id: u32,
    pub(crate) next_herd: u32,
    pub born: [i64; 2],
    /// Those that died by themselves, and those that people killed.
    pub died: [i64; 2],
    pub killed: [i64; 2],
    /// Those that came into the valley from outside, and those that left it.
    pub came: [i64; 2],
    pub left: [i64; 2],
}

/// The way of one deer to a stay: a line with up to three corners.
struct Path {
    points: [PointCm; 4],
    corners: usize,
    /// The hundredth of a second at which it sets off, and the second at which it gets there.
    leaves: i64,
    arrives: i64,
    gait: Gait,
}

/// The way from `a` to `b`, or `or` where they are the same place.
fn towards(a: PointCm, b: PointCm, or: (i32, i32)) -> (i32, i32) {
    if a == b {
        or
    } else {
        (b.x.0 - a.x.0, b.y.0 - a.y.0)
    }
}

/// How far a frightened deer gets in `t` hundredths of a second.
const fn fled_cm(t: i64) -> i64 {
    let gallop = SPEEDS_UP + (GALLOP_CM - SPEEDS_UP_CM) * 100 / GALLOP;
    if t <= SPEEDS_UP {
        t * t / 25
    } else if t <= gallop {
        SPEEDS_UP_CM + (t - SPEEDS_UP) * GALLOP / 100
    } else {
        GALLOP_CM + (t - gallop) * TROT / 100
    }
}

/// How many hundredths of a second it takes to get so far.
fn time_to_flee(cm: i64) -> i64 {
    if cm <= SPEEDS_UP_CM {
        (cm * 25).isqrt() + 1
    } else if cm <= GALLOP_CM {
        SPEEDS_UP + (cm - SPEEDS_UP_CM) * 100 / GALLOP + 1
    } else {
        SPEEDS_UP + (GALLOP_CM - SPEEDS_UP_CM) * 100 / GALLOP + (cm - GALLOP_CM) * 100 / TROT + 1
    }
}

impl Path {
    fn line(points: &[PointCm], leaves: i64, gait: Gait) -> Self {
        let mut all = [points[0]; 4];
        all[..points.len()].copy_from_slice(points);
        let mut path = Self {
            points: all,
            corners: points.len(),
            leaves,
            arrives: 0,
            gait,
        };
        path.arrives = match gait {
            Gait::Walk => leaves / 100 + (path.length() + WALK - 1) / WALK,
            Gait::Flee => (leaves + time_to_flee(path.length()) + 99).div_euclid(100),
        };
        path
    }

    fn length(&self) -> i64 {
        let pairs = self.points[..self.corners].windows(2);
        pairs.map(|p| i64::from(distance(p[0], p[1]).0)).sum()
    }

    /// Which way a deer faces at the end of it.
    fn last_way(&self) -> (i32, i32) {
        let pairs = self.points[..self.corners].windows(2).rev();
        let mut ways = pairs.map(|p| towards(p[0], p[1], (0, 0)));
        ways.find(|w| *w != (0, 0)).unwrap_or((1, 0))
    }

    fn at(&self, land: &DeerLand, cs: i64) -> Pose {
        let t = cs - self.leaves;
        let mut facing = towards(self.points[0], self.points[1], self.last_way());
        if t <= 0 {
            return Pose {
                point: self.points[0],
                doing: Doing::Standing,
                facing,
                look: None,
            };
        }
        let mut gone = match self.gait {
            Gait::Walk => t * WALK / 100,
            Gait::Flee => fled_cm(t),
        };
        let doing = match self.gait {
            Gait::Walk => Doing::Walking,
            Gait::Flee if gone <= GALLOP_CM => Doing::Running,
            Gait::Flee => Doing::Trotting,
        };
        let mut point = self.points[self.corners - 1];
        for p in self.points[..self.corners].windows(2) {
            let whole = i64::from(distance(p[0], p[1]).0);
            facing = towards(p[0], p[1], facing);
            if gone < whole {
                point = land.round_plants(p[0], p[1], gone, whole);
                break;
            }
            gone -= whole;
        }
        Pose {
            point,
            doing,
            facing,
            look: None,
        }
    }
}

impl Stay {
    fn doing_at(&self, second: i64) -> What {
        let begun = self.doing.partition_point(|d| d.0 <= second);
        self.doing[begun.max(1) - 1].1
    }

    /// Seconds of feeding in this stay from `from` to `to`, with everything `late` seconds late.
    fn fed(&self, from: i64, to: i64, late: i64) -> i64 {
        let mut fed = 0;
        for (i, &(start, what)) in self.doing.iter().enumerate() {
            if what == What::Feed {
                let end = self.doing.get(i + 1).map_or(to, |next| next.0 + late);
                fed += (end.min(to) - (start + late).max(from)).max(0);
            }
        }
        fed
    }
}

impl Stay {
    pub(crate) fn around(&self, land: &DeerLand) -> Around {
        let mut all = Around {
            low: self.start,
            high: self.start,
        };
        all.take_in(land.node(self.node));
        all
    }
}

impl Herd {
    /// The stay that a second falls in.
    pub(crate) fn stay(&self, second: i64) -> usize {
        self.plan
            .partition_point(|s| s.from <= second)
            .saturating_sub(1)
    }

    /// The middle of the group in a stay.
    fn middle(&self, land: &DeerLand, stay: &Stay) -> PointCm {
        let p = land.node(stay.node);
        if !land.is_ground(stay.node) {
            return p;
        }
        let room =
            GROUND_RADIUS_CM - 1_200 - 390 * i64::from(self.members.len() as u32).isqrt() as i32;
        let side =
            |draw: u32| (draw % 1_000) as i32 * room.max(0) * 7 / 5_000 - room.max(0) * 7 / 10;
        let draw = hash(self.id, i64::from(stay.node), 21);
        PointCm::new(
            Cm(p.x.0 + side(draw & 0xffff)),
            Cm(p.y.0 + side(draw >> 16)),
        )
    }

    /// Where a deer of the group is after `turn` steps of feeding.
    fn place(&self, land: &DeerLand, stay: &Stay, deer: &Deer, turn: i64) -> PointCm {
        let middle = self.middle(land, stay);
        let (sx, sy) = SLOTS[usize::from(deer.slot) % SLOTS.len()];
        if !land.is_ground(stay.node) {
            // They wait close together at the water.
            let p = PointCm::new(Cm(middle.x.0 + sx * 2 / 5), Cm(middle.y.0 + sy * 2 / 5));
            return land.clear(p);
        }
        // The group drifts over the ground as it feeds.
        let drift = |leg: i64| {
            let draw = hash(self.id, stay.from, 100 + leg);
            let side = |v: u32| (v % 1_000) as i32 - 500;
            PointCm::new(Cm(side(draw & 0xffff)), Cm(side(draw >> 16)))
        };
        let (leg, part) = (turn.div_euclid(16), turn.rem_euclid(16));
        let drift = between(drift(leg), drift(leg + 1), part, 16);
        let own = hash(deer.id, stay.from, turn);
        let side = |v: u32| (v % 201) as i32 - 100;
        land.clear(PointCm::new(
            Cm(middle.x.0 + sx + drift.x.0 + side(own & 0xffff)),
            Cm(middle.y.0 + sy + drift.y.0 + side(own >> 16)),
        ))
    }

    /// The way of a deer to its first place in a stay, if it was not there already.
    fn path(&self, land: &DeerLand, i: usize, deer: &Deer, standing: bool) -> Option<Path> {
        let stay = &self.plan[i];
        let goal = self.place(land, stay, deer, 0);
        let moved = deer.moved.filter(|m| m.0 == stay.from).map(|m| m.1);
        let Some((from, gait)) = stay.came else {
            return moved.map(|p| Path::line(&[p, goal], stay.from * 100, Gait::Walk));
        };
        let slot = i32::from(deer.slot);
        match gait {
            Gait::Walk => {
                let lane = (slot % 3 - 1) * 120;
                let out = land.edge(from, stay.node, lane);
                let into = land.edge(stay.node, from, -lane);
                let passes = stay.from + GATHER_SECONDS + i64::from(slot) * FILE_SECONDS;
                let rest = i64::from(distance(out, into).0) + i64::from(distance(into, goal).0);
                let arrives = passes + (rest + WALK - 1) / WALK;
                let start = if !standing {
                    out
                } else if let Some(p) = moved {
                    p
                } else if i == 0 {
                    return None;
                } else {
                    self.activity(land, i - 1, deer, stay.from).point
                };
                let leaves = passes - seconds_for(start, out, WALK);
                let mut path = Path::line(&[start, out, into, goal], leaves * 100, gait);
                // The same whether or not anybody asks where it started.
                path.arrives = arrives.max(path.arrives);
                Some(path)
            }
            Gait::Flee => {
                let start = moved.unwrap_or(stay.start);
                let lane = (slot % 5 - 2) * 150;
                let near = |node: u16| distance(start, land.node(node)).0 <= GROUND_RADIUS_CM;
                let mut points = vec![start];
                if near(from) {
                    points.push(land.edge(from, stay.node, lane));
                }
                if !near(stay.node) {
                    points.push(land.edge(stay.node, from, -lane));
                }
                points.push(goal);
                // The first to see somebody goes first.
                let (begins, within) = stay.flight;
                let leaves = begins + i64::from(hash(deer.id, stay.from, 5)) % within.max(1);
                Some(Path::line(&points, leaves, gait))
            }
        }
    }

    /// What a deer does at a second of a stay after it got there.
    fn activity(&self, land: &DeerLand, i: usize, deer: &Deer, second: i64) -> Pose {
        let stay = &self.plan[i];
        let path = self.path(land, i, deer, false);
        let there = path.as_ref().map_or(stay.from, |p| p.arrives);
        if land.is_way_out(stay.node) {
            return Pose {
                point: self.place(land, stay, deer, 0),
                doing: Doing::Standing,
                facing: path.map_or((1, 0), |p| p.last_way()),
                look: None,
            };
        }
        if !land.is_ground(stay.node) {
            return self.at_the_water(land, i, deer, second);
        }
        let late = i64::from(hash(deer.id, i64::from(stay.node), 9)) % SPREAD_SECONDS;
        let what = stay.doing_at((second - late).max(stay.from));
        let fed = stay.fed(there, second, late);
        let (turn, into) = (fed / TURN_SECONDS, fed % TURN_SECONDS);
        let to = self.place(land, stay, deer, turn);
        let mut point = to;
        let own = hash(deer.id, stay.from, 27);
        let own = ((own % 200) as i32 - 100, (own / 200 % 200) as i32 - 99);
        let own = if own == (0, 0) { (1, 0) } else { own };
        let mut facing = path.map_or(own, |p| p.last_way());
        if turn > 0 {
            let from = self.place(land, stay, deer, turn - 1);
            let whole = i64::from(distance(from, to).0);
            facing = towards(from, to, facing);
            point = land.round_plants(from, to, (into * STEP).min(whole), whole);
        }
        let mood = hash(deer.id, turn, 13) % 10;
        let doing = match what {
            What::Feed if mood == 0 || deer.rutting && mood < 7 => Doing::Standing,
            What::Feed => Doing::Feeding,
            What::Lie if hash(deer.id, second.div_euclid(700), 17).is_multiple_of(3) => {
                Doing::Lying
            }
            What::Lie => Doing::Chewing,
            What::Drink | What::Stand => Doing::Standing,
        };
        Pose {
            point,
            doing,
            facing,
            look: None,
        }
    }

    /// They drink in turns, as many at once as there is room for at the bank.
    fn at_the_water(&self, land: &DeerLand, i: usize, deer: &Deer, second: i64) -> Pose {
        let stay = &self.plan[i];
        let banks = land.banks(stay.node);
        let slot = usize::from(deer.slot);
        let waits = self.place(land, stay, deer, 0);
        let Bank { stand: bank, water } = banks[slot % banks.len()];
        let turn = (slot / banks.len()) as i64;
        let begins = self.gathered(land, i) + turn * DRINK_SECONDS;
        let there = seconds_for(waits, bank, WALK);
        let t = second - begins;
        let to_bank = towards(waits, bank, (1, 0));
        let pose = |point, doing, facing| Pose {
            point,
            doing,
            facing,
            look: None,
        };
        if t <= 0 || t >= DRINK_SECONDS {
            pose(waits, Doing::Standing, to_bank)
        } else if t < there {
            pose(between(waits, bank, t, there), Doing::Walking, to_bank)
        } else if t < DRINK_SECONDS - there {
            pose(bank, Doing::Drinking, towards(bank, water, to_bank))
        } else {
            let t = DRINK_SECONDS - t;
            let back = (-to_bank.0, -to_bank.1);
            pose(between(waits, bank, t, there), Doing::Walking, back)
        }
    }

    /// Where a calf keeps from its mother at `at`: at her side, and behind her when she has gone up
    /// to the water.
    fn behind(
        &self,
        land: &DeerLand,
        mother: &Deer,
        second: i64,
        at: PointCm,
        beside: (i32, i32),
    ) -> (i32, i32) {
        let i = self.stay(second);
        let stay = &self.plan[i];
        let dry = land.is_ground(stay.node) || land.is_way_out(stay.node);
        if dry || second < self.gathered(land, i) {
            return beside;
        }
        let banks = land.banks(stay.node);
        let bank = banks[usize::from(mother.slot) % banks.len()].stand;
        let waits = self.place(land, stay, mother, 0);
        let whole = distance(waits, bank).0.max(1);
        let gone = distance(waits, at).0.min(whole);
        let back = |v: i32| v * 170 / whole;
        let part = |side: i32, back: i32| side + (back - side) * gone / whole;
        (
            part(beside.0, back(waits.x.0 - bank.x.0)),
            part(beside.1, back(waits.y.0 - bank.y.0)),
        )
    }

    /// When the last of the group gets to a stay. Walking, that does not depend on who asks.
    pub(crate) fn gathered(&self, land: &DeerLand, i: usize) -> i64 {
        let stay = &self.plan[i];
        let Some((from, gait)) = stay.came else {
            let goal = self.middle(land, stay);
            let slack = 2 * i64::from(GROUND_RADIUS_CM) / WALK;
            return stay.from + slack + seconds_for(stay.start, goal, WALK);
        };
        let whole = i64::from(distance(land.node(from), land.node(stay.node)).0);
        stay.from
            + match gait {
                Gait::Walk => self.walks_for(whole),
                Gait::Flee => 11 + time_to_flee(whole + i64::from(GROUND_RADIUS_CM)) / 100,
            }
    }

    /// Seconds from when the group sets off until all have walked `whole` cm to another place.
    fn walks_for(&self, whole: i64) -> i64 {
        GATHER_SECONDS + self.members.len() as i64 * FILE_SECONDS + whole / WALK + 15
    }

    fn deer_pose(&self, land: &DeerLand, deer: &Deer, cs: i64) -> Pose {
        let (second, part) = (cs.div_euclid(100), cs.rem_euclid(100));
        let i = self.stay(second);
        let mut pose = match self.path(land, i, deer, true) {
            Some(path) if second < path.arrives => path.at(land, cs),
            _ => {
                let mut pose = self.activity(land, i, deer, second);
                if part > 0 && self.stay(second + 1) == i {
                    let next = self.activity(land, i, deer, second + 1).point;
                    pose.point = between(pose.point, next, part, 100);
                }
                pose
            }
        };
        pose.point = land.clear(pose.point);
        let still = !matches!(
            pose.doing,
            Doing::Walking | Doing::Trotting | Doing::Running
        );
        if still && let Some(at) = self.watches(second) {
            pose.look = Some(at);
            if pose.doing != Doing::Lying {
                pose.doing = Doing::Watching;
            }
        }
        pose
    }

    fn watches(&self, second: i64) -> Option<PointCm> {
        let mut alarms = self.alarms.iter().rev();
        alarms
            .find(|a| (a.from..a.until).contains(&second))
            .map(|a| a.at)
    }

    /// Whether the whole group is at its place at a second, not on the way.
    pub(crate) fn is_settled(&self, land: &DeerLand, second: i64) -> bool {
        let i = self.stay(second);
        second >= self.gathered(land, i)
    }

    /// The middle of the ground it is at or on its way to.
    /// Whether it is not running from anybody.
    pub(crate) fn is_calm(&self, land: &DeerLand, second: i64) -> bool {
        let stay = &self.plan[self.stay(second)];
        !matches!(stay.came, Some((_, Gait::Flee))) || self.is_settled(land, second)
    }

    /// The ways it took between two seconds, each with the second it set off.
    pub fn went(&self, from: i64, to: i64) -> impl Iterator<Item = (u16, u16, i64)> + '_ {
        self.plan
            .iter()
            .filter(move |s| (from..=to).contains(&s.from))
            .filter_map(|s| Some((s.came?.0, s.node, s.from)))
    }

    pub(crate) fn centre_node(&self, land: &DeerLand, second: i64) -> PointCm {
        land.node(self.node_at(second))
    }

    /// The node it is at or on its way to.
    pub(crate) fn node_at(&self, second: i64) -> u16 {
        self.plan[self.stay(second)].node
    }

    /// Whether the middle of the group comes within `reach` of a box between two seconds.
    fn comes_near(
        &self,
        land: &DeerLand,
        (from, to): (i64, i64),
        walk: &Around,
        reach: i64,
    ) -> bool {
        // In each stay it is somewhere between where that starts and the ground it is going to.
        let reach = reach + i64::from(GROUND_RADIUS_CM);
        self.roams.is_within(reach, walk)
            && self.plan[self.stay(from)..=self.stay(to)]
                .iter()
                .any(|s| s.around(land).is_within(reach, walk))
    }

    fn centre(&self, land: &DeerLand, second: i64) -> PointCm {
        let i = self.stay(second);
        let stay = &self.plan[i];
        let goal = self.middle(land, stay);
        let t = second - stay.from;
        match stay.came {
            None => between(stay.start, goal, t, seconds_for(stay.start, goal, WALK)),
            Some((_, Gait::Walk)) => {
                let last = self.members.len() as i64 * FILE_SECONDS;
                let t = t - GATHER_SECONDS / 2 - last / 2;
                between(
                    stay.start,
                    goal,
                    t.max(0),
                    seconds_for(stay.start, goal, WALK),
                )
            }
            Some((_, Gait::Flee)) => {
                let whole = i64::from(distance(stay.start, goal).0);
                between(stay.start, goal, fled_cm(t * 100).min(whole), whole)
            }
        }
    }

    /// Forgets the plan from `second` on, and goes on from there to `node`.
    fn turn_to(&mut self, land: &DeerLand, second: i64, stay: Stay) {
        self.plan.retain(|s| s.from < second);
        if let Some(last) = self.plan.last_mut() {
            last.doing.retain(|d| d.0 < second);
        }
        self.alarms.retain(|a| a.from < second);
        self.add_stay(land, stay);
    }

    fn add_stay(&mut self, land: &DeerLand, stay: Stay) {
        self.roams.take_in(stay.start);
        self.roams.take_in(land.node(stay.node));
        self.plan.push(stay);
    }

    /// The box round the whole plan as it is now.
    pub(crate) fn around_plan(&self, land: &DeerLand) -> Option<Around> {
        Around::of(self.plan.iter().flat_map(|s| [s.start, land.node(s.node)]))
    }

    /// When the bout that a second falls in ends.
    fn bout_ends(&self, second: i64) -> i64 {
        let i = self.stay(second);
        let next = self.plan[i].doing.iter().map(|d| d.0).find(|d| *d > second);
        next.or_else(|| self.plan.get(i + 1).map(|s| s.from))
            .unwrap_or(self.planned_to)
    }

    /// Seconds the group fed on each ground from `from` until `to`.
    pub(crate) fn fed(&self, land: &DeerLand, from: i64, to: i64) -> Vec<(u16, i64)> {
        let mut fed = Vec::new();
        for (i, stay) in self.plan.iter().enumerate() {
            let begins = self.gathered(land, i).max(from);
            let ends = self.plan.get(i + 1).map_or(to, |next| next.from).min(to);
            let seconds = stay.fed(begins, ends.max(begins), 0);
            if seconds > 0 && land.is_ground(stay.node) {
                fed.push((stay.node, seconds));
            }
        }
        fed
    }
}

impl Deers {
    pub(crate) fn nobody(config: &ValleyConfig, nav: &NavMap, layout: &Arc<ValleyLayout>) -> Self {
        let land = DeerLand::new(config, nav, layout);
        // The valley begins with nearly a full store of what grew this year.
        let food = land.room.map(|room| vec![room / 10 * 9; land.grounds]);
        Self {
            land: Arc::new(land),
            list: Vec::new(),
            herds: Vec::new(),
            food,
            shut: Shut::default(),
            camps: Default::default(),
            next_id: 0,
            next_herd: 0,
            born: [0; 2],
            died: [0; 2],
            killed: [0; 2],
            came: [0; 2],
            left: [0; 2],
        }
    }

    pub fn get(&self, id: u32) -> Option<&Deer> {
        let i = self.list.binary_search_by_key(&id, |d| d.id).ok()?;
        Some(&self.list[i])
    }

    pub fn herd(&self, id: u32) -> Option<&Herd> {
        let i = self.herds.binary_search_by_key(&id, |h| h.id).ok()?;
        Some(&self.herds[i])
    }

    /// Food left on the grounds, per mille of what they can hold.
    pub fn food_share(&self, species: Species) -> i64 {
        let s = species as usize;
        let left: i64 = self.food[s].iter().map(|f| i64::from(*f)).sum();
        left * 1_000 / (i64::from(self.land.room[s]) * self.land.grounds as i64).max(1)
    }

    /// The group of a deer.
    pub fn herd_of(&self, deer: u32) -> Option<&Herd> {
        self.herd(self.get(deer)?.herd)
    }

    /// Where a deer is at a second of the run, and what it is doing.
    pub fn pose(&self, deer: &Deer, second: i64) -> Pose {
        self.pose_cs(deer, second * 100)
    }

    /// The same at a hundredth of a second, when the deer's `herd` is already known.
    pub(crate) fn pose_cs_in_herd(&self, herd: &Herd, deer: &Deer, cs: i64) -> Pose {
        if let Some(dies) = deer.wound.and_then(|w| w.dies).filter(|&d| cs >= d) {
            return Pose {
                doing: Doing::Dead,
                look: None,
                ..self.pose_cs_in_herd(herd, deer, dies - 1)
            };
        }
        let lying = |point| Pose {
            point,
            doing: Doing::Lying,
            facing: (1, 0),
            look: None,
        };
        if let Some((point, _)) = deer.hides {
            return lying(point);
        }
        if deer.slot != BESIDE_MOTHER {
            return herd.deer_pose(&self.land, deer, cs);
        }
        self.pose_cs(deer, cs)
    }

    /// If `deer` is guaranteed to hold one exact pose across `[start_cs, end_cs]`, returns it.
    pub(crate) fn constant_pose_in(
        &self,
        herd: &Herd,
        deer: &Deer,
        start_cs: i64,
        end_cs: i64,
    ) -> Option<Pose> {
        if deer.wound.and_then(|w| w.dies).is_some_and(|d| d <= end_cs) {
            return None;
        }
        if let Some((point, _)) = deer.hides {
            return Some(Pose {
                point,
                doing: Doing::Lying,
                facing: (1, 0),
                look: None,
            });
        }
        if deer.slot == BESIDE_MOTHER {
            return None;
        }
        let s0 = start_cs.div_euclid(100);
        let s1 = end_cs.div_euclid(100) + 1;
        let i = herd.stay(s0);
        if herd.stay(s1) != i {
            return None;
        }
        let stay = &herd.plan[i];
        if !self.land.is_ground(stay.node) {
            return None;
        }
        if herd
            .path(&self.land, i, deer, true)
            .is_some_and(|p| s0 < p.arrives)
        {
            return None;
        }
        let there = herd
            .path(&self.land, i, deer, false)
            .as_ref()
            .map_or(stay.from, |p| p.arrives);
        let late = i64::from(hash(deer.id, i64::from(stay.node), 9)) % SPREAD_SECONDS;
        let fed0 = stay.fed(there, s0, late);
        let fed1 = stay.fed(there, s1, late);
        if fed0 == fed1 {
            return Some(herd.deer_pose(&self.land, deer, start_cs));
        }
        let turn0 = fed0 / TURN_SECONDS;
        if turn0 == fed1 / TURN_SECONDS {
            if turn0 == 0 {
                return Some(herd.deer_pose(&self.land, deer, start_cs));
            }
            let from = herd.place(&self.land, stay, deer, turn0 - 1);
            let to = herd.place(&self.land, stay, deer, turn0);
            if (fed0 % TURN_SECONDS) * STEP >= i64::from(distance(from, to).0) {
                return Some(herd.deer_pose(&self.land, deer, start_cs));
            }
        }
        None
    }

    /// The same at a hundredth of a second.
    pub fn pose_cs(&self, deer: &Deer, cs: i64) -> Pose {
        if let Some(dies) = deer.wound.and_then(|w| w.dies).filter(|&d| cs >= d) {
            return Pose {
                doing: Doing::Dead,
                look: None,
                ..self.pose_cs(deer, dies - 1)
            };
        }
        let second = cs.div_euclid(100);
        let lying = |point| Pose {
            point,
            doing: Doing::Lying,
            facing: (1, 0),
            look: None,
        };
        if let Some((point, _)) = deer.hides {
            return lying(point);
        }
        let Some(herd) = self.herd(deer.herd) else {
            return lying(self.land.node(0));
        };
        let beside = |id: u32| self.get(id).filter(|m| m.herd == deer.herd);
        let Some(mother) = deer
            .mother
            .filter(|_| deer.slot == BESIDE_MOTHER)
            .and_then(beside)
        else {
            return herd.deer_pose(&self.land, deer, cs);
        };
        let place = |cs: i64| {
            let second = cs.div_euclid(100);
            let pose = herd.deer_pose(&self.land, mother, cs);
            let beside = BESIDE[hash(deer.id, 0, 19) as usize % BESIDE.len()];
            let (dx, dy) = herd.behind(&self.land, mother, second, pose.point, beside);
            let p = PointCm::new(Cm(pose.point.x.0 + dx), Cm(pose.point.y.0 + dy));
            Pose {
                point: self.land.clear(p),
                ..pose
            }
        };
        let mut pose = place(cs);
        if pose.doing == Doing::Drinking {
            pose.doing = Doing::Standing;
        }
        if pose.doing == Doing::Feeding && hash(deer.id, second.div_euclid(400), 23) % 5 < 2 {
            // The young feed less, and look about more.
            pose.doing = Doing::Standing;
        }
        // It comes to her from where it was.
        if let Some((from, at)) = deer.moved
            && herd.plan[herd.stay(second)].from == from
            && herd.plan[herd.stay(second)].came.is_none()
        {
            let to = place(cs.max(from * 100));
            let takes = seconds_for(at, to.point, WALK);
            if second - from < takes {
                pose = Pose {
                    point: self.land.round_plants(
                        at,
                        to.point,
                        (second - from) * i64::from(distance(at, to.point).0) / takes.max(1),
                        i64::from(distance(at, to.point).0),
                    ),
                    doing: Doing::Walking,
                    facing: towards(at, to.point, to.facing),
                    look: None,
                };
            }
        }
        pose
    }

    /// The middle of a group.
    pub fn centre(&self, herd: &Herd, second: i64) -> PointCm {
        herd.centre(&self.land, second)
    }

    /// The groups whose middle may be within `reach` of a place at some time from second `from` to
    /// `to`, and some that are further off.
    pub(crate) fn herds_near(
        &self,
        place: PointCm,
        reach: i64,
        (from, to): (i64, i64),
    ) -> impl Iterator<Item = &Herd> {
        let place = Around {
            low: place,
            high: place,
        };
        let near = move |h: &&Herd| h.comes_near(&self.land, (from, to), &place, reach);
        self.herds.iter().filter(near)
    }

    /// Where every deer of a group is at `second`, noted on each as the start of a new stay.
    fn note_places(&mut self, members: &[u32], second: i64) {
        let points: Vec<PointCm> = members
            .iter()
            .map(|id| {
                self.pose(self.get(*id).expect("a member that lives"), second)
                    .point
            })
            .collect();
        for (id, point) in members.iter().zip(points) {
            let i = self.index(*id);
            self.list[i].moved = Some((second, point));
        }
    }

    pub(crate) fn index(&self, id: u32) -> usize {
        self.list
            .binary_search_by_key(&id, |d| d.id)
            .expect("a deer that lives")
    }

    /// Makes `members` the group `h`, which begins a new stay where it is.
    pub(crate) fn regroup(&mut self, h: usize, members: Vec<u32>, second: i64, calves: &[u32]) {
        self.note_places(&members, second);
        let mut slot = 0;
        for &id in &members {
            let i = self.index(id);
            self.list[i].herd = self.herds[h].id;
            self.list[i].slot = if calves.contains(&id) {
                BESIDE_MOTHER
            } else {
                slot += 1;
                slot - 1
            };
        }
        let herd = &mut self.herds[h];
        herd.members = members;
        let i = herd.stay(second);
        let (node, what) = (herd.plan[i].node, herd.plan[i].doing_at(second));
        let ends = herd.bout_ends(second);
        let start = herd.centre(&self.land, second);
        herd.turn_to(
            &self.land,
            second,
            Stay {
                from: second,
                node,
                came: None,
                flight: (0, 0),
                start,
                doing: vec![(second, what)],
            },
        );
        herd.planned_to = ends.max(second + 600);
    }

    /// The group runs from somebody at `person`.
    fn flee(&mut self, config: &ValleyConfig, h: usize, second: i64, person: PointCm) {
        self.flee_at(config, h, (second * 100, ONE_BY_ONE), person);
    }

    /// A group has noticed somebody and runs.
    pub(crate) fn take_fright(
        &mut self,
        config: &ValleyConfig,
        herd: u32,
        second: i64,
        person: PointCm,
    ) {
        if let Ok(h) = self.herds.binary_search_by_key(&herd, |h| h.id) {
            self.flee(config, h, second, person);
        }
    }

    /// The group of a deer runs from the noise of a shot, if it is not running already.
    pub(crate) fn startle(&mut self, config: &ValleyConfig, deer: u32, cs: i64, person: PointCm) {
        let Some(deer) = self.get(deer).filter(|d| d.hides.is_none()) else {
            return;
        };
        let id = deer.herd;
        let h = self.herds.binary_search_by_key(&id, |h| h.id);
        let h = h.expect("its group");
        let (herd, second) = (&self.herds[h], cs.div_euclid(100));
        let stay = &herd.plan[herd.stay(second)];
        if matches!(stay.came, Some((_, Gait::Flee))) && !herd.is_settled(&self.land, second) {
            return;
        }
        self.flee_at(config, h, (cs, AT_ONCE), person);
    }

    fn flee_at(&mut self, config: &ValleyConfig, h: usize, flight: (i64, i64), person: PointCm) {
        let second = flight.0.div_euclid(100);
        let herd = &self.herds[h];
        let land = Arc::clone(&self.land);
        let i = herd.stay(second);
        let stay = &herd.plan[i];
        let here = herd.centre(&land, second);
        let on_the_way = !herd.is_settled(&land, second) && stay.came.is_some();
        let ways: Vec<(u16, u16)> = match stay.came {
            Some((from, _)) if on_the_way => vec![(from, stay.node), (stay.node, from)],
            _ => land
                .ways(herd.species, stay.node)
                .map(|to| (stay.node, to))
                .collect(),
        };
        let far = i64::from(distance(here, person).0);
        let best = ways.into_iter().max_by_key(|&(from, to)| {
            let goal = land.node(to);
            let passes = away_from_line(person, here, goal).0 < far * 4 / 5;
            let away = i64::from(distance(goal, person).0);
            let shut = self.shut.way(from, to);
            (!passes, !shut, land.is_ground(to), away)
        });
        let Some((from, to)) = best else { return };
        let members = herd.members.clone();
        let left = stay.node;
        self.note_places(&members, second);
        let herd = &mut self.herds[h];
        herd.turn_to(
            &land,
            second,
            Stay {
                from: second,
                node: to,
                came: Some((from, Gait::Flee)),
                flight,
                start: here,
                doing: vec![(second, What::Stand)],
            },
        );
        let there = herd.gathered(&land, herd.plan.len() - 1);
        herd.planned_to = there + CALM_SECONDS;
        // They look back until all is quiet.
        herd.alarms.push(Alarm {
            from: there - 60,
            until: there + CALM_SECONDS / 2,
            at: person,
        });
        herd.going.clear();
        if herd.nursery != Some(left) && land.is_ground(left) {
            herd.wary.push((left, second + WARY_SECONDS));
        }
        self.plan_day(config, h, second);
    }

    /// Plans the group's bouts until past the midnight after `second`.
    pub(crate) fn plan_day(&mut self, config: &ValleyConfig, h: usize, second: i64) {
        let until = (second.div_euclid(DAY_SECONDS) + 1) * DAY_SECONDS + 3_600;
        let mut others = vec![0; self.land.nodes.len()];
        for herd in &self.herds {
            if herd.id != self.herds[h].id && herd.species == self.herds[h].species {
                others[usize::from(herd.node_at(second))] += 1;
            }
        }
        while self.herds[h].planned_to < until {
            let (to, what, lasts) = self.next_bout(config, h, &others);
            let land = &self.land;
            let herd = &mut self.herds[h];
            let from = herd.planned_to;
            let last = herd.plan.last_mut().expect("a stay");
            if to == last.node {
                if last.doing_at(from) != what {
                    last.doing.push((from, what));
                }
                herd.planned_to = from + lasts;
            } else {
                let came = Some((last.node, Gait::Walk));
                let start = herd.centre(land, from);
                let stay = Stay {
                    from,
                    node: to,
                    came,
                    flight: (0, 0),
                    start,
                    doing: vec![(from, what)],
                };
                herd.add_stay(land, stay);
                let i = herd.plan.len() - 1;
                herd.planned_to = herd.gathered(land, i) + lasts;
            }
        }
    }

    /// Where the group goes next, what it does there and for how long.
    fn next_bout(&mut self, config: &ValleyConfig, h: usize, others: &[i32]) -> (u16, What, i64) {
        let hurt = self.is_hurt(h, self.herds[h].planned_to);
        let land = &self.land;
        let herd = &mut self.herds[h];
        let now = herd.planned_to;
        let minute = Minute(now.div_euclid(60).max(0));
        let last = herd.plan.last().expect("a stay");
        let (here, before) = (last.node, last.doing_at(now));
        let draw = |tag: i64| i64::from(hash(herd.id, now, tag));
        let warm = is_warm_half(config, minute);
        // Bouts are shorter in summer, and they lie longer in the cold.
        let feeds = (if warm { 80 } else { 65 } + draw(1) % 80) * 60;
        let lies = (if warm { 60 } else { 85 } + draw(2) % 75) * 60;

        if !land.is_ground(here) {
            let ground = land.ways(herd.species, here).next().unwrap_or(here);
            if herd.going.front() == Some(&ground) {
                herd.going.pop_front();
            }
            return (ground, What::Feed, feeds);
        }
        if hurt {
            return (here, What::Lie, 3_600);
        }
        if let Some(out) = herd.leaves {
            let last = land.ways(herd.species, out).next().unwrap_or(here);
            if here == last && !self.shut.way(here, out) {
                // It gets there on the hour, when the valley looks who has gone.
                let whole = i64::from(distance(land.node(here), land.node(out)).0);
                let wait = (-(now + herd.walks_for(whole))).rem_euclid(3_600);
                return if wait == 0 {
                    (out, What::Stand, 3_600)
                } else {
                    (here, What::Feed, wait)
                };
            }
            let way = land.way_to(herd.species, here, last, &self.shut);
            if let Some(&to) = way.as_ref().and_then(|w| w.front()) {
                return (to, What::Feed, 300 + draw(3) % 600);
            }
            // People have shut the way. It stays.
            herd.leaves = None;
        }
        if let Some(to) = herd.going.pop_front() {
            if land.ways(herd.species, here).any(|w| w == to) && !self.shut.way(here, to) {
                // It feeds a little as it goes.
                return (to, What::Feed, 300 + draw(3) % 600);
            }
            herd.going.clear();
        }
        // They are thirsty again after most of a day, or in the cold after nearly two.
        let dry = if warm { 14 } else { 36 } * 3_600;
        let thirst = dry + i64::from(hash(herd.id, herd.drank, 6)) % (dry / 2);
        let thirsty = now - herd.drank >= thirst;
        let is_open = |a: u16, b: u16| !self.shut.way(a, b);
        if thirsty && let Some(shore) = land.shore(here).filter(|&s| is_open(here, s)) {
            herd.drank = now;
            let banks = land.banks(shore).len();
            let turns = herd.members.len().div_ceil(banks) as i64;
            return (shore, What::Drink, turns * DRINK_SECONDS + 60);
        }
        if let Some(nursery) = herd.nursery
            && here != nursery
            && let Some(way) = land.way_to(herd.species, here, nursery, &self.shut)
        {
            herd.going = way;
            let to = herd.going.pop_front().expect("a ground further on");
            return (to, What::Feed, feeds / 2);
        }
        let stays = herd.waits || herd.nursery.is_some();
        let feed_next = before != What::Feed;
        let by_day = is_daylight(config, minute);
        let moves = if feed_next {
            draw(4) % 4 != 0
        } else {
            by_day && draw(4) % 3 == 0
        };
        let mut to = here;
        let shut_here = self.shut.nodes.contains(&here);
        if (moves && !stays) || shut_here {
            let home = land.node(herd.home);
            let own = distance(land.node(here), home).0;
            let range = herd.species.range_cm();
            let food = &self.food[herd.species as usize];
            let room = i64::from(land.room[herd.species as usize].max(1));
            let recent = |g: u16| herd.plan.iter().rev().take(4).any(|s| s.node == g);
            let worth = |g: u16| {
                let mut v = i64::from(food[usize::from(g)]) * 1_000 / room;
                v += draw(50 + i64::from(g)) % 500;
                if !feed_next || !warm {
                    v += i64::from(land.cover[usize::from(g)]) * 700 / i64::from(land.most_cover);
                }
                v += if thirsty && land.shore(g).is_some() {
                    900
                } else {
                    0
                };
                v -= if recent(g) { 600 } else { 0 };
                v -= i64::from(others[usize::from(g)]) * 500;
                v
            };
            let wary = |g: u16| herd.wary.iter().any(|w| w.0 == g && w.1 > now);
            let near = |g: u16| {
                let far = distance(land.node(g), home).0;
                far <= range || far < own
            };
            let open: Vec<u16> = land
                .ways(herd.species, here)
                .filter(|&g| is_open(here, g))
                .collect();
            let best = open
                .iter()
                .copied()
                .filter(|&g| near(g) && !wary(g))
                .max_by_key(|&g| (worth(g), g));
            to = best
                .or_else(|| open.first().copied().filter(|_| shut_here))
                .unwrap_or(here);
        }
        if feed_next {
            (to, What::Feed, feeds)
        } else {
            (to, What::Lie, lies)
        }
    }

    /// Feeds everything that can differ between two runs to a digest.
    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        for counts in [self.born, self.died, self.killed, self.came, self.left] {
            counts.into_iter().for_each(&mut *write);
        }
        for d in &self.list {
            write(d.wound.map_or(-1, |w| w.cs + w.dies.unwrap_or(0)));
            write(i64::from(d.id));
            write(i64::from(d.herd));
            write(i64::from(d.reserves));
            write(d.due.map_or(-1, |m| m.0));
        }
        for h in &self.herds {
            write(i64::from(h.id));
            write(i64::from(h.home));
            write(h.planned_to);
            write(h.leaves.map_or(-1, i64::from));
            for s in &h.plan {
                write(s.from);
                write(i64::from(s.node));
            }
        }
        write(self.food.iter().flatten().map(|f| i64::from(*f)).sum());
    }

    /// What is wrong with the books of the deer.
    pub fn faults(&self, config: &ValleyConfig, minute: Minute) -> Vec<String> {
        let mut faults = Vec::new();
        for species in Species::ALL {
            let s = species as usize;
            let alive = self.list.iter().filter(|d| d.species == species).count() as i64;
            let gone = self.died[s] + self.killed[s] + self.left[s];
            if self.born[s] + self.came[s] != alive + gone {
                faults.push(format!(
                    "{species:?} deer: {} born, {} came in, {alive} alive, {} died, {} killed, \
                     {} left",
                    self.born[s], self.came[s], self.died[s], self.killed[s], self.left[s]
                ));
            }
            let room = 0..=self.land.room[s];
            if self.food[s].iter().any(|f| !room.contains(f)) {
                faults.push(format!("{species:?} deer food out of bounds"));
            }
        }
        let mut grouped: Vec<u32> = Vec::new();
        for herd in &self.herds {
            grouped.extend(&herd.members);
            if herd.members.is_empty() || herd.plan.is_empty() {
                faults.push(format!("group {} of deer is empty", herd.id));
            }
            if herd.around_plan(&self.land).is_some_and(|mut all| {
                all.take_in(herd.roams.low);
                all.take_in(herd.roams.high);
                all != herd.roams
            }) {
                faults.push(format!(
                    "group {} of deer roams further than noted",
                    herd.id
                ));
            }
            if herd.members.iter().any(|&m| {
                self.get(m)
                    .is_none_or(|d| d.herd != herd.id || d.species != herd.species)
            }) {
                faults.push(format!("group {} of deer has a stranger", herd.id));
            }
        }
        grouped.sort_unstable();
        if !grouped.iter().copied().eq(self.list.iter().map(|d| d.id)) {
            faults.push("deer without a group, or in two".to_string());
        }
        for d in &self.list {
            let mother = d.mother.and_then(|m| self.get(m));
            if d.is_calf(config, minute) && mother.is_some_and(|m| m.herd != d.herd) {
                faults.push(format!("deer {} is not with its mother", d.id));
            }
        }
        faults
    }
}

/// The slot of a calf, which has its place beside its mother.
pub(crate) const BESIDE_MOTHER: u8 = u8::MAX;

/// Groups near somebody's way look up as they come, and run when they come too close. `way` holds
/// the corners of the walk and the milliseconds after `minute` at which the walker gets to each.
pub fn walk_past(state: &mut ValleyState, minute: Minute, way: &[(PointCm, i64)]) {
    walk_past_quietly(state, minute, way, &|_| 1_000);
}

/// `walk_past` for somebody whom each group notices at only a part of the usual distance, `hush`
/// thousandths of it. Returns the groups that see them or that they can see, each with the second
/// of the first time.
pub(crate) fn walk_past_quietly(
    state: &mut ValleyState,
    minute: Minute,
    way: &[(PointCm, i64)],
    hush: &dyn Fn(u32) -> i64,
) -> Vec<Met> {
    let mut met: Vec<Met> = Vec::new();
    let ValleyState { deer, config, .. } = state;
    let start = minute.0 * 60;
    let end = way.last().map_or(0, |w| w.1 / 1_000);
    let Some(walk) = Around::of(way.iter().map(|w| w.0)) else {
        return met;
    };
    for h in 0..deer.herds.len() {
        let species = deer.herds[h].species;
        let size = deer.herds[h].members.len() as i64;
        let wide = 390 * (size * 100).isqrt() / 10;
        let reach = 2 * species.flight_cm() + wide + 1;
        if !deer.herds[h].comes_near(&deer.land, (start, start + end), &walk, reach) {
            continue;
        }
        let hush = hush(deer.herds[h].id);
        let id = deer.herds[h].id;
        let mut meets = |second: i64, fled: bool| match met.last_mut().filter(|m| m.herd == id) {
            Some(m) => m.fled |= fled,
            None => met.push(Met {
                herd: id,
                second,
                fled,
            }),
        };
        let (mut t, mut leg) = (0, 0);
        while t <= end {
            while leg + 2 < way.len() && way[leg + 1].1 <= t * 1_000 {
                leg += 1;
            }
            let walker = if way.len() < 2 {
                way[0].0
            } else {
                let ((a, from), (b, to)) = (way[leg], way[leg + 1]);
                between(a, b, t * 1_000 - from, to - from)
            };
            let second = start + t;
            let herd = &deer.herds[h];
            let centre = herd.centre(&deer.land, second);
            let far = (i64::from(distance(centre, walker).0) - wide).max(0);
            if far > 2 * species.flight_cm() {
                t += ((far - 2 * species.flight_cm()) / CLOSING).max(2);
                continue;
            }
            let stay = &herd.plan[herd.stay(second)];
            if matches!(stay.came, Some((_, Gait::Flee))) && !herd.is_settled(&deer.land, second) {
                t += 5;
                continue;
            }
            let least = far * 500 / hush;
            let seen = deer
                .land
                .noticed_from(species, centre, walker, least.min(far));
            let noticed = seen * hush / 1_000;
            if far <= noticed {
                deer.flee(config, h, second, walker);
                meets(second, true);
            } else if far <= seen {
                meets(second, false);
            }
            if noticed < far && far <= 2 * noticed {
                let alarms = &mut deer.herds[h].alarms;
                match alarms.last_mut().filter(|a| a.until >= second) {
                    Some(alarm) => (alarm.until, alarm.at) = (second + 12, walker),
                    None => alarms.push(Alarm {
                        from: second,
                        until: second + 12,
                        at: walker,
                    }),
                }
            }
            t += 5;
        }
    }
    let fled = met.iter().filter(|m| m.fled);
    let fled: Vec<(i64, PointCm)> = fled
        .filter_map(|m| {
            Some((
                m.second,
                state.deer.centre(state.deer.herd(m.herd)?, m.second),
            ))
        })
        .collect();
    for (second, at) in fled {
        let next = Minute(second.div_euclid(60).max(minute.0 + 1));
        for id in waiters_near(state, at) {
            address(state, id, next);
        }
    }
    met
}

/// Every hour: deer at the edge of the valley go out of it, and groups that find people or a new camp
/// close by leave.
pub(crate) fn deer_look_about(state: &mut ValleyState, minute: Minute) {
    state.deer.go_out(&state.config, minute);
    let mut hearths: Vec<PointCm> = Vec::new();
    let mut sitting: Vec<PointCm> = Vec::new();
    for p in state.foragers.iter().filter(|p| p.alive) {
        if !hearths.contains(&p.hearth) {
            hearths.push(p.hearth);
        }
        // Those who hide are noticed as `hunting::watch` says.
        let elsewhere = |t: &TaskRecord| matches!(t.kind, TaskKind::Walk | TaskKind::Wait);
        if !p.task.as_ref().is_some_and(elsewhere) && !sitting.contains(&p.position) {
            sitting.push(p.position);
        }
    }
    hearths.sort_unstable_by_key(|h| (h.x, h.y));
    let huts = state.huts.iter().filter(|h| h.stands());
    let camps = [hearths, huts.map(|h| h.position).collect()];
    let ValleyState { deer, config, .. } = state;
    let mut changed = false;
    if camps != deer.camps {
        let shut = deer.land.shut_by(&camps[0], &camps[1]);
        changed = shut != deer.shut;
        (deer.shut, deer.camps) = (shut, camps);
    }
    let second = minute.0 * 60;
    for h in 0..deer.herds.len() {
        let herd = &deer.herds[h];
        let flight = herd.species.flight_cm();
        let centre = herd.centre(&deer.land, second);
        let mut sitting = sitting.iter().copied();
        let close = sitting.find(|&p| {
            if is_far(p, centre, flight) {
                return false;
            }
            let far = i64::from(distance(p, centre).0);
            far <= flight && far <= deer.land.noticed_from(herd.species, centre, p, far)
        });
        if let Some(person) = close {
            deer.flee(config, h, second, person);
            continue;
        }
        let blocked = |s: &Stay| match s.came {
            Some((from, _)) => deer.shut.way(from, s.node),
            None => deer.shut.nodes.contains(&s.node),
        };
        let ahead = herd.plan.iter().filter(|s| s.from > second);
        if changed && herd.is_settled(&deer.land, second) && ahead.clone().any(blocked) {
            deer.replan(config, h, second);
        }
    }
}

impl Deers {
    /// Drops what the group meant to do after its present bout, and plans again.
    pub(crate) fn replan(&mut self, config: &ValleyConfig, h: usize, second: i64) {
        let herd = &mut self.herds[h];
        let ends = herd.bout_ends(second);
        let i = herd.stay(second);
        herd.plan.truncate(i + 1);
        herd.plan[i].doing.retain(|d| d.0 <= second);
        herd.planned_to = ends.max(second + 60);
        herd.going.clear();
        self.plan_day(config, h, second);
    }
}
