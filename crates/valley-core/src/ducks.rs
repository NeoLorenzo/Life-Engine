//! Mallards. Each pair has a stretch of shore, where it feeds at the edge and rests on open water,
//! and nests on land near by in spring. Where a duck is follows from the minute alone, so it costs
//! nothing between the nights. It flies off from people who come near, and leaves for the winter.
//!
//! Settings hold the time of real life. What ducks do by the year, such as brooding and growing up,
//! takes the same share of a year here.

use std::sync::Arc;

use crate::calendar::{
    day_of, day_of_year, days_to_window, in_window, run_day_of, window_days, year_of,
};
use crate::config::{SeasonWindow, ValleyConfig};
use crate::cord::food_room_kcal;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::food::{FoodKind, FoodLot, add_lots};
use crate::forager::{ForagerView, TaskChoice};
use crate::geometry::{distance, distance_sq};
use crate::hares::{away_from_line, between, hash, seconds_for};
use crate::mesh::{GROUND_AREA, GroundMesh, circle_walkable, triangle_at};
use crate::outside::{self, Crossing};
use crate::rng::{RngStream, StreamKind};
use crate::routes::{BankMemory, NavMap};
use crate::tasks::{ActionReason, TaskKind};
use crate::trunks::by_a_trunk;
use crate::units::{Cm, Kcal, MINUTES_PER_DAY, Minute, PerMille, PointCm};
use crate::year::{MILLION, REAL_DAYS, daily_loss};

/// Settings of the ducks, each with the number of real life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuckRules {
    /// The most pairs the valley has room for, whatever its shores.
    pub most_pairs: i32,
    /// Pairs keep at least this far from each other along a shore.
    pub pair_apart: Cm,
    /// When they are away for the winter.
    pub away_season: SeasonWindow,
    /// When they make their first nest.
    pub nest_season: SeasonWindow,
    pub least_clutch: i32,
    pub most_clutch: i32,
    /// Days of sitting on the eggs, and until the young can fly.
    pub brood_days: i32,
    pub fledge_days: i32,
    /// Share of the nests lost each day to foxes, crows and water.
    pub nest_loss_per_day: PerMille,
    /// Deaths a year for each living duck, for each in its first year, and for each that cannot fly
    /// yet, had each lived on until then.
    pub deaths_per_year: PerMille,
    pub first_year_deaths_per_year: PerMille,
    pub duckling_deaths_per_year: PerMille,
    pub grams: i32,
    /// Meat of a grown duck, and food in an egg.
    pub kcal: Kcal,
    pub egg_kcal: Kcal,
    pub egg_grams: i32,
    pub egg_keeps_hours: i32,
    /// Taking the eggs of one nest and packing them so that they do not break.
    pub take_eggs_minutes: i64,
}

impl Default for DuckRules {
    fn default() -> Self {
        Self {
            most_pairs: 1_000,
            pair_apart: Cm(50_000),
            away_season: SeasonWindow {
                start_per_mille: PerMille(700),
                end_per_mille: PerMille(975),
            },
            nest_season: SeasonWindow {
                start_per_mille: PerMille(60),
                end_per_mille: PerMille(130),
            },
            least_clutch: 8,
            most_clutch: 11,
            brood_days: 28,
            fledge_days: 55,
            nest_loss_per_day: PerMille(32),
            deaths_per_year: PerMille(467),
            first_year_deaths_per_year: PerMille(658),
            duckling_deaths_per_year: PerMille(3_250),
            grams: 1_210,
            kcal: Kcal(630),
            egg_kcal: Kcal(85),
            egg_grams: 50,
            egg_keeps_hours: 21 * 24,
            take_eggs_minutes: 5,
        }
    }
}

impl DuckRules {
    /// Food in a kilogram of duck as it was caught.
    pub const fn kcal_per_kg(&self) -> Kcal {
        Kcal(self.kcal.0 * 1_000 / self.grams)
    }

    /// Food in a kilogram of eggs in their shells.
    pub const fn egg_kcal_per_kg(&self) -> Kcal {
        Kcal(self.egg_kcal.0 * 1_000 / self.egg_grams)
    }

    /// Adds what is wrong with these settings to `errors`.
    pub(crate) fn validate(&self, errors: &mut Vec<String>) {
        for (name, value, least, most) in [
            ("most_pairs", self.most_pairs, 0, 10_000),
            ("pair_apart", self.pair_apart.0, 5_000, 1_000_000),
            ("least_clutch", self.least_clutch, 1, 20),
            ("most_clutch", self.most_clutch, self.least_clutch, 20),
            ("brood_days", self.brood_days, 1, 100),
            ("fledge_days", self.fledge_days, 1, 200),
            ("nest_loss_per_day", self.nest_loss_per_day.0, 0, 1_000),
            ("deaths_per_year", self.deaths_per_year.0, 0, 1_000),
            (
                "first_year_deaths_per_year",
                self.first_year_deaths_per_year.0,
                0,
                10_000,
            ),
            (
                "duckling_deaths_per_year",
                self.duckling_deaths_per_year.0,
                0,
                10_000,
            ),
            ("grams", self.grams, 1, 20_000),
            ("kcal", self.kcal.0, 1, 100_000),
            ("egg_kcal", self.egg_kcal.0, 1, 10_000),
            ("egg_grams", self.egg_grams, 1, 1_000),
            ("egg_keeps_hours", self.egg_keeps_hours, 1, 8_760),
            ("take_eggs_minutes", self.take_eggs_minutes as i32, 1, 60),
        ] {
            if !(least..=most).contains(&value) {
                errors.push(format!("ducks.{name} must be from {least} to {most}"));
            }
        }
    }
}

/// Places on the water that a pair keeps to.
const PATH: usize = 6;
/// The path of a pair stays within this distance of the middle of its stretch.
const PATH_REACH_CM: i32 = 25_000;
/// How far from the edge ducks feed, and rest.
const FEEDS_OUT_CM: i64 = 350;
const RESTS_OUT_CM: [i64; 3] = [2_500, 1_400, 700];
/// Ducks of a pair keep this close to each other.
const APART_CM: i32 = 160;
/// How far from the water nests lie, and the spots a pair chooses from.
const NEST_FROM_CM: i32 = 1_000;
const NEST_TO_CM: i32 = 9_000;
const NEST_SPOTS: usize = 6;
/// Ducks make no nest this close to a hearth.
const NEST_CLEARANCE_CM: u64 = 8_000;
/// How long ducks stay at one place on the water, and how fast they swim and fly.
const STAY_SECONDS: i64 = 600;
const SWIM_CM_PER_SECOND: i64 = 45;
const FLY_CM_PER_SECOND: i64 = 1_500;
/// The nearest and furthest from which ducks take flight from people. Mostly about 60 m.
const FLIGHT_CM: (i64, i64) = (3_500, 9_000);
/// Away from people for so long, in seconds.
const STAYS_AWAY: (u32, u32) = (600, 1_200);
/// How far people make out a duck on the water.
const SEEN_CM: i64 = 15_000;
/// Someone this close to a nest finds it, or puts up the duck that sits on it.
pub(crate) const NEST_SEEN_CM: i64 = 1_000;
/// Out of a day of stays a sitting duck leaves the eggs for one in this many.
const SITS: i64 = 24;

/// A stretch of shore with room for one pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    pub body_id: i32,
    /// Dry ground at the edge of the water, where people can stand.
    pub bank: PointCm,
    pub bank_id: usize,
    /// Places on the water, each joined to the next by water. The last one is for resting.
    path: Vec<PointCm>,
    nests: Vec<PointCm>,
    /// The path and the nests lie within this of the bank.
    reach: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuckLand {
    pub stretches: Vec<Stretch>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duck {
    pub id: u32,
    pub female: bool,
    pub birth: Minute,
    pub stretch: u16,
    away: Option<Away>,
    /// Nests begun this year, and the day of the year from which she makes the next.
    nests: u8,
    nest_from: i64,
}

/// A flight from people, and back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Away {
    second: i64,
    from: PointCm,
    to: PointCm,
    /// When it sets off back.
    until: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nest {
    pub id: u32,
    pub mother: u32,
    pub stretch: u16,
    pub at: PointCm,
    pub begun: Minute,
    pub clutch: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Feeding,
    Resting,
    Swimming,
    Flying,
    Sitting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pose {
    pub point: PointCm,
    pub doing: Doing,
}

/// All ducks and nests of the valley, each in order of id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ducks {
    pub land: Arc<DuckLand>,
    pub list: Vec<Duck>,
    pub nests: Vec<Nest>,
    pub next_id: u32,
    pub next_nest: u32,
    pub born: i64,
    /// Dead of anything but people.
    pub died: i64,
    pub caught: i64,
    /// Those that came from other valleys, and those that went there because no stretch was free.
    pub came: i64,
    pub left: i64,
    /// Eggs laid, and what became of them.
    pub laid: i64,
    pub hatched: i64,
    pub eggs_lost: i64,
    pub eggs_taken: i64,
}

/// Real days of growing, as time here.
fn grown_in(config: &ValleyConfig, real_days: i32) -> i64 {
    i64::from(real_days) * MINUTES_PER_DAY * i64::from(config.days_per_year) / REAL_DAYS
}

/// Whether `p` is on open water.
fn on_water(mesh: &GroundMesh, p: PointCm) -> bool {
    triangle_at(mesh, p.x.0, p.y.0).is_some_and(|t| mesh.area[t] != GROUND_AREA)
}

/// Whether ducks can swim straight from `a` to `b`, with some room beside them.
fn water_between(mesh: &GroundMesh, a: PointCm, b: PointCm) -> bool {
    let steps = i64::from(distance(a, b).0) / 150 + 1;
    (0..=steps).all(|i| {
        let p = between(a, b, i, steps);
        let beside = |dx: i32, dy: i32| PointCm::new(Cm(p.x.0 + dx), Cm(p.y.0 + dy));
        let r = APART_CM + 10;
        [(0, 0), (r, 0), (-r, 0), (0, r), (0, -r)]
            .into_iter()
            .all(|(dx, dy)| on_water(mesh, beside(dx, dy)))
    })
}

/// `out` cm from the middle of the shore edge behind `bank` straight out over the water.
fn out_from(mesh: &GroundMesh, bank: &BankMemory, out: i64) -> PointCm {
    let corner = |e: usize| mesh.tv[e] as usize;
    let id = bank.id;
    let (a, b) = (corner(id), corner(id / 3 * 3 + (id + 1) % 3));
    let dx = i64::from(mesh.vx[b] - mesh.vx[a]);
    let dy = i64::from(mesh.vy[b] - mesh.vy[a]);
    let long = (dx * dx + dy * dy).isqrt().max(1);
    // The land lies left of its shore edge.
    PointCm::new(
        Cm((mesh.vx[a] + mesh.vx[b]) / 2 + (dy * out / long) as i32),
        Cm((mesh.vy[a] + mesh.vy[b]) / 2 - (dx * out / long) as i32),
    )
}

impl DuckLand {
    pub fn new(config: &ValleyConfig, nav: &NavMap) -> Self {
        let rules = &config.ducks;
        let mesh = &nav.mesh;
        let mut stretches: Vec<Stretch> = Vec::new();
        let apart = i64::from(rules.pair_apart.0).pow(2) as u64;
        for (slot, bank) in nav.access_banks.iter().enumerate() {
            if stretches.len() as i64 >= i64::from(rules.most_pairs) {
                break;
            }
            if nav.bank_spots[slot] == u32::MAX
                || stretches
                    .iter()
                    .any(|s| distance_sq(s.bank, bank.point) < apart)
            {
                continue;
            }
            let near = nav.access_banks.iter().filter(|b| {
                b.body_id == bank.body_id
                    && distance_sq(b.point, bank.point) <= (PATH_REACH_CM as u64).pow(2)
            });
            let mut near: Vec<&BankMemory> = near.collect();
            near.sort_by_key(|b| (hash(bank.id as u32, b.id as i64, 1), b.id));
            let mut path: Vec<PointCm> = Vec::new();
            for b in std::iter::once(bank).chain(near.into_iter().take(60)) {
                let p = out_from(mesh, b, FEEDS_OUT_CM);
                let joined = match path.last() {
                    None => water_between(mesh, p, p),
                    Some(&last) => distance(last, p).0 > 1_000 && water_between(mesh, last, p),
                };
                if joined {
                    path.push(p);
                }
                if path.is_empty() || path.len() == PATH - 1 {
                    break;
                }
            }
            if path.len() < 2 {
                continue;
            }
            let last = path[path.len() - 1];
            let rest = RESTS_OUT_CM
                .into_iter()
                .map(|out| out_from(mesh, bank, out))
                .find(|&p| water_between(mesh, last, p));
            path.push(rest.unwrap_or(path[path.len() - 2]));
            let nests: Vec<PointCm> = (0..40)
                .map(|i| {
                    let draw =
                        |salt: i64, span: i32| (hash(bank.id as u32, i, salt) % span as u32) as i32;
                    PointCm::new(
                        Cm(bank.point.x.0 + draw(2, 2 * NEST_TO_CM) - NEST_TO_CM),
                        Cm(bank.point.y.0 + draw(3, 2 * NEST_TO_CM) - NEST_TO_CM),
                    )
                })
                .filter(|&p| {
                    let off = distance(p, bank.point).0;
                    (NEST_FROM_CM..=NEST_TO_CM).contains(&off) && circle_walkable(mesh, p, Cm(100))
                })
                .take(NEST_SPOTS)
                .collect();
            if nests.is_empty() {
                continue;
            }
            let reach = path
                .iter()
                .chain(&nests)
                .map(|&p| distance(p, bank.point).0);
            stretches.push(Stretch {
                body_id: bank.body_id,
                bank: bank.point,
                bank_id: bank.id,
                reach: i64::from(reach.max().unwrap_or(0)),
                path,
                nests,
            });
        }
        Self { stretches }
    }
}

/// The stay on the water that holds a second, and the seconds since it began.
const fn stay_at(second: i64) -> (i64, i64) {
    (
        second.div_euclid(STAY_SECONDS),
        second.rem_euclid(STAY_SECONDS),
    )
}

impl Stretch {
    /// The place of a pair in one stay: along the path and back again.
    fn place(&self, stretch: u16, stay: i64) -> usize {
        let round = 2 * (self.path.len() as i64 - 1);
        let i = (stay + i64::from(hash(u32::from(stretch), 0, 4) % 97)).rem_euclid(round);
        i.min(round - i) as usize
    }
}

impl Duck {
    pub fn can_fly(&self, config: &ValleyConfig, minute: Minute) -> bool {
        minute.0 - self.birth.0 >= grown_in(config, config.ducks.fledge_days)
    }

    /// Weight per mille of a grown duck.
    pub fn grown_per_mille(&self, config: &ValleyConfig, minute: Minute) -> i64 {
        let all = grown_in(config, config.ducks.fledge_days).max(1);
        (40 + 960 * (minute.0 - self.birth.0).max(0) / all).min(1_000)
    }

    /// Meat on it.
    pub fn kcal(&self, config: &ValleyConfig, minute: Minute) -> i64 {
        i64::from(config.ducks.kcal.0) * self.grown_per_mille(config, minute) / 1_000
    }

    /// Where it keeps beside its mate, so that they are not in one spot.
    fn beside(&self, p: PointCm) -> PointCm {
        let off = |salt| (hash(self.id, 0, salt) % (2 * APART_CM as u32)) as i32 - APART_CM;
        PointCm::new(Cm(p.x.0 + off(5)), Cm(p.y.0 + off(6)))
    }

    /// Where it is on the water when nobody disturbs it.
    fn swims(&self, land: &DuckLand, second: i64) -> Pose {
        let stretch = &land.stretches[usize::from(self.stretch)];
        let (stay, into) = stay_at(second);
        let at = |stay: i64| stretch.place(self.stretch, stay);
        let (before, now) = (stretch.path[at(stay - 1)], stretch.path[at(stay)]);
        let lasts = seconds_for(before, now, SWIM_CM_PER_SECOND).min(STAY_SECONDS);
        let point = self.beside(between(before, now, into, lasts));
        let doing = if into < lasts {
            Doing::Swimming
        } else if at(stay) + 1 == stretch.path.len() {
            Doing::Resting
        } else {
            Doing::Feeding
        };
        Pose { point, doing }
    }
}

/// Whether the owner of a nest sits on it in this stay.
fn sits(nest: &Nest, stay: i64) -> bool {
    (stay + i64::from(nest.id)).rem_euclid(SITS) != 0
}

/// Whether ducks are in the valley at a minute.
pub fn are_here(config: &ValleyConfig, minute: Minute) -> bool {
    !in_window(config, config.ducks.away_season, minute)
}

impl Ducks {
    /// One pair on every stretch.
    pub fn new(config: &ValleyConfig, land: DuckLand) -> Self {
        let mut ducks = Self {
            land: Arc::new(land),
            list: Vec::new(),
            nests: Vec::new(),
            next_id: 0,
            next_nest: 0,
            born: 0,
            died: 0,
            caught: 0,
            came: 0,
            left: 0,
            laid: 0,
            hatched: 0,
            eggs_lost: 0,
            eggs_taken: 0,
        };
        let mut rng = RngStream::for_substream(config.seed, StreamKind::Ducks { day: 0 });
        let year = i64::from(config.days_per_year) * MINUTES_PER_DAY;
        for stretch in 0..ducks.land.stretches.len() {
            for female in [false, true] {
                let years = 1 + i64::from(rng.int(3));
                ducks.list.push(Duck {
                    id: ducks.next_id,
                    female,
                    birth: Minute(-years * year + year / 4),
                    stretch: stretch as u16,
                    away: None,
                    nests: 0,
                    nest_from: 0,
                });
                ducks.next_id += 1;
            }
        }
        ducks.born = ducks.list.len() as i64;
        for i in 0..ducks.list.len() {
            ducks.list[i].nest_from = first_nest_day(config, ducks.list[i].id, 0);
        }
        ducks
    }

    pub fn get(&self, id: u32) -> Option<&Duck> {
        let i = self.list.binary_search_by_key(&id, |d| d.id).ok()?;
        Some(&self.list[i])
    }

    fn nest_of(&self, mother: u32) -> Option<&Nest> {
        self.nests.iter().find(|n| n.mother == mother)
    }

    /// Where a duck is at a second of the run, or `None` while it is away for the winter.
    pub fn pose(&self, config: &ValleyConfig, duck: &Duck, second: i64) -> Option<Pose> {
        if !are_here(config, Minute(second.div_euclid(60))) {
            return None;
        }
        if let Some(away) = duck.away {
            let flies = |a: PointCm, b: PointCm| seconds_for(a, b, FLY_CM_PER_SECOND).max(1);
            let there = flies(away.from, away.to);
            let into = second - away.second;
            if (0..there).contains(&into) {
                return Some(Pose {
                    point: between(away.from, away.to, into, there),
                    doing: Doing::Flying,
                });
            }
            if into >= 0 && second < away.until {
                return Some(Pose {
                    point: away.to,
                    doing: Doing::Resting,
                });
            }
            // It comes down where it will be then.
            let home = duck.swims(&self.land, away.until + STAY_SECONDS / 2).point;
            let back = flies(away.to, home);
            let into = second - away.until;
            if (0..back).contains(&into) {
                let down = self.on_its_own(duck, away.until + back);
                return Some(Pose {
                    point: between(away.to, down.point, into, back),
                    doing: Doing::Flying,
                });
            }
        }
        Some(self.on_its_own(duck, second))
    }

    fn on_its_own(&self, duck: &Duck, second: i64) -> Pose {
        let swims = duck.swims(&self.land, second);
        let Some(nest) = duck.female.then(|| self.nest_of(duck.id)).flatten() else {
            return swims;
        };
        let (stay, into) = stay_at(second);
        let sitting = |stay| second >= nest.begun.0 * 60 && sits(nest, stay);
        let now = sitting(stay);
        if now == sitting(stay - 1) {
            return if now {
                Pose {
                    point: nest.at,
                    doing: Doing::Sitting,
                }
            } else {
                swims
            };
        }
        // It flies between the nest and the water at the start of a stay.
        let water = duck.swims(&self.land, second - into + 60).point;
        let (from, to) = if now {
            (water, nest.at)
        } else {
            (nest.at, water)
        };
        let flight = seconds_for(from, to, FLY_CM_PER_SECOND).clamp(1, 60);
        if into < flight {
            Pose {
                point: between(from, to, into, flight),
                doing: Doing::Flying,
            }
        } else if now {
            Pose {
                point: nest.at,
                doing: Doing::Sitting,
            }
        } else if into < 60 {
            Pose {
                point: water,
                doing: Doing::Resting,
            }
        } else {
            swims
        }
    }

    /// Eggs in a nest at a minute: one a day of real life until the clutch is whole.
    pub fn eggs(config: &ValleyConfig, nest: &Nest, minute: Minute) -> i32 {
        let laid = (minute.0 - nest.begun.0).max(0) / grown_in(config, 1).max(1) + 1;
        (laid as i32).min(nest.clutch)
    }

    /// Someone takes all the eggs of a nest, and it is given up. Returns how many there were.
    pub fn take_eggs(&mut self, config: &ValleyConfig, id: u32, minute: Minute) -> i32 {
        let Some(i) = self.nests.iter().position(|n| n.id == id) else {
            return 0;
        };
        let nest = self.nests.remove(i);
        let eggs = Self::eggs(config, &nest, minute);
        self.laid += i64::from(eggs);
        self.eggs_taken += i64::from(eggs);
        self.give_up(config, nest.mother, minute);
        eggs
    }

    /// A duck without its nest tries once more some days later.
    fn give_up(&mut self, config: &ValleyConfig, mother: u32, minute: Minute) {
        if let Ok(i) = self.list.binary_search_by_key(&mother, |d| d.id) {
            let rest = grown_in(config, 10) / MINUTES_PER_DAY + 1;
            self.list[i].nest_from = day_of_year(config, minute) + rest;
        }
    }

    /// People have caught this duck.
    pub(crate) fn catch(&mut self, id: u32) -> Option<Duck> {
        let i = self.list.binary_search_by_key(&id, |d| d.id).ok()?;
        self.caught += 1;
        Some(self.list.remove(i))
    }

    /// Feeds everything that can differ between two runs to a digest.
    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        for v in [
            self.born,
            self.died,
            self.caught,
            self.came,
            self.left,
            self.laid,
            self.eggs_taken,
        ] {
            write(v);
        }
        for d in &self.list {
            write(i64::from(d.id));
            write(i64::from(d.stretch));
            write(d.away.map_or(-1, |a| a.second));
        }
        for n in &self.nests {
            write(i64::from(n.id));
            write(n.begun.0);
        }
    }

    /// What does not add up among the ducks.
    pub fn faults(&self) -> Vec<String> {
        let mut faults = Vec::new();
        let gone = self.died + self.caught + self.left;
        let missing = self.born + self.came - gone - self.list.len() as i64;
        if missing != 0 {
            faults.push(format!("{missing} ducks went missing"));
        }
        let eggs = self.laid - self.hatched - self.eggs_lost - self.eggs_taken;
        if eggs != 0 {
            faults.push(format!("{eggs} eggs went missing"));
        }
        for nest in &self.nests {
            if self.get(nest.mother).is_none_or(|d| !d.female) {
                faults.push(format!("nest {} has no mother", nest.id));
            }
        }
        if self.list.windows(2).any(|d| d[0].id >= d[1].id) {
            faults.push("ducks are out of order".to_string());
        }
        faults
    }
}

/// The day of a year on which a duck begins her first nest.
fn first_nest_day(config: &ValleyConfig, id: u32, year: i64) -> i64 {
    let (start, end) = window_days(config.days_per_year, config.ducks.nest_season);
    start + i64::from(hash(id, year, 7)) % (end - start).max(1)
}

/// What somebody saw of ducks on a walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sight {
    /// Ducks on a stretch of shore.
    Ducks { stretch: u16, minute: Minute },
    Nest {
        id: u32,
        at: PointCm,
        minute: Minute,
    },
}

/// Ducks near somebody's way fly off, and the walker sees them and the nests they pass. `way` holds
/// the corners of the walk and the milliseconds after `minute` at which they get to each.
pub fn pass_by(
    state: &mut ValleyState,
    walker: Option<usize>,
    minute: Minute,
    way: &[(PointCm, i64)],
) -> Vec<Sight> {
    let mut seen = Vec::new();
    if !are_here(&state.config, minute) || way.len() < 2 {
        return seen;
    }
    let xs = || way.iter().map(|w| i64::from(w.0.x.0));
    let ys = || way.iter().map(|w| i64::from(w.0.y.0));
    let low = (xs().min().unwrap_or(0), ys().min().unwrap_or(0));
    let high = (xs().max().unwrap_or(0), ys().max().unwrap_or(0));
    let land = Arc::clone(&state.ducks.land);
    let met = |p: PointCm, w: &[(PointCm, i64)]| {
        let (off, along, whole) = away_from_line(p, w[0].0, w[1].0);
        let when = w[0].1 + (w[1].1 - w[0].1) * along / whole.max(1);
        (off, minute.0 * 60 + when / 1_000)
    };
    let nearest = |p: PointCm| way.windows(2).map(|w| met(p, w)).min();
    // Whatever lies outside this is further than `reach` from every part of the way.
    let near = |p: PointCm, reach: i64| {
        let (x, y, reach) = (i64::from(p.x.0), i64::from(p.y.0), reach + 2);
        x + reach >= low.0 && x - reach <= high.0 && y + reach >= low.1 && y - reach <= high.1
    };
    let who = walker.map_or(0, |id| id as i64 + 1);
    for (s, stretch) in land.stretches.iter().enumerate() {
        let reach = stretch.reach + SEEN_CM;
        let (x, y) = (i64::from(stretch.bank.x.0), i64::from(stretch.bank.y.0));
        if x + reach < low.0 || x - reach > high.0 || y + reach < low.1 || y - reach > high.1 {
            continue;
        }
        let mut in_sight = None;
        let mut closest = None;
        for i in 0..state.ducks.list.len() {
            let duck = &state.ducks.list[i];
            if usize::from(duck.stretch) != s {
                continue;
            }
            // They move little while somebody goes by, so where they are when the way comes
            // closest to their shore is where they are met.
            let Some((_, about)) = *closest.get_or_insert_with(|| nearest(stretch.bank)) else {
                continue;
            };
            let at = |second| state.ducks.pose(&state.config, duck, second);
            let there = at(about).filter(|p| near(p.point, SEEN_CM));
            // Whoever stays further off than that neither sees it nor scares it.
            let passes = |p: PointCm| {
                way.windows(2)
                    .filter(|w| {
                        let apart = |a: i32, b: i32, at: i32| {
                            i64::from(a.min(b)) - i64::from(at) <= SEEN_CM + 2
                                && i64::from(at) - i64::from(a.max(b)) <= SEEN_CM + 2
                        };
                        let (a, b) = (w[0].0, w[1].0);
                        apart(a.x.0, b.x.0, p.x.0) && apart(a.y.0, b.y.0, p.y.0)
                    })
                    .map(|w| met(p, w))
                    .min()
            };
            let Some((off, second)) = there.and_then(|p| passes(p.point)) else {
                continue;
            };
            let Some(pose) = at(second) else { continue };
            if off <= SEEN_CM && pose.doing != Doing::Sitting {
                in_sight = Some(second);
            }
            let (least, most) = FLIGHT_CM;
            let shy = least + i64::from(hash(duck.id, second / 600, 8)) % (most - least);
            let flies = duck.can_fly(&state.config, minute)
                && !matches!(pose.doing, Doing::Flying)
                && off
                    <= if pose.doing == Doing::Sitting {
                        NEST_SEEN_CM
                    } else {
                        shy
                    };
            if !flies {
                continue;
            }
            // To the nearest water that is out of sight of whoever comes.
            let far = land
                .stretches
                .iter()
                .enumerate()
                .filter(|&(o, other)| o != s && distance(other.bank, pose.point).0 > 20_000);
            let to = far
                .min_by_key(|(_, other)| distance_sq(other.bank, pose.point))
                .map(|(_, other)| other.path[other.path.len() - 1]);
            let Some(to) = to else { continue };
            let draw = hash(duck.id, second, who) % (STAYS_AWAY.1 - STAYS_AWAY.0);
            let duck = &mut state.ducks.list[i];
            let to = duck.beside(to);
            let lasts = seconds_for(pose.point, to, FLY_CM_PER_SECOND);
            duck.away = Some(Away {
                second,
                from: pose.point,
                to,
                until: second + lasts + i64::from(STAYS_AWAY.0 + draw),
            });
        }
        if let Some(second) = in_sight {
            seen.push(Sight::Ducks {
                stretch: s as u16,
                minute: Minute(second.div_euclid(60)),
            });
        }
        for nest in state
            .ducks
            .nests
            .iter()
            .filter(|n| usize::from(n.stretch) == s && near(n.at, NEST_SEEN_CM))
        {
            if let Some((off, second)) = nearest(nest.at)
                && off <= NEST_SEEN_CM
            {
                seen.push(Sight::Nest {
                    id: nest.id,
                    at: nest.at,
                    // Once they are past, so that they turn back for it.
                    minute: Minute(second.div_euclid(60) + 1),
                });
            }
        }
    }
    seen
}

/// A nest that somebody came past.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenNest {
    pub id: u32,
    pub at: PointCm,
    pub minute: Minute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EggsEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub eggs: i32,
    pub kcal: i64,
}

/// How long people think of a nest that they came past and left.
const NEST_IN_MIND_MINUTES: i64 = 60;

/// Whether `person` could take away `eggs` eggs whole.
fn can_carry(config: &ValleyConfig, person: &Forager, eggs: i32) -> bool {
    person.nature.work_per_mille.0 >= 1_000
        && person.log == 0
        && food_room_kcal(config, person, FoodKind::Eggs)
            >= i64::from(eggs) * i64::from(config.ducks.egg_kcal.0)
}

/// Somebody keeps in mind the first nest on their way whose eggs they could carry. Returns when they
/// notice it.
pub(crate) fn notice_nest(state: &mut ValleyState, id: usize, seen: &[Sight]) -> Option<Minute> {
    let person = &state.foragers[id];
    let first = seen.iter().filter_map(|s| match *s {
        Sight::Nest { id, at, minute } => Some(SeenNest { id, at, minute }),
        Sight::Ducks { .. } => None,
    });
    let first = first
        .filter(|n| {
            let nest = state.ducks.nests.iter().find(|nest| nest.id == n.id);
            nest.is_some_and(|nest| {
                let eggs = Ducks::eggs(&state.config, nest, n.minute);
                can_carry(&state.config, person, eggs)
            })
        })
        .min_by_key(|n| (n.minute, n.id));
    state.foragers[id].nest = first;
    first.map(|n| n.minute)
}

/// Whoever stopped or turned off before they came to a nest does not know of it.
pub(crate) fn forget_nest(state: &mut ValleyState, id: usize, minute: Minute) {
    let person = &mut state.foragers[id];
    person.nest = person
        .nest
        .filter(|n| (0..NEST_IN_MIND_MINUTES).contains(&(minute.0 - n.minute.0)));
}

/// Someone who came past a nest goes to it and takes the eggs.
pub(crate) fn nest_task(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let person = view.person;
    let nest = person.nest?;
    if !can_carry(view.config, person, view.config.ducks.least_clutch) {
        return None;
    }
    if distance(person.position, nest.at).0 > AT_NEST_CM {
        return Some(TaskChoice::walk_to(nest.at, ActionReason::TakingEggs));
    }
    Some(TaskChoice {
        kind: TaskKind::Tend,
        ..TaskChoice::rest(ActionReason::TakingEggs)
    })
}

/// Close enough to reach into a nest.
const AT_NEST_CM: i32 = 150;

/// Somebody takes the eggs of the nest they were on their way to, if it is still there. Everybody
/// knows from birth that eggs are food. Returns the food in them.
pub(crate) fn take_nest(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> i64 {
    let Some(nest) = state.foragers[id].nest.take() else {
        return 0;
    };
    let config = &state.config;
    let there = state.ducks.nests.iter().find(|n| n.id == nest.id);
    let eggs = there.map_or(0, |n| Ducks::eggs(config, n, minute));
    if eggs == 0 || !can_carry(config, &state.foragers[id], eggs) {
        return 0;
    }
    let eggs = state.ducks.take_eggs(config, nest.id, minute);
    let kcal = i64::from(eggs) * i64::from(config.ducks.egg_kcal.0);
    let lot = FoodLot::new(FoodKind::Eggs, Kcal(kcal as i32), minute);
    let person = &mut state.foragers[id];
    person.carried = add_lots(&person.carried, &[lot]);
    state.totals.duck_kcal += kcal;
    state.totals.gathered_kcal += kcal;
    state.today.gathered_kcal += kcal;
    state.today.gathered_eggs_kcal += kcal;
    events.push(ValleyEvent::Eggs(EggsEvent {
        minute,
        forager_id: id,
        eggs,
        kcal,
    }));
    kcal
}

/// Every midnight: deaths, lost and new nests, hatching, and in spring who gets which stretch.
pub(crate) fn ducks_at_midnight(state: &mut ValleyState, minute: Minute) {
    let ValleyState {
        config,
        ducks,
        foragers,
        layout,
        stocks,
        ..
    } = state;
    let rules = &config.ducks;
    let dpy = i64::from(config.days_per_year);
    let day = day_of_year(config, minute);
    let mut rng = RngStream::for_substream(
        config.seed,
        StreamKind::Ducks {
            day: day_of(minute).max(0) as u32,
        },
    );

    let fledged = grown_in(config, rules.fledge_days);
    let year = dpy * MINUTES_PER_DAY;
    let before = ducks.list.len();
    ducks.list.retain(|d| {
        let age = minute.0 - d.birth.0;
        let hazard = if age < fledged {
            rules.duckling_deaths_per_year
        } else if age < year {
            rules.first_year_deaths_per_year
        } else {
            rules.deaths_per_year
        };
        !rng.chance_in(hazard.0.max(0) as u64, 1_000 * dpy as u64)
    });
    ducks.died += (before - ducks.list.len()) as i64;

    let loss = daily_loss(config, minute, i64::from(rules.nest_loss_per_day.0) * 1_000);
    let hatches = |n: &Nest| {
        minute.0 - n.begun.0 >= grown_in(config, n.clutch) + grown_in(config, rules.brood_days)
    };
    for nest in std::mem::take(&mut ducks.nests) {
        let eggs = Ducks::eggs(config, &nest, minute);
        if ducks.get(nest.mother).is_none() || rng.chance_in(loss.max(0) as u64, MILLION as u64) {
            ducks.laid += i64::from(eggs);
            ducks.eggs_lost += i64::from(eggs);
            ducks.give_up(config, nest.mother, minute);
        } else if hatches(&nest) {
            ducks.laid += i64::from(eggs);
            ducks.hatched += i64::from(eggs);
            ducks.born += i64::from(eggs);
            for _ in 0..eggs {
                ducks.list.push(Duck {
                    id: ducks.next_id,
                    female: rng.int(2) == 0,
                    birth: minute,
                    stretch: nest.stretch,
                    away: None,
                    nests: 0,
                    nest_from: 0,
                });
                ducks.next_id += 1;
            }
        } else {
            ducks.nests.push(nest);
        }
    }

    if days_to_window(config, rules.away_season, minute) == 0 {
        for duck in &mut ducks.list {
            duck.away = None;
        }
        return;
    }
    let (_, back) = window_days(config.days_per_year, rules.away_season);
    if day == back.rem_euclid(dpy) {
        take_stretches(ducks, &mut rng);
        let ahead = year_of(config, minute) + i64::from(back < dpy);
        come_in(ducks, config, minute, ahead - 1);
        for duck in &mut ducks.list {
            duck.nests = 0;
            duck.nest_from = first_nest_day(config, duck.id, ahead);
        }
    }

    // Two tries, and none so late that the young could not fly before they leave.
    let (leaves, _) = window_days(config.days_per_year, rules.away_season);
    let needs =
        (grown_in(config, rules.most_clutch + rules.brood_days) + fledged) / MINUTES_PER_DAY + 1;
    let (first, _) = window_days(config.days_per_year, rules.nest_season);
    if day < first || day + needs >= leaves {
        return;
    }
    let hearths: Vec<PointCm> = foragers
        .iter()
        .filter(|p| p.alive)
        .map(|p| p.hearth)
        .collect();
    let land = Arc::clone(&ducks.land);
    for i in 0..ducks.list.len() {
        let duck = &ducks.list[i];
        let paired = |d: &Duck| {
            ducks
                .list
                .iter()
                .any(|m| !m.female && m.stretch == d.stretch && m.can_fly(config, minute))
        };
        if !duck.female
            || !duck.can_fly(config, minute)
            || duck.nests >= 2
            || day < duck.nest_from
            || ducks.nest_of(duck.id).is_some()
            || !paired(duck)
        {
            continue;
        }
        let quiet = |p: &&PointCm| {
            hearths
                .iter()
                .all(|&h| distance_sq(h, **p) > NEST_CLEARANCE_CM.pow(2))
        };
        let stretch = &land.stretches[usize::from(duck.stretch)];
        let clear = |p: &&PointCm| !by_a_trunk(config, &layout.places, stocks, **p);
        let spots = stretch.nests.iter().filter(quiet).filter(clear);
        let spots: Vec<PointCm> = spots.copied().collect();
        if spots.is_empty() {
            continue;
        }
        let at = spots[rng.int(spots.len() as u32) as usize];
        let span = (rules.most_clutch - rules.least_clutch + 1).max(1) as u32;
        let clutch = rules.least_clutch + rng.int(span) as i32;
        let (mother, stretch) = (duck.id, duck.stretch);
        ducks.list[i].nests += 1;
        ducks.nests.push(Nest {
            id: ducks.next_nest,
            mother,
            stretch,
            at,
            begun: minute,
            clutch,
        });
        ducks.next_nest += 1;
    }
}

/// Ducks come back in spring. Those that had a stretch keep it, and the others take what is free of
/// the nearest to where they grew up. Whoever finds none goes on to other valleys.
fn take_stretches(ducks: &mut Ducks, rng: &mut RngStream) {
    let land = Arc::clone(&ducks.land);
    let mut taken = vec![[false; 2]; land.stretches.len()];
    let mut stays = vec![false; ducks.list.len()];
    // The oldest first, and among ducks of a year by lot.
    let mut order: Vec<(Minute, u32, usize)> = ducks
        .list
        .iter()
        .enumerate()
        .map(|(i, d)| (d.birth, rng.next_raw(), i))
        .collect();
    order.sort_unstable();
    for (_, _, i) in order {
        let duck = &mut ducks.list[i];
        let sex = usize::from(duck.female);
        let home = land.stretches[usize::from(duck.stretch)].bank;
        let free = (0..land.stretches.len()).filter(|&s| !taken[s][sex]);
        // Beside a mate rather than alone.
        let to = free.min_by_key(|&s| {
            let own = s == usize::from(duck.stretch);
            (
                !own,
                !taken[s][1 - sex],
                distance_sq(land.stretches[s].bank, home),
                s,
            )
        });
        if let Some(s) = to {
            taken[s][sex] = true;
            duck.stretch = s as u16;
            stays[i] = true;
        }
    }
    let before = ducks.list.len();
    let mut stays = stays.into_iter();
    ducks.list.retain(|_| stays.next().unwrap_or(false));
    ducks.left += (before - ducks.list.len()) as i64;
}

/// Ducks that found no stretch in the valleys round about come and look here, as many as a full
/// valley sends away. They were hatched in the calendar year `hatched`. Whoever finds none here
/// either goes on.
fn come_in(ducks: &mut Ducks, config: &ValleyConfig, minute: Minute, hatched: i64) {
    let land = Arc::clone(&ducks.land);
    let mut rng = outside::draws(config, minute, Crossing::Ducks);
    let mut taken = vec![[false; 2]; land.stretches.len()];
    for duck in &ducks.list {
        taken[usize::from(duck.stretch)][usize::from(duck.female)] = true;
    }
    let thousandths = land.stretches.len() as u64 * config.outside.ducks.max(0) as u64;
    let coming = thousandths / 1_000 + u64::from(rng.chance_in(thousandths % 1_000, 1_000));
    let rules = &config.ducks;
    let size = config.valley_size_cm;
    let second = minute.0 * 60;
    for _ in 0..coming {
        let mut rng = outside::one(&mut rng);
        let female = rng.int(2) == 0;
        let along = Cm(rng.int(size.0 as u32) as i32);
        let edge = match rng.int(4) {
            0 => PointCm::new(Cm(0), along),
            1 => PointCm::new(size, along),
            2 => PointCm::new(along, Cm(0)),
            _ => PointCm::new(along, size),
        };
        let sex = usize::from(female);
        let free = (0..land.stretches.len()).filter(|&s| !taken[s][sex]);
        // Beside a mate rather than alone.
        let to = free.min_by_key(|&s| {
            (
                !taken[s][1 - sex],
                distance_sq(land.stretches[s].bank, edge),
                s,
            )
        });
        let Some(stretch) = to else { continue };
        taken[stretch][sex] = true;
        let id = ducks.next_id;
        ducks.next_id += 1;
        ducks.came += 1;
        let laid = run_day_of(config, hatched, first_nest_day(config, id, hatched));
        let broods = grown_in(config, rules.most_clutch + rules.brood_days);
        let mut duck = Duck {
            id,
            female,
            birth: Minute(laid * MINUTES_PER_DAY + broods),
            stretch: stretch as u16,
            away: None,
            nests: 0,
            nest_from: 0,
        };
        // It flies in from the edge to where it will be on its water when it gets there.
        let flies = |to: PointCm| seconds_for(edge, to, FLY_CM_PER_SECOND);
        let about = flies(duck.swims(&land, second).point);
        let to = duck.swims(&land, second + about).point;
        duck.away = Some(Away {
            second,
            from: edge,
            to,
            until: second + flies(to),
        });
        ducks.list.push(duck);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_goes_along_its_path_and_back() {
        let stretch = Stretch {
            body_id: 0,
            bank: PointCm::new(Cm(0), Cm(0)),
            bank_id: 0,
            path: (0..4).map(|i| PointCm::new(Cm(i * 2_000), Cm(0))).collect(),
            nests: Vec::new(),
            reach: 6_000,
        };
        let places: Vec<usize> = (0..12).map(|stay| stretch.place(3, stay)).collect();
        assert!(places.windows(2).all(|p| p[0].abs_diff(p[1]) == 1));
        assert!((0..4).all(|i| places.contains(&i)));
    }

    #[test]
    fn eggs_come_one_a_day_until_the_clutch_is_whole() {
        let config = ValleyConfig {
            days_per_year: 365,
            ..ValleyConfig::default()
        };
        let nest = Nest {
            id: 0,
            mother: 0,
            stretch: 0,
            at: PointCm::new(Cm(0), Cm(0)),
            begun: Minute(0),
            clutch: 9,
        };
        let eggs = |day: i64| Ducks::eggs(&config, &nest, Minute(day * MINUTES_PER_DAY));
        assert_eq!([eggs(0), eggs(4), eggs(8), eggs(30)], [1, 5, 9, 9]);
    }
}
