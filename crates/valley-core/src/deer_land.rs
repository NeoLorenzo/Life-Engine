//! The feeding grounds, ways and drinking places of the deer, fixed when the valley is made.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Arc;

use crate::config::ValleyConfig;
use crate::deer::Species;
use crate::geometry::{distance, distance_sq, is_far};
use crate::hares::{away_from_line, line_is_walkable};
use crate::layout::{ValleyLayout, on_main_land};
use crate::mesh::{
    GROUND_AREA, GroundMesh, circle_walkable, plane_height, triangle_at, walkable_at,
};
use crate::places::{PATCH_CM, PlaceTable};
use crate::rng::{RngStream, StreamKind};
use crate::routes::{BankMemory, NavMap};
use crate::units::{Cm, PointCm};
use crate::view::PlaceKind;

/// Dry open land round the middle of a feeding ground.
pub const GROUND_RADIUS_CM: i32 = 3_000;
/// Dry land round the middle of a drinking place.
pub const SHORE_RADIUS_CM: i32 = 800;
/// Feeding grounds lie about this far apart.
const SIDE_CM: i32 = 30_000;
const LONGEST_WAY_CM: i32 = SIDE_CM * 8 / 5;
/// Deer on a way keep within this distance of its middle line.
const WAY_HALF_CM: i32 = 500;
/// The furthest a drinking place lies from its ground.
const TO_WATER_CM: i32 = 45_000;
/// Deer at a drinking place spread out along this much of the bank to either side.
const BANK_REACH_CM: i32 = 1_600;
/// Where a deer stands to drink, and the edge of the water before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bank {
    pub stand: PointCm,
    pub water: PointCm,
}

/// The middle of the shore edge `id`, and straight back from it on land, as far as a deer reaches
/// with its head.
fn bank_at(mesh: &GroundMesh, id: usize) -> Bank {
    let corner = |e: usize| mesh.tv[e] as usize;
    let (a, b) = (corner(id), corner(id / 3 * 3 + (id + 1) % 3));
    let dx = i64::from(mesh.vx[b] - mesh.vx[a]);
    let dy = i64::from(mesh.vy[b] - mesh.vy[a]);
    let long = (dx * dx + dy * dy).isqrt().max(1);
    let water = PointCm::new(
        Cm((mesh.vx[a] + mesh.vx[b]) / 2),
        Cm((mesh.vy[a] + mesh.vy[b]) / 2),
    );
    // The land lies left of its shore edge.
    let stand = PointCm::new(
        Cm(water.x.0 - (dy * HEAD_CM / long) as i32),
        Cm(water.y.0 + (dx * HEAD_CM / long) as i32),
    );
    Bank { stand, water }
}

/// From the middle of a deer to its mouth when it drinks.
const HEAD_CM: i64 = 75;
/// How far a deer keeps from the middle of a tree, a hazel, a berry bush and a stone.
const TREE_CM: i32 = 80;
const HAZEL_CM: i32 = 120;
const BERRY_CM: i32 = 90;
const STONE_CM: i32 = 60;
/// A deer starts to go round a plant this far before it.
const BEND_CM: i64 = 250;
/// Deer keep this far from a hearth in use, on their grounds and on their ways. Estimate.
const HEARTH_TO_GROUND_CM: i64 = 20_000;
const HEARTH_TO_WAY_CM: i64 = 8_000;
const HUT_CM: i64 = 1_000;

/// Which grounds and ways deer keep off because people live there.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Shut {
    pub nodes: BTreeSet<u16>,
    ways: BTreeSet<(u16, u16)>,
}

impl Shut {
    pub fn way(&self, a: u16, b: u16) -> bool {
        self.nodes.contains(&b) || self.ways.contains(&(a.min(b), a.max(b)))
    }
}

/// A straight way to a node, and the deepest water on it in cm.
#[derive(Debug, Clone, Copy)]
struct Way {
    to: u16,
    deep: i32,
}

#[derive(Debug, Clone)]
pub struct DeerLand {
    places: Arc<PlaceTable>,
    /// The middles of the feeding grounds, after them those of the drinking places, and last the
    /// places at the edge of the valley where deer come in and go out.
    pub nodes: Vec<PointCm>,
    /// How many of the nodes are feeding grounds.
    pub grounds: usize,
    /// Where a straight way leads from each node.
    ways: Vec<Vec<Way>>,
    /// Dry places at the edge of the water, for each drinking place.
    banks: Vec<Vec<Bank>>,
    /// Trees and bushes on each ground.
    pub cover: Vec<i32>,
    pub most_cover: i32,
    /// Grams of food a ground holds at the end of the growing season, for each species.
    pub(crate) room: [i32; 2],
    pub(crate) land_cm2: i128,
}

impl DeerLand {
    pub(crate) fn new(config: &ValleyConfig, nav: &NavMap, layout: &ValleyLayout) -> Self {
        let mesh = &nav.mesh;
        let across = (config.valley_size_cm.0 / SIDE_CM).max(1);
        let mut rng = RngStream::for_substream(config.seed, StreamKind::DeerLand);
        let mut nodes = Vec::new();
        for row in 0..across {
            for col in 0..across {
                let edge = GROUND_RADIUS_CM + 300;
                let span = (SIDE_CM - 2 * edge) as u32;
                nodes.extend((0..12).find_map(|_| {
                    let p = PointCm::new(
                        Cm(col * SIDE_CM + edge + rng.int(span) as i32),
                        Cm(row * SIDE_CM + edge + rng.int(span) as i32),
                    );
                    (on_main_land(mesh, p) && circle_walkable(mesh, p, Cm(GROUND_RADIUS_CM)))
                        .then_some(p)
                }));
            }
        }
        let grounds = nodes.len();
        let mut ways = vec![Vec::new(); grounds];
        let dry = |a: PointCm, b: PointCm| {
            [0, -1, 1, -2, 2].iter().all(|side| {
                let off = side * WAY_HALF_CM / 2;
                line_is_walkable(mesh, aside(a, a, b, off), aside(b, a, b, off))
            })
        };
        let longest = i64::from(LONGEST_WAY_CM).pow(2) as u64;
        for a in 0..grounds {
            for b in a + 1..grounds {
                if distance_sq(nodes[a], nodes[b]) > longest {
                    continue;
                }
                let deep = if dry(nodes[a], nodes[b]) {
                    0
                } else {
                    deepest(mesh, nodes[a], nodes[b])
                };
                if deep <= Species::Red.wades_cm() {
                    ways[a].push(Way { to: b as u16, deep });
                    ways[b].push(Way { to: a as u16, deep });
                }
            }
        }
        let mut banks = Vec::new();
        for ground in 0..grounds {
            let at = nodes[ground];
            let near = |reach: i32, from: PointCm| {
                let sq = i64::from(reach).pow(2) as u64;
                nav.access_banks
                    .iter()
                    .filter(move |b| distance_sq(b.point, from) <= sq)
            };
            let mut shores: Vec<PointCm> = near(TO_WATER_CM, at).map(|b| b.point).collect();
            shores.sort_by_key(|b| (distance_sq(*b, at), b.x, b.y));
            let found = shores.iter().step_by(4).take(60).find_map(|&bank| {
                let far = i64::from(distance(bank, at).0);
                let back = i64::from(SHORE_RADIUS_CM + 150);
                if far < i64::from(GROUND_RADIUS_CM) + back {
                    return None;
                }
                let middle = crate::hares::between(bank, at, back, far);
                if !circle_walkable(mesh, middle, Cm(SHORE_RADIUS_CM)) || !dry(at, middle) {
                    return None;
                }
                let mut stands: Vec<Bank> = Vec::new();
                let mut edge: Vec<&BankMemory> = near(BANK_REACH_CM, middle).collect();
                edge.sort_by_key(|b| (distance_sq(b.point, bank), b.point.x, b.point.y));
                for edge in edge {
                    let place = bank_at(mesh, edge.id);
                    let b = place.stand;
                    let apart = |o: &Bank| distance(o.stand, b).0 >= 220;
                    if stands.iter().all(apart)
                        && walkable_at(mesh, b)
                        && line_is_walkable(mesh, middle, b)
                        && layout.places.is_clear(b, HAZEL_CM + 5)
                    {
                        stands.push(place);
                    }
                }
                stands.truncate(8);
                (stands.len() >= 2).then_some((middle, stands))
            });
            if let Some((middle, stands)) = found {
                let way = |to: usize| Way {
                    to: to as u16,
                    deep: 0,
                };
                ways[ground].push(way(nodes.len()));
                ways.push(vec![way(ground)]);
                nodes.push(middle);
                banks.push(stands);
            }
        }
        // Where the valley can be left: straight out from a ground, or a little to one side.
        let size = config.valley_size_cm.0;
        let rim = SHORE_RADIUS_CM + 10;
        for ground in 0..grounds {
            let at = nodes[ground];
            for out in 0..4 {
                let spot = [0, -1, 1, -2, 2]
                    .into_iter()
                    .map(|aside| {
                        let (x, y) = (
                            at.x.0 + aside * SIDE_CM / 8,
                            at.y.0 + aside * SIDE_CM / 8,
                        );
                        let (x, y) = match out {
                            0 => (rim, y),
                            1 => (size - rim, y),
                            2 => (x, rim),
                            _ => (x, size - rim),
                        };
                        PointCm::new(Cm(x), Cm(y))
                    })
                    .find(|&p| {
                        distance_sq(at, p) <= longest
                            && circle_walkable(mesh, p, Cm(SHORE_RADIUS_CM))
                            && dry(at, p)
                    });
                let Some(spot) = spot else { continue };
                let way = |to: usize| Way {
                    to: to as u16,
                    deep: 0,
                };
                ways[ground].push(way(nodes.len()));
                ways.push(vec![way(ground)]);
                nodes.push(spot);
            }
        }
        let cover: Vec<i32> = nodes[..grounds]
            .iter()
            .map(|p| {
                let mut n = 0;
                layout
                    .places
                    .for_each_patch_within(p.x.0, p.y.0, PATCH_CM, |patch| {
                        let grown = layout
                            .places
                            .places_in(patch)
                            .filter(|&id| layout.places.kind[id].is_cover());
                        n += grown.map(|id| layout.places.plant_count(id)).sum::<i32>();
                    });
                n
            })
            .collect();
        let land_cm2 = mesh
            .region_area2
            .get(&mesh.main_region)
            .map_or(0, |a| a / 2);
        let hectares = land_cm2 / 100_000_000;
        let room = |kg: i32| (hectares * i128::from(kg) * 1_000 / grounds.max(1) as i128) as i32;
        Self {
            places: Arc::clone(&layout.places),
            grounds,
            most_cover: cover.iter().copied().max().unwrap_or(0).max(1),
            cover,
            nodes,
            ways,
            banks,
            room: [
                room(config.red_deer_food_kg_per_hectare),
                room(config.roe_deer_food_kg_per_hectare),
            ],
            land_cm2,
        }
    }

    pub fn node(&self, id: u16) -> PointCm {
        self.nodes[usize::from(id)]
    }

    pub fn is_ground(&self, node: u16) -> bool {
        usize::from(node) < self.grounds
    }

    /// Whether a node is where deer come into the valley and go out of it.
    pub(crate) fn is_way_out(&self, node: u16) -> bool {
        usize::from(node) >= self.grounds + self.banks.len()
    }

    pub(crate) fn ways_out(&self) -> impl Iterator<Item = u16> + use<> {
        (self.grounds + self.banks.len()) as u16..self.nodes.len() as u16
    }

    pub fn nearest_ground(&self, at: PointCm) -> Option<u16> {
        (0..self.grounds)
            .min_by_key(|&i| distance_sq(self.nodes[i], at))
            .map(|i| i as u16)
    }

    /// The grounds a way leads to from a node, through no water too deep for the species.
    pub(crate) fn ways(&self, species: Species, node: u16) -> impl Iterator<Item = u16> + '_ {
        self.ways[usize::from(node)]
            .iter()
            .filter(move |w| w.deep <= species.wades_cm() && self.is_ground(w.to))
            .map(|w| w.to)
    }

    /// The drinking place of a ground.
    pub(crate) fn shore(&self, ground: u16) -> Option<u16> {
        let ways = &self.ways[usize::from(ground)];
        ways.iter()
            .map(|w| w.to)
            .find(|&n| !self.is_ground(n) && !self.is_way_out(n))
    }

    pub(crate) fn banks(&self, node: u16) -> &[Bank] {
        &self.banks[usize::from(node) - self.grounds]
    }

    /// The grounds to go by from `from` to `to`, `to` among them.
    pub(crate) fn way_to(
        &self,
        species: Species,
        from: u16,
        to: u16,
        shut: &Shut,
    ) -> Option<VecDeque<u16>> {
        let mut before = vec![None; self.nodes.len()];
        let mut next = VecDeque::from([from]);
        before[usize::from(from)] = Some(from);
        while let Some(at) = next.pop_front() {
            if at == to {
                let mut way = VecDeque::new();
                let mut at = to;
                while at != from {
                    way.push_front(at);
                    at = before[usize::from(at)]?;
                }
                return Some(way);
            }
            for n in self.ways(species, at) {
                if before[usize::from(n)].is_none() && !shut.way(at, n) {
                    before[usize::from(n)] = Some(at);
                    next.push_back(n);
                }
            }
        }
        None
    }

    /// For each ground and drinking place, the first of those it is joined to by ways.
    pub(crate) fn parts(&self, species: Species, shut: &Shut) -> Vec<u16> {
        let mut part = vec![u16::MAX; self.nodes.len()];
        for first in 0..self.nodes.len() as u16 {
            let mut next = vec![first];
            while let Some(at) = next.pop() {
                if part[usize::from(at)] != u16::MAX {
                    continue;
                }
                part[usize::from(at)] = first;
                next.extend(self.ways(species, at).filter(|&n| !shut.way(at, n)));
                next.extend(self.shore(at).filter(|_| self.is_ground(at)));
            }
        }
        part
    }

    /// What lies too close to people: `hearths` in use, and `huts` that stand.
    pub(crate) fn shut_by(&self, hearths: &[PointCm], huts: &[PointCm]) -> Shut {
        let mut shut = Shut::default();
        let fires = hearths
            .iter()
            .map(|h| (*h, HEARTH_TO_GROUND_CM, HEARTH_TO_WAY_CM));
        let huts = huts.iter().map(|h| (*h, HUT_CM, HUT_CM));
        for (at, to_ground, to_way) in fires.chain(huts) {
            let reach = i64::from(LONGEST_WAY_CM) + to_ground;
            for a in 0..self.nodes.len() as u16 {
                if is_far(self.node(a), at, reach) {
                    continue;
                }
                let far = i64::from(distance(self.node(a), at).0);
                if far > reach {
                    continue;
                }
                let own = if self.is_ground(a) {
                    to_ground.max(HUT_CM + i64::from(GROUND_RADIUS_CM))
                } else {
                    to_way.max(HUT_CM + i64::from(BANK_REACH_CM))
                };
                if far <= own {
                    shut.nodes.insert(a);
                }
                for b in self.ways[usize::from(a)]
                    .iter()
                    .map(|w| w.to)
                    .filter(|&b| b > a)
                {
                    if away_from_line(at, self.node(a), self.node(b)).0 <= to_way {
                        shut.ways.insert((a, b));
                    }
                }
            }
        }
        shut
    }

    /// How close somebody at `person` must be for deer at `deer` to notice them: less far the more
    /// trees and bushes stand between.
    pub fn noticed_cm(&self, species: Species, deer: PointCm, person: PointCm) -> i64 {
        self.noticed_from(species, deer, person, 0)
    }

    /// `noticed_cm`, or anything less than `least` where it is less than that.
    pub(crate) fn noticed_from(
        &self,
        species: Species,
        deer: PointCm,
        person: PointCm,
        least: i64,
    ) -> i64 {
        let noticed = |hidden: i64| species.flight_cm() * 12 / (12 + hidden);
        let places = &self.places;
        let middle = crate::hares::between(deer, person, 1, 2);
        let whole = i64::from(distance(deer, person).0);
        // Twice the area between the line and a point is its distance from the line times `whole`.
        let (dx, dy) = (
            i64::from(person.x.0 - deer.x.0),
            i64::from(person.y.0 - deer.y.0),
        );
        let is_near = |p: PointCm, reach: i64| {
            let (px, py) = (i64::from(p.x.0 - deer.x.0), i64::from(p.y.0 - deer.y.0));
            (px * dy - py * dx).abs() <= reach * whole
        };
        let mut hidden = 0;
        places.for_each_patch_within(
            middle.x.0,
            middle.y.0,
            (whole / 2) as i32 + PATCH_CM,
            |patch| {
                // The corners of a patch are nearly three quarters of its side from its middle.
                if !is_near(places.patch_middle(patch), i64::from(PATCH_CM) * 3 / 4)
                    || noticed(hidden) < least
                {
                    return;
                }
                for id in places.places_in(patch) {
                    if noticed(hidden) < least {
                        return;
                    }
                    let wide = match places.kind[id] {
                        PlaceKind::WoodStand => 50,
                        PlaceKind::HazelThicket => 150,
                        PlaceKind::BerryThicket => 60,
                        _ => continue,
                    };
                    for plant in places.plants(id) {
                        let plant = places.plant_point(plant);
                        if !is_near(plant, wide + 5) {
                            continue;
                        }
                        let (off, along, _) = away_from_line(plant, deer, person);
                        hidden += i64::from(off <= wide && along > 200 && along + 200 < whole);
                    }
                }
            },
        );
        noticed(hidden)
    }

    /// Visits the plants and stones near `p`, with how far a deer keeps from each.
    fn plants_near(&self, p: PointCm, reach: i32, mut visit: impl FnMut(PointCm, i32)) {
        let places = &self.places;
        let low_x = p.x.0 - reach;
        let low_y = p.y.0 - reach;
        let wide = (2 * reach) as u32;
        let mut seen = [usize::MAX; 4];
        let corners = [
            (-reach, -reach),
            (reach, -reach),
            (-reach, reach),
            (reach, reach),
        ];
        for (i, (dx, dy)) in corners.into_iter().enumerate() {
            let patch = places.patch_at(p.x.0 + dx, p.y.0 + dy);
            if seen.contains(&patch) {
                continue;
            }
            seen[i] = patch;
            for id in places.places_in(patch) {
                let keep = match places.kind[id] {
                    PlaceKind::WoodStand => TREE_CM,
                    PlaceKind::HazelThicket => HAZEL_CM,
                    PlaceKind::BerryThicket => BERRY_CM,
                    PlaceKind::StoneOutcrop => STONE_CM,
                    PlaceKind::Burdock
                    | PlaceKind::Reedmace
                    | PlaceKind::Oak
                    | PlaceKind::Mushrooms => continue,
                };
                let range = places.plants(id);
                let xs = &places.plant_x[range.clone()];
                let ys = &places.plant_y[range];
                for (&x, &y) in xs.iter().zip(ys) {
                    if (x.wrapping_sub(low_x) as u32) <= wide
                        && (y.wrapping_sub(low_y) as u32) <= wide
                    {
                        visit(PointCm::new(Cm(x), Cm(y)), keep);
                    }
                }
            }
        }
    }

    /// The nearest place to `p` that is clear of trunks and bushes.
    pub(crate) fn clear(&self, p: PointCm) -> PointCm {
        let mut at = p;
        for _ in 0..6 {
            let mut worst: Option<(i32, PointCm, i32)> = None;
            self.plants_near(at, HAZEL_CM, |q, keep| {
                let short = keep - distance(q, at).0;
                if short > 0 && worst.is_none_or(|w| short > w.0) {
                    worst = Some((short, q, keep));
                }
            });
            let Some((_, q, keep)) = worst else {
                return at;
            };
            let far = distance(q, at).0;
            let (dx, dy) = if far == 0 {
                (1, 0)
            } else {
                (at.x.0 - q.x.0, at.y.0 - q.y.0)
            };
            let far = far.max(1);
            at = PointCm::new(
                Cm(q.x.0 + dx * (keep + 5) / far),
                Cm(q.y.0 + dy * (keep + 5) / far),
            );
        }
        // In thick growth it takes the nearest gap.
        let places = &self.places;
        let ring = [
            (5, 0),
            (4, 4),
            (0, 5),
            (-4, 4),
            (-5, 0),
            (-4, -4),
            (0, -5),
            (4, -4),
        ];
        (0..40)
            .flat_map(|out| ring.map(|(x, y)| (x * 5 * out, y * 5 * out)))
            .map(|(x, y)| PointCm::new(Cm(p.x.0 + x), Cm(p.y.0 + y)))
            .find(|&at| places.is_clear(at, 55))
            .unwrap_or(p)
    }

    /// A deer on its way from `a` to `b`, `t` of `whole` cm along, goes round what stands there.
    pub(crate) fn round_plants(&self, a: PointCm, b: PointCm, t: i64, whole: i64) -> PointCm {
        let p = crate::hares::between(a, b, t, whole);
        if whole == 0 {
            return p;
        }
        let (dx, dy) = (i64::from(b.x.0 - a.x.0), i64::from(b.y.0 - a.y.0));
        let mut off = 0;
        self.plants_near(p, BEND_CM as i32 + 50, |q, keep| {
            let (qx, qy) = (i64::from(q.x.0 - p.x.0), i64::from(q.y.0 - p.y.0));
            let along = (qx * dx + qy * dy) / whole;
            let left = (qy * dx - qx * dy) / whole;
            let keep = i64::from(keep);
            if along.abs() < BEND_CM && left.abs() < keep {
                let push = (keep - left.abs()) * (BEND_CM.pow(2) - along.pow(2)) / BEND_CM.pow(2);
                off += if left > 0 { -push } else { push };
            }
        });
        // The ends of a way are clear already.
        let off = off.clamp(-200, 200) * t.min(whole - t).clamp(0, 150) / 150;
        PointCm::new(
            Cm(p.x.0 - (dy * off / whole) as i32),
            Cm(p.y.0 + (dx * off / whole) as i32),
        )
    }

    /// A place beside a tree or bush near the edge of a ground, for a newborn to lie in.
    pub(crate) fn hiding_place(&self, ground: u16, draw: u32) -> PointCm {
        let middle = self.node(ground);
        let mut cover = Vec::new();
        for (dx, dy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let p = PointCm::new(Cm(middle.x.0 + dx * 1_200), Cm(middle.y.0 + dy * 1_200));
            self.plants_near(p, 1_100, |q, _| {
                if (1_200..=2_700).contains(&distance(q, middle).0) {
                    cover.push(q);
                }
            });
        }
        cover.sort_by_key(|p| (p.x, p.y));
        cover.dedup();
        let at = if cover.is_empty() {
            let side = |v: u32| (v % 3_000) as i32 - 1_500;
            PointCm::new(
                Cm(middle.x.0 + side(draw & 0xffff)),
                Cm(middle.y.0 + side(draw >> 16)),
            )
        } else {
            let plant = cover[draw as usize % cover.len()];
            crate::hares::between(plant, middle, 100, i64::from(distance(plant, middle).0))
        };
        self.clear(at)
    }

    /// Where the way from `a` to `b` leaves the ground `a`, `lane` cm to the left of its middle.
    pub(crate) fn edge(&self, a: u16, b: u16, lane: i32) -> PointCm {
        let (from, to) = (self.node(a), self.node(b));
        let whole = i64::from(distance(from, to).0);
        let out = if self.is_ground(a) {
            i64::from(GROUND_RADIUS_CM - 200).min(whole / 2)
        } else {
            0
        };
        let p = crate::hares::between(from, to, out, whole);
        self.clear(aside(p, from, to, lane))
    }
}

/// The deepest water within reach of deer on their way from `a` to `b`, in cm. It looks no further
/// where that is too deep to wade.
fn deepest(mesh: &GroundMesh, a: PointCm, b: PointCm) -> i32 {
    let whole = i64::from(distance(a, b).0).max(1);
    let mut deep = 0;
    for side in [0, -1, 1, -2, 2] {
        let off = side * WAY_HALF_CM / 2;
        let (a, b) = (aside(a, a, b, off), aside(b, a, b, off));
        for along in (0..=whole).step_by(100) {
            let p = crate::hares::between(a, b, along, whole);
            let Some(t) = triangle_at(mesh, p.x.0, p.y.0) else {
                return i32::MAX;
            };
            if mesh.area[t] != GROUND_AREA {
                let bed = plane_height(mesh, t, p.x.0, p.y.0, true);
                deep = deep.max(plane_height(mesh, t, p.x.0, p.y.0, false) - bed);
            }
            if deep > Species::Red.wades_cm() {
                return deep;
            }
        }
    }
    deep
}

/// `p` moved `off` cm to the left of the direction from `a` to `b`.
fn aside(p: PointCm, a: PointCm, b: PointCm, off: i32) -> PointCm {
    let whole = i64::from(distance(a, b).0).max(1);
    let shift = |v: i32| (i64::from(v) * i64::from(off) / whole) as i32;
    PointCm::new(
        Cm(p.x.0 - shift(b.y.0 - a.y.0)),
        Cm(p.y.0 + shift(b.x.0 - a.x.0)),
    )
}
