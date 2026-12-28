//! Drawing the deer: feeding, walking, watching, lying, chewing, drinking, trotting and galloping.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3};
use valley_core::carcass::Carcass;
use valley_core::config::ValleyConfig;
use valley_core::deer::{Antlers, Deer, Deers, Doing, Pose, Species, shoulder_mm};
use valley_core::units::{MINUTES_PER_DAY, Minute, PointCm};

use crate::geometry::ModelMeshData;
use crate::season::visual_hash01;

/// Deer farther off than this are less than a pixel across.
const DRAW_M: f32 = 1_300.0;
/// Past this a deer is one simple shape.
const JOINTED_M: f32 = 250.0;
const TINTED: f32 = 3.0;
const TINT: [f32; 3] = [1.0; 3];
const PALE: [f32; 3] = [1.32, 1.38, 1.45];
const DARK: [f32; 3] = [0.62, 0.62, 0.64];
const BACK: [f32; 3] = [0.78, 0.76, 0.76];
const FLANK: [f32; 3] = [1.10, 1.12, 1.14];
const BLACK: [f32; 3] = [0.06, 0.05, 0.05];
const SPOT: [f32; 3] = [0.88, 0.80, 0.68];
const BONE: [f32; 3] = [0.44, 0.32, 0.21];
const VELVET: [f32; 3] = [0.36, 0.28, 0.23];

// A deer is built a metre high at the shoulder, facing +z.
/// Height of the middle of the trunk, standing and lying.
const TRUNK_Y: f32 = 0.74;
const LYING_Y: f32 = 0.225;
const NECK_AT: Vec3 = Vec3::new(0.0, 0.10, 0.34);
const NECK_M: f32 = 0.47;
const HEAD_M: f32 = 0.30;
const HIP: Vec3 = Vec3::new(0.085, -0.10, -0.33);
const SHOULDER: Vec3 = Vec3::new(0.080, -0.14, 0.27);
/// The halves of a hind and of a fore leg.
const HIND_M: [f32; 2] = [0.355, 0.325];
const FORE_M: [f32; 2] = [0.325, 0.290];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeerPart {
    Trunk,
    /// The pale patch round the tail.
    Rump,
    /// The spots of the newly born.
    Spots,
    Neck,
    Head,
    /// Hip to hock, and hock to hoof.
    Thigh,
    Shank,
    /// Shoulder to knee, and knee to hoof.
    Arm,
    Cannon,
    StagAntlers,
    /// A young stag's first.
    Spikes,
    BuckAntlers,
    /// Whole deer from afar.
    FarUp,
    FarDown,
    FarLying,
}

pub const DEER_PARTS: usize = 15;

/// A skin round rings along a line: each has its middle and its half width and half height across
/// the line, which runs along z, or along y if `up`.
fn push_skin(
    m: &mut ModelMeshData,
    rings: &[(Vec3, f32, f32)],
    up: bool,
    color: impl Fn(usize, f32) -> [f32; 3],
) {
    const SIDES: usize = 12;
    let point = |ring: &(Vec3, f32, f32), k: usize| {
        let (sin, cos) = (k as f32 / SIDES as f32 * TAU).sin_cos();
        let (across, along) = (ring.1 * cos, ring.2 * sin);
        ring.0
            + if up {
                Vec3::new(across, 0.0, -along)
            } else {
                Vec3::new(across, along, 0.0)
            }
    };
    for (i, pair) in rings.windows(2).enumerate() {
        for k in 0..SIDES {
            // How far up the side it is, -1 to 1.
            let high = ((k as f32 + 0.5) / SIDES as f32 * TAU).sin();
            let (a, b) = (point(&pair[0], k), point(&pair[0], k + 1));
            let (c, d) = (point(&pair[1], k + 1), point(&pair[1], k));
            m.push_quad(a, b, c, d, color(i, high), TINTED);
        }
    }
}

/// The meshes of a deer, in the order of [`DeerPart`]. Each hangs from its joint at the origin.
pub fn deer_meshes() -> [ModelMeshData; DEER_PARTS] {
    let v = Vec3::new;
    let new = ModelMeshData::default;
    let ring = |z: f32, y: f32, rx: f32, ry: f32| (v(0.0, y, z), rx, ry);

    let mut trunk = new();
    let rings = [
        ring(-0.525, 0.045, 0.004, 0.004),
        ring(-0.50, 0.04, 0.075, 0.085),
        ring(-0.42, 0.03, 0.140, 0.165),
        ring(-0.30, 0.025, 0.165, 0.200),
        ring(-0.12, -0.010, 0.165, 0.205),
        ring(0.08, -0.020, 0.165, 0.222),
        ring(0.24, 0.000, 0.150, 0.232),
        ring(0.36, 0.025, 0.115, 0.190),
        ring(0.44, 0.045, 0.060, 0.105),
        ring(0.465, 0.05, 0.004, 0.004),
    ];
    push_skin(&mut trunk, &rings, false, |_, high| match high {
        h if h > 0.9 => BACK,
        h if h > 0.6 => TINT,
        h if h > -0.6 => FLANK,
        _ => PALE,
    });

    let mut rump = new();
    // Lies just over the skin of the trunk.
    let rings = [
        ring(-0.532, 0.045, 0.004, 0.004),
        ring(-0.508, 0.042, 0.078, 0.088),
        ring(-0.455, 0.036, 0.122, 0.138),
    ];
    push_skin(&mut rump, &rings, false, |_, _| TINT);
    rump.push_pole(
        v(0.0, 0.120, -0.505),
        v(0.0, 0.005, -0.550),
        0.026,
        0.012,
        6,
        [0.85, 0.72, 0.60],
        TINTED,
    );

    let mut spots = new();
    for side in [-1.0, 1.0] {
        for (row, y) in [0.155_f32, 0.085, 0.015].into_iter().enumerate() {
            for k in 0..7 {
                let z = -0.36 + k as f32 * 0.105 + row as f32 * 0.045;
                let (rx, ry) = (0.162, 0.215);
                let across = rx * (1.0 - (y / ry).powi(2)).sqrt();
                let at = v(side * (across - 0.002), y, z);
                spots.push_blob(at, 0.013, 0.014, 0.018, 5, 3, SPOT, 0.0);
            }
        }
    }

    let mut neck = new();
    let rings = [
        (v(0.0, -0.13, 0.00), 0.060, 0.070),
        (v(0.0, -0.04, 0.00), 0.092, 0.115),
        (v(0.0, 0.08, 0.005), 0.084, 0.115),
        (v(0.0, 0.21, 0.01), 0.066, 0.086),
        (v(0.0, 0.34, 0.01), 0.054, 0.068),
        (v(0.0, 0.47, 0.00), 0.049, 0.060),
        (v(0.0, 0.505, 0.0), 0.030, 0.035),
    ];
    push_skin(&mut neck, &rings, true, |_, _| TINT);

    let mut head = new();
    let rings = [
        ring(-0.055, 0.015, 0.020, 0.025),
        ring(-0.03, 0.018, 0.052, 0.060),
        ring(0.05, 0.012, 0.060, 0.066),
        ring(0.13, -0.004, 0.044, 0.052),
        ring(0.23, -0.020, 0.030, 0.034),
        ring(0.285, -0.026, 0.028, 0.030),
        ring(0.30, -0.028, 0.012, 0.014),
    ];
    push_skin(&mut head, &rings, false, |i, high| {
        if i >= 3 && high < -0.3 { PALE } else { TINT }
    });
    head.push_blob(v(0.0, -0.016, 0.292), 0.021, 0.016, 0.014, 6, 4, BLACK, 0.0);
    for side in [-1.0, 1.0] {
        head.push_blob(
            v(side * 0.053, 0.026, 0.072),
            0.010,
            0.013,
            0.015,
            6,
            4,
            BLACK,
            0.0,
        );
        // Ears, held out to the sides, pale inside.
        let (root, wide, tip) = (
            v(side * 0.042, 0.055, -0.015),
            v(side * 0.105, 0.105, -0.025),
            v(side * 0.150, 0.140, -0.030),
        );
        head.push_pole(root, wide, 0.014, 0.034, 6, TINT, TINTED);
        head.push_pole(wide, tip, 0.034, 0.005, 6, TINT, TINTED);
        head.push_blob(
            v(side * 0.100, 0.098, 0.004),
            0.036,
            0.018,
            0.008,
            6,
            4,
            PALE,
            TINTED,
        );
    }

    // The hock lies straight below the hip; the stifle in front of the line between them.
    let mut thigh = new();
    let rings = [
        (v(0.0, -HIND_M[0], 0.0), 0.021, 0.028),
        (v(0.0, -0.27, 0.020), 0.026, 0.036),
        (v(0.0, -0.16, 0.050), 0.044, 0.075),
        (v(0.0, -0.04, 0.030), 0.062, 0.118),
        (v(0.0, 0.08, 0.005), 0.055, 0.110),
        (v(0.0, 0.14, 0.0), 0.020, 0.050),
    ];
    push_skin(&mut thigh, &rings, true, |_, _| TINT);
    let lower = |thick: f32, long: f32| {
        let mut m = new();
        let (top, fetlock) = (v(0.0, 0.015, 0.0), v(0.0, -long + 0.062, 0.0));
        m.push_blob(Vec3::ZERO, thick, 0.026, thick * 1.2, 7, 4, TINT, TINTED);
        m.push_pole(top, fetlock, thick * 0.92, thick * 0.68, 7, TINT, TINTED);
        let toe = v(0.0, -long + 0.026, 0.016);
        m.push_pole(fetlock, toe, thick * 0.80, thick * 0.80, 7, TINT, TINTED);
        m.push_pole(
            toe,
            v(0.0, -long, 0.026),
            thick * 0.88,
            thick,
            7,
            BLACK,
            0.0,
        );
        m
    };
    let mut arm = new();
    let rings = [
        (v(0.0, -FORE_M[0], 0.0), 0.020, 0.023),
        (v(0.0, -0.24, 0.0), 0.024, 0.030),
        (v(0.0, -0.12, -0.010), 0.036, 0.055),
        (v(0.0, 0.0, 0.0), 0.050, 0.088),
        (v(0.0, 0.13, 0.010), 0.040, 0.085),
        (v(0.0, 0.18, 0.012), 0.015, 0.040),
    ];
    push_skin(&mut arm, &rings, true, |_, _| TINT);

    [
        trunk,
        rump,
        spots,
        neck,
        head,
        thigh,
        lower(0.023, HIND_M[1]),
        arm,
        lower(0.021, FORE_M[1]),
        stag_antlers(),
        spikes(),
        buck_antlers(),
        far_mesh(Far::Up),
        far_mesh(Far::Down),
        far_mesh(Far::Lying),
    ]
}

const TIP: [f32; 3] = [1.75, 1.95, 2.2];

/// A pair of antlers: for each side a bent beam and its points, given for the right side.
fn antlers(beam: &[Vec3], thick: f32, tines: &[(usize, Vec3)]) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for side in [Vec3::new(-1.0, 1.0, 1.0), Vec3::ONE] {
        let last = beam.len() - 1;
        let width = |i: usize| thick * (1.0 - 0.62 * i as f32 / last as f32);
        for (i, pair) in beam.windows(2).enumerate() {
            let color = if i + 1 == last { TIP } else { TINT };
            let end = if i + 1 == last { 0.003 } else { width(i + 1) };
            m.push_pole(
                pair[0] * side,
                pair[1] * side,
                width(i),
                end,
                6,
                color,
                TINTED,
            );
        }
        for &(from, to) in tines {
            let (a, w) = (beam[from], width(from) * 0.78);
            let middle = a.lerp(to, 0.6) - Vec3::Y * a.distance(to) * 0.08;
            m.push_pole(a * side, middle * side, w, w * 0.7, 5, TINT, TINTED);
            m.push_pole(middle * side, to * side, w * 0.7, 0.003, 5, TIP, TINTED);
        }
    }
    m
}

/// Twelve points.
fn stag_antlers() -> ModelMeshData {
    let v = Vec3::new;
    let beam = [
        v(0.030, 0.0, 0.0),
        v(0.055, 0.045, -0.005),
        v(0.105, 0.095, -0.050),
        v(0.225, 0.215, -0.135),
        v(0.315, 0.375, -0.150),
        v(0.325, 0.490, -0.095),
        v(0.290, 0.610, -0.040),
    ];
    let tines = [
        (1, v(0.085, 0.115, 0.190)),
        (2, v(0.175, 0.175, 0.120)),
        (3, v(0.275, 0.310, 0.040)),
        (5, v(0.390, 0.580, -0.130)),
        (5, v(0.285, 0.580, 0.050)),
    ];
    antlers(&beam, 0.021, &tines)
}

fn spikes() -> ModelMeshData {
    let v = Vec3::new;
    let beam = [
        v(0.030, 0.0, 0.0),
        v(0.060, 0.120, -0.025),
        v(0.070, 0.250, -0.020),
    ];
    antlers(&beam, 0.013, &[])
}

/// Six points.
fn buck_antlers() -> ModelMeshData {
    let v = Vec3::new;
    let beam = [
        v(0.026, 0.0, 0.0),
        v(0.045, 0.080, -0.005),
        v(0.062, 0.165, 0.000),
        v(0.070, 0.225, -0.015),
        v(0.066, 0.320, 0.015),
    ];
    let tines = [(2, v(0.070, 0.235, 0.085)), (3, v(0.082, 0.275, -0.085))];
    antlers(&beam, 0.020, &tines)
}

#[derive(Clone, Copy, PartialEq)]
enum Far {
    Up,
    Down,
    Lying,
}

fn far_mesh(far: Far) -> ModelMeshData {
    let v = Vec3::new;
    let mut m = ModelMeshData::default();
    let y = if far == Far::Lying { LYING_Y } else { TRUNK_Y };
    m.push_blob(v(0.0, y, -0.02), 0.165, 0.225, 0.50, 7, 5, TINT, TINTED);
    m.push_blob(
        v(0.0, y + 0.05, -0.46),
        0.09,
        0.10,
        0.075,
        5,
        4,
        PALE,
        TINTED,
    );
    let from = v(0.0, y + 0.10, 0.32);
    let (neck, head) = match far {
        Far::Down => (2.55_f32, 1.30_f32),
        _ => (0.6, 0.35),
    };
    let poll = from + v(0.0, neck.cos(), neck.sin()) * NECK_M;
    let nose = poll + v(0.0, -head.sin(), head.cos()) * HEAD_M;
    m.push_pole(from, poll, 0.105, 0.055, 5, TINT, TINTED);
    m.push_pole(poll, nose, 0.062, 0.028, 5, TINT, TINTED);
    if far != Far::Lying {
        for (x, z) in [(0.085, -0.34), (-0.085, -0.30), (0.08, 0.26), (-0.08, 0.30)] {
            m.push_pole(v(x, 0.60, z), v(x, 0.0, z), 0.052, 0.026, 4, DARK, TINTED);
        }
    }
    m
}

/// How a deer holds itself. Angles are in radians from straight up for the neck and from level for
/// the head; a greater one is farther forward and down.
#[derive(Debug, Clone, Copy)]
pub struct Stance {
    /// 0 standing, 1 lying with its legs folded.
    lie: f32,
    /// How far the front of the body is down.
    tip: f32,
    neck: f32,
    head: f32,
    /// How far the head is turned to its left.
    turn: f32,
    /// How far apart the fore legs are, forwards and back.
    spread: f32,
}

impl Stance {
    pub fn of(doing: Doing) -> Self {
        let (lie, tip, neck, head, spread) = match doing {
            Doing::Feeding => (0.0, 0.10, 2.58, 1.28, 0.10),
            Doing::Drinking => (0.0, 0.11, 2.58, 1.20, 0.10),
            Doing::Walking => (0.0, 0.0, 0.80, 0.42, 0.0),
            Doing::Standing => (0.0, 0.0, 0.62, 0.36, 0.04),
            Doing::Watching => (0.0, -0.02, 0.26, 0.22, 0.03),
            Doing::Lying => (1.0, 0.0, 1.95, 0.30, 0.0),
            Doing::Chewing => (1.0, 0.0, 0.52, 0.34, 0.0),
            Doing::Trotting => (0.0, 0.0, 0.58, 0.24, 0.0),
            Doing::Running => (0.0, 0.0, 0.92, 0.22, 0.0),
            // Limp; `place_dead` lays it on its side.
            Doing::Dead => (0.0, 0.0, 1.25, 1.10, 0.0),
        };
        Self {
            lie,
            tip,
            neck,
            head,
            turn: 0.0,
            spread,
        }
    }

    fn mix(self, other: Self, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Self {
            lie: m(self.lie, other.lie),
            tip: m(self.tip, other.tip),
            neck: m(self.neck, other.neck),
            head: m(self.head, other.head),
            turn: m(self.turn, other.turn),
            spread: m(self.spread, other.spread),
        }
    }
}

/// Where the legs are in their stride: hind left and right, then fore left and right.
#[derive(Debug, Clone, Copy)]
pub struct Stride {
    phase: f32,
    /// How far a hoof goes before and behind its joint, for a deer a metre high.
    reach: f32,
    /// Share of a stride that a hoof is on the ground.
    duty: f32,
    lift: f32,
    after: [f32; 4],
    /// How far the body goes up and down, and tips forwards and back.
    bounce: f32,
    rock: f32,
    /// 0 standing still, 1 in full stride.
    amount: f32,
}

impl Stride {
    pub const STILL: Self = Self {
        phase: 0.0,
        reach: 0.0,
        duty: 1.0,
        lift: 0.0,
        after: [0.0; 4],
        bounce: 0.0,
        rock: 0.0,
        amount: 0.0,
    };

    /// Strides a second of a deer `size` metres high. It is the same at every speed of a gait, and
    /// a faster deer takes longer strides.
    fn pace(doing: Doing, size: f32) -> f32 {
        match doing {
            Doing::Running => 11.0 / (4.4 * size),
            Doing::Trotting => 4.0 / (2.2 * size),
            _ => 1.25 / (0.35 * size + 0.75).min(1.1 * size),
        }
    }

    /// Metres to a stride of a deer `size` metres high that goes `speed` metres a second.
    pub fn length(doing: Doing, speed: f32, size: f32) -> f32 {
        speed / Self::pace(doing, size)
    }

    /// The stride of a deer that has gone for `time` seconds.
    fn after(doing: Doing, speed: f32, time: f32, size: f32) -> Self {
        Self::at(doing, speed, time * Self::pace(doing, size), size)
    }

    /// `phase` counts strides.
    pub fn at(doing: Doing, speed: f32, phase: f32, size: f32) -> Self {
        let (duty, lift, after, bounce, rock) = match doing {
            Doing::Running => (0.20, 0.20, [0.0, 0.12, 0.50, 0.62], 0.05, 0.11),
            Doing::Trotting => (0.36, 0.13, [0.0, 0.5, 0.5, 0.0], 0.03, 0.0),
            _ => (0.62, 0.06, [0.0, 0.5, 0.25, 0.75], 0.0, 0.0),
        };
        Self {
            phase,
            reach: Self::length(doing, speed, size) / size * duty * 0.5,
            duty,
            lift,
            after,
            bounce,
            rock,
            amount: 1.0,
        }
    }

    /// Where a hoof is from under its joint.
    fn foot(&self, leg: usize) -> Vec3 {
        let c = (self.phase + self.after[leg]).rem_euclid(1.0);
        let (y, z) = if c < self.duty {
            (0.0, self.reach * (1.0 - 2.0 * c / self.duty))
        } else {
            let t = (c - self.duty) / (1.0 - self.duty) * PI;
            (self.lift * t.sin(), -self.reach * t.cos())
        };
        Vec3::new(0.0, y, z) * self.amount
    }
}

/// What one deer looks like.
pub struct Look {
    /// Metres at the shoulder.
    pub size: f32,
    pub red: bool,
    /// How stout it is, and how thick its neck.
    pub bulk: f32,
    pub mane: f32,
    pub coat: [f32; 3],
    pub neck: [f32; 3],
    pub rump: [f32; 3],
    pub spotted: bool,
    pub antlers: Option<(DeerPart, f32, [f32; 3])>,
}

/// The turns of the two halves of a leg whose joint is `down` above and `ahead` behind its hoof.
fn bend(ahead: f32, down: f32, [above, below]: [f32; 2], knee_ahead: bool) -> (f32, f32) {
    let far = ahead.hypot(down).clamp(0.12, above + below - 0.002);
    let way = (-ahead).atan2(down);
    let cos = (above * above + far * far - below * below) / (2.0 * above * far);
    let open = cos.clamp(-1.0, 1.0).acos();
    let upper = if knee_ahead { way - open } else { way + open };
    let (y, z) = (
        -far * way.cos() + above * upper.cos(),
        -far * way.sin() + above * upper.sin(),
    );
    (upper, (-z).atan2(-y))
}

/// Puts the parts of a deer at `at`, east and south in metres. `floor` is the height of what it
/// stands on, which is the bed where it wades.
pub fn place_deer(
    at: Vec2,
    yaw: f32,
    stance: &Stance,
    stride: &Stride,
    look: &Look,
    mut floor: impl FnMut(f32, f32) -> f32,
    mut put: impl FnMut(DeerPart, Mat4, [f32; 3]),
) {
    let turn = Mat4::from_rotation_x;
    let size = look.size;
    let (root, pitch) = lay(at, yaw, size, &mut floor);
    let (body, rock) = trunk(pitch, stance, stride);
    let thin = if look.red { 1.0 } else { 0.86 };
    let stout = Mat4::from_scale(Vec3::new(look.bulk, 0.5 + 0.5 * look.bulk, 1.0));
    put(DeerPart::Trunk, root * body * stout, look.coat);
    put(DeerPart::Rump, root * body, look.rump);
    if look.spotted {
        put(DeerPart::Spots, root * body, TINT);
    }

    let neck = body
        * Mat4::from_translation(NECK_AT)
        * Mat4::from_rotation_y(stance.turn * 0.65)
        * turn(stance.neck - rock);
    let thick = thin * look.mane;
    let wide = Mat4::from_scale(Vec3::new(thick, 1.0, thick));
    put(DeerPart::Neck, root * neck * wide, look.neck);
    let head = neck
        * Mat4::from_translation(Vec3::Y * NECK_M)
        * turn(stance.head - stance.neck)
        * Mat4::from_rotation_y(stance.turn * 0.35);
    put(DeerPart::Head, root * head, look.coat);
    if let Some((part, scale, color)) = look.antlers {
        let on = Mat4::from_translation(Vec3::new(0.0, 0.066, 0.005));
        // They lean back from the brow.
        let lean = on * turn(-0.45) * Mat4::from_scale(Vec3::splat(scale));
        put(part, root * head * lean, color);
    }

    let slim = Mat4::from_scale(Vec3::new(thin, 1.0, thin));
    for leg in 0..4 {
        let fore = leg > 1;
        let side = if leg % 2 == 0 { 1.0 } else { -1.0 };
        let (joint, halves) = if fore {
            (SHOULDER, FORE_M)
        } else {
            (HIP, HIND_M)
        };
        let from = body.transform_point3(joint * Vec3::new(side * look.bulk, 1.0, 1.0));
        let (upper, lower) = leg_turns(root, from, leg, stance, stride, &mut floor);
        let hip = Mat4::from_translation(from) * turn(upper);
        let knee = from + turn(upper).transform_vector3(Vec3::NEG_Y * halves[0]);
        let (above, below) = if fore {
            (DeerPart::Arm, DeerPart::Cannon)
        } else {
            (DeerPart::Thigh, DeerPart::Shank)
        };
        put(above, root * hip * slim, look.coat);
        let shin = Mat4::from_translation(knee) * turn(lower);
        put(below, root * shin * slim, look.coat);
    }
}

/// The trunk above the feet, and how far its stride rocks it forward.
fn trunk(pitch: f32, stance: &Stance, stride: &Stride) -> (Mat4, f32) {
    let lie = ease(0.0, 1.0, stance.lie);
    let beat = stride.phase * TAU;
    let sink = -0.6 * stride.reach * stride.reach / (HIND_M[0] + HIND_M[1]);
    // Highest between two steps of a trot, and once in a bound.
    let hop = stride.bounce * (0.5 - 0.5 * (beat * 2.0 - 1.2).cos());
    let y = TRUNK_Y + (LYING_Y - TRUNK_Y) * lie + (sink + hop) * stride.amount;
    let rock = stride.rock * (beat + 0.6).sin() * stride.amount;
    let tilt = Mat4::from_rotation_x(pitch + stance.tip + rock);
    (Mat4::from_translation(Vec3::Y * y) * tilt, rock)
}

/// The turns from upright of the two halves of a leg whose joint is at `from` above the feet at
/// `root`.
fn leg_turns(
    root: Mat4,
    from: Vec3,
    leg: usize,
    stance: &Stance,
    stride: &Stride,
    floor: &mut impl FnMut(f32, f32) -> f32,
) -> (f32, f32) {
    let fore = leg > 1;
    let side = if leg.is_multiple_of(2) { 1.0 } else { -1.0 };
    let halves = if fore { FORE_M } else { HIND_M };
    let apart = if fore { stance.spread } else { 0.045 };
    let still = side * apart * (1.0 - stride.amount);
    let foot = stride.foot(leg);
    let under = Vec3::new(from.x, 0.0, from.z + still + foot.z);
    let ground = root.transform_point3(under);
    let height = (floor(ground.x, ground.z) - root.w_axis.y) / root.y_axis.y + foot.y;
    let (upper, lower) = bend(under.z - from.z, from.y - height, halves, fore);
    // Folded, the leg lies forward along the body and back under it.
    let folded = if fore { (-1.42, 1.50) } else { (-1.36, 1.62) };
    // The hind knee comes forward first, or the shank would swing through the ground.
    let t = stance.lie;
    let (a, b) = if fore {
        (ease(0.0, 1.0, t), ease(0.0, 1.0, t))
    } else {
        (ease(0.0, 0.4, t), ease(0.1, 0.8, t))
    };
    (
        upper + (folded.0 - upper) * a,
        lower + (folded.1 - lower) * b,
    )
}

/// What a deer does that is dead.
pub const DEAD: Doing = Doing::Dead;

/// Seconds a deer takes to fall.
const FALLS_S: f32 = 1.6;

/// A deer that is dead, or falls down dead.
pub struct Dead<'a> {
    pub look: &'a Look,
    /// From 0, on its feet, to 1, on its side.
    pub fallen: f32,
    /// How it was when it died.
    pub from: (Stance, Stride),
    pub hide: bool,
    /// Share of its food still on it.
    pub left: f32,
}

/// The colour of meat with the skin off.
const MEAT: [f32; 3] = [0.33, 0.14, 0.12];

/// Puts a dead deer on its right side at `at`. The meat comes off it leg by leg, then off the neck
/// and the back. Returns where its bare ribs are to go once there is little left.
pub fn place_dead(
    at: Vec2,
    yaw: f32,
    dead: &Dead<'_>,
    mut floor: impl FnMut(f32, f32) -> f32,
    mut draw: impl FnMut(DeerPart, Mat4, [f32; 3]),
) -> Option<Mat4> {
    let turn = Mat4::from_rotation_x;
    let look = dead.look;
    let mut parts = Vec::with_capacity(16);
    let mut put = |part, m: Mat4, color| parts.push((part, m, color));
    // How far the lowest hoof is in the ground.
    let mut deep = 0.0_f32;
    let (root, pitch) = lay(at, yaw, look.size, &mut floor);
    // Its legs give way, it rolls over on its side, and then they and the neck go limp.
    let limp = ease(0.40, 1.0, dead.fallen);
    let over = ease(0.32, 0.88, dead.fallen);
    let (mut stance, mut stride) = dead.from;
    stance.lie += (1.0 - stance.lie) * (dead.fallen * 2.0).min(1.0);
    stance.turn *= 1.0 - limp;
    stride.amount *= 1.0 - ease(0.0, 0.4, dead.fallen);
    let (up, rock) = trunk(pitch, &stance, &stride);
    let tilt = pitch + stance.tip * (1.0 - limp) + rock;
    let y = up.w_axis.y + (0.150 * look.bulk - up.w_axis.y) * over;
    let body = root
        * Mat4::from_translation(Vec3::Y * y)
        * turn(tilt)
        * Mat4::from_rotation_z(PI * 0.5 * over);
    let skin = |hair: [f32; 3]| if dead.hide { hair } else { MEAT };
    // Shares of the food at which each piece is gone.
    let bare = dead.left < 0.22;
    let lean = 0.72 + 0.28 * ease(0.2, 0.6, dead.left);
    if !bare {
        let stout = Vec3::new(look.bulk * lean, (0.5 + 0.5 * look.bulk) * lean, 1.0);
        let stout = Mat4::from_scale(stout);
        put(DeerPart::Trunk, body * stout, skin(look.coat));
        if dead.hide {
            put(DeerPart::Rump, body, look.rump);
            if look.spotted {
                put(DeerPart::Spots, body, TINT);
            }
        }
    }

    let mix = |a: f32, b: f32| a + (b - a) * limp;
    let still = Stance::of(Doing::Dead);
    let (nape, brow) = (mix(stance.neck, still.neck), mix(stance.head, still.head));
    let neck = body
        * Mat4::from_translation(NECK_AT)
        * Mat4::from_rotation_y(stance.turn * 0.65)
        * turn(nape - rock);
    let thin = if look.red { 1.0 } else { 0.86 };
    let thick = thin * look.mane * if dead.left < 0.34 { 0.55 } else { 1.0 };
    let wide = Mat4::from_scale(Vec3::new(thick, 1.0, thick));
    if dead.left > 0.1 {
        put(DeerPart::Neck, neck * wide, skin(look.neck));
    }
    let head = neck
        * Mat4::from_translation(Vec3::Y * NECK_M)
        * turn(brow - nape)
        * Mat4::from_rotation_y(stance.turn * 0.35);
    // Nobody skins the head or the shanks.
    put(DeerPart::Head, head, look.coat);
    if let Some((part, scale, color)) = look.antlers {
        let on = Mat4::from_translation(Vec3::new(0.0, 0.066, 0.005));
        let lean = on * turn(-0.45) * Mat4::from_scale(Vec3::splat(scale));
        put(part, head * lean, color);
    }

    let slim = Mat4::from_scale(Vec3::new(thin, 1.0, thin));
    // Hind left and right, fore left and right. The upper ones go first.
    for (leg, gone) in [0.70, 0.42, 0.86, 0.58].into_iter().enumerate() {
        if dead.left < gone {
            continue;
        }
        let fore = leg > 1;
        let side = if leg % 2 == 0 { 1.0 } else { -1.0 };
        let (joint, halves, bends) = if fore {
            (SHOULDER, FORE_M, (-0.30, 0.25))
        } else {
            (HIP, HIND_M, (-0.35, 0.30))
        };
        let from = joint * Vec3::new(side * look.bulk, 1.0, 1.0);
        let on = up.transform_point3(from);
        let (upper, lower) = leg_turns(root, on, leg, &stance, &stride, &mut floor);
        let (upper, lower) = (
            mix(upper - tilt, bends.0 + 0.16 * side),
            mix(lower - tilt, bends.1 + 0.10 * side),
        );
        // The upper legs sink on the lower ones.
        let sag = Mat4::from_rotation_z(-0.14 * side.max(0.0) * limp);
        let hip = body * Mat4::from_translation(from) * sag;
        let (above, below) = if fore {
            (DeerPart::Arm, DeerPart::Cannon)
        } else {
            (DeerPart::Thigh, DeerPart::Shank)
        };
        put(above, hip * turn(upper) * slim, skin(look.coat));
        let knee = turn(upper).transform_vector3(Vec3::NEG_Y * halves[0]);
        let shin = hip * Mat4::from_translation(knee) * turn(lower);
        put(below, shin * slim, look.coat);
        let hoof = shin.transform_point3(Vec3::NEG_Y * halves[1]);
        deep = deep.max(floor(hoof.x, hoof.z) - hoof.y);
    }
    // The legs under it hold it up.
    let up = Mat4::from_translation(Vec3::Y * (deep - 0.03 * look.size).max(0.0));
    for (part, m, color) in parts {
        draw(part, up * m, color);
    }
    bare.then_some(up * body)
}

/// Where a deer `size` metres high stands, and how far the ground there tips it forward.
fn lay(at: Vec2, yaw: f32, size: f32, floor: &mut impl FnMut(f32, f32) -> f32) -> (Mat4, f32) {
    let ahead = Vec2::new(yaw.sin(), yaw.cos()) * size;
    let (front, back) = (at + ahead * SHOULDER.z, at + ahead * HIP.z);
    let (front, back) = (floor(front.x, front.y), floor(back.x, back.y));
    let long = SHOULDER.z - HIP.z;
    let y = back + (front - back) * (-HIP.z / long);
    let root = Mat4::from_translation(Vec3::new(at.x, y, at.y))
        * Mat4::from_rotation_y(yaw)
        * Mat4::from_scale(Vec3::splat(size));
    (root, -((front - back) / (long * size)).atan())
}

/// From one value to the next over ages in thousandths of a year.
fn grown(age: i32, steps: &[(i32, f32)]) -> f32 {
    let after = steps.partition_point(|s| s.0 <= age);
    let (Some(a), b) = (steps.get(after.wrapping_sub(1)), steps.get(after)) else {
        return steps[0].1;
    };
    b.map_or(a.1, |b| {
        a.1 + (b.1 - a.1) * (age - a.0) as f32 / (b.0 - a.0) as f32
    })
}

/// Height at the shoulder.
pub fn shoulder_m(species: Species, female: bool, age: i32) -> f32 {
    shoulder_mm(species, female, age) as f32 / 1_000.0
}

/// From 0 to 1 while `x` goes from one value to another.
fn ease(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far the winter coat has come in: it grows in autumn and is shed in late spring.
fn wintry(year: f32) -> f32 {
    let f = year.rem_euclid(1.0);
    ease(0.47, 0.62, f) + 1.0 - ease(0.11, 0.21, f)
}

/// Red in summer and grey-brown in winter. `year` counts from the spring equinox.
pub fn coat(species: Species, year: f32) -> [f32; 3] {
    let (summer, winter) = match species {
        Species::Red => (Vec3::new(0.43, 0.265, 0.155), Vec3::new(0.33, 0.27, 0.215)),
        Species::Roe => (Vec3::new(0.52, 0.30, 0.155), Vec3::new(0.33, 0.30, 0.27)),
    };
    summer.lerp(winter, wintry(year).min(1.0)).to_array()
}

/// What this deer looks like at a minute.
pub fn look_of(deer: &Deer, config: &ValleyConfig, minute: Minute, year: f32) -> Look {
    let age = deer.age_per_mille(config, minute);
    let antlers = deer.antlers(config, minute);
    look(deer.id, deer.species, deer.female, age, antlers, year)
}

/// What a dead deer looks like: as when it died.
pub fn look_of_dead(c: &Carcass, config: &ValleyConfig, year: f32) -> Look {
    let year_long = i64::from(config.days_per_year) * MINUTES_PER_DAY;
    let age = ((c.died.0 - c.birth.0) * 1_000 / year_long) as i32;
    look(c.deer, c.species, c.female, age, c.antlers, year)
}

fn look(id: u32, species: Species, female: bool, age: i32, antlers: Antlers, year: f32) -> Look {
    let red = species == Species::Red;
    let shade = 0.92 + 0.16 * visual_hash01(id.wrapping_mul(7_727));
    let coat = coat(species, year).map(|c| c * shade);
    let stag = red && !female;
    // The neck of a grown stag swells for the rut and keeps its mane till spring.
    let ruff = ease(0.38, 0.50, year) * (1.0 - ease(0.92, 1.0, year));
    let mane = if stag {
        ruff * grown(age, &[(1_000, 0.0), (5_000, 1.0)])
    } else {
        0.0
    };
    let rump = match species {
        Species::Red => Vec3::new(0.74, 0.55, 0.34),
        Species::Roe => {
            Vec3::new(0.80, 0.68, 0.50).lerp(Vec3::new(0.93, 0.91, 0.87), wintry(year).min(1.0))
        }
    };
    let (part, whole) = match species {
        Species::Red if age < 1_700 => (DeerPart::Spikes, 1.0),
        Species::Red => (
            DeerPart::StagAntlers,
            grown(age, &[(1_700, 0.55), (6_000, 1.0)]),
        ),
        Species::Roe => (
            DeerPart::BuckAntlers,
            grown(age, &[(800, 0.55), (3_000, 1.0)]),
        ),
    };
    let antlers = match antlers {
        Antlers::None => None,
        Antlers::Velvet { grown } => Some((part, whole * grown as f32 / 1_000.0, VELVET)),
        Antlers::Hard => Some((part, whole, BONE)),
    };
    Look {
        size: shoulder_m(species, female, age),
        red,
        bulk: if stag {
            grown(age, &[(1_000, 0.95), (6_000, 1.14)])
        } else {
            grown(age, &[(0, 0.84), (1_000, 0.96), (2_500, 1.0)])
        },
        mane: 1.0 + 0.42 * mane,
        coat,
        neck: Vec3::from(coat)
            .lerp(Vec3::new(0.20, 0.145, 0.105), 0.75 * mane)
            .to_array(),
        rump: rump.to_array(),
        spotted: age < if red { 230 } else { 180 },
        antlers,
    }
}

/// What the deer are drawn with.
pub struct DeerView<'a> {
    pub config: &'a ValleyConfig,
    pub half_cm: f32,
    pub display_minute: f64,
    /// Seconds of watching, which set the pace of the legs however fast the valley runs.
    pub watched: f32,
    /// Share of the year gone since the spring equinox.
    pub year: f32,
    pub eye: Vec3,
}

pub fn draw_deer(
    deers: &Deers,
    view: &DeerView<'_>,
    mut floor: impl FnMut(f32, f32) -> f32,
    mut put: impl FnMut(u32, DeerPart, Mat4, [f32; 3]),
) {
    let exact = view.display_minute * 60.0;
    let second = exact.floor() as i64;
    let part = (exact - exact.floor()) as f32;
    let minute = Minute(second.div_euclid(60));
    let metres =
        |p: PointCm| Vec2::new(p.x.0 as f32 - view.half_cm, p.y.0 as f32 - view.half_cm) * 0.01;
    let eye = Vec2::new(view.eye.x, view.eye.z);
    for deer in &deers.list {
        let mut put = |part, m, c| put(deer.id, part, m, c);
        let now = deers.pose(deer, second);
        let a = metres(now.point);
        let away = a.distance(eye);
        if away > DRAW_M {
            continue;
        }
        let next = deers.pose(deer, second + 1);
        let b = metres(next.point);
        let at = a.lerp(b, part);
        let look = look_of(deer, view.config, minute, view.year);
        let yaw = yaw_of(&now);
        if Vec3::new(at.x, view.eye.y, at.y).distance(view.eye) > JOINTED_M || away > JOINTED_M {
            let (root, pitch) = lay(at, yaw, look.size, &mut floor);
            let shape = match now.doing {
                Doing::Feeding | Doing::Drinking => DeerPart::FarDown,
                Doing::Lying | Doing::Chewing | Doing::Dead => DeerPart::FarLying,
                _ => DeerPart::FarUp,
            };
            put(shape, root * Mat4::from_rotation_x(pitch), look.coat);
            continue;
        }

        let chance = visual_hash01(deer.id.wrapping_mul(977));
        let time = view.watched + chance * 50.0;
        // It goes on as it was until the very moment of its death.
        let dies = deer.wound.and_then(|w| w.dies).map(|cs| cs as f64 * 0.01);
        let alive = dies.map_or(exact, |dies| exact.min(dies - 0.001));
        let m = moving(deers, deer, alive, dies, time, &look, metres);
        if let Some(dies) = dies.filter(|&d| exact >= d) {
            let dead = Dead {
                look: &look,
                fallen: (exact - dies) as f32 / FALLS_S,
                from: (m.stance, m.stride),
                hide: true,
                left: 1.0,
            };
            place_dead(m.at, m.yaw, &dead, &mut floor, &mut put);
        } else {
            place_deer(
                m.at, m.yaw, &m.stance, &m.stride, &look, &mut floor, &mut put,
            );
        }
    }
}

/// Where a live deer is and how it moves.
struct Moving {
    at: Vec2,
    yaw: f32,
    stance: Stance,
    stride: Stride,
}

/// A deer `exact` seconds into the run, before it `dies`. `time` sets the pace of its legs.
fn moving(
    deers: &Deers,
    deer: &Deer,
    exact: f64,
    dies: Option<f64>,
    time: f32,
    look: &Look,
    metres: impl Fn(PointCm) -> Vec2,
) -> Moving {
    let second = exact.floor() as i64;
    let last = dies.filter(|d| d.floor() as i64 == second || *d == (second + 1) as f64);
    // It gets to where it dies when it dies, and not at the end of that second.
    let part = match last {
        Some(d) => ((exact - second as f64) / (d - second as f64).max(0.01)).min(1.0) as f32,
        None => (exact - second as f64) as f32,
    };
    let now = deers.pose(deer, second);
    let next = match last {
        Some(_) => Pose {
            doing: now.doing,
            ..deers.pose(deer, second + 1)
        },
        None => deers.pose(deer, second + 1),
    };
    let (a, b) = (metres(now.point), metres(next.point));
    // It gets up, lies down, turns and lifts its head over the two seconds round a change.
    let (before, later) = (deers.pose(deer, second - 1), deers.pose(deer, second + 2));
    let held = |pose: &Pose| hold(pose, time);
    let stance = held(&before).mix(held(&next), part).mix(held(&now), 0.5);
    let yaw = yaw_of(&now);
    let lean = |pose: &Pose| (yaw_of(pose) - yaw + PI).rem_euclid(TAU) - PI;
    let yaw = yaw + 0.5 * (lean(&before) * (1.0 - part) + lean(&next) * part);

    let speed = a.distance(b);
    let stride = if speed < 0.03 {
        Stride::STILL
    } else {
        let start = if metres(before.point).distance(a) < 0.03 {
            part
        } else {
            1.0
        };
        let stop = if last.is_none() && b.distance(metres(later.point)) < 0.03 {
            1.0 - part
        } else {
            1.0
        };
        Stride {
            amount: start.min(stop),
            ..Stride::after(now.doing, speed, time, look.size)
        }
    };
    Moving {
        at: a.lerp(b, part),
        yaw,
        stance,
        stride,
    }
}

fn yaw_of(pose: &Pose) -> f32 {
    (pose.facing.0 as f32).atan2(pose.facing.1 as f32)
}

/// How a deer holds itself, with the small movements of its head.
fn hold(pose: &Pose, time: f32) -> Stance {
    let mut stance = Stance::of(pose.doing);
    match pose.doing {
        // Tearing off a mouthful, along the ground from side to side.
        Doing::Feeding => {
            stance.head += 0.05 * (time * 5.0).sin();
            stance.turn = 0.30 * (time * 0.45).sin();
        }
        Doing::Chewing => {
            stance.head += 0.025 * (time * 7.0).sin();
            stance.turn = 0.35 * (time * 0.11).sin();
        }
        Doing::Standing => stance.turn = 0.55 * (time * 0.23).sin(),
        Doing::Walking => stance.neck += 0.03 * (time * 6.0).sin(),
        _ => {}
    }
    if let Some(what) = pose.look {
        let (x, y) = (what.x.0 - pose.point.x.0, what.y.0 - pose.point.y.0);
        let to = (x as f32).atan2(y as f32) - yaw_of(pose);
        stance.turn = ((to + PI).rem_euclid(TAU) - PI).clamp(-1.9, 1.9);
    }
    stance
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVED_M: f32 = 0.1;
    const ALL: [Doing; 9] = [
        Doing::Feeding,
        Doing::Walking,
        Doing::Standing,
        Doing::Watching,
        Doing::Lying,
        Doing::Chewing,
        Doing::Drinking,
        Doing::Trotting,
        Doing::Running,
    ];

    /// Where the parts of a deer standing at the origin go.
    fn parts(
        stance: &Stance,
        stride: &Stride,
        floor: impl Fn(f32, f32) -> f32,
    ) -> Vec<(DeerPart, Mat4)> {
        let look = Look {
            size: 1.0,
            red: true,
            bulk: 1.0,
            mane: 1.0,
            coat: TINT,
            neck: TINT,
            rump: TINT,
            spotted: false,
            antlers: None,
        };
        let mut out = Vec::new();
        place_deer(
            Vec2::ZERO,
            0.0,
            stance,
            stride,
            &look,
            floor,
            |part, m, _| {
                out.push((part, m));
            },
        );
        out
    }

    fn hooves(parts: &[(DeerPart, Mat4)]) -> Vec<Vec3> {
        let hoof = |(part, m): &(DeerPart, Mat4)| {
            let long = match part {
                DeerPart::Shank => HIND_M[1],
                DeerPart::Cannon => FORE_M[1],
                _ => return None,
            };
            Some(m.transform_point3(Vec3::NEG_Y * long))
        };
        parts.iter().filter_map(hoof).collect()
    }

    fn at(parts: &[(DeerPart, Mat4)], part: DeerPart, point: Vec3) -> Vec3 {
        let found = parts.iter().find(|p| p.0 == part).expect("drawn");
        found.1.transform_point3(point)
    }

    #[test]
    fn a_standing_deer_has_its_hooves_on_the_ground_even_on_a_slope() {
        for slope in [-0.35_f32, 0.0, 0.35] {
            let floor = |x: f32, z: f32| slope * z + 0.1 * x;
            for doing in [Doing::Standing, Doing::Feeding, Doing::Watching] {
                let parts = parts(&Stance::of(doing), &Stride::STILL, floor);
                let hooves = hooves(&parts);
                assert_eq!(hooves.len(), 4);
                for h in hooves {
                    let off = h.y - floor(h.x, h.z);
                    assert!(
                        off.abs() < 0.02,
                        "{doing:?}: {off} m off the ground at {slope}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_hoof_goes_into_the_ground_and_some_carry_the_weight() {
        for (doing, metres) in [
            (Doing::Walking, 1.25),
            (Doing::Trotting, 4.0),
            (Doing::Running, 11.0),
        ] {
            let mut down = 0;
            for k in 0..40 {
                let stride = Stride::at(doing, metres, k as f32 / 40.0, 1.0);
                let hooves = hooves(&parts(&Stance::of(doing), &stride, |_, _| 0.0));
                assert!(
                    hooves.iter().all(|h| h.y > -0.02),
                    "{doing:?} {k}: {hooves:?}"
                );
                down += usize::from(hooves.iter().any(|h| h.y < 0.05));
            }
            assert!(down >= 14, "{doing:?} is on the ground {down} times in 40");
        }
    }

    #[test]
    fn a_hoof_on_the_ground_does_not_slide() {
        for (doing, metres) in [(Doing::Walking, 1.25), (Doing::Trotting, 4.0)] {
            let cycle = MOVED_M / Stride::length(doing, metres, 1.0);
            let foot = |phase: f32| Stride::at(doing, metres, phase, 1.0).foot(0);
            let (a, b) = (foot(0.05), foot(0.05 + cycle));
            assert_eq!(a.y, 0.0);
            assert_eq!(b.y, 0.0);
            // The body goes forward as far as the hoof goes back under it.
            let slid = MOVED_M - (a.z - b.z);
            assert!(slid.abs() < 0.002, "{doing:?} slides {slid} m");
        }
    }

    #[test]
    fn a_deer_falls_without_a_jump_and_stays_above_the_ground() {
        for species in Species::ALL {
            let shot = Look {
                antlers: None,
                spotted: false,
                ..look(5, species, true, 3_000, Antlers::None, 0.3)
            };
            for (doing, metres) in [
                (Doing::Standing, 0.0),
                (Doing::Feeding, 0.0),
                (Doing::Watching, 0.0),
                (Doing::Walking, 1.25),
                (Doing::Running, 11.0),
            ] {
                let stride = if metres > 0.0 {
                    Stride::at(doing, metres, 0.3, shot.size)
                } else {
                    Stride::STILL
                };
                let stance = Stance::of(doing);
                let collect = |fallen: Option<f32>| {
                    let mut parts = Vec::new();
                    let put = |part, m, _: [f32; 3]| parts.push((part, m));
                    match fallen {
                        None => {
                            place_deer(Vec2::ZERO, 0.0, &stance, &stride, &shot, |_, _| 0.0, put);
                        }
                        Some(fallen) => {
                            let dead = Dead {
                                look: &shot,
                                fallen,
                                from: (stance, stride),
                                hide: true,
                                left: 1.0,
                            };
                            place_dead(Vec2::ZERO, 0.0, &dead, |_, _| 0.0, put);
                        }
                    }
                    parts
                };
                let mut before = collect(None);
                // So finely that only a jump is far: a hoof at a run goes 5 m/s.
                for k in 0..=640 {
                    let now = collect(Some(k as f32 / 640.0));
                    assert_eq!(now.len(), before.len());
                    for ((part, a), (other, b)) in now.iter().zip(&before) {
                        assert_eq!(part, other);
                        let went = a.w_axis.distance(b.w_axis);
                        assert!(went < 0.015, "{doing:?} {k}: {part:?} jumps {went:.3} m");
                    }
                    for hoof in hooves(&now) {
                        assert!(hoof.y > -0.05, "{doing:?} {k}: hoof at {:.3}", hoof.y);
                    }
                    before = now;
                }
            }
        }
    }

    #[test]
    fn no_hoof_sinks_when_a_deer_lies_down() {
        for k in 0..=50 {
            let lies = Stance::of(Doing::Standing).mix(Stance::of(Doing::Lying), k as f32 / 50.0);
            for hoof in hooves(&parts(&lies, &Stride::STILL, |_, _| 0.0)) {
                assert!(hoof.y > -0.06, "{k}: hoof at {:.3}", hoof.y);
            }
        }
    }

    #[test]
    fn legs_go_on_evenly_however_long_somebody_watches() {
        // Whole centimetres make its speed waver from one second to the next.
        for (doing, metres) in [
            (Doing::Walking, 1.25),
            (Doing::Trotting, 4.0),
            (Doing::Running, 11.0),
        ] {
            for time in [1_003.3, 3_541.7, 7_211.9] {
                let foot = |speed| Stride::after(doing, speed, time, 1.1).foot(0);
                let off = foot(metres).distance(foot(metres + 0.01));
                assert!(off < 0.02, "{doing:?} skips {off} m after {time} s");
            }
        }
    }

    #[test]
    fn deer_eat_and_drink_with_their_mouths_down_and_watch_with_heads_high() {
        let nose = |doing| {
            let parts = parts(&Stance::of(doing), &Stride::STILL, |_, _| 0.0);
            at(&parts, DeerPart::Head, Vec3::new(0.0, -0.02, HEAD_M)).y
        };
        for doing in [Doing::Feeding, Doing::Drinking] {
            assert!(
                (0.0..0.10).contains(&nose(doing)),
                "{doing:?} {}",
                nose(doing)
            );
        }
        assert!(nose(Doing::Watching) > 1.1);
        assert!(nose(Doing::Lying) < nose(Doing::Chewing));
    }

    #[test]
    fn a_lying_deer_rests_on_the_ground() {
        for doing in ALL {
            let parts = parts(&Stance::of(doing), &Stride::STILL, |_, _| 0.0);
            let belly = at(&parts, DeerPart::Trunk, Vec3::new(0.0, -0.24, 0.08)).y;
            if matches!(doing, Doing::Lying | Doing::Chewing) {
                assert!(belly.abs() < 0.04, "{belly}");
            } else {
                assert!(belly > 0.35, "{doing:?} {belly}");
            }
        }
    }

    #[test]
    fn deer_are_red_in_summer_and_grey_brown_in_winter() {
        for species in Species::ALL {
            let (summer, winter) = (coat(species, 0.25), coat(species, 0.75));
            // Redder in summer.
            assert!(summer[0] / summer[2] > winter[0] / winter[2] + 0.5);
            let turn = coat(species, 0.999)[0] - coat(species, 0.001)[0];
            assert!(turn.abs() < 0.01, "jumps at the turn of the year");
        }
    }

    #[test]
    fn deer_grow_up() {
        for species in Species::ALL {
            for female in [true, false] {
                let size = |age| shoulder_m(species, female, age);
                assert!((0.35..0.65).contains(&(size(0) / size(8_000))));
                assert!((0..60).all(|k| size(k * 100) <= size(k * 100 + 100)));
            }
        }
        assert!(shoulder_m(Species::Red, false, 8_000) > shoulder_m(Species::Red, true, 8_000));
    }
}
