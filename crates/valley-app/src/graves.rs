//! Drawing the dead and their graves: a body lying still, the pit or the branches of those who bury
//! it, and the mound, which sinks and grows over.

use std::f32::consts::TAU;

use glam::{Mat4, Quat, Vec2, Vec3};
use valley_core::burial::{Offering, Way};
use valley_core::engine::ValleyState;
use valley_core::growth::age_milli;
use valley_core::units::{MINUTES_PER_DAY, PointCm};

use crate::camp::{Camps, YARD_M, plan, right_of};
use crate::goods::{BARK, LEAVES, Thing, hash, lie, mix, pole, shade};
use crate::ground::Ground;
use crate::snapshot::LiveSnapshot;

/// Mounds this far off are too small to see.
const DRAW_M: f32 = 400.0;
const EARTH: [f32; 3] = [0.27, 0.20, 0.13];
const GREEN: [f32; 3] = [0.29, 0.36, 0.16];
/// Years until a mound is as low as it gets, and until it is green all over. Estimates.
const SINKS_YEARS: f32 = 2.0;
const GREEN_YEARS: f32 = 1.0;
/// Days until fallen leaves and grass hide someone nobody buried. An estimate.
const HIDDEN_DAYS: f32 = 60.0;
/// Half the length and width of a grown person's grave.
const LONG_M: f32 = 0.85;
const WIDE_M: f32 = 0.48;
/// The share of the work after which they lay the body in and fill the pit again.
const LAID_IN: f32 = 0.6;

#[derive(Debug, Clone, PartialEq)]
pub struct GraveSnap {
    pub person: usize,
    pub group_id: Option<usize>,
    pub height_cm: i32,
    pub weight_kg: i32,
    pub age_years: f32,
    /// Where they lie.
    pub at: Vec2,
    pub days_dead: f32,
    pub carrier: Option<usize>,
    pub way: Option<Way>,
    /// How much of the work on the grave is done.
    pub done: f32,
    pub wood_kg: i32,
    /// Days, and years, since they were buried.
    pub buried: Option<(f32, f32)>,
    /// Those who dug, and for how many minutes.
    pub hands: Vec<(usize, i64)>,
    pub gifts: Vec<(usize, Offering)>,
    pub stood: usize,
}

/// Everyone who died, and where they are.
pub fn graves_of(state: &ValleyState, half_cm: f32) -> Vec<GraveSnap> {
    let place = |p: PointCm| Vec2::new(p.x.0 as f32 - half_cm, p.y.0 as f32 - half_cm) * 0.01;
    let config = &state.config;
    let days = |since: i64| (state.minute.0 - since) as f32 / MINUTES_PER_DAY as f32;
    let snap = |d: &valley_core::burial::Dead| {
        let person = &state.foragers[d.person];
        let work = d.way.map(|w| d.work(config, person.nature.weight_kg, w));
        GraveSnap {
            person: d.person,
            group_id: person.group_id,
            height_cm: person.nature.height_cm.0,
            weight_kg: person.nature.weight_kg.0,
            age_years: age_milli(config, person.birth_minute, d.died) as f32 / 1_000.0,
            at: place(d.at),
            days_dead: days(d.died.0),
            carrier: d.carrier,
            way: d.way,
            done: work.map_or(0.0, |w| (d.worked as f32 / w.max(1) as f32).min(1.0)),
            wood_kg: d.wood.0,
            buried: d.buried.map(|m| {
                let days = days(m.0);
                (days, days / config.days_per_year.max(1) as f32)
            }),
            hands: d.hands.clone(),
            gifts: d.gifts.clone(),
            stood: d.stood.len(),
        }
    };
    state.dead.iter().map(snap).collect()
}

/// Where the body is, if it is to be seen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Body {
    Lying(Vec2),
    /// On somebody's shoulders.
    On(usize),
}

impl GraveSnap {
    fn size(&self) -> f32 {
        (self.height_cm as f32 / 170.0).clamp(0.35, 1.15)
    }

    /// Along the grave, by whom it is for.
    pub fn along(&self) -> Vec2 {
        Vec2::from_angle(hash(self.person, 97) * TAU)
    }

    /// The outline of the grave, for pointing at it.
    pub fn half(&self) -> Vec2 {
        Vec2::new(WIDE_M, LONG_M) * self.size()
    }

    pub fn high(&self) -> f32 {
        match self.buried {
            Some((_, years)) => self.size() * mound_m(years),
            None => 0.35,
        }
    }

    /// Where they are on the ground. The engine knows no more than whose fire someone died at: they
    /// lie before it, out of the way.
    pub fn shown(&self, camps: &Camps) -> Option<Vec2> {
        if self.carrier.is_some() {
            return None;
        }
        let home = camps.home_at(self.at).filter(|_| self.way.is_none());
        Some(home.map_or(self.at, |h| h.at + h.way * (YARD_M + 1.6)))
    }

    pub fn body(&self, camps: &Camps) -> Option<Body> {
        if self.buried.is_some() || self.days_dead > HIDDEN_DAYS {
            return None;
        }
        if let Some(carrier) = self.carrier {
            return Some(Body::On(carrier));
        }
        let beside = match self.way {
            Some(Way::Pit) if self.done < LAID_IN => right_of(self.along()) * -1.15,
            _ => Vec2::ZERO,
        };
        Some(Body::Lying(self.shown(camps)? + beside))
    }

    /// Where the `k`th of those at the grave stands or kneels, and the way they face.
    pub fn place(&self, k: usize) -> (Vec2, Vec2) {
        let (along, right) = (self.along(), right_of(self.along()));
        // At its long side and its ends first, then round it in a wider ring.
        let first = [
            right * 0.95,
            right * 0.90 + along * 0.80,
            right * 0.90 - along * 0.80,
            along * 1.45,
        ];
        let out = if self.buried.is_none() && k < first.len() {
            first[k]
        } else {
            let k = if self.buried.is_none() {
                k - first.len()
            } else {
                k
            };
            let turn = Vec2::from_angle([0.0, 0.7, -0.7, 1.4, -1.4, 2.1, -2.1, 2.8][k % 8]);
            turn.rotate(right) * (1.45 + 0.8 * (k / 8) as f32)
        };
        (self.at + out, -out.normalize_or(Vec2::Y))
    }
}

/// Height of a grown person's mound so long after it was made.
fn mound_m(years: f32) -> f32 {
    0.40 - 0.28 * (years / SINKS_YEARS).clamp(0.0, 1.0).sqrt()
}

/// Where someone at a grave at `at` has their place.
pub fn work_place(graves: &[GraveSnap], at: Vec2, k: usize) -> Option<(Vec2, Vec2)> {
    // The one being dug first: two of them never lie in one place.
    let here = |g: &&GraveSnap| g.carrier.is_none() && g.at.distance(at) < 0.1;
    Some(graves.iter().find(here)?.place(k))
}

pub fn draw_graves(
    snap: &LiveSnapshot,
    camps: &Camps,
    eye: Vec3,
    ground: &mut Ground<'_>,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    for g in &snap.graves {
        let Some(at) = g.shown(camps).filter(|at| at.distance(plan(eye)) < DRAW_M) else {
            continue;
        };
        let seat = lie(ground, at, g.along(), 0.6);
        let size = g.size();
        // A heap of earth: how wide, high and long, and where its middle is.
        let mut heap = |at: Vec3, half: Vec3, color: [f32; 3]| {
            put(
                Thing::Dome,
                seat * Mat4::from_scale_rotation_translation(half, Quat::IDENTITY, at),
                color,
            );
        };
        if let Some((_, years)) = g.buried {
            let green = (years / GREEN_YEARS).clamp(0.0, 1.0);
            let color = mix(EARTH, GREEN, green);
            // It spreads as it sinks.
            let out = 1.0 + 0.12 * (years / SINKS_YEARS).min(1.0);
            let half = Vec3::new(WIDE_M * out, mound_m(years), LONG_M * out) * size;
            heap(Vec3::ZERO, half, color);
            // Not quite even: clods and tufts on it.
            for k in 0..9 {
                let h = |i: usize| hash(g.person * 11 + k, i);
                let at = Vec2::from_angle(h(98) * TAU) * 0.75 * h(99).sqrt();
                let up = (1.0 - at.length_squared()).max(0.0).sqrt() * 0.92;
                let clod = Vec3::new(at.x * half.x, up * half.y - 0.02, at.y * half.z);
                let r = 0.10 + 0.08 * h(100);
                heap(
                    clod,
                    Vec3::new(r, r * 0.45, r * 1.2),
                    shade(color, 0.86 + 0.25 * h(101)),
                );
            }
        } else if g.way == Some(Way::Pit) {
            let open = (g.done / LAID_IN).min(1.0);
            let filled = ((g.done - LAID_IN) / (1.0 - LAID_IN)).clamp(0.0, 1.0);
            let half = Vec3::new(WIDE_M, 0.05, LONG_M) * size;
            if filled < 0.3 {
                let wide = 0.35 + 0.65 * open;
                heap(
                    Vec3::ZERO,
                    Vec3::new(half.x * wide, 0.03, half.z * wide),
                    shade(EARTH, 0.55),
                );
            }
            // What was dug out lies at the far end until it goes back in.
            let out = (open * (1.0 - filled)).cbrt();
            if out > 0.05 {
                let at = Vec3::new(0.10, 0.0, -(LONG_M * size + 0.55));
                heap(at, Vec3::new(0.60, 0.42, 0.50) * out * size, EARTH);
            }
            if filled > 0.0 {
                heap(
                    Vec3::ZERO,
                    Vec3::new(half.x, mound_m(0.0) * filled.sqrt() * size, half.z),
                    EARTH,
                );
            }
        } else if g.way == Some(Way::Cover) {
            heap(
                Vec3::ZERO,
                Vec3::new(WIDE_M, mound_m(0.0) * g.done.sqrt(), LONG_M) * size,
                EARTH,
            );
        } else if g.days_dead > 2.0 {
            // Leaves and grass come over them by themselves.
            let hid = (g.days_dead / HIDDEN_DAYS).min(1.0);
            let half = Vec3::new(WIDE_M * 0.95, 0.10 + 0.22 * hid, LONG_M * 0.85) * size;
            for k in 0..(26.0 * hid).ceil() as usize {
                let h = |i: usize| hash(g.person * 13 + k, i);
                let at = Vec2::from_angle(h(102) * TAU) * h(103).sqrt();
                let up = (1.0 - at.length_squared()).max(0.0).sqrt() * half.y;
                let r = 0.10 + 0.10 * h(104);
                heap(
                    Vec3::new(at.x * half.x, up, at.y * half.z),
                    Vec3::new(r, 0.03, r * 1.3),
                    shade(mix(LEAVES, GREEN, h(105)), 0.7 + 0.4 * h(106)),
                );
            }
        }
        // The branches lie over the earth, and sink and rot with it.
        if g.wood_kg > 0 {
            let years = g.buried.map_or(0.0, |b| b.1);
            let up = mound_m(years) * size;
            let left = 1.0 - 0.6 * (years / (2.0 * SINKS_YEARS)).min(1.0);
            let all = (g.wood_kg as f32 * 0.5 * left).ceil() as usize;
            for k in 0..(all as f32 * g.done).ceil() as usize {
                let h = |i: usize| hash(g.person * 17 + k, i);
                let z = (h(107) - 0.5) * 1.7;
                let high = up * (1.0 - z * z).max(0.0).sqrt() * 0.92 + 0.02;
                let half = 0.42 + 0.22 * h(108);
                let slant = (h(109) - 0.5) * 0.9;
                let r = 0.012 + 0.012 * h(110);
                // Two halves, over the top and down each side.
                let top =
                    Vec3::new((h(111) - 0.5) * 0.2, high, z * LONG_M) * Vec3::new(size, 1.0, size);
                for side in [-1.0, 1.0] {
                    let foot = Vec3::new(side * half, 0.02, z * LONG_M + side * slant * 0.5);
                    let foot = foot * Vec3::new(size, 1.0, size);
                    put(
                        Thing::Pole,
                        seat * pole(top, foot, r),
                        shade(BARK, 0.8 + 0.4 * h(112)),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mound_only_sinks() {
        let heights: Vec<f32> = (0..=20).map(|i| mound_m(i as f32 * 0.25)).collect();
        assert!(heights.windows(2).all(|w| w[1] <= w[0]));
        assert!(*heights.last().expect("one") > 0.05);
    }
}
