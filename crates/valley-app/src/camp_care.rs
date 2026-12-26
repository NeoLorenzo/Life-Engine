//! Drawing the ground round the fires: how bare it is, what lies about on it, the logs to sit on and
//! the rubbish heap.

use std::f32::consts::TAU;

use glam::{Mat4, Vec2, Vec3};
use valley_core::camp_care::{CareEvent, GROUND_DM2};
use valley_core::engine::ValleyState;
use valley_core::evenings::PLACES;

use crate::camera::Camera;
use crate::camp::{Camps, dry, home_way, plan};
use crate::evening::RING_M;
use crate::goods::{BARK, Thing, hash, lie, pole, shade};
use crate::ground::Ground;
use crate::snapshot::{LiveSnapshot, StaticWorld};

/// How far the ground of a camp reaches from its fire.
pub const GROUND_M: f32 = 4.0;
/// Half the thickness of a log.
pub const LOG_R: f32 = 0.058;
const LOG_M: f32 = 1.85;
/// People are drawn sitting this much nearer to the fire than the place they have.
const UNDER_M: f32 = 0.16;
/// From the fire to the rubbish heap.
const HEAP_M: f32 = 5.6;
const DRAW_M: f32 = 120.0;
/// Shells and bones that one drawn piece stands for.
const PIECE_KG: f32 = 0.05;
const PIECES: usize = 150;

#[derive(Debug, Clone, PartialEq)]
pub struct GroundSnap {
    /// Where the fire is drawn.
    pub at: Vec2,
    /// The part of it without plants.
    pub bare: f32,
    pub rubbish_kg: f32,
    pub heap_kg: f32,
    /// Which sides of the fire they lie on.
    pub logs: Vec<usize>,
}

pub fn grounds_of(state: &ValleyState, half_cm: f32) -> Vec<GroundSnap> {
    let drawn = |g: &valley_core::camp_care::CampGround| {
        let at = plan(Camera::cm_to_world(g.at.x.0, 0, g.at.y.0, half_cm));
        GroundSnap {
            at: if g.shared { at } else { home_way(at, None).1 },
            bare: 1.0 - g.plants_dm2 as f32 / GROUND_DM2 as f32,
            rubbish_kg: g.rubbish_g as f32 / 1_000.0,
            heap_kg: g.heap_g as f32 / 1_000.0,
            logs: g.logs.iter().map(|log| log.side).collect(),
        }
    };
    state.grounds.iter().map(drawn).collect()
}

/// What someone did for their camp, after their name.
pub fn did_for_camp(e: &CareEvent) -> String {
    let m2 = (e.cleared_dm2 + 50) / 100;
    match (e.log, m2, e.rubbish_g) {
        (true, ..) => " laid a log to sit on by the fire".into(),
        (_, 0, _) => " carried the rubbish away from the fire".into(),
        (_, _, 0) => format!(" cleared {m2} m² of ground round the fire"),
        _ => format!(" cleared {m2} m² of ground round the fire and carried the rubbish away"),
    }
}

/// Where someone who clears the ground is at a moment of their movement, and which way they look.
/// They go from spot to spot, and round those that are not `free`.
pub fn at_the_ground(
    fire: Vec3,
    id: usize,
    cycle: f32,
    free: impl Fn(Vec2) -> bool,
) -> (Vec3, Vec3) {
    let first = (cycle / 4.0) as usize;
    let at = |spot: usize| {
        let a = (hash(id, 3) + spot as f32 * 0.13) * TAU;
        let out = Vec3::new(a.sin(), 0.0, a.cos());
        let far = 2.3 + 1.5 * hash(id * 31 + spot, 7);
        (fire + out * far, Vec3::new(out.z, 0.0, -out.x))
    };
    (first..first + 24)
        .map(at)
        .find(|&(p, _)| free(plan(p)))
        .unwrap_or_else(|| at(first))
}

/// The middle of the log on `side` of the fire, and the way it lies.
fn log_at(fire: Vec2, side: usize) -> (Vec2, Vec2) {
    let a = (side as f32 * 2.0 + 0.5) / PLACES as f32 * TAU;
    let out = Vec2::new(a.sin(), a.cos());
    (
        fire + out * (RING_M * (TAU * 0.5 / PLACES as f32).cos() - UNDER_M),
        out.perp(),
    )
}

/// Where the heap of the camp at `fire` is: at the edge of the ground, away from the shelters.
fn heap_at(world: &StaticWorld, camps: &Camps, fire: Vec2) -> Vec2 {
    let room = |p: Vec2| {
        let homes = camps.homes.iter().map(|h| h.at.distance(p) - 1.0);
        let things = camps.places().map(|(_, plot)| plot.distance(p));
        let near = homes.chain(things).fold(6.0, f32::min);
        if dry(world, p) { near } else { -10.0 }
    };
    (0..16)
        .map(|k| fire + Vec2::from_angle(k as f32 / 16.0 * TAU) * HEAP_M)
        .max_by(|a, b| room(*a).total_cmp(&room(*b)))
        .unwrap_or(fire)
}

pub fn draw_grounds(
    world: &StaticWorld,
    camps: &Camps,
    snap: &LiveSnapshot,
    ground: &mut Ground<'_>,
    eye: Vec3,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    for g in &snap.grounds {
        if plan(eye).distance(g.at) > DRAW_M {
            continue;
        }
        let seed = (g.at.x * 10.0) as i32 as u32 as usize % 100_000;
        for &side in &g.logs {
            let (mid, way) = log_at(g.at, side);
            let long = LOG_M * (0.94 + 0.06 * hash(seed + side, 1));
            let mut end = |s: f32| {
                let p = mid + way * long * 0.5 * s;
                Vec3::new(p.x, ground.height(p.x, p.y) + LOG_R * 0.9, p.y)
            };
            let (a, b) = (end(-1.0), end(1.0));
            let color = shade(BARK, 0.8 + 0.4 * hash(seed + side, 2));
            put(Thing::Pole, pole(a, b, LOG_R * 1.05), color);
        }
        let pieces = ((g.rubbish_kg / PIECE_KG).ceil() as usize).min(PIECES);
        for i in 0..pieces {
            let h = |k: usize| hash(seed * 1_031 + i, k);
            // Most of it lies where it was dropped, the rest was tossed behind.
            let far = if h(11) < 0.7 {
                1.0 + 1.2 * h(12)
            } else {
                2.2 + 1.8 * h(12)
            };
            let p = g.at + Vec2::from_angle(h(13) * TAU) * far;
            let size = Vec3::new(0.020 + 0.022 * h(14), 0.009, 0.016 + 0.012 * h(15));
            let seat = lie(ground, p, Vec2::from_angle(h(16) * TAU), 0.1);
            let color = if h(17) < 0.8 { SHELL } else { BONE };
            put(
                Thing::Dome,
                seat * Mat4::from_scale(size),
                shade(color, 0.8 + 0.4 * h(18)),
            );
        }
        if g.heap_kg >= 0.5 {
            // Loose plants and shells, some 100 kg to the cubic metre, in a heap four times as wide as high.
            let high = (g.heap_kg / 100.0 / (TAU / 3.0 * 4.0)).cbrt();
            let at = heap_at(world, camps, g.at);
            let seat = lie(ground, at, Vec2::Y, 0.4);
            put(
                Thing::Dome,
                seat * Mat4::from_scale(Vec3::new(high * 2.0, high, high * 2.0)),
                HEAP,
            );
        }
    }
}

const SHELL: [f32; 3] = [0.50, 0.33, 0.18];
const BONE: [f32; 3] = [0.80, 0.75, 0.64];
const HEAP: [f32; 3] = [0.33, 0.29, 0.17];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evening::seat;

    #[test]
    fn who_clears_the_ground_goes_round_what_stands_on_it() {
        let fire = Vec3::new(3.0, 0.0, 9.0);
        // A shelter takes up everything to one side of the fire.
        let free = |p: Vec2| p.x > 2.5;
        for id in 0..40 {
            for spot in 0..30 {
                let (at, _) = at_the_ground(fire, id, spot as f32 * 4.0 + 1.0, free);
                assert!(free(plan(at)), "{id} works in the shelter at {at}");
                assert!(at.distance(fire) < GROUND_M);
            }
        }
    }

    #[test]
    fn two_sit_on_every_log() {
        let fire = Vec2::new(12.0, -7.0);
        for side in 0..PLACES / 2 {
            let (mid, way) = log_at(fire, side);
            for place in [side * 2, side * 2 + 1] {
                let (at, _) = seat(Vec3::new(fire.x, 0.0, fire.y), place, 5);
                let off = plan(at) - mid;
                assert!(off.dot(way).abs() < LOG_M * 0.5, "{off}");
                assert!((off.dot(way.perp()).abs() - UNDER_M).abs() < 0.2, "{off}");
            }
        }
    }
}
