//! What wear does to the look of a shelter: bad poles slip, bad bark hangs loose, the whole of it
//! leans, and once it has come down it lies in a heap that sinks into the ground.

use std::f32::consts::PI;

use glam::{Mat4, Vec3};
use valley_core::engine::ValleyState;
use valley_core::huts::{Hut, parts};
use valley_core::units::MINUTES_PER_DAY;

use crate::goods::{SHEET_M, Thing, hash, mix, pole, shade};
use crate::shelter::Shape;

/// The kinds of parts of a shelter.
pub const POLES: usize = 0;
pub const TIES: usize = 1;
pub const BARK: usize = 2;
pub const LOGS: usize = 3;

/// Wood and bark that rain and sun have been at for years, and what grows on them in the end.
const GREY: [f32; 3] = [0.36, 0.35, 0.32];
const MOSS: [f32; 3] = [0.24, 0.30, 0.13];
/// How far a shelter leans to one side for each metre of its height before it comes down.
const LEAN: f32 = 0.16;

/// How whole a shelter is: shares of its poles, ties, bark and logs, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Wear {
    /// Not there, or not put in yet.
    pub gone: [f32; 4],
    /// Gone bad, and still in it.
    pub bad: [f32; 4],
    /// All the new parts put in since it was built. More than 1 once all of them were changed.
    pub renewed: [f32; 4],
    /// Being mended, with this much of the work done.
    pub mending: Option<f32>,
}

/// What became of a shelter that came down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ruin {
    /// Sleepers it covered.
    pub places: usize,
    pub days: f32,
    /// Whether it is bark that somebody laid there, and never stood.
    pub laid: bool,
}

/// One pole, tie, sheet of bark or log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// As old as the shelter.
    Old,
    /// Put in when it was mended.
    New,
    Bad,
    Gone,
}

impl Wear {
    /// `h` as it is, with `up` of the work on it done.
    pub fn of(state: &ValleyState, h: &Hut, up: f32) -> Self {
        let places = h.fallen.map_or(h.sleeps, |f| f.sleeps.max(1));
        if places <= 0 {
            return Self::default();
        }
        let whole = parts(&state.config, h.tier, places);
        let whole = [whole.wood.0, whole.ties.0, whole.bark.0, whole.logs];
        let here = [h.wood.0, h.ties.0, h.bark.0, h.logs];
        let share = |part: [i32; 4]| -> [f32; 4] {
            std::array::from_fn(|i| part[i].max(0) as f32 / whole[i].max(1) as f32)
        };
        let of = |s: valley_core::wear::Stuff| share([s.wood.0, s.ties.0, s.bark.0, s.logs]);
        let missing = share(std::array::from_fn(|i| whole[i] - here[i]));
        Self {
            gone: h.mending.map_or(missing, |work| {
                of(work.lacked).map(|lacked| lacked * (1.0 - up))
            }),
            bad: of(h.worn),
            renewed: of(h.renewed),
            mending: h.mending.map(|_| up),
        }
    }

    /// How part `i` of kind `kind` is. The parts that have been in it longest go first.
    pub fn part(&self, kind: usize, id: usize, i: usize) -> Part {
        let since = hash(id + i, 90 + kind) - self.renewed[kind];
        let turn = since.rem_euclid(1.0);
        // New parts go in one after the other where the bad ones were taken out.
        let (gone, bad) = (self.gone[kind], self.bad[kind]);
        if turn < bad {
            Part::Bad
        } else if turn < bad + gone {
            Part::Gone
        } else if since < 0.0 {
            Part::New
        } else {
            Part::Old
        }
    }

    /// How far gone the worst of its frame is, from 0 to 1 where it comes down.
    fn worst(&self) -> f32 {
        let frame = [POLES, TIES, LOGS].map(|k| self.bad[k] + self.gone[k]);
        (frame.into_iter().fold(0.0, f32::max) * 2.0).min(1.0)
    }

    /// How it leans.
    pub fn lean(&self, id: usize) -> Mat4 {
        let far = LEAN * self.worst().powi(2);
        let side = if hash(id, 94) < 0.5 { -far } else { far };
        let mut m = Mat4::IDENTITY;
        m.y_axis = Vec3::new(side, 1.0 - 0.35 * far, -0.5 * far).extend(0.0);
        m
    }
}

/// The colour of a pole, sheet or log that is `c` when it is of an age with the shelter.
pub fn aged(c: [f32; 3], part: Part) -> [f32; 3] {
    match part {
        Part::Bad => shade(mix(c, GREY, 0.65), 0.80),
        Part::New => shade(c, 1.28),
        Part::Old | Part::Gone => c,
    }
}

/// A bad pole that slipped out of its ties at one end.
pub fn slipped(a: Vec3, b: Vec3, seed: usize) -> (Vec3, Vec3) {
    let h = |k| hash(seed, k) - 0.5;
    let (low, high) = if a.y <= b.y { (a, b) } else { (b, a) };
    let drop = 0.10 + 0.14 * hash(seed, 95);
    let high = Vec3::new(
        high.x + 0.16 * h(96),
        (high.y - drop).max(0.03),
        high.z + 0.16 * h(97),
    );
    (low, high)
}

/// A bad sheet of bark that slid down out of its ties and stands off from the roof.
pub fn loose(m: Mat4, seed: usize) -> Mat4 {
    let down = Vec3::new(0.0, -0.08 - 0.20 * hash(seed, 97), 0.02);
    let out = 0.04 + 0.10 * hash(seed, 95);
    let turn = 0.24 * (hash(seed, 96) - 0.5);
    m * Mat4::from_translation(down) * Mat4::from_rotation_z(turn) * Mat4::from_rotation_x(out)
}

/// What is left of a shelter that came down: poles and logs on top of each other with the bark over
/// them, lower and greener every day.
pub fn draw_heap(
    seat: Mat4,
    shape: Shape,
    kg: f32,
    wear: &Wear,
    days: f32,
    id: usize,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let left = 1.0 - wear.gone[if shape.house() { LOGS } else { POLES }].clamp(0.0, 1.0);
    // It stays propped up on itself for a while.
    let high = left * left;
    // What is gone within a year was taken, and did not rot.
    let rot = (1.0 - left) * (days / 365.0).min(1.0);
    let old = |c: [f32; 3], seed: usize| {
        let c = mix(c, GREY, 0.45 + 0.4 * rot);
        shade(mix(c, MOSS, 0.75 * rot * hash(seed, 91)), 0.88)
    };
    let mut lay = |a: Vec3, b: Vec3, r: f32, seed: usize, kind: usize| {
        if hash(seed, 90) < wear.gone[kind] {
            return;
        }
        let h = |k| hash(seed, k) - 0.5;
        let along = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
        // What stood upright fell over any way.
        let way = if along.length() > 0.4 * a.distance(b) {
            along.normalize()
        } else {
            let turn = 2.0 * PI * hash(seed, 92);
            Vec3::new(turn.cos(), 0.0, turn.sin())
        };
        let way = (way + Vec3::new(0.5 * h(93), 0.0, 0.5 * h(94))).normalize();
        let long = a.distance(b);
        let mid =
            (a + b) * 0.5 * Vec3::new(0.85, 0.0, 0.85) + Vec3::new(0.3 * h(95), 0.0, 0.3 * h(96));
        // The nearer the middle, the more lies under it.
        let under = (0.32 - 0.16 * plan_length(mid)).max(0.02) * high;
        let up = [97, 98].map(|k| r * 0.6 + under * hash(seed, k));
        // One end of some still rests on the others.
        let prop = if hash(seed, 99) < 0.35 {
            0.75 * high * hash(seed, 100)
        } else {
            0.0
        };
        let half = way * long * 0.5;
        let (from, to) = (
            mid - half + Vec3::Y * up[0],
            mid + half + Vec3::Y * (up[1] + prop),
        );
        let c = old(
            shade(crate::goods::LOG_BARK, 0.80 + 0.3 * hash(seed, 75)),
            seed,
        );
        put(Thing::Pole, seat * pole(from, to, r), c);
    };
    for (i, (a, b, r)) in shape.logs().into_iter().enumerate() {
        lay(a, b, r, id + i + 40, LOGS);
    }
    for (i, (a, b, r)) in shape.frame(kg).into_iter().enumerate() {
        lay(a, b, r, id + i, POLES);
    }
    for (i, m) in shape.sheets().into_iter().enumerate() {
        let seed = id + i + 300;
        if hash(seed, 90) < wear.gone[BARK] {
            continue;
        }
        let h = |k| hash(seed, k) - 0.5;
        let mid = m.transform_point3(Vec3::Y * 0.5) * Vec3::new(0.85, 0.0, 0.85);
        let y =
            0.04 + (0.34 - 0.14 * plan_length(mid)).max(0.02) * high * (0.5 + 0.5 * hash(seed, 97));
        let flat = Mat4::from_translation(Vec3::new(mid.x + 0.2 * h(95), y, mid.z + 0.2 * h(96)))
            * Mat4::from_rotation_y(2.0 * PI * hash(seed, 92))
            * Mat4::from_rotation_x(-PI * 0.5 + 0.7 * high * h(93))
            * Mat4::from_rotation_y(0.7 * high * h(94))
            * Mat4::from_scale(Vec3::new(SHEET_M.x, SHEET_M.y, 0.8))
            * Mat4::from_translation(Vec3::NEG_Y * 0.5);
        let c = old(crate::goods::SHEET_BARK, seed);
        put(
            Thing::Sheet,
            seat * flat,
            shade(c, 0.8 + 0.35 * hash(seed, 84)),
        );
    }
}

fn plan_length(v: Vec3) -> f32 {
    v.x.hypot(v.z)
}

impl Ruin {
    pub fn of(state: &ValleyState, h: &Hut) -> Option<Self> {
        let fallen = h.fallen.filter(|_| h.ruined())?;
        Some(Self {
            places: fallen.sleeps.max(1) as usize,
            days: (state.minute.0 - fallen.minute.0) as f32 / MINUTES_PER_DAY as f32,
            laid: fallen.sleeps <= 0,
        })
    }
}
