//! Exact integer geometry helpers ported from `archive/ts-browser-life19:src/valley/geometry.ts`
//! plus square-spiral hearth ring geometry from `config.ts`.

use crate::units::{Cm, PointCm, Seconds};

/// `2^15 / sqrt(x)` for `x` from 1/4 to 1, by the top ten bits of `x`.
const INVERSE_ROOTS: &[u16; 1_024] = &{
    let mut table = [0; 1_024];
    let mut i = 256;
    while i < 1_024 {
        table[i] = ((1u64 << 41) / (2 * i as u64 + 1)).isqrt() as u16;
        i += 1;
    }
    table
};

/// Exact floor integer square root for `u64`, in half the time of the standard one: it multiplies
/// where that divides.
#[inline]
pub const fn isqrt_u64(n: u64) -> u64 {
    let half = (n | 1).leading_zeros() / 2;
    // `n` as a share of 2^64, made at least a quarter, and `inverse` one over its root.
    let share = (n | 1) << (2 * half);
    let high = share >> 32;
    let inverse = INVERSE_ROOTS[(share >> 54) as usize & 1_023] as u64;
    // Two steps of Newton's method: 20 good bits of the inverse, then 32 of the root.
    let inverse = (inverse * ((3u64 << 62).wrapping_sub(high * inverse * inverse) >> 32)) >> 15;
    let root = (high * inverse) >> 31;
    let short = share.wrapping_sub(root * root) as i64;
    let root = root.wrapping_add_signed(((short >> 16) * inverse as i64) >> 48) >> half;
    // It can be one off either way.
    let left = n.wrapping_sub(root * root) as i64;
    if left < 0 {
        root - 1
    } else if left > 2 * root as i64 {
        root + 1
    } else {
        root
    }
}

/// Exact floor integer square root for non-negative `i64`.
#[inline]
pub fn isqrt_i64(n: i64) -> i64 {
    assert!(n >= 0, "isqrt_i64 requires a non-negative integer");
    isqrt_u64(n as u64) as i64
}

/// Squared Euclidean distance between two centimetre points in overflow-safe `u64`.
#[inline]
pub const fn distance_sq_xy(ax: i32, ay: i32, bx: i32, by: i32) -> u64 {
    let dx = (ax as i64) - (bx as i64);
    let dy = (ay as i64) - (by as i64);
    ((dx * dx) + (dy * dy)) as u64
}

/// Squared Euclidean distance between two [`PointCm`] coordinates.
#[inline]
pub const fn distance_sq(a: PointCm, b: PointCm) -> u64 {
    distance_sq_xy(a.x.0, a.y.0, b.x.0, b.y.0)
}

/// Straight-line distance rounded down to whole centimetres.
#[inline]
pub const fn distance(a: PointCm, b: PointCm) -> Cm {
    Cm(isqrt_u64(distance_sq(a, b)) as i32)
}

/// Whether two points are further than `reach` apart along either axis, which is quick to tell.
#[inline]
pub const fn is_far(a: PointCm, b: PointCm, reach: i64) -> bool {
    a.x.0.abs_diff(b.x.0) as i64 > reach || a.y.0.abs_diff(b.y.0) as i64 > reach
}

/// Straight-line distance rounded up to whole centimetres.
#[inline]
pub const fn distance_up(a: PointCm, b: PointCm) -> Cm {
    let sq = distance_sq(a, b);
    let root = isqrt_u64(sq);
    if root * root == sq {
        Cm(root as i32)
    } else {
        Cm((root + 1) as i32)
    }
}

/// Whole seconds to walk `dist` at `walk_cm_per_second`, rounded up (`ceil(dist / speed)`).
#[inline]
pub fn walk_seconds(dist: Cm, walk_cm_per_second: Cm) -> Seconds {
    assert!(dist.0 >= 0, "walk distance must not be negative");
    assert!(walk_cm_per_second.0 > 0, "walking speed must be positive");
    let d = i64::from(dist.0);
    let speed = i64::from(walk_cm_per_second.0);
    if d == 0 {
        Seconds::ZERO
    } else {
        Seconds((d + speed - 1) / speed)
    }
}

/// Moves from `from` towards `to` by at most `step` centimetres, truncating toward zero so it never overshoots.
pub const fn step_towards(from: PointCm, to: PointCm, step: Cm) -> PointCm {
    let d = distance(from, to);
    if d.0 <= step.0 || d.0 == 0 {
        return to;
    }
    let dx = (to.x.0 as i64) - (from.x.0 as i64);
    let dy = (to.y.0 as i64) - (from.y.0 as i64);
    let step64 = step.0 as i64;
    let d64 = d.0 as i64;
    PointCm::new(
        Cm(from.x.0 + ((dx * step64) / d64) as i32),
        Cm(from.y.0 + ((dy * step64) / d64) as i32),
    )
}

/// Returns the first `count` points of the square spiral round a camp flag:
/// 8 points on ring 1, 16 on ring 2, and `8 * k` on ring `k`.
pub fn spiral_offsets(count: usize) -> Vec<(i32, i32)> {
    let mut points = Vec::with_capacity(count);
    let mut ring = 1i32;
    while points.len() < count {
        for x in -ring..=ring {
            points.push((x, -ring));
        }
        for y in (-ring + 1)..=ring {
            points.push((ring, y));
        }
        for x in (-ring..ring).rev() {
            points.push((x, ring));
        }
        for y in (-ring + 1..ring).rev() {
            points.push((-ring, y));
        }
        ring += 1;
    }
    points.truncate(count);
    points
}

/// Point `slot` (0-indexed) of the square spiral round a camp flag.
pub fn spiral_offset(slot: usize) -> (i32, i32) {
    let mut remaining = slot;
    let mut ring = 1i32;
    loop {
        let side = (2 * ring) as usize;
        let per_ring = 4 * side;
        if remaining < per_ring {
            return if remaining <= side {
                (-ring + remaining as i32, -ring)
            } else if remaining <= 2 * side {
                (ring, -ring + (remaining - side) as i32)
            } else if remaining <= 3 * side {
                (ring - (remaining - 2 * side) as i32, ring)
            } else {
                (-ring, ring - (remaining - 3 * side) as i32)
            };
        }
        remaining -= per_ring;
        ring += 1;
    }
}

/// The square spiral ring (starting at 1) containing `slot`.
#[inline]
pub fn ring_of(slot: usize) -> i32 {
    let (dx, dy) = spiral_offset(slot);
    dx.abs().max(dy.abs())
}

/// Slot `slot` round a camp flag projected onto circle `ring * hut_ring_cm`, exact across platforms.
pub fn ring_offset(hut_ring_cm: Cm, slot: usize) -> PointCm {
    let (dx, dy) = spiral_offset(slot);
    let radius = i128::from(ring_of(slot)) * i128::from(hut_ring_cm.0);
    let sq = u128::try_from(i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy))
        .expect("non-negative squared norm");
    let length = (sq * 100_000_000u128).isqrt() as i128;
    PointCm::new(
        Cm(((i128::from(dx) * radius * 10_000) / length) as i32),
        Cm(((i128::from(dy) * radius * 10_000) / length) as i32),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isqrt_is_the_same_as_the_standard_one() {
        let mut n = 1u64;
        for i in 0..200_000u64 {
            n ^= n << 13;
            n ^= n >> 7;
            n ^= n << 17;
            let any = n >> (i % 64);
            let root = any.isqrt();
            let square = root * root;
            for n in [
                any,
                i,
                square,
                square.wrapping_sub(1),
                square + root,
                u64::MAX - i,
            ] {
                assert_eq!(isqrt_u64(n), n.isqrt(), "{n}");
            }
        }
    }

    #[test]
    fn isqrt_and_distances_match_exact_integer_bounds() {
        assert_eq!(isqrt_u64(0), 0);
        assert_eq!(isqrt_u64(1), 1);
        assert_eq!(isqrt_u64(15), 3);
        assert_eq!(isqrt_u64(16), 4);
        assert_eq!(isqrt_i64(25), 5);

        let a = PointCm::new(Cm(0), Cm(0));
        let b = PointCm::new(Cm(300), Cm(400));
        assert_eq!(distance(a, b), Cm(500));
        assert_eq!(distance_up(a, b), Cm(500));

        let c = PointCm::new(Cm(100), Cm(100));
        assert_eq!(distance(a, c), Cm(141));
        assert_eq!(distance_up(a, c), Cm(142));
    }

    #[test]
    fn walk_seconds_and_step_towards_never_overshoot() {
        assert_eq!(walk_seconds(Cm(0), Cm(125)), Seconds(0));
        assert_eq!(walk_seconds(Cm(125), Cm(125)), Seconds(1));
        assert_eq!(walk_seconds(Cm(126), Cm(125)), Seconds(2));

        let start = PointCm::new(Cm(0), Cm(0));
        let goal = PointCm::new(Cm(300), Cm(400));
        assert_eq!(
            step_towards(start, goal, Cm(250)),
            PointCm::new(Cm(150), Cm(200))
        );
        assert_eq!(step_towards(start, goal, Cm(500)), goal);
        assert_eq!(step_towards(start, goal, Cm(900)), goal);
    }

    #[test]
    fn spiral_offsets_match_life19_square_spiral() {
        let points = spiral_offsets(9);
        assert_eq!(
            points,
            vec![
                (-1, -1),
                (0, -1),
                (1, -1),
                (1, 0),
                (1, 1),
                (0, 1),
                (-1, 1),
                (-1, 0),
                (-2, -2),
            ]
        );
        for (idx, pt) in points.iter().enumerate() {
            assert_eq!(spiral_offset(idx), *pt);
        }
        assert_eq!(ring_of(0), 1);
        assert_eq!(ring_of(7), 1);
        assert_eq!(ring_of(8), 2);
        // Cardinal slot 1=(0,-1) sits directly at (0, -700); diagonal slot 0=(-1,-1) projects onto circle 700.
        assert_eq!(ring_offset(Cm(700), 1), PointCm::new(Cm(0), Cm(-700)));
        let diag = ring_offset(Cm(700), 0);
        assert_eq!(diag, PointCm::new(Cm(-494), Cm(-494)));
    }
}
