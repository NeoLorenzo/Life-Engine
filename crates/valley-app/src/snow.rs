//! Where snow lies on what people have built, and how thick.
//!
//! The simulation says how much lies on open ground. A roof under the open sky holds as much of it
//! as its slope lets it, and none beside a burning fire, the same as the ground.

use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::geometry::ModelMeshData;
use crate::goods::{TUFT_M, Thing};

/// Snow slides off anything steeper than the first of these, as the height of the way out of it,
/// and all of it stays on what is flatter than the second.
const HOLDS: [f32; 2] = [0.40, 0.68];
/// It melts within the first of these from a fire and lies from the second on. The shader does the
/// same to the ground.
const MELTS_M: [f32; 2] = [0.9, 2.2];
/// Less than this only whitens what it lies on.
const LAYER_M: f32 = 0.02;
/// Snow in the light of the shader, as a colour of a mesh.
pub const WHITE: [f32; 3] = [0.906, 0.921, 0.945];

fn smooth([from, to]: [f32; 2], v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of the snow that stays on a face whose way out of it is `up` high.
pub fn held(up: f32) -> f32 {
    smooth(HOLDS, up)
}

/// Share of the snow that a fire `away` metres off leaves.
pub fn unmelted(away: f32) -> f32 {
    smooth(MELTS_M, away)
}

/// The way out of the outside of a piece of roof or wall.
fn out_of(at: Mat4) -> Vec3 {
    at.transform_vector3(Vec3::Z).normalize_or(Vec3::Y)
}

/// Whether snow whitens a thing that stands in the open.
pub fn whitens(thing: Thing, at: Mat4) -> bool {
    match thing {
        // Leaves are seen from both sides, so the ones laid from inside count too.
        Thing::Tuft | Thing::Thatch | Thing::Sheet => held(out_of(at).y.abs()) > 0.0,
        Thing::Firewood | Thing::Snow => true,
        _ => false,
    }
}

/// The same for what lies about a camp, away from the shelters. What hangs, and what people sleep
/// under, stays clear.
pub fn whitens_in_camp(thing: Thing, at: Mat4) -> bool {
    matches!(
        thing,
        Thing::Pole | Thing::Dome | Thing::Nuts(_) | Thing::NutFill(_)
    ) || whitens(thing, at)
}

/// The snow on a piece of a roof where `depth` metres lie on the ground.
pub fn layer(
    thing: Thing,
    at: Mat4,
    depth: f32,
    fires: impl Iterator<Item = Vec2>,
) -> Option<Mat4> {
    let size = match thing {
        Thing::Tuft | Thing::Thatch => TUFT_M,
        Thing::Sheet => Vec2::ONE,
        _ => return None,
    };
    let out = out_of(at);
    let middle = at.transform_point3(Vec3::Y * size.y * 0.5);
    let warm = fires.map(|f| unmelted(f.distance(Vec2::new(middle.x, middle.z))));
    let thick = depth * held(out.y) * warm.fold(1.0, f32::min);
    if thick < LAYER_M {
        return None;
    }
    // Straight down through it is as deep as on the ground. Pieces overlap, so that it is one layer.
    let across = at.transform_vector3(Vec3::X * size.x);
    let up = at.transform_vector3(Vec3::Y * size.y);
    let wider = |v: Vec3| v + v.normalize_or(Vec3::X) * 0.10;
    Some(Mat4::from_cols(
        wider(across).extend(0.0),
        wider(up).extend(0.0),
        (out * (thick * out.y + LIFT_M)).extend(0.0),
        middle.extend(1.0),
    ))
}

/// Brings the tops of layers that lie next to each other on one slope to one level, so that they
/// make a single sheet of snow however the leaves or the bark below overlap.
pub fn level(layers: &mut [Mat4]) {
    // The first layer of each slope, the ways out of all of them together, and how many they are.
    let mut slopes: Vec<(Vec3, Vec3, Vec3, f32)> = Vec::new();
    let mut on = Vec::with_capacity(layers.len());
    for m in layers.iter() {
        let (out, at) = (m.z_axis.truncate().normalize(), m.w_axis.truncate());
        let same = |s: &(Vec3, Vec3, Vec3, f32)| {
            s.1.dot(out) > 0.96 && (at - s.0).dot(s.2.normalize()).abs() < 0.40
        };
        let i = slopes.iter().position(same).unwrap_or_else(|| {
            slopes.push((at, out, Vec3::ZERO, 0.0));
            slopes.len() - 1
        });
        slopes[i].2 += out;
        slopes[i].3 += 1.0;
        on.push(i);
    }
    // Leaves lean a little, all the same way, so where the pieces lie tells the slope better.
    for (i, slope) in slopes.iter_mut().enumerate() {
        let on = || layers.iter().zip(&on).filter(|(_, of)| **of == i);
        let at = || on().map(|(m, _)| m.w_axis.truncate());
        let middle = at().sum::<Vec3>() / slope.3;
        slope.0 = middle;
        slope.2 = facing(at().map(|p| p - middle), slope.2.normalize());
    }
    let mut tops = vec![0.0; slopes.len()];
    for (m, &i) in layers.iter().zip(&on) {
        let (foot, _, out, n) = slopes[i];
        tops[i] += (m.transform_point3(Vec3::Z) - foot).dot(out) / n;
    }
    for (m, i) in layers.iter_mut().zip(on) {
        let (foot, out, top) = (slopes[i].0, slopes[i].2, tops[i]);
        let at = m.w_axis.truncate();
        let flat = |v: Vec4| {
            let v = v.truncate();
            ((v - out * v.dot(out)).normalize() * v.length()).extend(0.0)
        };
        m.x_axis = flat(m.x_axis);
        m.y_axis = flat(m.y_axis);
        m.z_axis = (out * (top - (at - foot).dot(out))).extend(0.0);
    }
}

/// The way out of the plane nearest to these points round its middle, which is about `out`.
fn facing(points: impl Iterator<Item = Vec3>, out: Vec3) -> Vec3 {
    let (u, v) = out.any_orthonormal_pair();
    let [mut uu, mut uv, mut vv, mut uo, mut vo] = [0.0; 5];
    for p in points {
        let (x, y, off) = (p.dot(u), p.dot(v), p.dot(out));
        uu += x * x;
        uv += x * y;
        vv += y * y;
        uo += x * off;
        vo += y * off;
    }
    let all = uu * vv - uv * uv;
    if all < 1e-3 * (uu + vv) * (uu + vv) {
        // They lie in a row, or there is one alone.
        return out;
    }
    let [by_u, by_v] = [(uo * vv - vo * uv) / all, (vo * uu - uo * uv) / all];
    (out - u * by_u - v * by_v).normalize()
}

/// How far the leaves of a roof stand out of it.
const LIFT_M: f32 = 0.05;

/// A layer a metre each way, its middle at the origin and its top at z = 1, rounded at the rim.
pub fn mesh() -> ModelMeshData {
    const RIM: [(f32, f32); 4] = [(0.50, 0.0), (0.50, 0.60), (0.485, 0.88), (0.46, 1.0)];
    let mut m = ModelMeshData::default();
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let at = |(r, z): (f32, f32), k: usize| {
        let (x, y) = corners[k % 4];
        Vec3::new(x * r, y * r, z)
    };
    let mut quad = |[a, b, c, d]: [Vec3; 4]| {
        m.push_tri(a, b, c, [1.0; 3], 3.0);
        m.push_tri(a, c, d, [1.0; 3], 3.0);
    };
    for k in 0..4 {
        for two in RIM.windows(2) {
            quad([
                at(two[0], k),
                at(two[0], k + 1),
                at(two[1], k + 1),
                at(two[1], k),
            ]);
        }
    }
    quad([0, 1, 2, 3].map(|k| at(RIM[3], k)));
    quad([3, 2, 1, 0].map(|k| at(RIM[0], k)));
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goods::SHEET_M;

    const NO_FIRE: [Vec2; 0] = [];

    /// A piece whose outside leans back from upright by this angle.
    fn leaning(by: f32) -> Mat4 {
        Mat4::from_rotation_x(-by) * Mat4::from_scale(Vec3::new(SHEET_M.x, SHEET_M.y, 1.0))
    }

    #[test]
    fn snow_lies_on_roofs_and_not_on_walls_or_below_them() {
        let thick = |at| layer(Thing::Sheet, at, 0.2, NO_FIRE.into_iter()).is_some();
        for (degrees, lies) in [(0.0_f32, false), (20.0, false), (48.0, true), (90.0, true)] {
            let at = leaning(degrees.to_radians());
            assert_eq!(thick(at), lies, "{degrees}");
            assert_eq!(whitens(Thing::Tuft, at), lies, "{degrees}");
        }
        assert!(!thick(leaning(-1.2)), "the underside of a roof");
        assert!(!whitens(Thing::Pole, Mat4::IDENTITY), "poles under a roof");
        assert!(whitens_in_camp(Thing::Pole, Mat4::IDENTITY));
    }

    #[test]
    fn it_is_as_deep_as_on_the_ground() {
        let flat = leaning(std::f32::consts::FRAC_PI_2);
        for depth in [0.03, 0.10, 0.40] {
            let m = layer(Thing::Sheet, flat, depth, NO_FIRE.into_iter()).expect("snow");
            let top = m.transform_point3(Vec3::Z).y;
            assert!((top - depth - LIFT_M).abs() < 0.001, "{top} of {depth}");
        }
        assert!(layer(Thing::Sheet, flat, 0.0, NO_FIRE.into_iter()).is_none());
    }

    #[test]
    fn snow_on_one_slope_is_one_sheet_as_thick_at_both_ends() {
        // Bunches of leaves lean a little, all the same way.
        let leans = Mat4::from_rotation_y(0.1);
        let piece = |i: usize| {
            let at = Vec3::new(0.5 * (i % 12) as f32, (i / 12) as f32, 0.0);
            let at = leaning(0.8) * Mat4::from_translation(at) * leans;
            layer(Thing::Sheet, at, 0.1, NO_FIRE.into_iter())
        };
        let mut layers: Vec<Mat4> = (0..36).filter_map(piece).collect();
        assert_eq!(layers.len(), 36);
        level(&mut layers);
        let out = leaning(0.8).transform_vector3(Vec3::Z);
        let thick = layers.iter().map(|m| m.transform_point3(Vec3::Z).dot(out));
        let (thin, most) = thick.fold((9.0_f32, 0.0_f32), |(a, b), t| (a.min(t), b.max(t)));
        assert!(thin > 0.09 && most < thin + 0.01, "{thin} to {most}");
    }

    #[test]
    fn a_fire_keeps_it_off() {
        let flat = leaning(std::f32::consts::FRAC_PI_2);
        let beside = |x: f32| layer(Thing::Sheet, flat, 0.1, [Vec2::new(x, 0.0)].into_iter());
        assert!(beside(0.3).is_none());
        assert!(beside(4.0).is_some());
    }
}
