//! Drawing the hunt: spears in the air and where they came down, blood on the ground, and dead
//! deer as they are cut up. All of it follows the records of the engine.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Quat, Vec2, Vec3};
use valley_core::carcass::{Carcass, meat_room};
use valley_core::deer::Antlers;
use valley_core::engine::ValleyState;
use valley_core::hares::Hares;
use valley_core::shots::{Mark, Missile, Shot, Struck};
use valley_core::tasks::TaskKind;
use valley_core::units::PointCm;
use valley_core::weapons::Lying;

use crate::camp::Goods;
use crate::deer::{self, Dead, DeerPart, Stride, deer_meshes, look_of_dead, place_dead};
use crate::geometry::{MODEL_FLOATS_PER_VERT, ModelMeshData};
use crate::goods::{BARK, PEELED, Thing, hash, pole, shade};
use crate::ground::Ground;
use crate::hares::{HareView, Stance, draw_hares, lying_dead, place_hare, size_of_grams};

/// Spears, blood and carcasses farther off than this are too small to see.
const SPEAR_M: f32 = 160.0;
/// Twisted nettle fibre.
const CORD: [f32; 3] = [0.52, 0.46, 0.33];
const BLOOD_M: f32 = 45.0;
const CARCASS_M: f32 = 1_500.0;
/// From the middle of a spear to its point.
pub const HALF_SPEAR_M: f32 = 1.1;
pub const HALF_ARROW_M: f32 = 0.45;
/// How far in front of whoever throws the middle of the spear is when it leaves the hand.
const AHEAD_M: f32 = 0.4;
/// Metres between drops of blood, and for how many seconds a wound drips.
const DRIP_M: f32 = 2.5;
const DRIPS_S: i64 = 3_600;

const TINTED: f32 = 3.0;
const WHITE: [f32; 3] = [1.0; 3];
const CHARRED: [f32; 3] = [0.16, 0.12, 0.09];
const BONE: [f32; 3] = [0.72, 0.64, 0.50];
const ANTLER: [f32; 3] = [0.44, 0.32, 0.21];
/// How far a dead deer sinks in water: its hair is hollow.
const FLOATS_M: f32 = 0.18;
const FLESH: [f32; 3] = [0.33, 0.13, 0.11];
const HAIR: [f32; 3] = [0.40, 0.27, 0.17];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HuntPart {
    /// Its middle at the origin and its point along +z.
    Spear,
    /// A kilogram of venison cut long and thin, hanging from the origin.
    Strip,
    /// The spine and ribs of a deer a metre high, where its trunk is.
    Ribs,
    Blood,
    RolledHide,
    Antlers,
    /// A long bone of about half a kilogram, along x.
    Bone,
    /// Like the spear.
    Arrow,
    /// Strung, upright, with its grip at the origin and its back to +z.
    Bow,
    /// A peeled stem for a bow, along y.
    Stave,
    /// The two pieces of a spear that broke, lying where it would lie.
    BrokenSpear,
    BrokenArrow,
}

pub const HUNT_PARTS: usize = 12;

/// In the order of [`HuntPart`].
pub fn hunt_meshes() -> [ModelMeshData; HUNT_PARTS] {
    [
        spear_mesh(),
        strip_mesh(),
        ribs_mesh(),
        blood_mesh(),
        rolled_hide_mesh(),
        antlers_mesh(),
        bone_mesh(),
        arrow_mesh(),
        bow_mesh(),
        stave_mesh(),
        broken_mesh(&spear_mesh(), HALF_SPEAR_M, 0.0140),
        broken_mesh(&arrow_mesh(), HALF_ARROW_M, 0.0050),
    ]
}

/// A peeled hazel pole of 2.2 m and some 750 g, scraped to a point that was turned over the fire.
pub fn spear_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let z = |z: f32| Vec3::Z * z;
    // Thickest a little before the middle.
    m.push_pole(z(-HALF_SPEAR_M), z(0.2), 0.0105, 0.0140, 7, PEELED, 0.0);
    m.push_pole(z(0.2), z(0.90), 0.0140, 0.0125, 7, PEELED, 0.0);
    m.push_pole(
        z(0.90),
        z(0.99),
        0.0125,
        0.0095,
        7,
        shade(PEELED, 0.62),
        0.0,
    );
    m.push_pole(z(0.99), z(HALF_SPEAR_M), 0.0095, 0.001, 7, CHARRED, 0.0);
    m
}

/// The two pieces of a spear or an arrow `thick` in the middle that broke there, one across the
/// other's end, with splinters where it broke.
fn broken_mesh(whole: &ModelMeshData, half: f32, thick: f32) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    // The fore piece turned about its point.
    let point = Vec3::Z * half;
    let fore = Mat4::from_translation(point)
        * Mat4::from_rotation_y(0.32)
        * Mat4::from_translation(-point);
    for (piece, side) in [(Mat4::IDENTITY, -1.0), (fore, 1.0)] {
        // Everything past the break is drawn in to it.
        let mut part = whole.clone();
        for corner in part.floats.as_chunks_mut::<MODEL_FLOATS_PER_VERT>().0 {
            if corner[2] * side < 0.0 {
                corner[..3].fill(0.0);
            }
        }
        m.push_mesh(&part, piece, WHITE);
        for (turn, long) in [(0.4, 5.0), (2.6, 8.0), (4.5, 3.5)] {
            let (x, y) = f32::sin_cos(turn);
            let at = Vec3::new(x, y, 0.0) * thick * 0.5;
            let tip = at + Vec3::new(0.0, 0.0, -side * long * thick);
            let (at, tip) = (piece.transform_point3(at), piece.transform_point3(tip));
            m.push_pole(at, tip, thick * 0.45, thick * 0.05, 3, PEELED, 0.0);
        }
    }
    m
}

/// A hazel shoot of 90 cm and some 45 g, scraped, and pointed over the fire like a spear.
pub fn arrow_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let z = |z: f32| Vec3::Z * z;
    m.push_pole(z(-HALF_ARROW_M), z(0.36), 0.0040, 0.0050, 5, PEELED, 0.0);
    m.push_pole(z(0.36), z(HALF_ARROW_M), 0.0048, 0.0008, 5, CHARRED, 0.0);
    m
}

/// From the grip of a bow to the end of a limb, in a straight line, and from there to the middle of
/// the string.
const LIMB_M: f32 = 0.745;
const HALF_STRING_M: f32 = 0.730;
/// How far the string of a bow is from the grip, at rest and fully drawn.
pub const BRACED_M: f32 = 0.15;
pub const DRAWN_M: f32 = 0.62;

/// The upper limb of a bow, from the grip along +y and bulging to its back.
pub fn limb_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let at = |s: f32| Vec3::new(0.0, LIMB_M * s, 0.16 * s * (1.0 - s));
    let thick = |s: f32| 0.0165 - 0.0085 * s;
    for i in 0..6 {
        let (a, b) = (i as f32 / 6.0, (i + 1) as f32 / 6.0);
        m.push_pole(at(a), at(b), thick(a), thick(b), 7, PEELED, 0.0);
    }
    m
}

/// A metre of bow string, along +y.
pub fn string_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_pole(Vec3::ZERO, Vec3::Y, 0.0024, 0.0024, 4, CORD, 0.0);
    m
}

/// The two limbs of a bow and the two halves of its string, with the string `drawn` metres behind
/// the grip. The limbs bend as far as the string, which does not stretch, pulls them.
pub fn bow_pieces(drawn: f32) -> ([Mat4; 2], [Mat4; 2]) {
    let sin =
        (LIMB_M * LIMB_M + drawn * drawn - HALF_STRING_M * HALF_STRING_M) / (2.0 * LIMB_M * drawn);
    let bend = sin.clamp(0.0, 1.0).asin();
    let (up, down) = (
        Mat4::from_rotation_x(-bend),
        Mat4::from_rotation_x(bend) * Mat4::from_rotation_z(PI),
    );
    let half = |limb: Mat4| {
        let tip = limb.transform_point3(Vec3::Y * LIMB_M);
        let to = Vec3::new(0.0, 0.0, -drawn) - tip;
        Mat4::from_scale_rotation_translation(
            Vec3::new(1.0, to.length(), 1.0),
            Quat::from_rotation_arc(Vec3::Y, to.normalize()),
            tip,
        )
    };
    ([up, down], [half(up), half(down)])
}

/// A bow of green hazel, strung with nettle cord and not drawn.
pub fn bow_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let (limbs, halves) = bow_pieces(BRACED_M);
    for limb in limbs {
        m.push_mesh(&limb_mesh(), limb, WHITE);
    }
    for half in halves {
        m.push_mesh(&string_mesh(), half, WHITE);
    }
    m
}

pub fn stave_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let y = |y: f32| Vec3::Y * y;
    m.push_pole(y(-0.76), y(0.76), 0.021, 0.018, 7, PEELED, 0.0);
    m
}

/// How a bow lies flat on the ground.
pub fn lying_bow() -> Mat4 {
    Mat4::from_rotation_x(PI * 0.5) * Mat4::from_rotation_y(PI * 0.5)
}

pub fn strip_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for (y, rx, ry, rz) in [
        (-0.07, 0.030, 0.075, 0.018),
        (-0.18, 0.050, 0.110, 0.026),
        (-0.29, 0.042, 0.100, 0.022),
    ] {
        m.push_blob(Vec3::new(0.006, y, 0.0), rx, ry, rz, 8, 5, WHITE, TINTED);
    }
    m
}

/// A kilogram of leg: meat round a bone that shows at one end.
pub fn joint_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = |y: f32, z: f32| Vec3::new(0.0, y, z);
    m.push_blob(v(0.0, -0.05), 0.050, 0.046, 0.085, 9, 6, FLESH, 0.0);
    m.push_blob(
        v(0.004, 0.05),
        0.033,
        0.032,
        0.080,
        8,
        5,
        shade(FLESH, 1.12),
        0.0,
    );
    m.push_pole(v(0.0, 0.08), v(0.0, 0.19), 0.011, 0.012, 6, BONE, 0.0);
    m
}

/// A hide rolled up with the hair out, 70 cm across.
pub fn rolled_hide_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let x = |x: f32| Vec3::new(x, 0.0, 0.0);
    m.push_pole(x(-0.35), x(0.35), 0.090, 0.082, 10, HAIR, 0.0);
    // The rolled layers show at the ends.
    let inside = [0.70, 0.55, 0.45];
    for (end, r) in [(-0.352, 0.075), (0.352, 0.068)] {
        m.push_pole(x(end * 0.98), x(end), r, r * 0.85, 9, inside, 0.0);
        m.push_pole(
            x(end * 0.99),
            x(end * 1.004),
            r * 0.6,
            r * 0.5,
            8,
            HAIR,
            0.0,
        );
    }
    m
}

/// Both antlers of a stag with the piece of skull they grow from.
pub fn antlers_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let stag = &deer_meshes()[DeerPart::StagAntlers as usize];
    m.push_mesh(stag, Mat4::IDENTITY, ANTLER);
    m.push_blob(Vec3::ZERO, 0.055, 0.022, 0.045, 7, 4, BONE, 0.0);
    m
}

fn ribs_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    let raw = shade(BONE, 0.85);
    m.push_pole(
        v(0.0, 0.10, -0.46),
        v(0.0, 0.15, 0.0),
        0.026,
        0.028,
        6,
        raw,
        0.0,
    );
    m.push_pole(
        v(0.0, 0.15, 0.0),
        v(0.0, 0.13, 0.40),
        0.028,
        0.024,
        6,
        raw,
        0.0,
    );
    // The pelvis.
    m.push_blob(v(0.0, 0.07, -0.40), 0.095, 0.050, 0.095, 8, 5, raw, 0.0);
    for i in 0..9 {
        let z = -0.06 + 0.047 * i as f32;
        // Widest in the middle of the chest.
        let wide = 0.145 - 0.055 * (z / 0.32).max(0.0).powi(2);
        for side in [-1.0, 1.0] {
            let ring = |a: f32| {
                let at = v(side * wide * a.sin(), 0.13 - 0.165 * (1.0 - a.cos()), z);
                at + Vec3::Z * (-0.03 * a)
            };
            for k in 0..5 {
                let (a, b) = (k as f32 * 0.52 + 0.1, (k + 1) as f32 * 0.52 + 0.1);
                m.push_pole(ring(a), ring(b), 0.0085, 0.008, 4, BONE, 0.0);
            }
        }
    }
    // What is left between the ribs.
    m.push_blob(
        v(0.0, 0.0, 0.13),
        0.085,
        0.12,
        0.17,
        8,
        6,
        shade(FLESH, 0.55),
        0.0,
    );
    m
}

/// A few drops within a hand's breadth.
fn blood_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for k in 0..7 {
        let (a, far) = (k as f32 * 2.4, 0.03 + 0.028 * k as f32);
        let r = 0.030 - 0.003 * k as f32;
        let at = Vec3::new(a.sin() * far, 0.012, a.cos() * far);
        m.push_blob(at, r, 0.004, r * 0.8, 7, 3, [0.30, 0.02, 0.02], 0.0);
    }
    m
}

fn bone_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let x = |x: f32| Vec3::new(x, 0.016, 0.0);
    m.push_pole(x(-0.13), x(0.13), 0.014, 0.013, 6, BONE, 0.0);
    for end in [-0.13, 0.13] {
        m.push_blob(x(end), 0.026, 0.021, 0.024, 6, 4, BONE, 0.0);
    }
    m
}

/// A dead deer and how far those who are at it have come.
#[derive(Debug, Clone)]
pub struct Cut {
    pub carcass: Carcass,
    pub at: Vec2,
    pub hide: bool,
    /// Share of its food that is still on it.
    pub left: f32,
}

/// All there is of the hunt at a minute besides the people and the living deer.
#[derive(Debug, Clone, Default)]
pub struct HuntSnap {
    /// Throws of the last minutes, and of this one to its end.
    pub shots: Vec<Shot>,
    pub lying: Vec<Lying>,
    /// Throws of the last day that broke what was thrown.
    pub broken: Vec<Shot>,
    pub carcasses: Vec<Cut>,
    /// Hares that a throw of this minute hits, each with the moment, as they are until then.
    pub hit: Vec<(i64, Hares)>,
    /// Dead hares, with that moment if it is in this minute.
    pub hares: Vec<(Option<i64>, PointCm, i32)>,
    /// Drops of the wounded: the second and the place.
    pub blood: Vec<(i64, Vec2)>,
}

impl HuntSnap {
    pub fn of(state: &ValleyState, half_cm: f32) -> Self {
        let now = state.minute.0;
        let shots: Vec<Shot> = state
            .arms
            .log
            .iter()
            .filter(|s| s.lands >= (now - 1) * 6_000)
            .copied()
            .collect();
        let hits = |id: u32| {
            let of_it =
                |s: &&Shot| matches!(s.hit, Struck::Animal { mark: Mark::Hare(h), .. } if h == id);
            shots.iter().find(of_it).map(|s| s.lands)
        };
        let dead = &state.arms.hares;
        let mut blood = Vec::new();
        for c in &state.carcasses.list {
            drip(&c.trail, half_cm, &mut blood);
        }
        for d in &state.deer.list {
            if let Some(wound) = d.wound {
                let to = (wound.cs / 100 + DRIPS_S).min(now * 60 + 60);
                drip(
                    &state.deer.trail(d.id, wound.cs, to * 100),
                    half_cm,
                    &mut blood,
                );
            }
        }
        Self {
            carcasses: state
                .carcasses
                .list
                .iter()
                .map(|c| cut(state, c, half_cm))
                .collect(),
            lying: state.arms.lying.clone(),
            broken: state.arms.log.iter().filter(|s| s.broke).copied().collect(),
            hit: dead
                .iter()
                .filter_map(|d| {
                    let hares = Hares {
                        list: vec![d.hare.clone()],
                        ..no_hares(&state.hares)
                    };
                    Some((hits(d.hare.id)?, hares))
                })
                .collect(),
            hares: dead
                .iter()
                .map(|d| (hits(d.hare.id), d.at, d.grams))
                .collect(),
            shots,
            blood,
        }
    }

    /// The carcass somebody at `here` stands by: its place, the way it lies and its height.
    pub fn carcass_by(&self, here: Vec2) -> Option<(Vec2, Vec2, f32)> {
        let near = self.carcasses.iter().filter(|c| c.at.distance(here) <= 2.0);
        let c = near.min_by(|a, b| a.at.distance(here).total_cmp(&b.at.distance(here)))?;
        let way = Vec2::new(c.carcass.facing.0 as f32, c.carcass.facing.1 as f32);
        let tall = c.carcass.tall_mm as f32 * 0.001;
        Some((c.at, way.normalize_or(Vec2::Y), tall))
    }

    /// Spears or arrows somebody has in hand at a hundredth of a second, of the `left` that remain
    /// to them after all they let go of this minute.
    pub fn in_hand(&self, who: usize, missile: Missile, left: usize, cs: f64) -> usize {
        let to_come = |s: &&Shot| s.who == who && s.missile == missile && s.cs as f64 > cs;
        left + self.shots.iter().filter(to_come).count()
    }

    /// Seconds since somebody let go of a spear or an arrow, or until they do, below 0: of the throw that is
    /// closest.
    pub fn throwing(&self, who: usize, cs: f64) -> Option<(f32, &Shot)> {
        let since = |s: &Shot| ((cs - s.cs as f64) * 0.01) as f32;
        let own = self.shots.iter().filter(|s| s.who == who);
        let near = own.min_by(|a, b| since(a).abs().total_cmp(&since(b).abs()))?;
        Some((since(near), near))
    }

    /// The throw or shot that something lies there from.
    fn threw(&self, spear: &Lying) -> Option<&Shot> {
        let mut own = self.shots.iter().filter(|s| s.who == spear.owner);
        own.find(|s| s.from == spear.from && s.to == spear.at)
    }
}

fn no_hares(hares: &Hares) -> Hares {
    Hares {
        land: hares.land.clone(),
        list: Vec::new(),
        next_id: 0,
        born: 0,
        died: 0,
    }
}

/// The state of a carcass with the work of whoever is at it right now.
fn cut(state: &ValleyState, c: &Carcass, half_cm: f32) -> Cut {
    let (mut hide, mut left) = (c.remains.hides > 0, i64::from(c.left.0));
    for p in &state.foragers {
        let at_it = |t: &&valley_core::tasks::TaskRecord| {
            t.kind == TaskKind::Butcher
                && valley_core::geometry::distance(p.position, c.at).0 <= 200
        };
        if let Some(task) = p.task.as_ref().filter(at_it) {
            let minutes = state.minute.0 - task.start_minute.0;
            let (on, rest) = c.after(minutes, meat_room(&state.config, p));
            hide &= on;
            left -= i64::from(c.left.0 - rest.0);
        }
    }
    Cut {
        carcass: c.clone(),
        at: place(c.at, half_cm),
        hide,
        left: left.max(0) as f32 / c.whole.0.max(1) as f32,
    }
}

/// Drops along a trail that is known every 30 m.
fn drip(trail: &[(i64, PointCm)], half_cm: f32, out: &mut Vec<(i64, Vec2)>) {
    let metres = |p: PointCm| place(p, half_cm);
    let Some(&(first, _)) = trail.first() else {
        return;
    };
    for pair in trail.windows(2) {
        let ((from, a), (to, b)) = (
            (pair[0].0, metres(pair[0].1)),
            (pair[1].0, metres(pair[1].1)),
        );
        if from > first + DRIPS_S {
            break;
        }
        let n = (a.distance(b) / DRIP_M).ceil().max(1.0) as usize;
        for i in 0..n {
            let t = i as f32 / n as f32;
            let second = from + ((to - from) as f32 * t) as i64;
            let seed = second as usize;
            let off = Vec2::new(hash(seed, 90) - 0.5, hash(seed, 91) - 0.5);
            out.push((second, a.lerp(b, t) + off * 0.5));
        }
    }
}

fn place(p: PointCm, half_cm: f32) -> Vec2 {
    Vec2::new(p.x.0 as f32 - half_cm, p.y.0 as f32 - half_cm) * 0.01
}

/// Half its length, and how far in front of the body its middle is as it is let go.
const fn size(missile: Missile) -> (f32, f32) {
    match missile {
        Missile::Spear => (HALF_SPEAR_M, AHEAD_M),
        Missile::Arrow => (HALF_ARROW_M, 0.45),
    }
}

const fn part_of(missile: Missile) -> Thing {
    Thing::Hunt(match missile {
        Missile::Spear => HuntPart::Spear,
        Missile::Arrow => HuntPart::Arrow,
    })
}

/// The middle of a thrown spear or an arrow and the way it points at a hundredth of a second, while it is in the
/// air: how far along its way over the ground in metres, how high, and how steeply it goes up.
///
/// The engine follows one point from the body of whoever throws to where the point of the spear goes
/// in. The spear is that long, so its middle starts in the hand and its point ends there.
fn flight(shot: &Shot, cs: f64) -> Option<(f32, f32, f32)> {
    if cs < shot.cs as f64 || cs >= shot.lands as f64 {
        return None;
    }
    let (half, ahead) = size(shot.missile);
    let long = ((shot.lands - shot.cs).max(1) as f64 * 0.01) as f32;
    let t = ((cs - shot.cs as f64) * 0.01) as f32;
    let share = t / long;
    let far = place(shot.from, 0.0).distance(place(shot.to, 0.0));
    let rise = (shot.rise as f32 - 981.0 * t) * 0.01;
    let steep = rise.atan2(far / long);
    let up = (shot.up as f32 + (shot.rise as f32 - 490.5 * t) * t) * 0.01;
    Some((
        far * share + ahead * (1.0 - share) - half * steep.cos() * share,
        up - half * steep.sin() * share,
        steep,
    ))
}

/// A spear with its middle at `at`, pointing along `way` and upwards by `steep`.
fn pointing(at: Vec3, way: Vec2, steep: f32) -> Mat4 {
    let turn = Quat::from_rotation_y(way.x.atan2(way.y)) * Quat::from_rotation_x(-steep);
    Mat4::from_rotation_translation(turn, at)
}

/// A spear or its pieces on the ground with the point at `at`, after `shot` brought it there: it
/// falls from where it struck and drops flat over the point.
fn dropped(
    at: Vec2,
    way: Vec2,
    half: f32,
    shot: Option<&Shot>,
    cs: f64,
    ground: &mut Ground<'_>,
) -> Mat4 {
    let (steep, high) = shot.map_or((0.0, 0.0), |s| {
        let after = ((cs - s.lands as f64) * 0.01) as f32;
        let came = flight(s, (s.lands - 1) as f64).map_or(0.0, |f| f.2);
        let fell = 4.905 * after * after;
        (
            came * (1.0 - after / 0.35).clamp(0.0, 1.0),
            (s.end_up as f32 * 0.01 - fell).max(0.0),
        )
    });
    let (middle, tail) = (at - way * half, at - way * half * 2.0);
    let (a, b) = (ground.height(tail.x, tail.y), ground.height(at.x, at.y));
    let steep = ((b - a) / (2.0 * half)).atan() + steep;
    let y = b + 0.03 + high - half * steep.sin();
    pointing(Vec3::new(middle.x, y, middle.y), way, steep)
}

/// What draws the hunt.
pub fn draw_hunt(
    hunt: &HuntSnap,
    view: &HareView<'_>,
    year: f32,
    ground: &mut Ground<'_>,
    depth: impl Fn(Vec2) -> Option<f32>,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let cs = view.display_minute * 6_000.0;
    let eye = Vec2::new(view.eye.x, view.eye.z);
    let seen = |at: Vec2, far: f32| {
        at.distance(eye) < far && Vec3::new(at.x, view.eye.y, at.y).distance(view.eye) < far
    };
    let thing = |part| Thing::Hunt(part);

    for shot in &hunt.shots {
        let (from, to) = (place(shot.from, view.half_cm), place(shot.to, view.half_cm));
        let Some((far, up, steep)) = flight(shot, cs).filter(|_| seen(from, SPEAR_M)) else {
            continue;
        };
        let way = (to - from).normalize_or(Vec2::Y);
        let share = (cs - shot.cs as f64) as f32 / (shot.lands - shot.cs).max(1) as f32;
        let (low, high) = (ground.height(from.x, from.y), ground.height(to.x, to.y));
        let at = from + way * far;
        let at = Vec3::new(at.x, low + (high - low) * share + up, at.y);
        put(part_of(shot.missile), pointing(at, way, steep), WHITE);
    }

    for spear in &hunt.lying {
        let (half, part) = (size(spear.missile).0, part_of(spear.missile));
        let at = place(spear.at, view.half_cm);
        let shot = hunt.threw(spear);
        if !seen(at, SPEAR_M) || shot.is_some_and(|s| cs < s.lands as f64) {
            continue;
        }
        let way = (at - place(spear.from, view.half_cm)).normalize_or(Vec2::Y);
        let middle = at - way * half;
        if spear.up > 0 {
            // Its point is in a tree.
            let y = ground.height(at.x, at.y) + spear.up as f32 * 0.01;
            let at = Vec3::new(middle.x, y, middle.y);
            put(part, pointing(at, way, 0.0), WHITE);
            continue;
        }
        put(part, dropped(at, way, half, shot, cs, ground), WHITE);
    }
    for shot in &hunt.broken {
        let at = place(shot.to, view.half_cm);
        if cs < shot.lands as f64 || !seen(at, SPEAR_M) {
            continue;
        }
        let part = thing(match shot.missile {
            Missile::Spear => HuntPart::BrokenSpear,
            Missile::Arrow => HuntPart::BrokenArrow,
        });
        let way = (at - place(shot.from, view.half_cm)).normalize_or(Vec2::Y);
        let half = size(shot.missile).0;
        put(part, dropped(at, way, half, Some(shot), cs, ground), WHITE);
    }

    for (lands, hares) in &hunt.hit {
        if cs < *lands as f64 {
            draw_hares(hares, view, ground, |_, thing, m, c| put(thing, m, c));
        }
    }
    for &(hit, at, grams) in &hunt.hares {
        let at = place(at, view.half_cm);
        if hit.is_some_and(|lands| cs < lands as f64) || !seen(at, SPEAR_M) {
            continue;
        }
        let way = hash(grams as usize, 93) * TAU;
        let size = Mat4::from_scale(Vec3::splat(size_of_grams(grams)));
        let root = lying_dead(ground.lay(at.x, at.y, 0.2), way) * size;
        place_hare(root, &Stance::DEAD, view.coat, &mut put);
    }

    for (i, &(second, at)) in hunt.blood.iter().enumerate() {
        // It does not stay on water.
        if seen(at, BLOOD_M) && (second * 100) as f64 <= cs && depth(at).is_none() {
            let turn = Mat4::from_rotation_y(hash(i, 92) * TAU);
            let size = Mat4::from_scale(Vec3::splat(0.6 + 0.8 * hash(i, 94)));
            let m = ground.lay(at.x, at.y, 0.2) * turn * size;
            put(thing(HuntPart::Blood), m, WHITE);
        }
    }

    for cut in hunt.carcasses.iter().filter(|c| seen(c.at, CARCASS_M)) {
        let c = &cut.carcass;
        let mut look = look_of_dead(c, view.config, year);
        if c.antlers == Antlers::Hard && c.remains.antlers == 0 {
            look.antlers = None;
        }
        let dead = Dead {
            look: &look,
            fallen: 1.0,
            from: (deer::Stance::of(deer::DEAD), Stride::STILL),
            hide: cut.hide,
            left: cut.left,
        };
        let yaw = (c.facing.0 as f32).atan2(c.facing.1 as f32);
        // In water it floats low, or lies on the bed where that is higher.
        let sinks = |x: f32, z: f32| depth(Vec2::new(x, z)).unwrap_or(0.0).min(FLOATS_M);
        let floor = |x: f32, z: f32| ground.height(x, z) - sinks(x, z);
        let bare = place_dead(cut.at, yaw, &dead, floor, |part, m, color| {
            put(Thing::Deer(part), m, color);
        });
        if let Some(m) = bare {
            put(thing(HuntPart::Ribs), m, WHITE);
        }
    }
}

/// What a household keeps of its hunts, beside its store: spears, bows and
/// arrows and the wood for them, hides, antlers, bones.
pub fn draw_kept(
    floor: Mat4,
    goods: &Goods,
    id: usize,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let at = |x: f32, y: f32, z: f32| Mat4::from_translation(Vec3::new(x, y, z));
    let spear = Thing::Hunt(HuntPart::Spear);
    for i in 0..goods.spears {
        let x = 0.80 + 0.055 * (i % 4) as f32;
        let y = 0.018 + 0.030 * (i / 4) as f32;
        put(
            spear,
            floor * at(x, y, 0.15 + 0.06 * hash(id + i, 95)),
            WHITE,
        );
    }
    for i in 0..goods.poles {
        let from = Vec3::new(1.05 + 0.06 * i as f32, 0.02, -1.0);
        let whole = pole(from, from + Vec3::Z * 2.4, 0.016);
        put(Thing::Pole, floor * whole, shade(BARK, 0.95));
    }
    let flat = |x: f32, y: f32| floor * at(x, y, 0.1) * lying_bow();
    for i in 0..goods.bows {
        put(
            Thing::Hunt(HuntPart::Bow),
            flat(1.42, 0.02 + 0.04 * i as f32),
            WHITE,
        );
    }
    for i in 0..goods.staves {
        put(
            Thing::Hunt(HuntPart::Stave),
            flat(1.52 + 0.05 * i as f32, 0.02),
            WHITE,
        );
    }
    // A handful of arrows, and the shoots for others beside it.
    for (n, x, color) in [
        (goods.arrows, 1.30, WHITE),
        (goods.shafts, 1.22, shade(BARK, 1.6)),
    ] {
        for i in 0..n {
            let (across, up) = (0.012 * (i % 4) as f32, 0.008 + 0.010 * (i / 4) as f32);
            let along = -0.55 + 0.04 * hash(id + i, 97);
            put(
                Thing::Hunt(HuntPart::Arrow),
                floor * at(x + across, up, along),
                color,
            );
        }
    }
    let hide = Thing::Hunt(HuntPart::RolledHide);
    for i in 0..goods.kept.hides.max(0) as usize {
        let (row, up) = (i % 3, i / 3);
        let m = at(-1.05, 0.09 + 0.17 * up as f32, -0.45 + 0.20 * row as f32);
        put(hide, floor * m, WHITE);
    }
    for i in 0..goods.kept.antlers.max(0) as usize / 2 {
        let m = at(-1.05, 0.03 + 0.10 * i as f32, 0.42) * Mat4::from_rotation_y(0.9 * i as f32);
        put(Thing::Hunt(HuntPart::Antlers), floor * m, WHITE);
    }
    // One for every half kilogram, in a heap.
    for i in 0..goods.kept.bone_grams.max(0) as usize / 500 {
        let layer = i / 5;
        let m = at(-1.05, 0.03 * layer as f32, 0.75 + 0.06 * (i % 5) as f32)
            * Mat4::from_rotation_y(0.5 * (hash(id + i, 96) - 0.5) + PI * 0.5 * (layer % 2) as f32);
        put(Thing::Hunt(HuntPart::Bone), floor * m, WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valley_core::shots::Missile;
    use valley_core::units::Cm;

    const AT: i64 = 5_000_000;

    /// Thrown 10 m to the east in 0.63 s.
    fn thrown(who: usize, cs: i64) -> Shot {
        Shot {
            mark: valley_core::shots::Mark::Deer(0),
            far: 1_000,
            who,
            missile: Missile::Spear,
            cs,
            lands: cs + 63,
            from: PointCm::new(Cm(0), Cm(0)),
            to: PointCm::new(Cm(1_000), Cm(0)),
            up: 170,
            end_up: 0,
            rise: 40,
            hit: Struck::Ground,
            broke: false,
        }
    }

    #[test]
    fn a_spear_is_in_the_hand_until_it_is_let_go_and_then_in_the_air_until_it_lands() {
        let hunt = HuntSnap {
            shots: vec![thrown(3, AT), thrown(3, AT + 1_200)],
            ..HuntSnap::default()
        };
        // They have one left after both throws.
        for (cs, held) in [(-1, 3), (0, 2), (1_199, 2), (1_200, 1), (5_000, 1)] {
            assert_eq!(
                hunt.in_hand(3, Missile::Spear, 1, (AT + cs) as f64),
                held,
                "at {cs}"
            );
            assert_eq!(hunt.in_hand(4, Missile::Spear, 1, (AT + cs) as f64), 1);
        }
        let flies = |cs: i64| flight(&hunt.shots[0], (AT + cs) as f64).is_some();
        assert_eq!([-1, 0, 62, 63].map(flies), [false, true, true, false]);
    }

    #[test]
    fn the_point_of_a_spear_comes_down_where_the_engine_says() {
        let shot = thrown(0, AT);
        let (far, up, steep) = flight(&shot, (AT + 62) as f64).expect("in the air");
        assert!(steep < -0.1, "{steep}");
        let tip = Vec2::new(
            far + HALF_SPEAR_M * steep.cos(),
            up + HALF_SPEAR_M * steep.sin(),
        );
        let engine = Vec2::new(10.0 * 62.0 / 63.0, shot.up_at(AT + 62) as f32 * 0.01);
        assert!(tip.distance(engine) < 0.05, "{tip} for {engine}");
        // It leaves the hand of whoever throws it.
        let (far, up, _) = flight(&shot, AT as f64).expect("in the air");
        assert!((far - AHEAD_M).abs() < 0.01 && (up - 1.7).abs() < 0.01);
    }

    #[test]
    fn a_broken_spear_lies_in_two_pieces_as_long_as_the_whole() {
        let ends = |m: &ModelMeshData| {
            let z = m
                .floats
                .as_chunks::<MODEL_FLOATS_PER_VERT>()
                .0
                .iter()
                .map(|c| c[2]);
            (z.clone().fold(0.0, f32::min), z.fold(0.0, f32::max))
        };
        for (whole, half) in [(spear_mesh(), HALF_SPEAR_M), (arrow_mesh(), HALF_ARROW_M)] {
            let (tail, tip) = ends(&broken_mesh(&whole, half, 0.01));
            assert!(
                (tail + half).abs() < 0.001 && (tip - half).abs() < 0.01,
                "{tail} {tip}"
            );
        }
    }

    #[test]
    fn whoever_throws_goes_by_the_throw_that_is_nearest() {
        let hunt = HuntSnap {
            shots: vec![thrown(3, AT), thrown(3, AT + 1_200)],
            ..HuntSnap::default()
        };
        let t = |cs: i64| hunt.throwing(3, (AT + cs) as f64).map(|t| t.0);
        assert_eq!(t(-100), Some(-1.0));
        assert_eq!(t(100), Some(1.0));
        assert_eq!(t(1_100), Some(-1.0));
        assert!(hunt.throwing(4, AT as f64).is_none());
    }

    #[test]
    fn blood_drips_along_the_trail_and_dries_up() {
        let at = |x: i32| PointCm::new(Cm(x), Cm(0));
        let mut out = Vec::new();
        let trail = [
            (0, at(0)),
            (5, at(3_000)),
            (10, at(6_000)),
            (9_000, at(9_000)),
        ];
        drip(&trail, 0.0, &mut out);
        assert!(out.windows(2).all(|p| p[0].0 <= p[1].0));
        assert!(out.iter().all(|d| d.1.y.abs() < 0.3));
        let near = |x: f32| out.iter().any(|d| (d.1.x - x).abs() < DRIP_M);
        assert!(near(15.0) && near(50.0));
        let late = [(0, at(0)), (9_000, at(9_000)), (9_010, at(12_000))];
        out.clear();
        drip(&late, 0.0, &mut out);
        assert!(out.iter().all(|d| d.1.x < 91.0));
    }
}
