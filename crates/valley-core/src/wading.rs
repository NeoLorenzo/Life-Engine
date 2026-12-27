//! Which water can be waded, by whom, and the quickest way that wades.
//!
//! A triangle of water is open by its deepest point: the water's surface less the real ground under
//! it. People go in to the top of their legs and no deeper, and walk some way round to stay dry.
//! Water is only ever crossed: every place people walk to is on land.

use std::collections::{BTreeSet, VecDeque};

use crate::config::ValleyConfig;
use crate::geometry::{distance, distance_sq};
use crate::mesh::{GROUND_AREA, GroundMesh, plane_height};
use crate::nature::PersonNature;
use crate::routes::{
    ASTAR_SCALE, Knowledge, NavMap, Route, SearchBuffers, knows, on_walkable_ground,
    scaled_dist_ceil, scaled_dist_floor, triangle_distance_zero, triangle_point, wadeable_triangle,
};
use crate::terrain::{DEEPER, GRASS, SHALLOWS, Terrain, height_at, terrain_percent_of};
use crate::units::{Cm, PointCm};

/// Dry land, and the reach of someone who never wades.
pub const LAND: u8 = 0;
/// Deepest water a child who can wade goes into, in cm.
pub const SHALLOW: u8 = 50;
/// Deepest water that anybody goes into, however tall, in cm.
pub const DEEP: u8 = 100;
/// Water nobody goes through.
pub const CLOSED: u8 = u8::MAX;

/// Height times weight, in cm·kg, from which a child keeps their footing, and a grown-up theirs.
const CHILD_CM_KG: i32 = 2_500;
const GROWN_CM_KG: i32 = 5_000;
/// Deepest water a grown-up goes into, in percent of their height: the top of the legs.
const LEGS_PERCENT: i32 = 50;
/// How much further people walk to stay out of the water, for each cm of its depth: about what
/// taking off what they wear on their legs, drying them and dressing again takes. An estimate.
const DETOUR_CM: i64 = 200;
/// How far onto the land someone leaving the water goes.
const STEP_ASHORE_CM: i64 = 30;
/// Depth is looked at every two metres.
const DEPTH_STEP_CM: i32 = 200;

/// Deepest water that someone with this body wades, in cm.
pub const fn wades(nature: &PersonNature) -> u8 {
    let size = nature.height_cm.0 * nature.weight_kg.0;
    if size > GROWN_CM_KG {
        let legs = nature.height_cm.0 * LEGS_PERCENT / 100;
        if legs < DEEP as i32 { legs as u8 } else { DEEP }
    } else if size >= CHILD_CM_KG {
        SHALLOW
    } else {
        LAND
    }
}

/// The ground code of water `cm` deep.
pub(crate) const fn water_ground(cm: u8) -> u8 {
    if cm <= SHALLOW { SHALLOWS } else { DEEPER }
}

/// Dry way that someone walks rather than go into the water of `route`, in cm.
pub(crate) fn shuns_cm(nav: &NavMap, route: &Route) -> i64 {
    let deep = route.segments.iter().map(|s| nav.wade[s.triangle]);
    let mut before = deep.clone().next().unwrap_or(LAND);
    let deeper = deep.map(|cm| i64::from(cm.saturating_sub(std::mem::replace(&mut before, cm))));
    deeper.sum::<i64>() * DETOUR_CM
}

/// True for someone standing in water, with no land in reach of their feet.
pub fn in_water(nav: &NavMap, p: PointCm) -> bool {
    !on_walkable_ground(&nav.mesh, p)
}

/// Nearest known land to someone standing in the water at `p`, across water they can wade.
pub fn nearest_shore(nav: &NavMap, knowledge: &Knowledge, wade: u8, p: PointCm) -> Option<PointCm> {
    let mesh = &nav.mesh;
    let half = |x: i32, y: i32| (i64::from(x) * 2, i64::from(y) * 2);
    let from = half(p.x.0, p.y.0);
    let mut todo = vec![wadeable_triangle(nav, knowledge, wade, p)?];
    let mut seen: BTreeSet<usize> = todo.iter().copied().collect();
    let mut shores = Vec::new();
    while let Some(t) = todo.pop() {
        for e in 0..3 {
            let Ok(next) = usize::try_from(mesh.tn[3 * t + e]) else {
                continue;
            };
            if nav.wade[next] > wade || !knows(knowledge, next) {
                continue;
            }
            if nav.wade[next] == LAND {
                let corner = |e: usize| {
                    let v = mesh.tv[3 * t + e % 3] as usize;
                    half(mesh.vx[v], mesh.vy[v])
                };
                let (x2, y2) = crossing(corner(e), corner(e + 1), from, from);
                let edge = PointCm::new(Cm((x2 / 2) as i32), Cm((y2 / 2) as i32));
                shores.push(step_onto(mesh, next, edge));
            } else if seen.insert(next) {
                todo.push(next);
            }
        }
    }
    shores
        .into_iter()
        .min_by_key(|&shore| (distance_sq(shore, p), shore.x, shore.y))
}

/// A point a step inland of `edge` on the triangle `t`, or its middle where it is too thin for one.
fn step_onto(mesh: &GroundMesh, t: usize, edge: PointCm) -> PointCm {
    let middle = triangle_point(mesh, t);
    let far = i64::from(distance(edge, middle).0).max(1);
    let part = |d: i32| (i64::from(d) * STEP_ASHORE_CM.min(far) / far) as i32;
    let inland = PointCm::new(
        Cm(edge.x.0 + part(middle.x.0 - edge.x.0)),
        Cm(edge.y.0 + part(middle.y.0 - edge.y.0)),
    );
    if triangle_distance_zero(mesh, t, inland.x.0, inland.y.0) {
        inland
    } else {
        middle
    }
}

/// How deep the water on each triangle is at its deepest, in cm.
pub(crate) fn wade_depths(terrain: &Terrain, mesh: &GroundMesh) -> Vec<u8> {
    (0..mesh.triangles)
        .map(|t| {
            if mesh.area[t] == GROUND_AREA {
                return LAND;
            }
            let deepest = deepest_cm(terrain, mesh, t);
            if deepest <= i32::from(DEEP) {
                deepest.max(1) as u8
            } else {
                CLOSED
            }
        })
        .collect()
}

/// Deepest water found on `t`, looking no further once it is too deep for anyone.
fn deepest_cm(terrain: &Terrain, mesh: &GroundMesh, t: usize) -> i32 {
    let depth = |x, y| plane_height(mesh, t, x, y, false) - height_at(terrain, x, y);
    let corners = [0, 1, 2].map(|e| mesh.tv[3 * t + e] as usize);
    let (xs, ys) = (corners.map(|v| mesh.vx[v]), corners.map(|v| mesh.vy[v]));
    let mut deepest = depth(mesh.cx[t], mesh.cy[t]);
    for (&x, &y) in xs.iter().zip(&ys) {
        deepest = deepest.max(depth(x, y));
    }
    let ends = |of: [i32; 3]| (of[0].min(of[1]).min(of[2]), of[0].max(of[1]).max(of[2]));
    let ((x0, x1), (y0, y1)) = (ends(xs), ends(ys));
    for y in (y0..=y1).step_by(DEPTH_STEP_CM as usize) {
        // Where this row enters and leaves the triangle.
        let (mut left, mut right) = (x1, x0);
        for e in 0..3 {
            let (a, b) = ((xs[e], ys[e]), (xs[(e + 1) % 3], ys[(e + 1) % 3]));
            if a.1 == b.1 || !(a.1.min(b.1)..=a.1.max(b.1)).contains(&y) {
                continue;
            }
            let over = i64::from(b.0 - a.0) * i64::from(y - a.1);
            let x = a.0 + over.div_euclid(i64::from(b.1 - a.1)) as i32;
            (left, right) = (left.min(x), right.max(x));
        }
        let skip = (left - x0 + DEPTH_STEP_CM - 1) / DEPTH_STEP_CM * DEPTH_STEP_CM;
        for x in (x0 + skip..=right).step_by(DEPTH_STEP_CM as usize) {
            if deepest > i32::from(DEEP) {
                return deepest;
            }
            deepest = deepest.max(depth(x, y));
        }
    }
    deepest
}

/// What the search for a ford needs of a triangle, together in memory because it looks at thousands of
/// them for one walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FordTriangle {
    /// Corners in half centimetres.
    corners: [(i32, i32); 3],
    /// Neighbour across each edge, or `-1`.
    next: [i32; 3],
    wade: u8,
    /// Depth of each neighbour (or `CLOSED` when there is none), fitting in the struct's padding.
    next_wade: [u8; 3],
}

pub(crate) fn ford_triangles(mesh: &GroundMesh, wade: &[u8]) -> Vec<FordTriangle> {
    let corner = |side: usize| {
        let v = mesh.tv[side] as usize;
        (mesh.vx[v] * 2, mesh.vy[v] * 2)
    };
    (0..mesh.triangles)
        .map(|t| {
            let next = [0, 1, 2].map(|e| mesh.tn[3 * t + e]);
            let next_wade = next.map(|n| usize::try_from(n).map_or(CLOSED, |n| wade[n]));
            FordTriangle {
                corners: [0, 1, 2].map(|e| corner(3 * t + e)),
                next,
                wade: wade[t],
                next_wade,
            }
        })
        .collect()
}

/// Where the shortest way from `p` to `goal` touches the edge from `a` to `b`.
///
/// Water is cut into long thin triangles, a whole stream into a few, so the middle of an edge says
/// little about where it is crossed.
#[inline]
fn crossing(a: (i64, i64), b: (i64, i64), p: (i64, i64), goal: (i64, i64)) -> (i64, i64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let square = (dx * dx + dy * dy).max(1);
    let (px, py) = (p.0 - a.0, p.1 - a.1);
    let (gx, gy) = (goal.0 - a.0, goal.1 - a.1);
    let off_p = (py * dx - px * dy).abs();
    let off_goal = (gy * dx - gx * dy).abs();
    let along_p = px * dx + py * dy;
    let at = if off_p == 0 {
        along_p
    } else {
        let along_goal = gx * dx + gy * dy;
        let denom = off_p + off_goal;
        let share = if off_goal == 0 {
            1_000
        } else if (off_p as u64) <= (u32::MAX as u64 / 1_000) && (denom as u64) <= u32::MAX as u64 {
            ((off_p as u32 * 1_000) / denom as u32) as i64
        } else {
            ((off_p as u64 * 1_000) / denom as u64) as i64
        };
        along_p + (along_goal - along_p) / 1_000 * share
    };
    if at <= 0 {
        return a;
    }
    if at >= square {
        return b;
    }
    let frac = if (at as u64) <= (u32::MAX as u64 / 1_000) && (square as u64) <= u32::MAX as u64 {
        ((at as u32 * 1_000) / square as u32) as i64
    } else {
        ((at as u64 * 1_000) / square as u64) as i64
    };
    (a.0 + dx * frac / 1_000, a.1 + dy * frac / 1_000)
}

/// What somebody looked for a way between: the triangles, the points and how deep they wade.
type Sought = (usize, usize, PointCm, PointCm, u8);

/// How many of the ways that somebody looked for last are kept.
const KEPT_WAYS: usize = 64;

/// The ways that somebody found by [`wading_corridor`], for as long as they learn of no new ground:
/// they go between the same few places day after day.
#[derive(Debug, Clone, Default)]
pub struct FoundWays {
    revision: u64,
    /// The last one looked for comes last.
    ways: VecDeque<(Sought, Option<Box<[u32]>>)>,
}

impl FoundWays {
    /// [`wading_corridor`], or what it gave before.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn corridor(
        &mut self,
        nav: &NavMap,
        config: &ValleyConfig,
        knowledge: &Knowledge,
        wade: u8,
        first: usize,
        last: usize,
        from: PointCm,
        to: PointCm,
        buffers: &mut SearchBuffers,
    ) -> Option<Vec<usize>> {
        if self.revision != knowledge.revision {
            self.revision = knowledge.revision;
            self.ways.clear();
        }
        let sought = (first, last, from, to, wade);
        if let Some(i) = self.ways.iter().rposition(|w| w.0 == sought) {
            let known = self.ways.remove(i)?;
            let way = known.1.as_deref();
            let way = way.map(|way| way.iter().map(|&t| t as usize).collect());
            self.ways.push_back(known);
            return way;
        }
        let way = wading_corridor(nav, config, knowledge, wade, first, last, from, to, buffers);
        if self.ways.len() == KEPT_WAYS {
            self.ways.pop_front();
        }
        let kept = way.as_deref();
        let kept = kept.map(|way| way.iter().map(|&t| t as u32).collect());
        self.ways.push_back((sought, kept));
        way
    }
}

/// Triangles of the quickest way over known land and water no deeper than `wade`, with a metre of
/// water counted as the land it takes as long to walk, and going in as [`DETOUR_CM`] says.
#[allow(clippy::too_many_arguments)]
fn wading_corridor(
    nav: &NavMap,
    config: &ValleyConfig,
    knowledge: &Knowledge,
    wade: u8,
    first: usize,
    last: usize,
    from: PointCm,
    to: PointCm,
    buffers: &mut SearchBuffers,
) -> Option<Vec<usize>> {
    let mesh = &nav.mesh;
    let grass = i64::from(terrain_percent_of(config, GRASS));
    let weight =
        |deep: u8| i64::from(terrain_percent_of(config, water_ground(deep))) * 1_000 / grass;
    let slower = [weight(SHALLOW), weight(DEEP)];
    // Costs are in parts of half a centimetre.
    let detour = 2 * DETOUR_CM * ASTAR_SCALE as i64;
    let half = |p: PointCm| (i64::from(p.x.0) * 2, i64::from(p.y.0) * 2);
    let ((from_x2, from_y2), (to_x2, to_y2)) = (half(from), half(to));
    let stamp = buffers.prepare(mesh.triangles);
    let nodes = buffers.nodes.as_mut_slice();
    let know_bytes = knowledge.triangles.as_slice();
    let fords = nav.fords.as_slice();
    let use_fast = mesh.triangles <= crate::water::FastHeap::MAX_ID
        && config.valley_size_cm.0 <= 2_000_000
        && slower[1] <= 10_000;
    // Half centimetres of any valley fit.
    let short = |p: (i64, i64)| (p.0 as i32, p.1 as i32);
    let start = &mut nodes[first];
    start.point = short((from_x2, from_y2));
    start.seen = stamp;
    start.cost = 0;
    start.parent = -1;
    let start_h = scaled_dist_floor(from_x2, from_y2, to_x2, to_y2);
    if use_fast {
        let heap = &mut buffers.fast_heap;
        heap.push(first as u32, start_h);
        while !heap.is_empty() {
            let t = heap.pop_id() as usize;
            let here = &mut nodes[t];
            if here.closed == stamp {
                continue;
            }
            here.closed = stamp;
            if t == last {
                break;
            }
            let so_far = here.cost;
            let parent = here.parent;
            let (px, py) = (i64::from(here.point.0), i64::from(here.point.1));
            let triangle = &fords[t];
            let tri_wade = triangle.wade;
            let slow = slower[usize::from(tri_wade > SHALLOW)];
            let t_i32 = t as i32;
            for e in 0..3 {
                if triangle.next_wade[e] > wade {
                    continue;
                }
                let next_i32 = triangle.next[e];
                if next_i32 == parent {
                    continue;
                }
                let Ok(next) = usize::try_from(next_i32) else {
                    continue;
                };
                if ((know_bytes[next >> 3] >> (next & 7)) & 1) == 0 {
                    continue;
                }
                let there = &mut nodes[next];
                if there.closed == stamp {
                    continue;
                }
                let seen = there.seen == stamp;
                if seen && (so_far > there.cost || (so_far == there.cost && t_i32 >= there.parent))
                {
                    continue;
                }
                let c0 = triangle.corners[e];
                let c1 = triangle.corners[if e == 2 { 0 } else { e + 1 }];
                let (x2, y2) = crossing(
                    (i64::from(c0.0), i64::from(c0.1)),
                    (i64::from(c1.0), i64::from(c1.1)),
                    (px, py),
                    (to_x2, to_y2),
                );
                let step = scaled_dist_ceil(px, py, x2, y2);
                let cost = if tri_wade == LAND {
                    so_far + step
                } else {
                    so_far + step * slow / 1_000
                } + i64::from(triangle.next_wade[e].saturating_sub(tri_wade)) * detour;
                if !seen || cost < there.cost || (cost == there.cost && t_i32 < there.parent) {
                    there.seen = stamp;
                    there.cost = cost;
                    there.parent = t_i32;
                    there.point = short((x2, y2));
                    let least = cost + scaled_dist_floor(x2, y2, to_x2, to_y2);
                    heap.push(next as u32, least);
                }
            }
        }
    } else {
        let heap = &mut buffers.heap;
        heap.push(first as u32, start_h);
        while !heap.is_empty() {
            let t = heap.pop_id() as usize;
            let here = &mut nodes[t];
            if here.closed == stamp {
                continue;
            }
            here.closed = stamp;
            if t == last {
                break;
            }
            let so_far = here.cost;
            let parent = here.parent;
            let (px, py) = (i64::from(here.point.0), i64::from(here.point.1));
            let triangle = &fords[t];
            let tri_wade = triangle.wade;
            let slow = slower[usize::from(tri_wade > SHALLOW)];
            let t_i32 = t as i32;
            for e in 0..3 {
                if triangle.next_wade[e] > wade {
                    continue;
                }
                let next_i32 = triangle.next[e];
                if next_i32 == parent {
                    continue;
                }
                let Ok(next) = usize::try_from(next_i32) else {
                    continue;
                };
                if ((know_bytes[next >> 3] >> (next & 7)) & 1) == 0 {
                    continue;
                }
                let there = &mut nodes[next];
                if there.closed == stamp {
                    continue;
                }
                let seen = there.seen == stamp;
                if seen && (so_far > there.cost || (so_far == there.cost && t_i32 >= there.parent))
                {
                    continue;
                }
                let c0 = triangle.corners[e];
                let c1 = triangle.corners[if e == 2 { 0 } else { e + 1 }];
                let (x2, y2) = crossing(
                    (i64::from(c0.0), i64::from(c0.1)),
                    (i64::from(c1.0), i64::from(c1.1)),
                    (px, py),
                    (to_x2, to_y2),
                );
                let step = scaled_dist_ceil(px, py, x2, y2);
                let cost = if tri_wade == LAND {
                    so_far + step
                } else {
                    so_far + step * slow / 1_000
                } + i64::from(triangle.next_wade[e].saturating_sub(tri_wade)) * detour;
                if !seen || cost < there.cost || (cost == there.cost && t_i32 < there.parent) {
                    there.seen = stamp;
                    there.cost = cost;
                    there.parent = t_i32;
                    there.point = short((x2, y2));
                    let least = cost + scaled_dist_floor(x2, y2, to_x2, to_y2);
                    heap.push(next as u32, least);
                }
            }
        }
    }
    if nodes[last].closed != stamp {
        return None;
    }
    let mut corridor = vec![last];
    let mut t = last;
    while t != first {
        t = nodes[t].parent as usize;
        corridor.push(t);
    }
    corridor.reverse();
    Some(corridor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::banks::build_banks;
    use crate::nature::{BodyDraw, Personality, Sex, derive_nature};
    use crate::routes::{SharedNavScratch, build_nav, standing_triangle_scratch};
    use crate::terrain::generate_terrain;
    use crate::units::{Kg, Minute};
    use crate::ways::{WalkFound, WalkPlan, find_walk};

    /// Flat land where `depth_cm` gives the depth of the water in each 5 m cell, 0 for land.
    struct Land {
        config: ValleyConfig,
        nav: NavMap,
        knowledge: Knowledge,
    }

    impl Land {
        fn new(depth_cm: impl Fn(usize, usize) -> i32) -> Self {
            // Flat land is cut into triangles far larger than the valley's hills are.
            let config = ValleyConfig {
                mesh_max_edge_cm: Cm(1_000),
                ..ValleyConfig::flat_land()
            };
            let mut terrain = generate_terrain(&config).expect("terrain");
            let cells = terrain.cells;
            let bed: Vec<i32> = (0..cells * cells)
                .map(|i| -depth_cm(i % cells, i / cells))
                .collect();
            let mut water = crate::water::derive_water(
                cells,
                terrain.cell_cm,
                &bed,
                config.river_catchment_m2.into(),
                config.river_depth_cm,
            )
            .expect("water");
            water.shore = Some(build_banks(&water, &terrain.height));
            terrain.water = water;
            let ground = terrain.ground.clone();
            let nav = build_nav(&config, &terrain, &ground);
            let mut knowledge = Knowledge::new_empty(nav.mesh.triangles);
            knowledge.fill_all();
            Self {
                config,
                nav,
                knowledge,
            }
        }

        fn person(&self, years: i32) -> PersonNature {
            derive_nature(
                &self.config,
                &BodyDraw {
                    sex: Sex::Female,
                    adult_height_cm: Cm(160),
                    adult_weight_kg: self.config.reference_body_kg,
                    adult_grip_kg: self.config.reference_grip_kg,
                    traits: Personality::default(),
                    age_milli: years * 1_000,
                    pregnant: false,
                },
            )
        }

        fn walk(&self, years: i32, from: PointCm, to: PointCm) -> Option<WalkFound> {
            find_walk(
                &self.nav,
                &self.config,
                &self.person(years),
                Minute(0),
                from,
                &self.knowledge,
                &[],
                to,
                false,
                Kg(0),
                None,
            )
        }

        fn metres(&self, walk: &WalkFound, wet: bool) -> i32 {
            walk.route
                .segments
                .iter()
                .filter(|s| (self.nav.mesh.area[s.triangle] != 0) == wet)
                .map(|s| s.length_cm.0)
                .sum::<i32>()
                / 100
        }
    }

    const fn at(x_m: i32, y_m: i32) -> PointCm {
        PointCm::new(Cm(x_m * 100), Cm(y_m * 100))
    }

    /// The deepest water on `walk`, in cm.
    fn deepest(land: &Land, walk: &WalkFound) -> u8 {
        let deep = walk
            .route
            .segments
            .iter()
            .map(|s| land.nav.wade[s.triangle]);
        deep.max().unwrap_or(LAND)
    }

    /// A stream 5 m wide and 400 m long from west to east, 200 m north of the edge.
    fn stream(depth: i32) -> impl Fn(usize, usize) -> i32 {
        move |col, row| {
            if row == 40 && (20..100).contains(&col) {
                depth
            } else {
                0
            }
        }
    }

    #[test]
    fn a_stream_is_crossed_when_the_way_round_is_long() {
        let land = Land::new(stream(50));
        let walk = land.walk(30, at(303, 150), at(303, 250)).expect("walk");
        assert!((3..=8).contains(&land.metres(&walk, true)), "{walk:?}");
        assert!(land.metres(&walk, false) < 105);
        assert_eq!(walk.plan, WalkPlan::Straight);
    }

    #[test]
    fn deep_water_is_never_crossed() {
        let land = Land::new(stream(150));
        let walk = land.walk(30, at(303, 150), at(303, 250)).expect("walk");
        assert_eq!(land.metres(&walk, true), 0);
        assert!(land.metres(&walk, false) > 400);
    }

    #[test]
    fn a_short_way_round_beats_a_long_wade() {
        // A shallow lake 200 m wide; the straight line runs 10 m inside its southern shore.
        let land = Land::new(|col, row| {
            if (40..80).contains(&col) && (40..80).contains(&row) {
                40
            } else {
                0
            }
        });
        let walk = land.walk(30, at(180, 210), at(420, 210)).expect("walk");
        assert_eq!(land.metres(&walk, true), 0, "{walk:?}");
        assert!(land.metres(&walk, false) < 260);
    }

    #[test]
    fn a_ford_beside_deep_water_is_found_when_it_is_quicker() {
        // Two streams 5 m apart. The first is too deep, but ends 22 m east of the walker.
        let land = Land::new(|col, row| match row {
            40 if (20..65).contains(&col) => 150,
            42 if (20..100).contains(&col) => 40,
            _ => 0,
        });
        let walk = land.walk(30, at(303, 150), at(303, 250)).expect("walk");
        assert!((3..=9).contains(&land.metres(&walk, true)), "{walk:?}");
        assert!(land.metres(&walk, false) < 130, "{walk:?}");
    }

    #[test]
    fn grown_ups_wade_deeper_than_children_and_small_children_stay_out() {
        let (from, to) = (at(303, 150), at(303, 250));
        let wades = |land: &Land, years| {
            let walk = land.walk(years, from, to).expect("walk");
            land.metres(&walk, true) > 0
        };
        let knee = Land::new(stream(50));
        let hip = Land::new(stream(75));
        assert!(wades(&knee, 30) && wades(&knee, 9) && !wades(&knee, 4));
        assert!(wades(&hip, 30) && !wades(&hip, 9) && !wades(&hip, 4));
        // Over the legs of someone 160 cm tall, on a bed wide enough to be level in the middle.
        let waist = Land::new(|col, row| {
            if (40..42).contains(&row) && (20..100).contains(&col) {
                85
            } else {
                0
            }
        });
        assert!(!wades(&waist, 30));
    }

    #[test]
    fn a_taller_person_wades_deeper() {
        let land = Land::new(|_, _| 0);
        let tall = |cm| {
            wades(&PersonNature {
                height_cm: Cm(cm),
                ..land.person(30)
            })
        };
        assert_eq!([150, 160, 184, 230].map(tall), [75, 80, 92, DEEP]);
    }

    #[test]
    fn people_go_some_way_round_to_stay_dry_and_further_for_deeper_water() {
        // The stream ends 53 m from where they would cross it.
        let short = |depth| {
            move |col: usize, row: usize| {
                if row == 40 && (50..71).contains(&col) {
                    depth
                } else {
                    0
                }
            }
        };
        let wet = |land: &Land, x| {
            let walk = land.walk(30, at(x, 150), at(x, 250)).expect("walk");
            land.metres(&walk, true) > 0
        };
        assert!(!wet(&Land::new(short(50)), 303), "42 m further");
        // The nearer end is 100 m off, which makes the way round some 125 m longer.
        let long = |depth| {
            move |col: usize, row: usize| {
                if (40..42).contains(&row) && (30..110).contains(&col) {
                    depth
                } else {
                    0
                }
            }
        };
        assert!(wet(&Land::new(long(30)), 250), "far round for the shins");
        assert!(!wet(&Land::new(long(78)), 250), "not for the waist");
    }

    #[test]
    fn the_shallow_place_of_a_stream_is_chosen() {
        // The deep water ends 40 m east of the walker, and only shallow water lies beyond it.
        let land = Land::new(|col, row| match (row, col) {
            (40, 20..62) => 78,
            (42, 20..100) => 20,
            _ => 0,
        });
        let walk = land.walk(30, at(270, 150), at(270, 250)).expect("walk");
        assert!(land.metres(&walk, true) > 0);
        assert!((1..=20).contains(&deepest(&land, &walk)), "{walk:?}");
    }

    /// Nobody goes in that deep, but a child may be set down there when whoever carries it stops.
    #[test]
    fn someone_in_water_too_deep_for_them_gets_out() {
        let land = Land::new(stream(150));
        for years in [30, 9, 4] {
            let from = at(303, 202);
            assert!(in_water(&land.nav, from));
            let shore = nearest_shore(&land.nav, &land.knowledge, CLOSED, from).expect("a shore");
            let walk = land.walk(years, from, shore).expect("a way out");
            assert!(land.metres(&walk, true) <= 4);
        }
    }

    /// Whoever is in water too deep for them looks for any way at all, also along the edge of the
    /// valley, where there is no ground on one side.
    #[test]
    fn a_way_out_of_deep_water_ends_at_the_edge_of_the_valley() {
        let land = Land::new(stream(150));
        let (from, to) = (at(303, 202), at(300, 1));
        let on = |p| wadeable_triangle(&land.nav, &land.knowledge, CLOSED, p).expect("ground");
        let mut buffers = SearchBuffers::default();
        for (from, to) in [(from, to), (to, from), (at(5, 1), at(300, 1))] {
            let way = wading_corridor(
                &land.nav,
                &land.config,
                &land.knowledge,
                CLOSED,
                on(from),
                on(to),
                from,
                to,
                &mut buffers,
            );
            assert_eq!(way.expect("a way").last(), Some(&on(to)));
        }
    }

    #[test]
    fn wading_is_slower_and_an_hour_of_it_costs_what_an_hour_of_walking_does() {
        let land = Land::new(stream(50));
        let walk = land.walk(30, at(303, 150), at(303, 250)).expect("walk");
        let pace = |wet: bool| {
            let parts = walk
                .route
                .segments
                .iter()
                .filter(|s| (land.nav.mesh.area[s.triangle] != 0) == wet);
            parts.fold((0i128, 0i128), |(cm, time), s| {
                (
                    cm + i128::from(s.length_cm.0),
                    time + i128::from(s.time_units),
                )
            })
        };
        let ((dry_cm, dry_time), (wet_cm, wet_time)) = (pace(false), pace(true));
        let slower_percent = 100 * dry_cm * wet_time / (wet_cm * dry_time);
        assert!((160..175).contains(&slower_percent), "{slower_percent}");
        let rate = walk.route.segments[0].energy_per_hour;
        assert!(
            walk.route
                .segments
                .iter()
                .all(|s| s.energy_per_hour == rate)
        );
    }

    #[test]
    fn someone_standing_in_the_water_can_walk_out_of_it() {
        let land = Land::new(stream(50));
        let walk = land.walk(30, at(303, 202), at(303, 250)).expect("walk");
        assert!(land.metres(&walk, true) <= 4);
        // Nobody walks to a place in the water.
        assert!(land.walk(30, at(303, 250), at(303, 202)).is_none());
    }

    #[test]
    fn the_way_ashore_ends_on_land_from_every_ford_in_the_valley() {
        let config = ValleyConfig {
            seed: 3,
            ..ValleyConfig::default()
        };
        let terrain = generate_terrain(&config).expect("terrain");
        let nav = build_nav(&config, &terrain, &terrain.ground);
        let mesh = &nav.mesh;
        let mut knowledge = Knowledge::new_empty(mesh.triangles);
        knowledge.fill_all();
        let mut tried = 0;
        for t in (0..mesh.triangles).filter(|&t| (1..=SHALLOW).contains(&nav.wade[t])) {
            let ford = PointCm::new(Cm(mesh.cx[t]), Cm(mesh.cy[t]));
            if let Some(shore) = nearest_shore(&nav, &knowledge, SHALLOW, ford) {
                assert!(!in_water(&nav, shore), "{ford:?} to {shore:?}");
                tried += 1;
            }
        }
        assert!(tried > 1_000, "{tried}");
    }

    /// People stood for days on the very line where a ford turns too deep, until they died of thirst.
    #[test]
    fn someone_on_the_edge_of_deep_water_can_still_walk_out() {
        let config = ValleyConfig {
            seed: 3,
            ..ValleyConfig::default()
        };
        let terrain = generate_terrain(&config).expect("terrain");
        let nav = build_nav(&config, &terrain, &terrain.ground);
        let mesh = &nav.mesh;
        let mut knowledge = Knowledge::new_empty(mesh.triangles);
        knowledge.fill_all();
        let mut shared = SharedNavScratch::new();
        let mut tried = 0;
        for t in (0..mesh.triangles).filter(|&t| (1..=DEEP).contains(&nav.wade[t])) {
            let middle = PointCm::new(Cm(mesh.cx[t]), Cm(mesh.cy[t]));
            if nearest_shore(&nav, &knowledge, DEEP, middle).is_none() {
                continue;
            }
            for e in 0..3 {
                if usize::try_from(mesh.tn[3 * t + e]).is_ok_and(|n| nav.wade[n] != CLOSED) {
                    continue;
                }
                let [a, b] = [e, (e + 1) % 3].map(|e| mesh.tv[3 * t + e] as usize);
                for part in [10, 25, 50, 75, 90] {
                    let on = |a: i32, b: i32| Cm(a + (b - a) * part / 100);
                    let edge = PointCm::new(on(mesh.vx[a], mesh.vx[b]), on(mesh.vy[a], mesh.vy[b]));
                    let shore = nearest_shore(&nav, &knowledge, DEEP, edge);
                    assert!(
                        shore.is_some_and(|p| !in_water(&nav, p)),
                        "{edge:?}: {shore:?}"
                    );
                    let on = standing_triangle_scratch(&nav, &knowledge, DEEP, edge, &mut shared);
                    assert!(on.is_some_and(|t| nav.wade[t] <= DEEP), "{edge:?}: {on:?}");
                    tried += 1;
                }
            }
        }
        assert!(tried > 1_000, "{tried}");
    }

    #[test]
    fn an_island_is_in_reach_only_over_a_ford() {
        // Water 15 m wide right round 25 m of land, with the walker outside it.
        let ring = |depth: i32| {
            move |col: usize, row: usize| {
                let (c, r) = (col.abs_diff(60), row.abs_diff(60));
                if c.max(r) <= 5 && c.max(r) > 2 {
                    depth
                } else {
                    0
                }
            }
        };
        let (from, to) = (at(200, 302), at(302, 302));
        assert!(Land::new(ring(50)).walk(30, from, to).is_some());
        assert!(Land::new(ring(150)).walk(30, from, to).is_none());
    }
}
