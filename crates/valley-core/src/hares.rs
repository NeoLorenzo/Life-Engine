//! Mountain hares. Each one lies in a hollow by day and goes round the feeding spots of its range at
//! night, always along the same runs. Its place at any second follows from its round alone, so a
//! hare costs nothing between the nights. It runs from people who walk up to it.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::calendar::{dawn_minute, day_of, dusk_minute, is_warm_half, minute_of_day};
use crate::config::ValleyConfig;
use crate::engine::ValleyState;
use crate::geometry::{distance, distance_sq};
use crate::layout::on_main_land;
use crate::mesh::{GROUND_AREA, GroundMesh, circle_walkable, walkable_triangle};
use crate::outside::{self, Crossing};
use crate::places::{PATCH_CM, PlaceTable};
use crate::rng::{RngStream, StreamKind, mix_seed};
use crate::routes::line_corridor;
use crate::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};
use crate::year::{REAL_DAYS, minutes_by_year, natural_days, nature_age};

/// Feeding spots on one hare's round.
pub const ROUND: usize = 8;
/// Dry open ground round every feeding spot, where hares feed and lie.
pub const SPOT_RADIUS_CM: i32 = 2_500;
/// Hares stay off spots this close to a hearth in use.
pub const HEARTH_CLEARANCE_CM: i32 = 10_000;
/// How often a hare that is not grown looks whether there is more food one run further on. Estimate.
const YOUNG_LOOK_ROUND_DAYS: u32 = 7;
/// Rounds a hare without one chooses from. It takes the one with the fewest other hares.
const CHOICES: usize = 4;
/// A lying or feeding hare runs when somebody comes this close.
const FLUSH_CM: i64 = 1_500;
/// From how far people see a hare that lies still.
pub(crate) const SITS_CM: i64 = 800;
/// Unhurried hopping, and flight. A mountain hare can reach about 17 m/s for a moment.
const HOP_CM_PER_SECOND: i64 = 150;
const FLIGHT_CM_PER_SECOND: i64 = 1_000;
/// It gathers speed at 12 m/s each second, so it is at full speed after this many hundredths of a
/// second and this many cm.
const SPEEDS_UP: i64 = 83;
const SPEEDS_UP_CM: i64 = SPEEDS_UP * SPEEDS_UP * 3 / 50;
/// A feeding hare moves on a few metres this often.
const GRAZE_SECONDS: i64 = 240;
/// Time to go from the middle of a spot to where the hare settles in it.
const SETTLE_SECONDS: i64 = 25;
const STOP_SECONDS: i64 = 4;
/// Somebody this close to a spot may come close to a hare at it.
const MEET_CM: i64 = SPOT_RADIUS_CM as i64 + FLUSH_CM;
const CELL_CM: i32 = 5_000;
/// No point of a cell is further from its middle than this.
const CELL_REACH_CM: i64 = 3_600;
/// A hare this close to a trap on its run goes by it.
const PASS_CM: i32 = 300;
const HOLLOWS: usize = 8;
const NEWBORN_GRAMS: i64 = 100;

/// A run, by the spots it joins, the lower number first.
pub type RunKey = (u16, u16);

fn run_key(a: u16, b: u16) -> RunKey {
    (a.min(b), a.max(b))
}

/// Feeding spots and the runs between them, fixed when the valley is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HareLand {
    pub spots: Vec<PointCm>,
    /// Spots a run leads to from each spot.
    pub runs: Vec<Vec<u16>>,
    /// Runs over the edge of the valley. The land outside is like the land inside, seen in a mirror
    /// at the edge. So a run from a spot leads to the image of another, or of its own, and with it
    /// goes the point where it crosses.
    over: Vec<Vec<(u16, PointCm)>>,
    /// Places to lie under cover, [`HOLLOWS`] for each spot.
    hollows: Vec<PointCm>,
    /// The spot in each square of the land, `side_cm` across.
    squares: Vec<Option<u16>>,
    side_cm: i32,
    across: i32,
    /// For each cell of the land, [`CELL_CM`] across: the spots a walker there may come close to,
    /// and the runs through it.
    cells: Vec<Cell>,
    cells_across: i32,
    /// Hares the land can feed.
    pub room: usize,
    /// Hares on as much land outside.
    outside: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Cell {
    spots: Vec<u16>,
    runs: Vec<RunKey>,
}

/// One hare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hare {
    pub id: u32,
    pub female: bool,
    pub birth: Minute,
    /// When it dies if nothing gets it first.
    pub death: Minute,
    /// The spots it goes round, each joined to the next by a run.
    pub round: [u16; ROUND],
    /// How far into its round it is on day 0.
    pub phase: u8,
    flight: Option<Flight>,
    /// The trap it is about to go under, or lies in.
    pub snare: Option<Snare>,
}

/// The moment a hare trips a trap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snare {
    pub second: i64,
    pub trap: u32,
    pub at: PointCm,
    pub killed: bool,
}

/// A run from a disturbance to the next spot. Until the hundredth of a second `cs` the hare keeps to
/// its old round.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Flight {
    cs: i64,
    from: PointCm,
    /// Middle of the spot it leaves, and of the spot it goes to.
    by: PointCm,
    to: PointCm,
    old_phase: u8,
    /// It leaves the valley, and `to` is where it crosses the edge.
    out: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Resting,
    Feeding,
    Hopping,
    Running,
    /// In a trap.
    Caught,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pose {
    pub point: PointCm,
    pub doing: Doing,
}

/// Spatial grid cell width for [`Hares::poses_near`] lookups (500 m).
const HARE_GRID_CM: i32 = 50_000;

/// All hares of the valley, in order of id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hares {
    pub land: Arc<HareLand>,
    pub list: Vec<Hare>,
    pub next_id: u32,
    pub born: i64,
    pub died: i64,
    /// Those that came into the valley from outside, and those that left it.
    pub came: i64,
    pub left: i64,
    /// Those that live outside, by the same rules. One that comes in here is not taken from them, so
    /// that land stays full, whatever happens in here.
    outside: Vec<Hare>,
    next_outside: u32,
    spot_hares: Vec<Vec<u16>>,
    grid_cells: Vec<Vec<u16>>,
    grid_across: i32,
    indexed_len: usize,
    indexed_last_id: Option<u32>,
}

/// Where a moment falls in the hares' day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Time {
    /// Lying up, at the spot of this day.
    Day(i64),
    /// On the way from one spot of the round to the next.
    Leg {
        night: i64,
        leg: i64,
        /// Seconds since the leg began, its first second, and how long it lasts.
        into: i64,
        start: i64,
        lasts: i64,
    },
}

/// A night is one leg longer than the round, so that a hare lies up at another spot every day.
const LEGS: i64 = ROUND as i64 + 1;

fn time_at(config: &ValleyConfig, second: i64) -> Time {
    let minute = Minute(second.div_euclid(60));
    let day = day_of(minute);
    let dusk = |day: i64| {
        let start = day * MINUTES_PER_DAY;
        (start + dusk_minute(config, Minute(start.max(0)))) * 60
    };
    let dawn = |day: i64| {
        let start = day * MINUTES_PER_DAY;
        (start + dawn_minute(config, Minute(start.max(0)))) * 60
    };
    let night = if second < dawn(day) {
        day - 1
    } else if second >= dusk(day) {
        day
    } else {
        return Time::Day(day);
    };
    let from = dusk(night);
    let lasts = ((dawn(night + 1) - from) / LEGS).max(1);
    let leg = ((second - from) / lasts).min(LEGS - 1);
    let start = from + leg * lasts;
    Time::Leg {
        night,
        leg,
        into: second - start,
        start,
        lasts,
    }
}

/// The legs of a night that fall in the seconds from `from` until `to`.
fn legs_between(config: &ValleyConfig, from: i64, to: i64) -> Vec<Time> {
    let mut legs: Vec<Time> = Vec::new();
    let mut second = from;
    while second < to {
        let time = time_at(config, second);
        second = if let Time::Leg { start, lasts, .. } = time {
            if legs.last().is_none_or(|l| l.step() != time.step()) {
                legs.push(time);
            }
            (start + lasts).max(second + 1)
        } else {
            second + 60
        };
    }
    legs
}

impl Time {
    /// Steps along the round from a hare's phase to the spot it is at or leaving.
    fn step(self) -> i64 {
        match self {
            Self::Day(day) => day,
            Self::Leg { night, leg, .. } => night + leg,
        }
    }
}

pub(crate) fn hash(a: u32, b: i64, c: i64) -> u32 {
    mix_seed(mix_seed(a.wrapping_add(1)) ^ mix_seed((b as u32) ^ mix_seed(c as u32)))
}

/// `t` of `whole` parts of the way from `a` to `b`.
pub(crate) fn between(a: PointCm, b: PointCm, t: i64, whole: i64) -> PointCm {
    let along =
        |a: i32, b: i32| a + (i64::from(b - a) * t.clamp(0, whole.max(1)) / whole.max(1)) as i32;
    PointCm::new(Cm(along(a.x.0, b.x.0)), Cm(along(a.y.0, b.y.0)))
}

pub(crate) fn seconds_for(a: PointCm, b: PointCm, cm_per_second: i64) -> i64 {
    (i64::from(distance(a, b).0) + cm_per_second - 1) / cm_per_second
}

impl HareLand {
    pub fn new(config: &ValleyConfig, mesh: &GroundMesh, places: &PlaceTable) -> Self {
        // A round of eight spots takes in about five squares of the grid.
        let range_cm2 = i64::from(config.hare_range_hectares) * 100_000_000;
        let side_cm = (range_cm2 / 5).isqrt() as i32;
        let across = (config.valley_size_cm.0 / side_cm).max(1);
        let mut rng = RngStream::for_substream(config.seed, StreamKind::HareLand);
        let mut spots = Vec::new();
        let mut squares = Vec::new();
        for row in 0..across {
            for col in 0..across {
                // Keep off the edges of the square, so that spots stay apart.
                let edge = (side_cm / 7).max(SPOT_RADIUS_CM);
                let span = (side_cm - 2 * edge).max(1) as u32;
                let spot = (0..12).find_map(|_| {
                    let p = PointCm::new(
                        Cm(col * side_cm + edge + rng.int(span) as i32),
                        Cm(row * side_cm + edge + rng.int(span) as i32),
                    );
                    (on_main_land(mesh, p) && circle_walkable(mesh, p, Cm(SPOT_RADIUS_CM)))
                        .then_some(p)
                });
                squares.push(spot.map(|_| spots.len() as u16));
                spots.extend(spot);
            }
        }
        let mut land = Self {
            runs: vec![Vec::new(); spots.len()],
            over: vec![Vec::new(); spots.len()],
            hollows: Vec::with_capacity(spots.len() * HOLLOWS),
            spots,
            squares,
            side_cm,
            across,
            cells: Vec::new(),
            cells_across: config.valley_size_cm.0.div_euclid(CELL_CM) + 1,
            room: 0,
            outside: 0,
        };
        let longest = land.longest_run();
        for a in 0..land.spots.len() {
            for b in land.spots_near(land.spots[a], longest) {
                if usize::from(b) > a
                    && line_is_walkable(mesh, land.spots[a], land.spots[usize::from(b)])
                {
                    land.runs[a].push(b);
                    land.runs[usize::from(b)].push(a as u16);
                }
            }
        }
        land.find_runs_over(config.valley_size_cm.0, mesh);
        for spot in 0..land.spots.len() {
            let found = hollows_of(places, land.spots[spot], spot as u32);
            land.hollows.extend(found);
        }
        land.fill_cells();
        let land_cm2 = mesh
            .region_area2
            .get(&mesh.main_region)
            .map_or(0, |a| a / 2);
        if land.runs.iter().any(|r| !r.is_empty()) {
            let hares = |per_km2: i32| (land_cm2 * i128::from(per_km2) / 10_000_000_000) as usize;
            land.room = hares(config.hares_per_km2);
            land.outside = hares(config.outside.hares_per_km2);
        }
        land
    }

    /// Joins spots near an edge of the valley, `size` cm across, to those as near to it outside.
    fn find_runs_over(&mut self, size: i32, mesh: &GroundMesh) {
        let longest = self.longest_run();
        for s in 0..self.spots.len() {
            let a = self.spots[s];
            let edges = [a.x.0, size - a.x.0, a.y.0, size - a.y.0];
            for (edge, own) in edges.into_iter().enumerate() {
                if own >= longest {
                    continue;
                }
                // The image of a spot is further off than the spot itself.
                for t in self.spots_near(a, longest) {
                    let b = self.spot(t);
                    let (image, theirs) = match edge {
                        0 => (PointCm::new(Cm(-b.x.0), b.y), b.x.0),
                        1 => (PointCm::new(Cm(2 * size - b.x.0), b.y), size - b.x.0),
                        2 => (PointCm::new(b.x, Cm(-b.y.0)), b.y.0),
                        _ => (PointCm::new(b.x, Cm(2 * size - b.y.0)), size - b.y.0),
                    };
                    if distance(a, image).0 > longest {
                        continue;
                    }
                    let p = between(a, image, i64::from(own), i64::from(own + theirs));
                    // The land ends at the edge, so they are seen up to a metre from it.
                    let inside = |v: Cm| Cm(v.0.clamp(100, size - 100));
                    let p = PointCm::new(inside(p.x), inside(p.y));
                    if line_is_walkable(mesh, a, p) && line_is_walkable(mesh, b, p) {
                        self.over[s].push((t, p));
                    }
                }
            }
        }
    }

    /// Spots within `radius_cm` of a point.
    pub fn spots_near(&self, at: PointCm, radius_cm: i32) -> Vec<u16> {
        let square = |v: i32| v.div_euclid(self.side_cm).clamp(0, self.across - 1);
        let (col0, col1) = (square(at.x.0 - radius_cm), square(at.x.0 + radius_cm));
        let (row0, row1) = (square(at.y.0 - radius_cm), square(at.y.0 + radius_cm));
        let near = i64::from(radius_cm).pow(2) as u64;
        (row0..=row1)
            .flat_map(|row| (col0..=col1).map(move |col| (row * self.across + col) as usize))
            .filter_map(|i| self.squares[i])
            .filter(|&s| distance_sq(self.spots[usize::from(s)], at) <= near)
            .collect()
    }

    pub fn nearest_spot(&self, at: PointCm) -> Option<u16> {
        (0..self.spots.len())
            .min_by_key(|&i| distance_sq(self.spots[i], at))
            .map(|i| i as u16)
    }

    pub fn spot(&self, id: u16) -> PointCm {
        self.spots[usize::from(id)]
    }

    /// Notes in each cell what lies near it.
    fn fill_cells(&mut self) {
        let mut cells = vec![Cell::default(); (self.cells_across * self.cells_across) as usize];
        let middle = |cell: usize| {
            let (col, row) = (
                cell as i32 % self.cells_across,
                cell as i32 / self.cells_across,
            );
            PointCm::new(
                Cm(col * CELL_CM + CELL_CM / 2),
                Cm(row * CELL_CM + CELL_CM / 2),
            )
        };
        for (s, &spot) in self.spots.iter().enumerate() {
            for cell in self.cells_between(spot, spot, MEET_CM as i32) {
                if i64::from(distance(middle(cell), spot).0) <= MEET_CM + CELL_REACH_CM {
                    cells[cell].spots.push(s as u16);
                }
            }
            for &t in self.runs[s].iter().filter(|&&t| usize::from(t) > s) {
                let to = self.spot(t);
                for cell in self.cells_between(spot, to, 0) {
                    if away_from_line(middle(cell), spot, to).0 <= CELL_REACH_CM {
                        cells[cell].runs.push((s as u16, t));
                    }
                }
            }
        }
        self.cells = cells;
    }

    /// The cells of the upright rectangle round `a` and `b`, `more` cm wider on every side.
    fn cells_between(
        &self,
        a: PointCm,
        b: PointCm,
        more: i32,
    ) -> impl Iterator<Item = usize> + use<> {
        let across = self.cells_across;
        let cell = |v: i32| v.div_euclid(CELL_CM).clamp(0, across - 1);
        let (cols, rows) = (
            cell(a.x.0.min(b.x.0) - more)..=cell(a.x.0.max(b.x.0) + more),
            cell(a.y.0.min(b.y.0) - more)..=cell(a.y.0.max(b.y.0) + more),
        );
        rows.flat_map(move |row| cols.clone().map(move |col| (row * across + col) as usize))
    }

    /// The runs that the way from `a` to `b` crosses, and where.
    pub(crate) fn runs_crossed(&self, a: PointCm, b: PointCm) -> Vec<(RunKey, PointCm)> {
        let mut found: Vec<(RunKey, PointCm)> = Vec::new();
        for cell in self.cells_between(a, b, 0) {
            for &run in &self.cells[cell].runs {
                if let Some(at) = crossing(self.spot(run.0), self.spot(run.1), a, b)
                    && found.iter().all(|f| f.0 != run)
                {
                    found.push((run, at));
                }
            }
        }
        found
    }

    /// Appends the spots whose hares somebody walking from `a` to `b` may come close to,
    /// along with `(along, whole)` along the segment so callers avoid recomputing `away_from_line`.
    fn spots_met_into(
        &self,
        a: PointCm,
        b: PointCm,
        seg: usize,
        out: &mut Vec<(u16, usize, i64, i64)>,
    ) {
        let start_len = out.len();
        let whole = i64::from(distance(a, b).0);
        let pad = MEET_CM as i32;
        let min_x = a.x.0.min(b.x.0) - pad;
        let max_x = a.x.0.max(b.x.0) + pad;
        let min_y = a.y.0.min(b.y.0) - pad;
        let max_y = a.y.0.max(b.y.0) + pad;
        for cell in self.cells_between(a, b, 0) {
            for &spot in &self.cells[cell].spots {
                let p = self.spot(spot);
                if p.x.0 < min_x || p.x.0 > max_x || p.y.0 < min_y || p.y.0 > max_y {
                    continue;
                }
                if out[start_len..].iter().any(|&(s, _, _, _)| s == spot) {
                    continue;
                }
                let (off, along, w) = away_from_line_with_whole(p, a, b, whole);
                if off <= MEET_CM {
                    out.push((spot, seg, along, w));
                }
            }
        }
    }

    const fn longest_run(&self) -> i32 {
        self.side_cm * 8 / 5
    }

    /// A round of joined spots beginning at `start`, or out along the runs and back the same way.
    fn draw_round(
        &self,
        rng: &mut RngStream,
        start: u16,
        open: &dyn Fn(u16) -> bool,
    ) -> Option<[u16; ROUND]> {
        for _ in 0..40 {
            let mut round = [start; ROUND];
            let mut n = 1;
            while n < ROUND {
                let next: Vec<u16> = self.runs[usize::from(round[n - 1])]
                    .iter()
                    .copied()
                    .filter(|s| open(*s) && !round[..n].contains(s))
                    .collect();
                if next.is_empty() {
                    break;
                }
                round[n] = next[rng.int(next.len() as u32) as usize];
                n += 1;
            }
            if n == ROUND && self.runs[usize::from(round[ROUND - 1])].contains(&start) {
                return Some(round);
            }
        }
        let mut round = [start; ROUND];
        for n in 1..=ROUND / 2 {
            let mut next: Vec<u16> = self.runs[usize::from(round[n - 1])]
                .iter()
                .copied()
                .filter(|s| open(*s))
                .collect();
            if next.iter().any(|s| !round[..n].contains(s)) {
                next.retain(|s| !round[..n].contains(s));
            }
            if next.is_empty() {
                return None;
            }
            round[n] = next[rng.int(next.len() as u32) as usize];
            round[ROUND - n] = round[n];
        }
        Some(round)
    }

    fn emptiest_round(
        &self,
        rng: &mut RngStream,
        start: u16,
        open: &dyn Fn(u16) -> bool,
        users: &[i32],
    ) -> Option<[u16; ROUND]> {
        (0..CHOICES)
            .filter_map(|_| self.draw_round(rng, start, open))
            .min_by_key(|r| crowd(users, r))
    }

    /// `n` hares of every age, spread over the land.
    fn fill(&self, config: &ValleyConfig, rng: &mut RngStream, n: usize) -> Vec<Hare> {
        let mut list = Vec::with_capacity(n);
        let starts: Vec<u16> = (0..self.spots.len() as u16)
            .filter(|&s| !self.runs[usize::from(s)].is_empty())
            .collect();
        let mut users = vec![0; self.spots.len()];
        let lifespan = hare_life_minutes(config);
        for _ in 0..n {
            let round = (0..CHOICES)
                .filter_map(|_| {
                    let start = starts[rng.int(starts.len() as u32) as usize];
                    self.draw_round(rng, start, &|_| true)
                })
                .min_by_key(|r| crowd(&users, r));
            let Some(round) = round else { continue };
            for s in round {
                users[usize::from(s)] += 1;
            }
            // More of those alive on any day are long-lived ones.
            let life = rng.int(lifespan).max(rng.int(lifespan)) + 1;
            let birth = -i64::from(rng.int(life));
            list.push(Hare {
                id: list.len() as u32,
                female: rng.int(2) == 0,
                birth: Minute(birth),
                death: Minute(birth + i64::from(life)),
                round,
                phase: rng.int(ROUND as u32) as u8,
                flight: None,
                snare: None,
            });
        }
        list
    }
}

/// Lying places beside trees and bushes near the middle of a spot, or in the grass where there are none.
fn hollows_of(places: &PlaceTable, spot: PointCm, tag: u32) -> [PointCm; HOLLOWS] {
    let near = i64::from(SPOT_RADIUS_CM - 200).pow(2) as u64;
    let mut cover = Vec::new();
    places.for_each_patch_within(spot.x.0, spot.y.0, SPOT_RADIUS_CM + PATCH_CM, |patch| {
        for id in places.places_in(patch) {
            if places.kind[id].is_cover() {
                cover.extend(
                    places
                        .plants(id)
                        .map(|p| places.plant_point(p))
                        .filter(|p| distance_sq(*p, spot) <= near),
                );
            }
        }
    });
    std::array::from_fn(|i| {
        if cover.is_empty() {
            return scatter(spot, hash(tag, i as i64, 7));
        }
        let tree = cover[i * cover.len() / HOLLOWS];
        let far = i64::from(distance(tree, spot).0);
        between(tree, spot, 60 + 25 * i as i64, far)
    })
}

/// A place within [`SPOT_RADIUS_CM`] of the middle of a spot.
fn scatter(spot: PointCm, draw: u32) -> PointCm {
    let off = |v: u32| (v % 3_401) as i32 - 1_700;
    PointCm::new(
        Cm(spot.x.0 + off(draw & 0xffff)),
        Cm(spot.y.0 + off(draw >> 16)),
    )
}

pub(crate) fn line_is_walkable(mesh: &GroundMesh, a: PointCm, b: PointCm) -> bool {
    let (Some(first), Some(last)) = (walkable_triangle(mesh, a), walkable_triangle(mesh, b)) else {
        return false;
    };
    line_corridor(mesh, first, last, a, b, |t| mesh.area[t] == GROUND_AREA).is_some()
}

/// Where the line `a`â€“`b` crosses `c`â€“`d`, if it does.
fn crossing(a: PointCm, b: PointCm, c: PointCm, d: PointCm) -> Option<PointCm> {
    let side = |p: PointCm, q: PointCm, r: PointCm| {
        i64::from(q.x.0 - p.x.0) * i64::from(r.y.0 - p.y.0)
            - i64::from(q.y.0 - p.y.0) * i64::from(r.x.0 - p.x.0)
    };
    let (from_a, from_b) = (side(c, d, a), side(c, d, b));
    let (from_c, from_d) = (side(a, b, c), side(a, b, d));
    if from_a.signum() * from_b.signum() >= 0 || from_c.signum() * from_d.signum() >= 0 {
        return None;
    }
    let along = |from: i32, to: i32| {
        let part = i128::from(to - from) * i128::from(from_a) / i128::from(from_a - from_b);
        from + part as i32
    };
    Some(PointCm::new(
        Cm(along(a.x.0, b.x.0)),
        Cm(along(a.y.0, b.y.0)),
    ))
}

impl Hare {
    /// The runs of its round.
    pub fn runs(&self) -> [RunKey; ROUND] {
        std::array::from_fn(|i| run_key(self.round[i], self.round[(i + 1) % ROUND]))
    }

    /// The spot `step` steps along its round.
    fn spot(&self, phase: u8, step: i64) -> u16 {
        self.round[(i64::from(phase) + step).rem_euclid(ROUND as i64) as usize]
    }

    fn hollow(&self, land: &HareLand, spot: u16) -> PointCm {
        let p = land.hollows[usize::from(spot) * HOLLOWS + self.id as usize % HOLLOWS];
        // Two hares that choose the same tree lie a little apart.
        let off = |v: u32| (v % 121) as i32 - 60;
        let draw = hash(self.id, i64::from(spot), 3);
        PointCm::new(Cm(p.x.0 + off(draw & 0xffff)), Cm(p.y.0 + off(draw >> 16)))
    }

    /// Where it feeds at a spot. It hops on a few metres every few minutes.
    fn graze(&self, land: &HareLand, spot: u16, second: i64) -> Pose {
        let turn = second.div_euclid(GRAZE_SECONDS);
        let place = |turn: i64| scatter(land.spot(spot), hash(self.id, i64::from(spot), turn));
        let (from, to) = (place(turn - 1), place(turn));
        let into = second.rem_euclid(GRAZE_SECONDS);
        let takes = seconds_for(from, to, HOP_CM_PER_SECOND);
        Pose {
            point: between(from, to, into, takes),
            doing: if into < takes {
                Doing::Hopping
            } else {
                Doing::Feeding
            },
        }
    }

    /// Where its round takes it, and the step of the spot it stands at, if it is at one.
    fn planned(&self, land: &HareLand, phase: u8, time: Time, second: i64) -> (Pose, Option<i64>) {
        let lying = |spot: u16| Pose {
            point: self.hollow(land, spot),
            doing: Doing::Resting,
        };
        let step = time.step();
        let here = self.spot(phase, step);
        let Time::Leg {
            night,
            leg,
            into,
            start,
            lasts,
        } = time
        else {
            return (lying(here), Some(step));
        };
        let there = self.spot(phase, step + 1);
        // Hares do not all set off at once.
        let wait = i64::from(hash(self.id, night, leg)) % (lasts / 3).max(1);
        let leaves = if leg == 0 {
            lying(here)
        } else {
            self.graze(land, here, into.min(wait) + start)
        };
        if into < wait {
            return (leaves, Some(step));
        }
        let arrives = if leg == LEGS - 1 {
            lying(there)
        } else {
            self.graze(land, there, second)
        };
        let (a, b) = (land.spot(here), land.spot(there));
        let out = seconds_for(leaves.point, a, HOP_CM_PER_SECOND);
        let along = seconds_for(a, b, HOP_CM_PER_SECOND);
        let t = into - wait;
        let point = if t < out {
            between(leaves.point, a, t, out)
        } else if t < out + along {
            between(a, b, t - out, along)
        } else if t < out + along + SETTLE_SECONDS {
            between(b, arrives.point, t - out - along, SETTLE_SECONDS)
        } else {
            return (arrives, Some(step + 1));
        };
        let doing = Doing::Hopping;
        (Pose { point, doing }, None)
    }

    /// The seconds at which it gets to each of `points` in the middle part of a leg.
    fn passes(
        &self,
        land: &HareLand,
        time: Time,
        points: &BTreeMap<RunKey, Vec<(usize, PointCm)>>,
        mut found: impl FnMut(i64, usize),
    ) {
        let Time::Leg {
            night,
            leg,
            start,
            lasts,
            ..
        } = time
        else {
            return;
        };
        let wait = i64::from(hash(self.id, night, leg)) % (lasts / 3).max(1);
        let leaves = start + wait;
        let phase = match &self.flight {
            Some(f) if leaves * 100 < f.cs => f.old_phase,
            _ => self.phase,
        };
        let step = time.step();
        let (here, there) = (self.spot(phase, step), self.spot(phase, step + 1));
        let Some(points) = points.get(&run_key(here, there)) else {
            return;
        };
        let from = if leg == 0 {
            self.hollow(land, here)
        } else {
            self.graze(land, here, leaves).point
        };
        let a = land.spot(here);
        let out = seconds_for(from, a, HOP_CM_PER_SECOND);
        for &(i, at) in points {
            let second = leaves + out + seconds_for(a, at, HOP_CM_PER_SECOND);
            // A hare on the run from somebody is elsewhere.
            let into = Time::Leg {
                night,
                leg,
                into: second - start,
                start,
                lasts,
            };
            if second < start + lasts
                && distance(self.pose_at(land, into, second * 100).0.point, at).0 <= PASS_CM
            {
                found(second, i);
            }
        }
    }

    /// Where it is at a hundredth of a second, which falls at `time`.
    fn pose_at(&self, land: &HareLand, time: Time, cs: i64) -> (Pose, Option<i64>) {
        let second = cs.div_euclid(100);
        if let Some(snare) = self.snare.filter(|s| second >= s.second) {
            let doing = Doing::Caught;
            return (
                Pose {
                    point: snare.at,
                    doing,
                },
                None,
            );
        }
        let Some(flight) = &self.flight else {
            return self.planned(land, self.phase, time, second);
        };
        let t = cs - flight.cs;
        if t < 0 {
            return self.planned(land, flight.old_phase, time, second);
        }
        let (plan, step) = self.planned(land, self.phase, time, second);
        let out = i64::from(distance(flight.from, flight.by).0);
        let along = i64::from(distance(flight.by, flight.to).0);
        let gone = if t < SPEEDS_UP {
            t * t * 3 / 50
        } else {
            SPEEDS_UP_CM + (t - SPEEDS_UP) * FLIGHT_CM_PER_SECOND / 100
        };
        let point = if gone < out {
            between(flight.from, flight.by, gone, out)
        } else if gone < out + along {
            between(flight.by, flight.to, gone - out, along)
        } else if flight.out {
            // The next look at who has gone takes it out of the valley.
            let doing = Doing::Feeding;
            return (
                Pose {
                    point: flight.to,
                    doing,
                },
                None,
            );
        } else {
            let there = (gone - out - along) * 100 / FLIGHT_CM_PER_SECOND;
            // Its round may have taken it further than it could stop in.
            let rest = seconds_for(flight.to, plan.point, FLIGHT_CM_PER_SECOND).max(STOP_SECONDS);
            if there >= rest * 100 {
                return (plan, step);
            }
            between(flight.to, plan.point, there, rest * 100)
        };
        let doing = Doing::Running;
        (Pose { point, doing }, None)
    }

    /// Whether it may be within `reach` of a place in a step of its round: it keeps to the spots it
    /// is between, or runs from where it was.
    fn may_be_near(&self, land: &HareLand, step: i64, place: PointCm, reach: i64) -> bool {
        // A hare feeds and lies within the radius of a spot.
        let reach = reach + i64::from(SPOT_RADIUS_CM) + 100;
        let spot = |phase: u8, step: i64| land.spot(self.spot(phase, step));
        let first = spot(self.phase, step);
        let (mut low, mut high) = (first, first);
        let mut take_in = |p: PointCm| {
            low = PointCm::new(low.x.min(p.x), low.y.min(p.y));
            high = PointCm::new(high.x.max(p.x), high.y.max(p.y));
        };
        take_in(spot(self.phase, step + 1));
        if let Some(f) = &self.flight {
            take_in(spot(f.old_phase, step));
            take_in(spot(f.old_phase, step + 1));
            [f.from, f.by, f.to].into_iter().for_each(&mut take_in);
        }
        if let Some(snare) = self.snare {
            take_in(snare.at);
        }
        let gap = |a: Cm, b: Cm, p: Cm| i64::from((a.0 - p.0).max(p.0 - b.0));
        gap(low.x, high.x, place.x).max(gap(low.y, high.y, place.y)) <= reach
    }

    /// Which part of its round it is on at a hundredth of a second: a flight still to come has not
    /// taken it further yet.
    fn phase_at(&self, cs: i64) -> u8 {
        match &self.flight {
            Some(f) if cs < f.cs => f.old_phase,
            _ => self.phase,
        }
    }

    /// Runs off at a hundredth of a second to the next spot of its round, and goes on from there.
    fn flee(&mut self, land: &HareLand, cs: i64, from: PointCm, step: i64) {
        self.phase = self.phase_at(cs);
        self.flight = Some(Flight {
            cs,
            from,
            by: land.spot(self.spot(self.phase, step)),
            to: land.spot(self.spot(self.phase, step + 1)),
            old_phase: self.phase,
            out: false,
        });
        self.phase = (self.phase + 1) % ROUND as u8;
    }

    /// Leaves the spot it is at for the first one of `round`, and keeps to that round from then on.
    fn move_to(
        &mut self,
        land: &HareLand,
        minute: Minute,
        (pose, step): (Pose, i64),
        round: [u16; ROUND],
    ) {
        let here = self.spot(self.phase_at(minute.0 * 6_000), step);
        self.round = round;
        self.phase = (-step).rem_euclid(ROUND as i64) as u8;
        self.flight = Some(Flight {
            cs: minute.0 * 6_000,
            from: pose.point,
            by: land.spot(here),
            to: land.spot(round[0]),
            old_phase: self.phase,
            out: false,
        });
    }

    /// Leaves the spot it is at to go out of the valley at `edge`.
    fn leave(&mut self, land: &HareLand, minute: Minute, (pose, step): (Pose, i64), edge: PointCm) {
        self.phase = self.phase_at(minute.0 * 6_000);
        self.flight = Some(Flight {
            cs: minute.0 * 6_000,
            from: pose.point,
            by: land.spot(self.spot(self.phase, step)),
            to: edge,
            old_phase: self.phase,
            out: true,
        });
    }

    /// Weight. A young hare is full grown at about half a year.
    pub fn grams(&self, config: &ValleyConfig, minute: Minute) -> i32 {
        let full = i64::from(config.hare_grams);
        let days = nature_age(config, minute.0 - self.birth.0);
        let grown = i64::from(config.hare_grown_days);
        let young = NEWBORN_GRAMS.min(full);
        (young + (full - young) * days.min(grown) / grown) as i32
    }

    pub fn is_grown(&self, config: &ValleyConfig, minute: Minute) -> bool {
        nature_age(config, minute.0 - self.birth.0) >= i64::from(config.hare_grown_days)
    }
}

impl Hares {
    /// Fills the land with as many hares as it can feed, of every age.
    pub fn new(config: &ValleyConfig, land: HareLand) -> Self {
        let max_cm = (land.cells_across * CELL_CM).max(HARE_GRID_CM);
        let grid_across = (max_cm / HARE_GRID_CM + 2).max(1);
        let mut rng = RngStream::for_substream(config.seed, StreamKind::Hares { day: 0 });
        let list = land.fill(config, &mut rng, land.room);
        let mut rng = outside::draws(config, Minute::ZERO, Crossing::Hares);
        let outside = land.fill(config, &mut rng, land.outside);
        let mut hares = Self {
            land: Arc::new(land),
            next_id: list.len() as u32,
            born: list.len() as i64,
            list,
            died: 0,
            came: 0,
            left: 0,
            next_outside: outside.len() as u32,
            outside,
            spot_hares: Vec::new(),
            grid_cells: Vec::new(),
            grid_across,
            indexed_len: usize::MAX,
            indexed_last_id: None,
        };
        hares.reindex();
        hares
    }

    /// The same land with this one hare on it.
    pub fn only(&self, hare: Hare) -> Self {
        let mut hares = Self {
            land: self.land.clone(),
            list: vec![hare],
            next_id: 0,
            born: 0,
            died: 0,
            came: 0,
            left: 0,
            outside: Vec::new(),
            next_outside: 0,
            spot_hares: Vec::new(),
            grid_cells: Vec::new(),
            grid_across: self.grid_across,
            indexed_len: usize::MAX,
            indexed_last_id: None,
        };
        hares.reindex();
        hares
    }

    #[inline]
    fn is_indexed(&self) -> bool {
        self.indexed_len == self.list.len()
            && self.indexed_last_id == self.list.last().map(|h| h.id)
            && !self.grid_cells.is_empty()
    }

    /// Rebuilds spatial and per-spot hare lookup indices from `self.list`.
    pub(crate) fn reindex(&mut self) {
        let spots = self.land.spots.len();
        if self.spot_hares.len() != spots {
            self.spot_hares.resize_with(spots, Vec::new);
        } else {
            for v in &mut self.spot_hares {
                v.clear();
            }
        }
        let across = self.grid_across.max(1);
        let total = (across * across) as usize;
        if self.grid_cells.len() != total {
            self.grid_cells.resize_with(total, Vec::new);
        } else {
            for v in &mut self.grid_cells {
                v.clear();
            }
        }
        let pad = SPOT_RADIUS_CM + 100;
        let cell_of = |v: i32| v.div_euclid(HARE_GRID_CM).clamp(0, across - 1);
        for (i, hare) in self.list.iter().enumerate() {
            let idx = i as u16;
            let mut min_x = i32::MAX;
            let mut min_y = i32::MAX;
            let mut max_x = i32::MIN;
            let mut max_y = i32::MIN;
            for &s in &hare.round {
                let sv = &mut self.spot_hares[usize::from(s)];
                if sv.last() != Some(&idx) {
                    sv.push(idx);
                }
                let p = self.land.spot(s);
                min_x = min_x.min(p.x.0);
                min_y = min_y.min(p.y.0);
                max_x = max_x.max(p.x.0);
                max_y = max_y.max(p.y.0);
            }
            if let Some(f) = &hare.flight {
                for p in [f.from, f.by, f.to] {
                    min_x = min_x.min(p.x.0);
                    min_y = min_y.min(p.y.0);
                    max_x = max_x.max(p.x.0);
                    max_y = max_y.max(p.y.0);
                }
            }
            if let Some(snare) = hare.snare {
                min_x = min_x.min(snare.at.x.0);
                min_y = min_y.min(snare.at.y.0);
                max_x = max_x.max(snare.at.x.0);
                max_y = max_y.max(snare.at.y.0);
            }
            let (c0, c1) = (cell_of(min_x - pad), cell_of(max_x + pad));
            let (r0, r1) = (cell_of(min_y - pad), cell_of(max_y + pad));
            for r in r0..=r1 {
                let row = (r * across) as usize;
                for c in c0..=c1 {
                    self.grid_cells[row + c as usize].push(idx);
                }
            }
        }
        self.indexed_len = self.list.len();
        self.indexed_last_id = self.list.last().map(|h| h.id);
    }

    fn index_flight(&mut self, i: usize) {
        if !self.is_indexed() {
            return;
        }
        let Some(f) = &self.list[i].flight else {
            return;
        };
        let across = self.grid_across.max(1);
        let pad = SPOT_RADIUS_CM + 100;
        let cell_of = |v: i32| v.div_euclid(HARE_GRID_CM).clamp(0, across - 1);
        let min_x = f.from.x.0.min(f.by.x.0).min(f.to.x.0);
        let max_x = f.from.x.0.max(f.by.x.0).max(f.to.x.0);
        let min_y = f.from.y.0.min(f.by.y.0).min(f.to.y.0);
        let max_y = f.from.y.0.max(f.by.y.0).max(f.to.y.0);
        let (c0, c1) = (cell_of(min_x - pad), cell_of(max_x + pad));
        let (r0, r1) = (cell_of(min_y - pad), cell_of(max_y + pad));
        let idx = i as u16;
        for r in r0..=r1 {
            let row = (r * across) as usize;
            for c in c0..=c1 {
                let cell = &mut self.grid_cells[row + c as usize];
                if let Err(pos) = cell.binary_search(&idx) {
                    cell.insert(pos, idx);
                }
            }
        }
    }

    /// If `hare` is guaranteed to lie stationary in its hollow across `[s0, s1]`, returns that pose.
    pub(crate) fn constant_pose_in(
        &self,
        config: &ValleyConfig,
        hare: &Hare,
        s0: i64,
        s1: i64,
    ) -> Option<Pose> {
        if hare.flight.is_some() || hare.snare.is_some() {
            return None;
        }
        if let (Time::Day(d0), Time::Day(d1)) = (time_at(config, s0), time_at(config, s1))
            && d0 == d1
        {
            let spot = hare.spot(hare.phase, d0);
            return Some(Pose {
                point: hare.hollow(&self.land, spot),
                doing: Doing::Resting,
            });
        }
        None
    }

    /// Where a hare is at a second of the run, and what it is doing.
    pub fn pose(&self, config: &ValleyConfig, hare: &Hare, second: i64) -> Pose {
        hare.pose_at(&self.land, time_at(config, second), second * 100)
            .0
    }

    /// The same at a hundredth of a second.
    pub fn pose_cs(&self, config: &ValleyConfig, hare: &Hare, cs: i64) -> Pose {
        let (second, part) = (cs.div_euclid(100), cs.rem_euclid(100));
        let mut pose = hare.pose_at(&self.land, time_at(config, second), cs).0;
        if part > 0 && pose.doing == Doing::Hopping {
            pose.point = between(
                pose.point,
                self.pose(config, hare, second + 1).point,
                part,
                100,
            );
        }
        pose
    }

    pub fn get(&self, id: u32) -> Option<&Hare> {
        let i = self.list.binary_search_by_key(&id, |h| h.id).ok()?;
        Some(&self.list[i])
    }

    /// A hare runs from the noise of a shot, if it is at a spot and not running already.
    pub(crate) fn startle(&mut self, config: &ValleyConfig, id: u32, cs: i64) {
        let land = Arc::clone(&self.land);
        let time = time_at(config, cs.div_euclid(100));
        let Ok(i) = self.list.binary_search_by_key(&id, |h| h.id) else {
            return;
        };
        let hare = &mut self.list[i];
        if let (pose, Some(step)) = hare.pose_at(&land, time, cs) {
            hare.snare = None;
            hare.flee(&land, cs, pose.point, step);
            self.index_flight(i);
        }
    }

    /// Where every hare is, in order of id.
    pub fn poses<'a>(
        &'a self,
        config: &ValleyConfig,
        second: i64,
    ) -> impl Iterator<Item = (&'a Hare, Pose)> + 'a {
        let time = time_at(config, second);
        self.list
            .iter()
            .map(move |h| (h, h.pose_at(&self.land, time, second * 100).0))
    }

    /// Where the hares are that are within `reach` of a place, and some that are further off, in
    /// order of id.
    pub(crate) fn poses_near<'a>(
        &'a self,
        config: &ValleyConfig,
        second: i64,
        place: PointCm,
        reach: i64,
    ) -> impl Iterator<Item = (&'a Hare, Pose)> + 'a {
        let time = time_at(config, second);
        let step = time.step();
        let mut out: Vec<(&'a Hare, Pose)> = Vec::new();
        if self.is_indexed() {
            let across = self.grid_across;
            let pad = reach as i32;
            let cell_of = |v: i32| v.div_euclid(HARE_GRID_CM).clamp(0, across - 1);
            let (c0, c1) = (cell_of(place.x.0 - pad), cell_of(place.x.0 + pad));
            let (r0, r1) = (cell_of(place.y.0 - pad), cell_of(place.y.0 + pad));
            if c0 == c1 && r0 == r1 {
                let cell = &self.grid_cells[(r0 * across + c0) as usize];
                for &idx in cell {
                    let h = &self.list[usize::from(idx)];
                    if h.may_be_near(&self.land, step, place, reach) {
                        out.push((h, h.pose_at(&self.land, time, second * 100).0));
                    }
                }
            } else {
                let mut cands: Vec<u16> = Vec::with_capacity(32);
                for r in r0..=r1 {
                    let row = (r * across) as usize;
                    for c in c0..=c1 {
                        cands.extend_from_slice(&self.grid_cells[row + c as usize]);
                    }
                }
                cands.sort_unstable();
                cands.dedup();
                for idx in cands {
                    let h = &self.list[usize::from(idx)];
                    if h.may_be_near(&self.land, step, place, reach) {
                        out.push((h, h.pose_at(&self.land, time, second * 100).0));
                    }
                }
            }
        } else {
            for h in &self.list {
                if h.may_be_near(&self.land, step, place, reach) {
                    out.push((h, h.pose_at(&self.land, time, second * 100).0));
                }
            }
        }
        out.into_iter()
    }

    /// Whether any hare goes along a run on its round.
    pub fn use_run(&self, run: RunKey) -> bool {
        self.list.iter().any(|h| {
            (0..ROUND).any(|i| {
                let next = h.round[(i + 1) % ROUND];
                (h.round[i], next) == run || (next, h.round[i]) == run
            })
        })
    }

    /// Every time a hare gets to one of `points` on the runs from second `from` until `to`: the
    /// second, the hare's place in the list, and the number of the point.
    pub(crate) fn passing(
        &self,
        config: &ValleyConfig,
        points: &BTreeMap<RunKey, Vec<(usize, PointCm)>>,
        from: i64,
        to: i64,
    ) -> Vec<(i64, usize, usize)> {
        let mut passing = Vec::new();
        for leg in legs_between(config, from, to) {
            for (i, hare) in self.list.iter().enumerate() {
                hare.passes(&self.land, leg, points, |second, point| {
                    if (from..to).contains(&second) {
                        passing.push((second, i, point));
                    }
                });
            }
        }
        passing
    }

    /// Feeds everything that can differ between two runs to a digest.
    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        for v in [self.born, self.died, self.came, self.left] {
            write(v);
        }
        write(i64::from(self.next_outside));
        for h in self.list.iter().chain(&self.outside) {
            write(i64::from(h.id));
            write(h.death.0);
            write(i64::from(h.phase));
            write(i64::from(h.round[0]));
            write(h.flight.as_ref().map_or(-1, |f| f.cs));
        }
    }

    /// How many of `list` come to each spot.
    fn users(&self, list: &[Hare]) -> Vec<i32> {
        let mut users = vec![0; self.land.spots.len()];
        for s in list.iter().flat_map(|h| h.round) {
            users[usize::from(s)] += 1;
        }
        users
    }

    /// Hares that set out over the edge before `minute` are gone.
    pub(crate) fn go_out(&mut self, minute: Minute) {
        let gone = |h: &Hare| {
            h.snare.is_none()
                && h.flight
                    .as_ref()
                    .is_some_and(|f| f.out && f.cs < minute.0 * 6_000)
        };
        let before = self.list.len();
        self.list.retain(|h| !gone(h));
        if self.list.len() < before {
            self.left += (before - self.list.len()) as i64;
            self.reindex();
        }
    }

    /// The night of the hares outside, by the rules of those in here. Young ones that have found
    /// emptier land in the valley come in over the edge. `users` are the hares here at each spot.
    fn night_outside(
        &mut self,
        config: &ValleyConfig,
        minute: Minute,
        rng: &mut RngStream,
        open: &dyn Fn(u16) -> bool,
        users: &mut [i32],
    ) {
        let land = Arc::clone(&self.land);
        let night = Night {
            land: &land,
            config,
            minute,
            time: time_at(config, minute.0 * 60),
        };
        let all = |_: u16| true;
        let mut going = outside::one(rng);
        let mut rng = outside::one(rng);
        self.outside.retain(|h| h.death > minute);
        let mut theirs = self.users(&self.outside);
        let over = Over {
            rng: &mut going,
            open,
            users,
            stays: true,
        };
        let crossed = night.look_round(&mut self.outside, &mut rng, &all, &mut theirs, over);
        let next = &mut self.next_outside;
        night.breed(
            &mut self.outside,
            &mut rng,
            &all,
            &mut theirs,
            land.outside,
            next,
        );
        for Crossed {
            hare: i,
            edge,
            round,
            crowd: own,
        } in crossed
        {
            // Another may have come to the same land before it.
            if crowd(users, &round) + ROUND as i32 > own {
                continue;
            }
            for s in round {
                users[usize::from(s)] += 1;
            }
            let phase = (-night.time.step()).rem_euclid(ROUND as i64) as u8;
            self.list.push(Hare {
                id: self.next_id,
                round,
                phase,
                flight: Some(Flight {
                    cs: minute.0 * 6_000,
                    from: edge,
                    by: edge,
                    to: land.spot(round[0]),
                    old_phase: phase,
                    out: false,
                }),
                ..self.outside[i].clone()
            });
            self.next_id += 1;
            self.came += 1;
        }
    }
}

fn hare_life_minutes(config: &ValleyConfig) -> u32 {
    minutes_by_year(config, i64::from(config.hare_life_days)) as u32
}

/// Visits a night by all hares to the spots of a round.
fn crowd(users: &[i32], round: &[u16; ROUND]) -> i32 {
    round.iter().map(|&s| users[usize::from(s)]).sum()
}

/// Hares close to somebody's way run off as they pass. `way` holds the corners of the walk and the
/// milliseconds after `minute` at which the walker gets to each.
pub fn pass_through(state: &mut ValleyState, minute: Minute, way: &[(PointCm, i64)]) {
    pass_quietly(state, minute, way, FLUSH_CM, false);
}

/// From how far hares run from somebody, who may be creeping.
pub(crate) fn flush_cm(seed: u32, id: usize, minute: Minute, creeps: bool) -> i64 {
    if !creeps {
        return FLUSH_CM;
    }
    let kind = StreamKind::Stalk {
        minute,
        forager_id: id as u32,
    };
    let share = 300 + i64::from(RngStream::for_substream(seed, kind).int(700));
    FLUSH_CM * share / 1_000
}

/// Returns the hare that one who looks for them sees first, and the minute.
/// `pass_through` for somebody whom hares only notice from `flush_cm`.
pub(crate) fn pass_quietly(
    state: &mut ValleyState,
    minute: Minute,
    way: &[(PointCm, i64)],
    flush_cm: i64,
    looks: bool,
) -> Option<(Minute, u32)> {
    if !state.hares.is_indexed() {
        state.hares.reindex();
    }
    let land = Arc::clone(&state.hares.land);
    let mut raw_met: Vec<(u16, usize, i64, i64)> = Vec::new();
    for (i, pair) in way.windows(2).enumerate() {
        let (a, b) = (pair[0].0, pair[1].0);
        land.spots_met_into(a, b, i, &mut raw_met);
    }
    if raw_met.is_empty() {
        return None;
    }
    let mut met: Vec<(Minute, u16, usize)> = raw_met
        .into_iter()
        .map(|(spot, i, along, whole)| {
            let ((_, start), (_, end)) = (way[i], way[i + 1]);
            let at = minute.0 * 60 + (start + (end - start) * along / whole.max(1)) / 1_000;
            (Minute(at.div_euclid(60)), spot, i)
        })
        .collect();
    if looks {
        met.sort_by_key(|m| m.0);
    }
    let mut fled_indices: Vec<usize> = Vec::new();
    let mut seen_res = None;
    'outer: for (when, spot, i) in met {
        let (a, b) = (way[i].0, way[i + 1].0);
        let second = when.0 * 60;
        let time = time_at(&state.config, second);
        let step = time.step();
        let visitors_len = state.hares.spot_hares[usize::from(spot)].len();
        for vi in 0..visitors_len {
            let hare_idx = usize::from(state.hares.spot_hares[usize::from(spot)][vi]);
            let hare = &mut state.hares.list[hare_idx];
            if hare.spot(hare.phase, step) != spot && hare.spot(hare.phase, step + 1) != spot {
                continue;
            }
            if hare
                .flight
                .as_ref()
                .is_some_and(|f| f.cs.div_euclid(6_000) + 1 >= when.0)
            {
                continue;
            }
            let (pose, Some(at_step)) = hare.pose_at(&land, time, second * 100) else {
                continue;
            };
            // Who looks for hares sees one that is up before it takes notice of them, and stops.
            let seen_from = match pose.doing {
                Doing::Feeding | Doing::Hopping => MEET_CM,
                Doing::Resting if flush_cm < SITS_CM => SITS_CM,
                _ => 0,
            };
            if looks && when > minute && away_from_line(pose.point, a, b).0 < seen_from {
                seen_res = Some((when, hare.id));
                break 'outer;
            }
            if hare.spot(hare.phase, at_step) == spot
                && away_from_line(pose.point, a, b).0 <= flush_cm
            {
                // It will not come by the trap that would have caught it.
                hare.snare = None;
                hare.flee(&land, second * 100, pose.point, at_step);
                fled_indices.push(hare_idx);
            }
        }
    }
    for idx in fled_indices {
        state.hares.index_flight(idx);
    }
    seen_res
}

/// How far `p` lies from the line `a`–`b` in cm, and how far along the line its nearest point is.
#[inline]
pub(crate) fn away_from_line(p: PointCm, a: PointCm, b: PointCm) -> (i64, i64, i64) {
    let whole = i64::from(distance(a, b).0);
    away_from_line_with_whole(p, a, b, whole)
}

#[inline]
fn away_from_line_with_whole(p: PointCm, a: PointCm, b: PointCm, whole: i64) -> (i64, i64, i64) {
    if whole == 0 {
        return (i64::from(distance(p, a).0), 0, 0);
    }
    let dot = i64::from(p.x.0 - a.x.0) * i64::from(b.x.0 - a.x.0)
        + i64::from(p.y.0 - a.y.0) * i64::from(b.y.0 - a.y.0);
    let along = (dot / whole).clamp(0, whole);
    (
        i64::from(distance(p, between(a, b, along, whole)).0),
        along,
        whole,
    )
}

/// What young hares find that look over the edge.
struct Over<'a> {
    rng: &'a mut RngStream,
    open: &'a dyn Fn(u16) -> bool,
    users: &'a [i32],
    /// Whether another takes the place of one that goes.
    stays: bool,
}

/// A hare that goes over the edge, by its place in the list.
struct Crossed {
    hare: usize,
    edge: PointCm,
    /// Its round on the other side.
    round: [u16; ROUND],
    /// Visits a night by others where it was.
    crowd: i32,
}

/// Midnight on one side of the edge.
struct Night<'a> {
    land: &'a HareLand,
    config: &'a ValleyConfig,
    minute: Minute,
    time: Time,
}

impl Night<'_> {
    /// Young hares move on to emptier land, some of them over the edge.
    fn look_round(
        &self,
        list: &mut [Hare],
        rng: &mut RngStream,
        open: &dyn Fn(u16) -> bool,
        users: &mut [i32],
        over: Over<'_>,
    ) -> Vec<Crossed> {
        let Self {
            land,
            config,
            minute,
            time,
        } = *self;
        let nature = natural_days(config, minute);
        let mut crossed = Vec::new();
        for (i, hare) in list.iter_mut().enumerate() {
            if hare.is_grown(config, minute)
                || !nature.clone().any(|_| rng.int(YOUNG_LOOK_ROUND_DAYS) == 0)
            {
                continue;
            }
            let (pose, Some(step)) = hare.pose_at(land, time, minute.0 * 6_000) else {
                continue;
            };
            let here = usize::from(hare.spot(hare.phase, step));
            let runs = land.runs[here].iter().filter(|&&s| open(s));
            let ways_over = land.over[here].iter().map(|&(s, edge)| (s, Some(edge)));
            let ways: Vec<(u16, Option<PointCm>)> =
                runs.map(|&s| (s, None)).chain(ways_over).collect();
            if ways.is_empty() {
                continue;
            }
            let (to, edge) = ways[rng.int(ways.len() as u32) as usize];
            for s in hare.round {
                users[usize::from(s)] -= 1;
            }
            // Worth it only where there is food for one more hare than here.
            let own = crowd(users, &hare.round);
            let better =
                |users: &[i32], round: &[u16; ROUND]| crowd(users, round) + ROUND as i32 <= own;
            if let Some(edge) = edge {
                let round = if (over.open)(to) {
                    land.emptiest_round(over.rng, to, over.open, over.users)
                } else {
                    None
                };
                if let Some(round) = round.filter(|r| better(over.users, r)) {
                    hare.leave(land, minute, (pose, step), edge);
                    crossed.push(Crossed {
                        hare: i,
                        edge,
                        round,
                        crowd: own,
                    });
                    if !over.stays {
                        continue;
                    }
                }
            } else {
                let round = land.emptiest_round(rng, to, open, users);
                if let Some(round) = round.filter(|r| better(users, r)) {
                    hare.move_to(land, minute, (pose, step), round);
                }
            }
            for s in hare.round {
                users[usize::from(s)] += 1;
            }
        }
        crossed
    }

    /// In the warm half of the year females have young, where there is food for them: on this land
    /// there is some for `room` hares. Gives how many were born, and how many of them died.
    fn breed(
        &self,
        list: &mut Vec<Hare>,
        rng: &mut RngStream,
        open: &dyn Fn(u16) -> bool,
        users: &mut [i32],
        room: usize,
        next_id: &mut u32,
    ) -> (i64, i64) {
        let Self {
            land,
            config,
            minute,
            time,
        } = *self;
        let (mut born, mut died) = (0, 0);
        if !is_warm_half(config, minute) {
            return (born, died);
        }
        let mut males = vec![false; land.spots.len()];
        for hare in list.iter() {
            if !hare.female && hare.is_grown(config, minute) {
                for s in hare.round {
                    males[usize::from(s)] = true;
                }
            }
        }
        // Food for as many hares as an even spread of them would leave at one round.
        let room = (room * ROUND * ROUND / land.spots.len().max(1)) as i32;
        let life = hare_life_minutes(config);
        for i in 0..list.len() {
            let mother = &list[i];
            if !mother.female
                || !mother.is_grown(config, minute)
                || !mother.round.iter().any(|&s| males[usize::from(s)])
            {
                continue;
            }
            // A year's young all come in its warm half.
            let young = 2 * config.hare_young_per_year.max(0) as u64;
            let step = time.step();
            let here = mother.spot(mother.phase, step);
            for _ in natural_days(config, minute) {
                if !rng.chance_in(young, REAL_DAYS as u64) {
                    continue;
                }
                let round = land.emptiest_round(rng, here, open, users);
                let draw = (rng.int(2) == 0, rng.int(life));
                born += 1;
                let Some(round) = round.filter(|r| crowd(users, r) + (ROUND as i32) <= room) else {
                    died += 1;
                    continue;
                };
                for s in round {
                    users[usize::from(s)] += 1;
                }
                let id = *next_id;
                *next_id += 1;
                list.push(Hare {
                    id,
                    female: draw.0,
                    birth: minute,
                    death: Minute(minute.0 + i64::from(draw.1) + 1),
                    round,
                    phase: (-step).rem_euclid(ROUND as i64) as u8,
                    flight: None,
                    snare: None,
                });
            }
        }
        (born, died)
    }
}

/// Midnight: old hares die, those with people at their spots move off, young ones move on to emptier
/// land, and females have young where there is food for them.
pub fn hares_at_midnight(state: &mut ValleyState, minute: Minute) {
    let land = Arc::clone(&state.hares.land);
    let day = day_of(minute);
    debug_assert_eq!(minute_of_day(minute), 0);
    let mut rng = RngStream::for_substream(
        state.config.seed,
        StreamKind::Hares {
            day: day.max(0) as u32,
        },
    );
    state.hares.go_out(minute);
    let before = state.hares.list.len();
    state.hares.list.retain(|h| h.death > minute);
    state.hares.died += (before - state.hares.list.len()) as i64;

    let mut taken = vec![false; land.spots.len()];
    for p in state.foragers.iter().filter(|p| p.alive) {
        for spot in land.spots_near(p.hearth, HEARTH_CLEARANCE_CM) {
            taken[usize::from(spot)] = true;
        }
    }
    let open = |s: u16| !taken[usize::from(s)];
    let second = minute.0 * 60;
    let time = time_at(&state.config, second);

    for hare in &mut state.hares.list {
        if hare.round.iter().all(|&s| open(s)) {
            continue;
        }
        let (pose, Some(step)) = hare.pose_at(&land, time, second * 100) else {
            continue;
        };
        let here = hare.spot(hare.phase, step);
        let ways: Vec<u16> = std::iter::once(here)
            .chain(land.runs[usize::from(here)].iter().copied())
            .filter(|&s| open(s))
            .collect();
        // With people all round it, it first gets away along any run.
        let to = if ways.is_empty() {
            let any = &land.runs[usize::from(here)];
            any[rng.int(any.len() as u32) as usize]
        } else {
            ways[rng.int(ways.len() as u32) as usize]
        };
        let round = land
            .draw_round(&mut rng, to, &open)
            .or_else(|| land.draw_round(&mut rng, to, &|_| true));
        let Some(round) = round else { continue };
        hare.move_to(&land, minute, (pose, step), round);
    }

    let config = &state.config;
    let night = Night {
        land: &land,
        config,
        minute,
        time,
    };
    let mut users = state.hares.users(&state.hares.list);
    let outside_users = state.hares.users(&state.hares.outside);
    let mut crossings = outside::draws(config, minute, Crossing::Hares);
    let over = Over {
        rng: &mut outside::one(&mut crossings),
        open: &|_| true,
        users: &outside_users,
        stays: false,
    };
    let hares = &mut state.hares;
    night.look_round(&mut hares.list, &mut rng, &open, &mut users, over);
    hares.night_outside(config, minute, &mut crossings, &open, &mut users);
    let next = &mut hares.next_id;
    let (born, died) = night.breed(
        &mut hares.list,
        &mut rng,
        &open,
        &mut users,
        land.room,
        next,
    );
    hares.born += born;
    hares.died += died;
    hares.reindex();
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A hare that is about to run from somebody runs from where it is when a noise startles it first.
    #[test]
    fn a_hare_startled_before_it_would_have_run_stays_where_it_was() {
        let mut state = crate::engine::create_valley(ValleyConfig::default()).unwrap();
        let config = state.config.clone();
        let ids: Vec<u32> = state.hares.list.iter().map(|h| h.id).collect();
        let cs = 12 * 60 * 6_000;
        let at = |state: &ValleyState, id: u32, cs: i64| {
            let hare = state.hares.get(id).unwrap();
            state.hares.pose_cs(&config, hare, cs).point
        };
        for id in ids {
            let (before, soon) = (at(&state, id, cs), at(&state, id, cs + 100));
            state.hares.startle(&config, id, cs + 12_000);
            state.hares.startle(&config, id, cs + 24);
            assert_eq!(at(&state, id, cs), before, "hare {id}");
            let ran = distance(at(&state, id, cs + 100), soon).0;
            assert!(ran < 1_500, "hare {id} is {ran} cm off within a second");
        }
    }

    /// The quick look round misses no hare, not even one that has just been put to flight.
    #[test]
    fn the_hares_near_a_place_are_all_found() {
        let mut state = crate::engine::create_valley(ValleyConfig::default()).unwrap();
        let ids: Vec<u32> = state.hares.list.iter().map(|h| h.id).collect();
        let config = state.config.clone();
        let mut near = 0;
        for i in 0..600_i64 {
            let second = i * 1_237;
            for id in ids.iter().skip(i as usize % 5).step_by(5) {
                state.hares.startle(&config, *id, second * 100 - 300);
            }
            let someone = &state.hares.list[i as usize % ids.len()];
            let p = state.hares.pose(&config, someone, second).point;
            let place = PointCm::new(Cm(p.x.0 + 3_000), Cm(p.y.0 - 5_000));
            let within = |x: &(&Hare, Pose)| i64::from(distance(x.1.point, place).0) <= 10_000;
            let found = |all: Vec<(&Hare, Pose)>| -> Vec<(u32, PointCm)> {
                all.iter()
                    .filter(|x| within(x))
                    .map(|x| (x.0.id, x.1.point))
                    .collect()
            };
            let all = found(state.hares.poses(&config, second).collect());
            let quick = found(
                state
                    .hares
                    .poses_near(&config, second, place, 10_000)
                    .collect(),
            );
            assert_eq!(all, quick, "second {second}");
            near += all.len();
        }
        assert!(near > 600, "{near}");
    }
}
