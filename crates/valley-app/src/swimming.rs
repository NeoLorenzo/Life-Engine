//! People in the water for fun: where they are, and how they move.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3};

use crate::people::Pose;
use crate::season::visual_hash01;

/// Strokes to one length along the shore, and how fast people swim them, in m/s.
const STROKES: f32 = 9.0;
pub const SWIMS_MPS: f32 = 0.55;
/// Half of a length.
const HALF_M: f32 = 4.0;
/// Water over the bed that somebody of 1.70 m swims in without touching it.
pub const AFLOAT_M: f32 = 0.62;

/// Where in the lake someone is, from the place `at` they waded out to with `way` ahead of them: up
/// and down along the shore, and standing about after every third length. Children stay where they
/// stand. Also whether they swim.
pub fn place(
    depth_m: impl Fn(Vec3) -> Option<f32>,
    (at, way): (Vec3, Vec3),
    (id, height, grown): (usize, f32, bool),
    cycle: f32,
) -> (Vec3, Vec3, bool) {
    let length = (cycle / STROKES) as u32;
    let h = visual_hash01((id as u32 * 7_919) ^ (length * 104_729));
    let stand = (at, Quat::from_rotation_y(PI * (0.6 + 0.8 * h)) * way, false);
    let scale = height / 1.7;
    if !grown || length % 4 == id as u32 % 4 {
        return stand;
    }
    let along = Vec3::Y.cross(way).normalize_or(Vec3::X);
    let side = if length.is_multiple_of(2) { 1.0 } else { -1.0 };
    // As far as the water is neither too shallow nor over their head.
    let fits = |out: f32| {
        depth_m(at + along * side * out).is_some_and(|d| (AFLOAT_M * scale..height).contains(&d))
    };
    let steps = 1..=(HALF_M / 0.25) as usize;
    let far = steps
        .map(|n| n as f32 * 0.25)
        .take_while(|&out| fits(out))
        .last();
    match far {
        Some(far) if far > 1.0 => (at + along * side * far, along * side, true),
        _ => stand,
    }
}

/// How someone is in the water: how deep it is where they are, for somebody of 1.70 m, and whether
/// they swim or stand.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bathes {
    pub deep_m: f32,
    pub strokes: bool,
}

pub fn pose(c: f32, bathes: Bathes) -> Pose {
    if bathes.strokes {
        stroke(c, bathes.deep_m)
    } else {
        splash(c, bathes.deep_m)
    }
}

/// Breaststroke at the surface of water `deep` over the bed, for somebody of 1.70 m: the arms go out
/// in front, sweep round and come in under the chin while the legs draw up, then kick.
fn stroke(c: f32, deep: f32) -> Pose {
    let c = c.fract();
    // Arms: 0 stretched out in front, 1 in under the chest.
    let pull = crate::people::pulse(c, 0.10, 0.62);
    // Legs: drawn up while the arms come in, out and together again in the kick.
    let draw = crate::people::pulse(c, 0.32, 0.80);
    let sweep = (c * TAU).sin().max(0.0);
    Pose {
        hips: Some(deep - 0.16 - 0.03 * pull),
        lean: 1.28 - 0.18 * pull,
        head_pitch: -0.55 - 0.10 * pull,
        hip: [-1.42 + 0.85 * draw; 2],
        hip_out: [0.08 + 0.55 * draw; 2],
        knee: [0.12 + 0.95 * draw; 2],
        shoulder: [2.75 - 1.15 * pull; 2],
        arm_out: [0.05 + 0.65 * sweep; 2],
        elbow: [0.10 + 1.25 * pull; 2],
        ..Pose::upright()
    }
}

/// Standing about in it: scooping up water, throwing it over the shoulders, and looking round.
fn splash(c: f32, deep: f32) -> Pose {
    let beat = (c * 0.5).fract();
    let a = c * TAU;
    let scoop = crate::people::pulse(beat, 0.05, 0.45);
    let up = crate::people::pulse(beat, 0.38, 0.85);
    let step = (a * 0.5).sin();
    // Down to the surface with the hands, however deep they stand.
    let stoop = scoop * (0.95 - 0.75 * deep).clamp(0.10, 0.80);
    Pose {
        lean: 0.05 + stoop,
        twist: 0.22 * step * (1.0 - scoop),
        head_pitch: 0.20 * scoop - 0.25 * up,
        head_yaw: 0.35 * (a * 0.25).sin(),
        hip: [0.10 + 0.10 * step, 0.10 - 0.10 * step],
        hip_out: [0.14; 2],
        knee: [0.18 + 0.14 * step.max(0.0), 0.18 + 0.14 * (-step).max(0.0)],
        shoulder: [
            0.45 + 0.25 * scoop + 1.45 * up,
            0.40 + 0.30 * scoop + 1.35 * up,
        ],
        arm_out: [0.30 - 0.12 * scoop; 2],
        elbow: [0.45 - 0.15 * scoop + 1.15 * up; 2],
        ..Pose::upright()
    }
}
