//! The bends a walk makes round the trees that stand in its way.

use crate::config::ValleyConfig;
use crate::geometry::{distance, distance_sq, isqrt_u64};
use crate::mesh::triangle_at;
use crate::nature::PersonNature;
use crate::places::{PATCH_CM, PlaceStocks, PlaceTable};
use crate::routes::{
    CutPiece, Knowledge, NavMap, Route, RouteSegment, WalkEnergyRates, cut_path, knows,
    line_triangles, portals_of, route_triangle, segment_on, triangle_distance_zero,
};
use crate::tasks::loaded_speed;
use crate::units::{Cm, Kg, PointCm};

/// How near a line may come to a trunk below the clearance, for the rounding to whole centimetres.
const SLACK_CM: i64 = 2;
/// How far past the clearance a bend is made, so that the lines to and from it keep clear too.
const PAST_CM: i64 = 4;
/// Bends made in one leg before it is given up.
const DEEPEST: u32 = 7;

/// A standing tree, and how far a walker's middle keeps from its own.
#[derive(Debug, Clone, Copy)]
struct Trunk {
    at: PointCm,
    room: i64,
}

/// The nearest point to `c` on the line from `a` to `b`.
#[inline]
fn nearest_on(a: PointCm, b: PointCm, c: PointCm) -> PointCm {
    let (dx, dy) = (i64::from(b.x.0 - a.x.0), i64::from(b.y.0 - a.y.0));
    let square = dx * dx + dy * dy;
    if square == 0 {
        return a;
    }
    let along = i64::from(c.x.0 - a.x.0) * dx + i64::from(c.y.0 - a.y.0) * dy;
    if along <= 0 {
        return a;
    }
    if along >= square {
        return b;
    }
    let two_sq = 2 * square;
    let part = |d: i64| ((2 * along * d + square).div_euclid(two_sq)) as i32;
    PointCm::new(Cm(a.x.0 + part(dx)), Cm(a.y.0 + part(dy)))
}

fn touches(a: PointCm, b: PointCm, trunk: &Trunk) -> bool {
    let room = trunk.room - SLACK_CM;
    // Most trees are nowhere near the line, and this says so without a division.
    let apart = |a: i32, b: i32, at: i32| i64::from((a.min(b) - at).max(at - a.max(b)));
    if apart(a.x.0, b.x.0, trunk.at.x.0) >= room || apart(a.y.0, b.y.0, trunk.at.y.0) >= room {
        return false;
    }
    room > 0 && (distance_sq(nearest_on(a, b, trunk.at), trunk.at) as i64) < room * room
}

/// The point `far` cm from `c` in the direction `(dx, dy)`.
fn beside(c: PointCm, dx: i64, dy: i64, far: i64) -> PointCm {
    let length = isqrt_u64((dx * dx + dy * dy) as u64).max(1) as i64;
    let part = |d: i64| ((2 * d * far + length).div_euclid(2 * length)) as i32;
    PointCm::new(Cm(c.x.0 + part(dx)), Cm(c.y.0 + part(dy)))
}

/// Where someone who came from `from` stands to work at a tree: beside its trunk on known land, on
/// the near side if there is room, and still in the tree's patch.
pub(crate) fn beside_tree(
    nav: &NavMap,
    config: &ValleyConfig,
    places: &PlaceTable,
    knowledge: &Knowledge,
    tree: usize,
    from: PointCm,
) -> Option<PointCm> {
    let at = places.plant_point(tree);
    let toward = match (i64::from(from.x.0 - at.x.0), i64::from(from.y.0 - at.y.0)) {
        (0, 0) => (1, 0),
        way => way,
    };
    let (dx, dy) = toward;
    let far = i64::from(config.trunk_clearance_cm.0);
    [(dx, dy), (-dy, dx), (dy, -dx), (-dx, -dy)]
        .into_iter()
        .map(|(dx, dy)| beside(at, dx, dy, far))
        .find(|p| {
            places.patch_at(p.x.0, p.y.0) == places.patch_at(at.x.0, at.y.0)
                && route_triangle(nav, knowledge, *p, None).is_some()
        })
}

/// Whether `p` is nearer to a standing tree than people walk.
pub(crate) fn by_a_trunk(
    config: &ValleyConfig,
    places: &PlaceTable,
    stocks: &PlaceStocks,
    p: PointCm,
) -> bool {
    tree_within_clearance(config, places, p, |tree| {
        stocks.tree(config, tree).felled.is_none()
    })
}

/// Whether `p` is nearer to a tree than people walk, or to the stump of one.
pub(crate) fn by_a_tree(config: &ValleyConfig, places: &PlaceTable, p: PointCm) -> bool {
    tree_within_clearance(config, places, p, |_| true)
}

fn tree_within_clearance(
    config: &ValleyConfig,
    places: &PlaceTable,
    p: PointCm,
    counts: impl Fn(usize) -> bool,
) -> bool {
    let clear = config.trunk_clearance_cm.0;
    let clear_sq = i64::from(clear).pow(2) as u64;
    let mut found = false;
    places.for_each_patch_within(p.x.0, p.y.0, clear, |patch| {
        found = found
            || places
                .trees_in(patch)
                .any(|tree| distance_sq(places.plant_point(tree), p) < clear_sq && counts(tree));
    });
    found
}

/// The nearest place to `p`, going back towards `from`, where somebody can stand.
pub(crate) fn clear_of_trunks(
    config: &ValleyConfig,
    places: &PlaceTable,
    stocks: &PlaceStocks,
    p: PointCm,
    from: PointCm,
) -> PointCm {
    let whole = i64::from(distance(p, from).0);
    let (dx, dy) = (i64::from(from.x.0 - p.x.0), i64::from(from.y.0 - p.y.0));
    (0..whole)
        .step_by(20)
        .map(|far| beside(p, dx, dy, far))
        .find(|&q| !by_a_trunk(config, places, stocks, q))
        .unwrap_or(from)
}

/// The point clear of `trunk` on the side where the line from `a` to `b` passes it, or with `side`
/// at 1 or -1 to the left or right of it.
fn side_of(trunk: &Trunk, a: PointCm, b: PointCm, side: i64) -> PointCm {
    let near = nearest_on(a, b, trunk.at);
    let (mut dx, mut dy) = (
        i64::from(near.x.0 - trunk.at.x.0),
        i64::from(near.y.0 - trunk.at.y.0),
    );
    if (dx, dy) == (0, 0) || side != 0 {
        let side = if side == 0 { 1 } else { side };
        (dx, dy) = (
            i64::from(a.y.0 - b.y.0) * side,
            i64::from(b.x.0 - a.x.0) * side,
        );
    }
    beside(trunk.at, dx, dy, trunk.room + PAST_CM)
}

/// Adds to `out` the points of a way from `a` to `b` clear of `trunks`, `b` included, with every
/// trunk passed on the given `side` as in [`side_of`].
fn bend(
    a: PointCm,
    b: PointCm,
    trunks: &[Trunk],
    side: i64,
    depth: u32,
    out: &mut Vec<PointCm>,
) -> bool {
    let hit = trunks
        .iter()
        .filter(|t| touches(a, b, t))
        .min_by_key(|t| (distance_sq(nearest_on(a, b, t.at), a), t.at.x, t.at.y));
    let Some(trunk) = hit else {
        out.push(b);
        return true;
    };
    let round = side_of(trunk, a, b, side);
    depth < DEEPEST
        && round != a
        && round != b
        && bend(a, round, trunks, side, depth + 1, out)
        && bend(round, b, trunks, side, depth + 1, out)
}

/// Adds the straight line from `a` in triangle `first` to `b`, cut where it crosses from triangle to
/// triangle, and gives the one it ends in. `None` where it leaves the `open` ground.
fn leg(
    nav: &NavMap,
    first: usize,
    a: PointCm,
    b: PointCm,
    open: &impl Fn(usize) -> bool,
    out: &mut Vec<CutPiece>,
) -> Option<usize> {
    let mesh = &nav.mesh;
    if triangle_distance_zero(mesh, first, b.x.0, b.y.0) {
        out.push(CutPiece {
            x0: a.x.0,
            y0: a.y.0,
            x1: b.x.0,
            y1: b.y.0,
            triangle: first,
        });
        return Some(first);
    }
    let corridor = line_triangles(mesh, first, a, b, open).or_else(|| {
        // A turn at a corner of `first`, rounded to whole centimetres, may lie just outside it.
        if triangle_distance_zero(mesh, first, a.x.0, a.y.0) {
            return None;
        }
        let under = triangle_at(mesh, a.x.0, a.y.0).filter(|&t| open(t))?;
        line_triangles(mesh, under, a, b, open)
    })?;
    let portals = portals_of(mesh, &corridor);
    out.extend(cut_path(mesh, &corridor, &portals, &[a, b]));
    corridor.last().copied()
}

/// The stretch of a walk in `within` made clear of `trunks`: from end to end, or with `turns` by way
/// of each of its turns that is clear, keeping the pieces that already are. `side` is 0 to take the
/// straight line as it comes, or 1 or -1 to go left or right of the first tree in the way. With `every`
/// they keep to that side of every other tree as well.
fn past(
    nav: &NavMap,
    within: &[CutPiece],
    trunks: &[Trunk],
    turns: bool,
    side: i64,
    every: bool,
    open: &impl Fn(usize) -> bool,
) -> Option<Vec<CutPiece>> {
    let mut out = Vec::with_capacity(within.len() + 4);
    let mut points = Vec::with_capacity(8);
    let mut here = PointCm::new(Cm(within[0].x0), Cm(within[0].y0));
    let mut triangle = within[0].triangle;
    let mut first_hit = None;
    for (i, piece) in within.iter().enumerate() {
        let begin = PointCm::new(Cm(piece.x0), Cm(piece.y0));
        let end = PointCm::new(Cm(piece.x1), Cm(piece.y1));
        let hit = trunks.iter().find(|t| touches(begin, end, t));
        if turns && hit.is_none() && here == begin {
            out.push(*piece);
            (here, triangle) = (end, piece.triangle);
            continue;
        }
        first_hit = first_hit.or(hit);
        if i + 1 < within.len() && (!turns || trunks.iter().any(|t| touches(end, end, t))) {
            continue;
        }
        points.clear();
        points.push(here);
        let round = first_hit.take().filter(|_| side != 0).map(|t: &Trunk| {
            let (dx, dy) = (end.x.0 - here.x.0, end.y.0 - here.y.0);
            let (dx, dy) = (i64::from(dx) * side, i64::from(dy) * side);
            beside(t.at, -dy, dx, t.room + PAST_CM)
        });
        for next in round.into_iter().chain([end]) {
            if !bend(
                points[points.len() - 1],
                next,
                trunks,
                if every { side } else { 0 },
                0,
                &mut points,
            ) {
                return None;
            }
        }
        for p in points.windows(2) {
            triangle = leg(nav, triangle, p[0], p[1], open, &mut out)?;
        }
        here = end;
    }
    Some(out)
}

/// `route` with a bend round each standing tree it would brush, or `None` when it brushes none. A
/// walk to a tree stops beside it, and so does one to a spot under a tree if they go there only `to_look`.
///
/// The bend starts a few steps before the tree and costs the time its extra length takes. Where
/// water or unknown ground leaves no room on either side, the walk squeezes past.
#[allow(clippy::too_many_arguments)]
pub fn round_trunks(
    nav: &NavMap,
    config: &ValleyConfig,
    places: &PlaceTable,
    stocks: &PlaceStocks,
    nature: &PersonNature,
    knowledge: &Knowledge,
    load_kg: Kg,
    to_look: bool,
    route: &Route,
) -> Option<Route> {
    let clear = i64::from(config.trunk_clearance_cm.0);
    let old = &route.segments;
    let (first, last) = (old.first()?, old.last()?);
    let start = PointCm::new(Cm(first.x0), Cm(first.y0));
    let end = PointCm::new(Cm(last.x1), Cm(last.y1));
    let ends = |s: &RouteSegment| {
        (
            PointCm::new(Cm(s.x0), Cm(s.y0)),
            PointCm::new(Cm(s.x1), Cm(s.y1)),
        )
    };

    // Lazily populated cumulative segment lengths (avoids heap allocation when no trunk is hit).
    let mut begins: Vec<i64> = Vec::new();
    let ensure_begins = |begins: &mut Vec<i64>| {
        if begins.is_empty() {
            begins.reserve_exact(old.len() + 1);
            let mut acc = 0i64;
            for s in old {
                begins.push(acc);
                acc += i64::from(s.length_cm.0);
            }
            begins.push(acc);
        }
    };
    let point_at_with = |begins: &[i64], along: i64| {
        let i = begins.partition_point(|&b| b <= along).clamp(1, old.len()) - 1;
        let s = &old[i];
        let part = along - begins[i];
        let whole = i64::from(s.length_cm.0);
        if part >= whole {
            return ends(s).1;
        }
        let step = |d: i32| ((2 * part * i64::from(d) + whole).div_euclid(2 * whole)) as i32;
        PointCm::new(Cm(s.x0 + step(s.x1 - s.x0)), Cm(s.y0 + step(s.y1 - s.y0)))
    };

    let run = 3 * clear;
    let run_sq = run * run;
    let safe_run_sq = i128::from((run + 2) * (run + 2));
    let mut trunks: Vec<Trunk> = Vec::new();
    let mut bends: Vec<(i64, i64)> = Vec::new();
    let mut stop = i64::MAX;
    let mut begin = 0i64;
    let reach = run as i32;
    let last_patch = places.patches as i32 - 1;
    for s in old {
        let (a, b) = ends(s);
        let sdx = i64::from(s.x1 - s.x0);
        let sdy = i64::from(s.y1 - s.y0);
        let s_sq = sdx * sdx + sdy * sdy;
        let cross_lim = safe_run_sq * i128::from(s_sq);
        let min_x = s.x0.min(s.x1);
        let max_x = s.x0.max(s.x1);
        let min_y = s.y0.min(s.y1);
        let max_y = s.y0.max(s.y1);
        let row0 = (min_y - reach).div_euclid(PATCH_CM).clamp(0, last_patch);
        let row1 = (max_y + reach).div_euclid(PATCH_CM).clamp(0, last_patch);
        let col0 = (min_x - reach).div_euclid(PATCH_CM).clamp(0, last_patch);
        let col1 = (max_x + reach).div_euclid(PATCH_CM).clamp(0, last_patch);
        // Below the low edge wraps round to a large number, so one comparison tests both.
        let low_x = min_x - reach;
        let low_y = min_y - reach;
        let wide_x = (max_x - min_x) as u32 + 2 * reach as u32;
        let wide_y = (max_y - min_y) as u32 + 2 * reach as u32;
        for row in row0..=row1 {
            let row_base = row as usize * places.patches;
            for col in col0..=col1 {
                let trees = places.trees_in(row_base + col as usize);
                if trees.is_empty() {
                    continue;
                }
                let xs = &places.plant_x[trees.clone()];
                let ys = &places.plant_y[trees.clone()];
                for ((tree, &x), &y) in trees.zip(xs).zip(ys) {
                    if (x - low_x) as u32 > wide_x || (y - low_y) as u32 > wide_y {
                        continue;
                    }
                    if s_sq > 0 {
                        let cross =
                            i128::from(i64::from(x - s.x0) * sdy - i64::from(y - s.y0) * sdx);
                        if cross * cross > cross_lim {
                            continue;
                        }
                    }
                    let at = PointCm::new(Cm(x), Cm(y));
                    let near = nearest_on(a, b, at);
                    if distance_sq(near, at) as i64 > run_sq
                        || stocks.tree(config, tree).felled.is_some()
                    {
                        continue;
                    }
                    // Someone who starts or ends nearer than that has less room.
                    let within = |p: PointCm| {
                        let square = distance_sq(p, at) as i64;
                        if square >= clear * clear {
                            clear
                        } else {
                            isqrt_u64(square as u64) as i64
                        }
                    };
                    let mut room = within(start);
                    let beside = at == end || (to_look && within(end) < clear);
                    if beside && distance_sq(start, at) as i64 >= (clear + 1) * (clear + 1) {
                        ensure_begins(&mut begins);
                        // Where the walk last comes within reach of the tree.
                        let far = |p: PointCm| distance_sq(p, at) as i64 >= clear * clear;
                        let i = old.iter().rposition(|s| far(ends(s).0)).unwrap_or(0);
                        let (mut out, mut within) = (begins[i], begins[i + 1]);
                        while within - out > 1 {
                            let middle = i64::midpoint(out, within);
                            if far(point_at_with(&begins, middle)) {
                                out = middle;
                            } else {
                                within = middle;
                            }
                        }
                        stop = stop.min(out);
                    } else {
                        room = room.min(within(end));
                    }
                    let trunk = Trunk { at, room };
                    if touches(a, b, &trunk) && !beside {
                        let along = begin + isqrt_u64(distance_sq(a, near)) as i64;
                        bends.push((along - run, along + run));
                    }
                    if !trunks.iter().any(|t| t.at == at) {
                        trunks.push(trunk);
                    }
                }
            }
        }
        begin += i64::from(s.length_cm.0);
    }
    let length = begin;
    stop = stop.min(length);
    if bends.is_empty() && stop == length {
        return None;
    }
    ensure_begins(&mut begins);
    let point_at = |along: i64| point_at_with(&begins, along);
    bends.sort_unstable();
    let mut joined: Vec<(i64, i64)> = Vec::new();
    for (from, to) in bends {
        let (from, to) = (from.max(0), to.min(stop));
        match joined.last_mut() {
            Some(before) if from <= before.1 => before.1 = before.1.max(to),
            _ if from < to => joined.push((from, to)),
            _ => {}
        }
    }

    // The old walk between two lengths along it.
    let pieces_of = |from: i64, to: i64| -> Vec<CutPiece> {
        let begin = begins[1..].partition_point(|&over| over <= from);
        let end = begins[..old.len()].partition_point(|&begin| begin < to);
        (begin..end)
            .map(|i| {
                let (a, b) = ends(&old[i]);
                let a = if begins[i] < from { point_at(from) } else { a };
                let b = if begins[i + 1] > to { point_at(to) } else { b };
                CutPiece {
                    x0: a.x.0,
                    y0: a.y.0,
                    x1: b.x.0,
                    y1: b.y.0,
                    triangle: old[i].triangle,
                }
            })
            .collect()
    };

    let rates = WalkEnergyRates::from_nature(nature);
    let speed = loaded_speed(config, nature.weight_kg, nature.walk_cm_per_second, load_kg).0;
    let timed = |piece: CutPiece| segment_on(nav, config, rates, speed, piece);
    let mut segments: Vec<RouteSegment> = Vec::with_capacity(old.len() + 6 * joined.len());
    let keep = |segments: &mut Vec<RouteSegment>, from: i64, to: i64| {
        let begin = begins[1..].partition_point(|&over| over <= from);
        let end = begins[..old.len()].partition_point(|&begin| begin < to);
        for i in begin..end {
            if begins[i] >= from && begins[i + 1] <= to {
                segments.push(old[i]);
            } else {
                let (a, b) = ends(&old[i]);
                let a = if begins[i] < from { point_at(from) } else { a };
                let b = if begins[i + 1] > to { point_at(to) } else { b };
                let piece = CutPiece {
                    x0: a.x.0,
                    y0: a.y.0,
                    x1: b.x.0,
                    y1: b.y.0,
                    triangle: old[i].triangle,
                };
                segments.extend(timed(piece));
            }
        }
    };
    let mut done = 0;
    for (from, to) in joined {
        let within = pieces_of(from, to);
        let deepest = within.iter().map(|p| nav.wade[p.triangle]).max()?;
        let open = |t: usize| nav.wade[t] <= deepest && knows(knowledge, t);
        // Straight past the turns of the old walk, or else by way of them. Trees in a row along a
        // shore may leave room only on the land side of them all.
        let bent = [false, true]
            .into_iter()
            .flat_map(|turns| [0, 1, -1].map(|side| (turns, side, false)))
            .chain(
                [false, true]
                    .into_iter()
                    .flat_map(|turns| [1, -1].map(|side| (turns, side, true))),
            )
            .find_map(|(turns, side, every)| {
                past(nav, &within, &trunks, turns, side, every, &open)
            });
        if let Some(bent) = bent {
            keep(&mut segments, done, from);
            segments.extend(bent.into_iter().filter_map(timed));
            done = to;
        }
    }
    keep(&mut segments, done, stop);
    Some(Route::of(segments))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routes::build_nav;
    use crate::terrain::generate_terrain;

    fn point(x: i32, y: i32) -> PointCm {
        PointCm::new(Cm(x), Cm(y))
    }

    #[test]
    fn a_way_goes_on_from_a_turn_rounded_out_of_its_triangle() {
        let config = ValleyConfig::flat_land();
        let terrain = generate_terrain(&config).expect("terrain");
        let nav = build_nav(&config, &terrain, &terrain.ground);
        let mesh = &nav.mesh;
        let mut turns = 0;
        for first in (0..mesh.triangles).step_by(7) {
            let corner = mesh.tv[3 * first] as usize;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let a = point(mesh.vx[corner] + dx, mesh.vy[corner] + dy);
                let Some(under) = triangle_at(mesh, a.x.0, a.y.0) else {
                    continue;
                };
                if triangle_distance_zero(mesh, first, a.x.0, a.y.0) {
                    continue;
                }
                let b = point(mesh.cx[under], mesh.cy[under]);
                let mut out = Vec::new();
                assert!(leg(&nav, first, a, b, &|_| true, &mut out).is_some());
                assert_eq!((out[0].x0, out[0].y0), (a.x.0, a.y.0));
                let last = out[out.len() - 1];
                assert_eq!((last.x1, last.y1), (b.x.0, b.y.0));
                turns += 1;
            }
        }
        assert!(turns > 50, "{turns}");
    }

    #[test]
    fn a_way_past_a_row_of_trees_can_keep_to_one_side_of_them_all() {
        // Two trees at the edge of a pond that lies to the right of them.
        let trunks = [(268, 276), (288, 621)].map(|(x, y)| Trunk {
            at: point(x, y),
            room: 60,
        });
        for (side, on) in [(1, -1), (-1, 1)] {
            let mut points = vec![point(208, 100)];
            assert!(bend(
                points[0],
                point(353, 789),
                &trunks,
                side,
                0,
                &mut points
            ));
            for pair in points.windows(2) {
                assert!(trunks.iter().all(|t| !touches(pair[0], pair[1], t)));
            }
            for t in &trunks {
                let beside = points[1..points.len() - 1]
                    .iter()
                    .min_by_key(|p| distance_sq(**p, t.at))
                    .expect("a bend");
                assert_eq!((beside.x.0 - t.at.x.0).signum(), on, "{points:?}");
            }
        }
    }
}
