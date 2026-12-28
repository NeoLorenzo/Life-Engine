//! Drawing the ducks: swimming, tipping up to feed, flying, and sitting on their eggs.

use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec3};
use valley_core::ducks::{Doing, Ducks};
use valley_core::units::Minute;

use crate::geometry::ModelMeshData;
use crate::goods::Thing;
use crate::ground::Ground;
use crate::hares::HareView;
use crate::season::visual_hash01;

/// Ducks farther off than this are less than a pixel across, and nests hidden by the grass.
const DRAW_M: f32 = 400.0;
const NEST_M: f32 = 70.0;
/// Past this a duck is one simple shape.
const JOINTED_M: f32 = 70.0;
/// How fast they climb and come down, and for how long: they fly above the tallest trees.
const CLIMB_M_PER_S: f32 = 3.5;
const CLIMB_SECONDS: i64 = 6;
/// A duckling keeps its down until it is about so much of its full weight.
const DOWNY_PER_MILLE: i64 = 350;

const BILL: [f32; 3] = [0.72, 0.62, 0.20];
const BLACK: [f32; 3] = [0.07, 0.06, 0.05];
const WHITE: [f32; 3] = [0.88, 0.88, 0.85];
const EGG: [f32; 3] = [0.76, 0.80, 0.70];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuckPart {
    Drake,
    Hen,
    Duckling,
    DrakeHead,
    HenHead,
    DucklingHead,
    /// One wing spread to +x.
    Wing,
    DrakeFar,
    HenFar,
    Nest,
    Egg,
    /// A dead one hanging by its feet.
    Killed,
}

pub const DUCK_PARTS: usize = 12;

/// The colours of one kind of duck: back and sides, breast, head.
struct Plumage {
    body: [f32; 3],
    breast: [f32; 3],
    tail: [f32; 3],
    head: [f32; 3],
    ring: Option<[f32; 3]>,
}

const DRAKE: Plumage = Plumage {
    body: [0.55, 0.53, 0.50],
    breast: [0.30, 0.17, 0.11],
    tail: BLACK,
    head: [0.05, 0.24, 0.15],
    ring: Some(WHITE),
};
const HEN: Plumage = Plumage {
    body: [0.41, 0.31, 0.21],
    breast: [0.48, 0.36, 0.24],
    tail: [0.52, 0.42, 0.30],
    head: [0.44, 0.34, 0.23],
    ring: None,
};
const DUCKLING: Plumage = Plumage {
    body: [0.38, 0.30, 0.16],
    breast: [0.74, 0.62, 0.28],
    tail: [0.34, 0.27, 0.15],
    head: [0.62, 0.51, 0.23],
    ring: None,
};

/// The meshes by [`DuckPart`]. A duck faces +z with its waterline at y = 0; its head hangs from the
/// joint at the foot of the neck.
pub fn duck_meshes() -> [ModelMeshData; DUCK_PARTS] {
    [
        body_mesh(&DRAKE),
        body_mesh(&HEN),
        body_mesh(&DUCKLING),
        head_mesh(&DRAKE),
        head_mesh(&HEN),
        head_mesh(&DUCKLING),
        wing_mesh(),
        far_mesh(&DRAKE),
        far_mesh(&HEN),
        nest_mesh(),
        egg_mesh(),
        duck_body(),
    ]
}

fn body_mesh(p: &Plumage) -> ModelMeshData {
    let v = Vec3::new;
    let mut m = ModelMeshData::default();
    m.push_blob(
        v(0.0, 0.035, -0.03),
        0.088,
        0.075,
        0.175,
        10,
        7,
        p.body,
        0.0,
    );
    m.push_blob(
        v(0.0, 0.040, 0.090),
        0.076,
        0.072,
        0.095,
        9,
        6,
        p.breast,
        0.0,
    );
    // Folded wings, a little darker, their tips crossed over the tail.
    let wing = p.body.map(|c| c * 0.80);
    for side in [-1.0, 1.0] {
        m.push_blob(
            v(side * 0.060, 0.062, -0.055),
            0.034,
            0.042,
            0.150,
            7,
            5,
            wing,
            0.0,
        );
        m.push_pole(
            v(side * 0.050, 0.075, -0.15),
            v(side * -0.008, 0.098, -0.25),
            0.024,
            0.004,
            5,
            wing,
            0.0,
        );
    }
    m.push_pole(
        v(0.0, 0.055, -0.17),
        v(0.0, 0.085, -0.29),
        0.050,
        0.012,
        6,
        p.tail,
        0.0,
    );
    m
}

fn head_mesh(p: &Plumage) -> ModelMeshData {
    let v = Vec3::new;
    let mut m = ModelMeshData::default();
    m.push_pole(
        v(0.0, -0.02, -0.010),
        v(0.0, 0.095, 0.018),
        0.036,
        0.025,
        8,
        p.head,
        0.0,
    );
    if let Some(ring) = p.ring {
        m.push_pole(
            v(0.0, 0.022, 0.0),
            v(0.0, 0.032, 0.003),
            0.0355,
            0.0345,
            8,
            ring,
            0.0,
        );
    }
    m.push_blob(v(0.0, 0.118, 0.030), 0.031, 0.033, 0.044, 9, 6, p.head, 0.0);
    m.push_blob(v(0.0, 0.106, 0.088), 0.015, 0.008, 0.034, 7, 4, BILL, 0.0);
    for side in [-1.0, 1.0] {
        m.push_blob(
            v(side * 0.028, 0.124, 0.046),
            0.005,
            0.006,
            0.006,
            5,
            3,
            BLACK,
            0.0,
        );
    }
    m
}

fn wing_mesh() -> ModelMeshData {
    const FEATHERS: [f32; 3] = [0.42, 0.36, 0.29];
    const SPECULUM: [f32; 3] = [0.17, 0.24, 0.55];
    let v = Vec3::new;
    let mut m = ModelMeshData::default();
    m.push_blob(v(0.13, 0.0, 0.0), 0.15, 0.012, 0.068, 9, 4, FEATHERS, 0.0);
    m.push_blob(v(0.32, 0.0, 0.0), 0.13, 0.008, 0.042, 8, 4, FEATHERS, 0.0);
    m.push_box(v(0.13, 0.0, 0.0), v(0.055, 0.0135, 0.016), SPECULUM, 0.0);
    m
}

fn far_mesh(p: &Plumage) -> ModelMeshData {
    let v = Vec3::new;
    let mut m = ModelMeshData::default();
    m.push_blob(v(0.0, 0.040, -0.02), 0.090, 0.078, 0.200, 6, 4, p.body, 0.0);
    m.push_pole(
        v(0.0, 0.05, 0.14),
        v(0.0, 0.20, 0.17),
        0.045,
        0.036,
        5,
        p.head,
        0.0,
    );
    m
}

/// A bowl of dry grass lined with the hen's own down.
fn nest_mesh() -> ModelMeshData {
    const GRASS: [f32; 3] = [0.55, 0.47, 0.28];
    const DOWN: [f32; 3] = [0.38, 0.33, 0.28];
    let mut m = ModelMeshData::default();
    m.push_blob(
        Vec3::new(0.0, 0.0, 0.0),
        0.12,
        0.018,
        0.12,
        12,
        4,
        DOWN,
        0.0,
    );
    for i in 0..110_u32 {
        let h = |k: u32| visual_hash01(i * 97 + k);
        let a = h(1) * TAU;
        let out = 0.125 + 0.050 * h(2);
        let at = Vec3::new(
            a.cos() * out,
            0.008 + 0.055 * h(3) * (1.0 - h(2) * 0.6),
            a.sin() * out,
        );
        let b = a + PI * 0.5 + (h(4) - 0.5) * 0.9;
        let along = Vec3::new(b.cos(), (h(5) - 0.5) * 0.35, b.sin()) * (0.05 + 0.05 * h(6));
        let color = GRASS.map(|c| c * (0.7 + 0.5 * h(7)));
        m.push_pole(at - along, at + along, 0.0035, 0.002, 3, color, 0.0);
    }
    m
}

/// A dead duck hanging from the origin by its feet, its neck and one wing down. Tinted, so that one
/// off the fire has another colour.
pub fn duck_body() -> ModelMeshData {
    const TINTED: f32 = 3.0;
    let v = Vec3::new;
    let shade = |k: f32| [k; 3];
    let mut m = ModelMeshData::default();
    for side in [-1.0, 1.0] {
        let (foot, knee) = (v(side * 0.006, 0.010, 0.0), v(side * 0.026, -0.070, 0.0));
        m.push_pole(foot, knee, 0.006, 0.008, 5, shade(0.95), TINTED);
    }
    m.push_blob(
        v(0.0, -0.185, 0.0),
        0.076,
        0.135,
        0.066,
        10,
        7,
        shade(1.0),
        TINTED,
    );
    m.push_pole(
        v(0.0, -0.29, 0.0),
        v(0.010, -0.42, 0.004),
        0.030,
        0.019,
        7,
        shade(0.9),
        TINTED,
    );
    m.push_blob(
        v(0.012, -0.440, 0.006),
        0.026,
        0.036,
        0.026,
        7,
        5,
        shade(0.85),
        TINTED,
    );
    m.push_blob(
        v(0.014, -0.492, 0.008),
        0.012,
        0.028,
        0.007,
        6,
        4,
        shade(0.6),
        TINTED,
    );
    m.push_blob(
        v(0.078, -0.235, 0.006),
        0.016,
        0.125,
        0.044,
        7,
        5,
        shade(0.78),
        TINTED,
    );
    m
}

/// Half a kilogram of eggs in a heap, as somebody holds them.
pub fn clutch_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    for i in 0..10_usize {
        let (at, up) = if i < 7 {
            (egg_at(i), 0.0)
        } else {
            (egg_at(i - 7) * 0.8, 0.032)
        };
        let turned =
            Mat4::from_translation(at + Vec3::Y * up) * Mat4::from_rotation_y(i as f32 * 1.7);
        m.push_mesh(&egg_mesh(), turned, [1.0; 3]);
    }
    m
}

/// 57 mm long, lying along x on the origin.
pub fn egg_mesh() -> ModelMeshData {
    let mut m = ModelMeshData::default();
    m.push_blob(Vec3::Y * 0.020, 0.0285, 0.0205, 0.0205, 10, 7, EGG, 0.0);
    m
}

/// Where one egg of a clutch lies in its nest.
fn egg_at(i: usize) -> Vec3 {
    let a = i as f32 * 2.399_963;
    let out = 0.088 * ((i as f32 + 0.35) / 12.0).sqrt();
    Vec3::new(a.cos() * out, 0.014, a.sin() * out)
}

/// How a duck holds itself. Positive angles tip the front down.
#[derive(Debug, Clone, Copy)]
struct Stance {
    tip: f32,
    head: f32,
    /// How far up the wings are, or `None` while they are folded.
    wings: Option<f32>,
}

fn place_duck(
    root: Mat4,
    s: Stance,
    [body, head]: [DuckPart; 2],
    put: &mut impl FnMut(DuckPart, Mat4),
) {
    let turn = Mat4::from_rotation_x;
    let at = |x: f32, y: f32, z: f32| Mat4::from_translation(Vec3::new(x, y, z));
    let trunk = root * at(0.0, 0.02, 0.0) * turn(s.tip) * at(0.0, -0.02, 0.0);
    put(body, trunk);
    put(head, trunk * at(0.0, 0.070, 0.135) * turn(s.head));
    if let Some(up) = s.wings {
        let shoulders = trunk * at(0.0, 0.085, 0.030);
        let wing = at(0.03, 0.0, 0.0);
        put(DuckPart::Wing, shoulders * Mat4::from_rotation_z(up) * wing);
        let left = Mat4::from_rotation_y(PI) * Mat4::from_rotation_z(up);
        put(DuckPart::Wing, shoulders * left * wing);
    }
}

/// Draws every duck, and every nest with the eggs in it.
pub fn draw_ducks(
    ducks: &Ducks,
    view: &HareView<'_>,
    ground: &mut Ground<'_>,
    mut put: impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let mut put = |part: DuckPart, m: Mat4| put(Thing::Duck(part), m, [1.0; 3]);
    let exact = view.display_minute * 60.0;
    let second = exact.floor() as i64;
    let part = (exact - exact.floor()) as f32;
    let minute = Minute(second.div_euclid(60));
    let metres = |cm: i32| (cm as f32 - view.half_cm) * 0.01;
    let far = |at: Vec3| (at - view.eye * Vec3::new(1.0, 0.0, 1.0)).length();

    for nest in &ducks.nests {
        let at = Vec3::new(metres(nest.at.x.0), 0.0, metres(nest.at.y.0));
        let eggs = Ducks::eggs(view.config, nest, minute);
        if far(at) > NEST_M || eggs == 0 {
            continue;
        }
        let root = ground.lay(at.x, at.z, 0.2);
        put(DuckPart::Nest, root);
        for i in 0..eggs as usize {
            let turned = Mat4::from_rotation_y(i as f32 * 1.7);
            put(
                DuckPart::Egg,
                root * Mat4::from_translation(egg_at(i)) * turned,
            );
        }
    }

    for duck in &ducks.list {
        let pose = |second| ducks.pose(view.config, duck, second);
        let (Some(now), Some(next)) = (pose(second), pose(second + 1)) else {
            continue;
        };
        let place = |p: valley_core::units::PointCm| Vec3::new(metres(p.x.0), 0.0, metres(p.y.0));
        let (a, b) = (place(now.point), place(next.point));
        if far(a) > DRAW_M {
            continue;
        }
        let at = a.lerp(b, part);
        let flies = |second| pose(second).is_some_and(|p| p.doing == Doing::Flying);
        // It climbs from where it took off and comes down to where it lands.
        let height = |second: i64| {
            let near = (1..=CLIMB_SECONDS).find(|k| !flies(second - k) || !flies(second + k));
            match flies(second) {
                true => near.unwrap_or(CLIMB_SECONDS) as f32 * CLIMB_M_PER_S,
                false => 0.0,
            }
        };
        let flying = now.doing == Doing::Flying;
        let high = if flying || next.doing == Doing::Flying {
            let (low, high) = (height(second), height(second + 1));
            low + (high - low) * part
        } else {
            0.0
        };
        let chance = visual_hash01(duck.id.wrapping_mul(977));
        let step = b - a;
        let yaw = if step.length() > 0.02 {
            step.x.atan2(step.z)
        } else {
            chance * TAU + now.point.x.0 as f32 * 0.01
        };
        let grown = duck.grown_per_mille(view.config, minute);
        let size = (grown as f32 / 1_000.0).cbrt();
        let phase = view.watched + chance * 20.0;
        let bob = match now.doing {
            Doing::Feeding | Doing::Resting | Doing::Swimming => 0.006 * (phase * 1.3).sin(),
            _ => 0.0,
        };
        let up = Vec3::Y * (ground.height(at.x, at.z) + high + bob);
        let root = Mat4::from_translation(at + up)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_scale(Vec3::splat(size));
        let downy = grown < DOWNY_PER_MILLE;
        if (at + up - view.eye).length() > JOINTED_M {
            put(
                if duck.female || downy {
                    DuckPart::HenFar
                } else {
                    DuckPart::DrakeFar
                },
                root,
            );
            continue;
        }
        // Tipped up with its head on the bed for a while, then up to breathe and look about.
        let spell = (phase / 9.0).fract();
        let stance = match now.doing {
            Doing::Feeding if spell < 0.6 => {
                let down = (spell / 0.06).min((0.6 - spell) / 0.06).clamp(0.0, 1.0);
                Stance {
                    tip: 1.25 * down,
                    head: 0.35 * down + 0.05 * (phase * 9.0).sin() * down,
                    wings: None,
                }
            }
            Doing::Feeding | Doing::Swimming => Stance {
                tip: 0.0,
                head: 0.05 * (phase * 4.0).sin(),
                wings: None,
            },
            // The head sunk between the shoulders.
            Doing::Resting | Doing::Sitting => Stance {
                tip: 0.0,
                head: -0.28 + 0.03 * (phase * 0.9).sin(),
                wings: None,
            },
            Doing::Flying => Stance {
                tip: -0.05,
                head: 1.05,
                wings: Some(0.15 + 0.75 * (phase * 6.0 * TAU).sin()),
            },
        };
        let parts = match (downy, duck.female) {
            (true, _) => [DuckPart::Duckling, DuckPart::DucklingHead],
            (_, true) => [DuckPart::Hen, DuckPart::HenHead],
            _ => [DuckPart::Drake, DuckPart::DrakeHead],
        };
        let root = match now.doing {
            Doing::Sitting => root * Mat4::from_translation(Vec3::Y * 0.045),
            _ => root,
        };
        place_duck(root, stance, parts, &mut put);
    }
}

/// Where someone at `from` crouches to take the eggs of the nearest nest: just short of it, facing
/// it. None if there is none within their reach.
pub fn beside_the_nest(ducks: &Ducks, from: Vec3, half_cm: f32) -> Option<(Vec3, Vec3)> {
    let nests = ducks.nests.iter().map(|nest| {
        let metres = |cm: i32| (cm as f32 - half_cm) * 0.01;
        Vec3::new(metres(nest.at.x.0), from.y, metres(nest.at.y.0))
    });
    let far = |nest: &Vec3| (*nest - from).length();
    let nest = nests
        .filter(|nest| far(nest) < 2.0)
        .min_by(|a, b| far(a).total_cmp(&far(b)))?;
    let to_it = (nest - from).normalize_or(Vec3::Z);
    Some((nest - to_it * 0.55, to_it))
}

/// A dead one floating at `at`, its neck limp.
pub fn dead_on_the_water(at: Vec3, yaw: f32, mut put: impl FnMut(DuckPart, Mat4)) {
    let root = Mat4::from_translation(at + Vec3::Y * 0.02)
        * Mat4::from_rotation_y(yaw)
        * Mat4::from_rotation_z(1.3);
    let limp = Stance {
        tip: 0.0,
        head: 1.45,
        wings: None,
    };
    place_duck(root, limp, [DuckPart::Hen, DuckPart::HenHead], &mut put);
}

#[cfg(test)]
mod tests {
    use super::*;
    use valley_core::config::ValleyConfig;
    use valley_core::ducks::Nest;
    use valley_core::engine::create_valley;
    use valley_core::units::{Cm, PointCm};

    #[test]
    fn a_duck_flies_over_the_tallest_tree() {
        use crate::flora::{birch_near, broadleaf_near, pine_near};
        use crate::geometry::MODEL_FLOATS_PER_VERT;
        use crate::plants::{PlantKind, drawn_plants, tall_of};
        let state = create_valley(ValleyConfig::default()).expect("valley");
        let half_cm = state.config.valley_size_cm.0 as f32 * 0.5;
        let trees = drawn_plants(&state, half_cm).filter(|p| p.kind == PlantKind::Tree);
        let size = trees.map(|p| tall_of(&p)).fold(0.0, f32::max);
        let meshes = [pine_near(), birch_near(), broadleaf_near()];
        let tops = meshes.iter().flat_map(|m| {
            let points = m.floats.as_chunks::<MODEL_FLOATS_PER_VERT>().0;
            points.iter().map(|v| v[1])
        });
        let tallest = size * tops.fold(0.0, f32::max);
        let high = CLIMB_SECONDS as f32 * CLIMB_M_PER_S;
        assert!(
            tallest > 5.0 && high > tallest,
            "{high} m, a tree {tallest} m"
        );
    }

    #[test]
    fn whoever_takes_eggs_faces_the_nest_from_beside_it() {
        let mut ducks = create_valley(ValleyConfig::default())
            .expect("valley")
            .ducks;
        ducks.nests = vec![Nest {
            id: 1,
            mother: 1,
            stretch: 0,
            at: PointCm::new(Cm(1_000), Cm(1_000)),
            begun: Minute(0),
            clutch: 9,
        }];
        let nest = Vec3::new(5.0, 2.0, 5.0);
        for from in [nest, nest + Vec3::X, nest - Vec3::Z * 1.4] {
            let (at, face) = beside_the_nest(&ducks, from, 500.0).expect("a nest");
            assert!((at + face * 0.55 - nest).length() < 0.01, "{at} {face}");
        }
        assert!(beside_the_nest(&ducks, nest + Vec3::X * 3.0, 500.0).is_none());
    }
}
