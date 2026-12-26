//! Where somebody who builds stands, and where their hands are at what they build: at the pole that
//! went up last, from a side where no other pole is in the way.

use glam::{Vec2, Vec3};

use crate::goods::nearest;

/// A place to stand, the way to face, and what is worked on from there: a point of a pole and the way
/// the pole runs. All as the poles are given, with the ground at 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grip {
    pub stand: Vec2,
    pub face: Vec2,
    pub at: Vec3,
    pub along: Vec3,
}

/// From the feet to under the hands, seen from above.
const REACH_M: f32 = 0.42;
/// Half as wide as a body with some room, and the least from one worker to the next.
const BODY_M: f32 = 0.20;
const APART_M: f32 = 0.65;
/// How low and how high somebody can well work.
const LOW_M: f32 = 0.45;
/// Work lower than this is done on the knees.
pub const LOW_WORK_M: f32 = 0.62;
const HIGH_M: f32 = 1.42;
/// More than so many poles back is not what they are at.
const LATEST: usize = 40;

/// How many of `all` pieces are there at `share` of the work, with the one that is being put in its
/// place.
pub fn with_the_next(all: usize, share: f32) -> usize {
    if share <= 0.0 {
        0
    } else {
        ((all as f32 * share.min(1.0)) as usize + 1).min(all)
    }
}

/// The places of up to `n` people at the poles that are `up`, the first at the newest. They keep
/// clear of `all` poles there will be, and stand only where they `may`.
pub fn grips(
    up: &[(Vec3, Vec3)],
    all: &[(Vec3, Vec3)],
    n: usize,
    may: impl Fn(Vec2) -> bool,
) -> Vec<Grip> {
    let mut out: Vec<Grip> = Vec::new();
    for &(a, b) in up.iter().rev().take(LATEST) {
        if out.len() == n {
            break;
        }
        let along = (b - a).normalize_or(Vec3::Y);
        let mut best: Option<(f32, Grip)> = None;
        for i in 0..=8 {
            let at = a.lerp(b, 0.06 + 0.11 * i as f32);
            if !(LOW_M..HIGH_M).contains(&at.y) {
                continue;
            }
            for k in 0..8 {
                let face = Vec2::from_angle(k as f32 * std::f32::consts::FRAC_PI_4);
                let stand = Vec2::new(at.x, at.z) - face * REACH_M;
                // Across the pole, with the hands before the chest.
                let cost = (at.y - 1.12).abs() + 0.8 * face.dot(Vec2::new(along.x, along.z)).abs();
                if best.is_some_and(|(least, _)| least <= cost)
                    || !may(stand)
                    || out.iter().any(|o| o.stand.distance(stand) < APART_M)
                    || !clear(stand, all)
                    || at.y < LOW_WORK_M && !feet_clear(stand, face, all)
                {
                    continue;
                }
                let grip = Grip {
                    stand,
                    face,
                    at,
                    along,
                };
                best = Some((cost, grip));
            }
        }
        out.extend(best.map(|(_, grip)| grip));
    }
    out
}

/// Whether nothing passes through somebody who stands there.
fn clear(stand: Vec2, all: &[(Vec3, Vec3)]) -> bool {
    let body = |y: f32| Vec3::new(stand.x, y, stand.y);
    all.iter()
        .all(|&(a, b)| nearest(a, b, body(0.15), body(1.55)).1 > BODY_M)
}

/// Whether nothing passes through the shins and feet of somebody on their knees there.
fn feet_clear(stand: Vec2, face: Vec2, all: &[(Vec3, Vec3)]) -> bool {
    let foot = stand - face * 0.50;
    let [knee, foot] = [stand, foot].map(|at| Vec3::new(at.x, 0.06, at.y));
    all.iter().all(|&(a, b)| nearest(a, b, knee, foot).1 > 0.16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_piece_being_put_up_is_there_from_the_first_minute() {
        assert_eq!(with_the_next(10, 0.0), 0);
        assert_eq!(with_the_next(10, 0.01), 1);
        assert_eq!(with_the_next(10, 0.55), 6);
        assert_eq!(with_the_next(10, 1.0), 10);
    }

    #[test]
    fn workers_reach_their_pole_and_stand_clear_of_all_of_them() {
        let post = |x: f32| (Vec3::new(x, -0.1, 0.0), Vec3::new(x, 1.5, 0.0));
        let all = [post(0.0), post(0.3), post(2.0)];
        let found = grips(&all, &all, 3, |_| true);
        assert!(found.len() >= 2);
        for (i, g) in found.iter().enumerate() {
            let to = Vec2::new(g.at.x, g.at.z) - g.stand;
            assert!((to.length() - REACH_M).abs() < 1e-3 && to.dot(g.face) > 0.4);
            assert!(clear(g.stand, &all));
            assert!(found[..i].iter().all(|o| o.stand.distance(g.stand) > 0.6));
        }
    }
}
