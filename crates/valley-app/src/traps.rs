//! Drawing the hare traps: logs side by side that lean on three sticks over a run, and fall on
//! whatever pushes the longest of those.

use std::collections::BTreeMap;

use glam::{Mat4, Quat, Vec2, Vec3};
use valley_core::engine::ValleyState;
use valley_core::hares::RunKey;
use valley_core::traps::{Caught, half_built};
use valley_core::units::{Minute, PointCm};

use crate::camp::{plan, right_of};
use crate::goods::{BARK, PEELED, Pole, Thing, hash, lie, part_of, pole, shade};
use crate::ground::Ground;
use crate::hares::{HareView, Stance, lying_dead, place_hare, size_of_grams};
use crate::snapshot::LiveSnapshot;

/// Sticks this far off are too thin to see.
const DRAW_M: f32 = 260.0;
const LOGS: usize = 5;
const LOG_M: f32 = 1.20;
const LOG_R: f32 = 0.035;
/// The end of the logs that stays on the ground, from the middle of the run.
const FOOT_X: f32 = -0.55;
/// How far the logs lean when set, and on a hare.
const SET: f32 = 0.358;
const ON_A_HARE: f32 = 0.15;
/// Where a caught hare lies, where it is skinned, and where whoever works there kneels.
const HARE_X: f32 = 0.30;
const SKINNING_X: f32 = 0.80;
const WORK_X: f32 = 1.22;
/// Where somebody kneels who ties the logs together as they lie.
const BUILD_X: f32 = 0.97;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrapSnap {
    /// None while it is being built.
    pub id: Option<u32>,
    pub at: Vec2,
    /// Along the run. The logs lie across it.
    pub way: Vec2,
    /// How much of the work of building it is done.
    pub built: f32,
    pub set: bool,
    pub holds: Option<Caught>,
}

/// Every trap of the valley, whole or begun.
pub fn traps_of(state: &ValleyState, half_cm: f32) -> Vec<TrapSnap> {
    let place = |p: PointCm| Vec2::new(p.x.0 as f32 - half_cm, p.y.0 as f32 - half_cm) * 0.01;
    let land = &state.hares.land;
    let along =
        |run: RunKey| (place(land.spot(run.1)) - place(land.spot(run.0))).normalize_or(Vec2::Y);
    let whole = state.traps.list.iter().map(|t| TrapSnap {
        id: Some(t.id),
        at: place(t.at),
        way: along(t.run),
        built: 1.0,
        set: t.set,
        holds: t.holds,
    });
    let begun = half_built(state).map(|t| TrapSnap {
        id: None,
        at: place(t.at),
        way: along(t.run),
        built: t.per_mille as f32 / 1_000.0,
        set: false,
        holds: None,
    });
    whole.chain(begun).collect()
}

/// Where someone at the trap at `at` kneels, by its raised end, and the way they face.
pub fn work_place(traps: &[TrapSnap], at: Vec2) -> Option<(Vec2, Vec2)> {
    let trap = traps.iter().find(|t| t.at.distance(at) < 0.1)?;
    let out = right_of(trap.way);
    let far = if trap.id.is_none() { BUILD_X } else { WORK_X };
    Some((trap.at + out * far, -out))
}

/// The logs, leaning by `lean`, and the two sticks that hold them together.
fn logs(lean: f32) -> Vec<Pole> {
    let along = Vec3::new(lean.cos(), lean.sin(), 0.0);
    let up = Vec3::new(-lean.sin(), lean.cos(), 0.0);
    let foot = Vec3::new(FOOT_X, LOG_R, 0.0);
    let mut out: Vec<Pole> = (0..LOGS)
        .map(|i| {
            let side = Vec3::Z * (i as f32 - (LOGS - 1) as f32 * 0.5) * LOG_R * 2.05;
            // Ends not quite in line.
            let a = foot + side + along * 0.05 * (hash(i, 81) - 0.5);
            (a, a + along * LOG_M, LOG_R * (0.92 + 0.12 * hash(i, 82)))
        })
        .collect();
    for x in [0.22, 0.95] {
        let mid = foot + along * x + up * (LOG_R + 0.012);
        out.push((mid - Vec3::Z * 0.21, mid + Vec3::Z * 0.21, 0.014));
    }
    out
}

/// The three sticks that hold the logs up: one upright, one slanting over it with the logs on its
/// end, and one across the run that keeps the slanting one from tipping.
fn trigger() -> [Pole; 3] {
    let v = Vec3::new;
    [
        (v(0.50, -0.03, 0.0), v(0.50, 0.28, 0.0), 0.013),
        (v(0.69, 0.12, 0.0), v(0.41, 0.355, 0.0), 0.012),
        (v(0.72, 0.125, 0.012), v(0.0, 0.15, 0.012), 0.010),
    ]
}

/// The same sticks where they lie once the logs are down.
fn sprung(seed: usize) -> [Pole; 3] {
    let mut k = 0;
    trigger().map(|(a, b, r)| {
        k += 1;
        let turn = Vec2::from_angle(hash(seed + k, 83) * 6.3);
        let half = Vec3::new(turn.x, 0.0, turn.y) * a.distance(b) * 0.5;
        let z = 0.30 * (k as f32 - 2.0) + 0.1 * (hash(seed + k, 84) - 0.5);
        let mid = Vec3::new(0.86, r, z);
        (mid - half, mid + half, r)
    })
}

pub fn draw_traps(
    snap: &LiveSnapshot,
    view: &HareView<'_>,
    ground: &mut Ground<'_>,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let second = (view.display_minute * 60.0).floor() as i64;
    let minute = Minute(second.div_euclid(60));
    // Hares that went under since the engine last looked at the traps.
    let new: BTreeMap<u32, Caught> = snap
        .hares
        .list
        .iter()
        .filter_map(|hare| {
            let snare = hare.snare.filter(|s| s.second <= second)?;
            let caught = Caught {
                second: snare.second,
                grams: hare.grams(view.config, minute),
                killed: snare.killed,
            };
            Some((snare.trap, caught))
        })
        .collect();
    for (i, trap) in snap.traps.iter().enumerate() {
        if trap.at.distance(plan(view.eye)) > DRAW_M {
            continue;
        }
        let holds = trap
            .holds
            .or_else(|| trap.id.and_then(|id| new.get(&id).copied()));
        let skinning = holds.is_some()
            && snap.persons.iter().any(|p| {
                let at = plan(Vec3::from_array(p.world_pos));
                p.carrying.skinning && !p.walking && at.distance(trap.at) < 0.1
            });
        let set = trap.set && holds.is_none();
        let lean = match holds {
            _ if set => SET,
            Some(_) if !skinning => ON_A_HARE,
            _ => 0.0,
        };
        let seat = lie(ground, trap.at, trap.way, 0.6);
        let seed = trap.id.map_or(i, |id| id as usize) * 13;
        let logs = logs(lean);
        let there = part_of(logs.len(), trap.built);
        for (k, &(a, b, r)) in logs[..there].iter().enumerate() {
            let c = shade(BARK, 0.80 + 0.35 * hash(seed + k, 85));
            put(Thing::Pole, seat * pole(a, b, r), c);
        }
        if trap.id.is_some() {
            let sticks = if set { trigger() } else { sprung(seed) };
            for (a, b, r) in sticks {
                put(Thing::Pole, seat * pole(a, b, r), PEELED);
            }
        }
        let Some(hare) = holds else {
            continue;
        };
        let x = if skinning { SKINNING_X } else { HARE_X };
        let size = Mat4::from_scale(Vec3::splat(size_of_grams(hare.grams)));
        let at = seat * Mat4::from_translation(Vec3::X * x) * size;
        // It came one way or the other along the run.
        let turn = if hash(hare.second as usize, 86) < 0.5 {
            0.0
        } else {
            std::f32::consts::PI
        };
        if hare.alive(minute) && !skinning {
            let root = at * Mat4::from_quat(Quat::from_rotation_y(turn));
            place_hare(root, &Stance::LYING, view.coat, &mut put);
        } else {
            place_hare(lying_dead(at, turn), &Stance::DEAD, view.coat, &mut put);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_logs_rest_on_the_slanting_stick_and_clear_the_long_one() {
        let logs = logs(SET);
        let (foot, _, r) = logs[LOGS / 2];
        let under = |x: f32| foot.y + (x - foot.x) * SET.tan() - r / SET.cos();
        let [upright, slanting, long] = trigger();
        let on = slanting.1;
        assert!(
            (under(on.x) - on.y).abs() < 0.02,
            "{} {}",
            under(on.x),
            on.y
        );
        assert!(under(upright.1.x) > upright.1.y);
        for x in [0.05, 0.3, 0.6] {
            assert!(under(x) > long.0.y.max(long.1.y) + long.2, "{x}");
        }
    }

    #[test]
    fn whoever_works_at_a_trap_kneels_by_its_raised_end() {
        let trap = TrapSnap {
            id: Some(3),
            at: Vec2::new(5.0, 7.0),
            way: Vec2::new(0.6, 0.8),
            built: 1.0,
            set: true,
            holds: None,
        };
        let (at, face) = work_place(&[trap], Vec2::new(5.0, 7.0)).expect("a trap");
        assert!((at.distance(trap.at) - WORK_X).abs() < 1e-4);
        assert!(face.dot(trap.way).abs() < 1e-4);
        assert!((trap.at - at).normalize().dot(face) > 0.99);
        assert_eq!(work_place(&[trap], Vec2::ZERO), None);
    }
}
