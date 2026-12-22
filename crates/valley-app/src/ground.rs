//! Height and slope of the drawn ground, which is the engine's own triangles.

use glam::{Mat4, Quat, Vec3};
use valley_core::mesh::{GroundMesh, triangle_at};

/// Reads the ground at points in world metres. It keeps the last triangle, so points close together
/// are quick to read.
#[derive(Clone)]
pub struct Ground<'a> {
    mesh: &'a GroundMesh,
    half_cm: f64,
    last: Option<Facet>,
}

/// One triangle: a corner, the two sides from it, and twice its area, in centimetres.
#[derive(Clone, Copy)]
struct Facet {
    corner: [f64; 3],
    sides: [[f64; 3]; 2],
    area: f64,
}

impl Facet {
    fn new(mesh: &GroundMesh, t: usize) -> Self {
        let [corner, b, c] = [0, 1, 2].map(|k| {
            let v = mesh.tv[3 * t + k] as usize;
            [mesh.vx[v], mesh.vy[v], mesh.vh[v]].map(f64::from)
        });
        let [b, c] = [b, c].map(|p| [0, 1, 2].map(|i| p[i] - corner[i]));
        Self {
            corner,
            sides: [b, c],
            area: b[0] * c[1] - b[1] * c[0],
        }
    }

    /// Share of each side that leads from the corner to a point.
    fn shares(&self, px: f64, py: f64) -> [f64; 2] {
        let [b, c] = self.sides;
        let (dx, dy) = (px - self.corner[0], py - self.corner[1]);
        [
            (dx * c[1] - dy * c[0]) / self.area,
            (b[0] * dy - b[1] * dx) / self.area,
        ]
    }

    fn holds([u, v]: [f64; 2]) -> bool {
        u >= 0.0 && v >= 0.0 && u + v <= 1.0
    }

    fn height(&self, [u, v]: [f64; 2]) -> f32 {
        ((self.corner[2] + u * self.sides[0][2] + v * self.sides[1][2]) * 0.01) as f32
    }
}

impl<'a> Ground<'a> {
    pub fn new(mesh: &'a GroundMesh, half_cm: f32) -> Self {
        Self {
            mesh,
            half_cm: f64::from(half_cm),
            last: None,
        }
    }

    fn map_cm(&self, x: f32, z: f32) -> [f64; 2] {
        [x, z].map(|v| f64::from(v) * 100.0 + self.half_cm)
    }

    /// Whether a point is in the triangle read last, so that the ground up to it is flat.
    pub fn in_last_triangle(&self, x: f32, z: f32) -> bool {
        let [px, py] = self.map_cm(x, z);
        self.last
            .is_some_and(|facet| Facet::holds(facet.shares(px, py)))
    }

    /// Height in metres. Unlike `mesh_height` it is not rounded to whole centimetres, which would
    /// tilt short things.
    pub fn height(&mut self, x: f32, z: f32) -> f32 {
        // Past the edge of the valley the ground goes on level.
        let edge = f64::from(self.mesh.size_cm.0);
        let [px, py] = self.map_cm(x, z).map(|v| v.clamp(0.0, edge));
        if let Some(facet) = &self.last {
            let shares = facet.shares(px, py);
            if Facet::holds(shares) {
                return facet.height(shares);
            }
        }
        self.last = triangle_at(self.mesh, px.round() as i32, py.round() as i32)
            .map(|t| Facet::new(self.mesh, t));
        self.last
            .as_ref()
            .map_or(0.0, |facet| facet.height(facet.shares(px, py)))
    }

    /// Rise per metre towards +X and +Z, over a square of `reach` metres to each side.
    pub fn slope(&mut self, x: f32, z: f32, reach: f32) -> [f32; 2] {
        [(reach, 0.0), (0.0, reach)].map(|(dx, dz)| {
            (self.height(x + dx, z + dz) - self.height(x - dx, z - dz)) / reach * 0.5
        })
    }

    /// Upward normal of the ground under something that reaches `reach` metres to each side.
    pub fn normal(&mut self, x: f32, z: f32, reach: f32) -> Vec3 {
        let [sx, sz] = self.slope(x, z, reach);
        Vec3::new(-sx, 1.0, -sz).normalize()
    }

    /// Lays something `reach` metres wide flat on the ground.
    pub fn lay(&mut self, x: f32, z: f32, reach: f32) -> Mat4 {
        let turn = Quat::from_rotation_arc(Vec3::Y, self.normal(x, z, reach));
        Mat4::from_rotation_translation(turn, Vec3::new(x, self.height(x, z), z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{
        LINE_FLOATS_PER_VERT, MODEL_FLOATS_PER_VERT, append_draped_ring, mesh_hearth,
        mesh_nut_store,
    };
    use crate::settings::RunSettings;
    use valley_core::engine::{ValleyState, create_valley_with_shore};
    use valley_core::mesh::mesh_height;

    const HALF_CM: f32 = 50_000.0;

    fn small_valley() -> ValleyState {
        let cfg = RunSettings {
            world_km: 1,
            founders: 4,
            ..RunSettings::default()
        }
        .to_valley_config()
        .expect("valid");
        create_valley_with_shore(cfg, false).expect("valley")
    }

    /// Points all over the valley, away from its edge.
    fn points() -> impl Iterator<Item = (f32, f32)> {
        (0..4_000).map(|i| {
            let i = i as f32;
            ((i * 0.618_034).fract() * 900.0 - 450.0, i * 0.225 - 450.0)
        })
    }

    #[test]
    fn heights_agree_with_the_engine() {
        let state = small_valley();
        let mut ground = Ground::new(&state.nav.mesh, HALF_CM);
        for (x, z) in points() {
            let cm = |v: f32| (v * 100.0 + HALF_CM).round() as i32;
            let engine = mesh_height(&state.nav.mesh, cm(x), cm(z)) as f32 * 0.01;
            assert!((ground.height(x, z) - engine).abs() < 0.025, "at {x}, {z}");
        }
    }

    #[test]
    fn hearths_and_nut_stores_sit_on_sloping_ground() {
        let state = small_valley();
        let mut ground = Ground::new(&state.nav.mesh, HALF_CM);
        for mesh in [mesh_hearth(), mesh_nut_store()] {
            let foot = |v: &&[f32]| v[1] < 0.0 && v[0].hypot(v[2]) > 0.2;
            let feet: Vec<&[f32]> = mesh
                .floats
                .as_chunks::<MODEL_FLOATS_PER_VERT>()
                .0
                .iter()
                .map(|v| v.as_slice())
                .filter(foot)
                .collect();
            assert!(!feet.is_empty());
            for (x, z) in points() {
                let lay = ground.lay(x, z, 0.42);
                for v in &feet {
                    let p = lay.transform_point3(Vec3::new(v[0], v[1], v[2]));
                    let gap = p.y - ground.height(p.x, p.z);
                    assert!(gap < 0.05, "{gap} m above the ground at {x}, {z}");
                }
            }
        }
    }

    #[test]
    fn camp_rings_stay_above_the_ground() {
        let state = small_valley();
        let mesh = &state.nav.mesh;
        let mut ground = Ground::new(mesh, HALF_CM);
        let (mut buried, mut all) = (0, 0);
        for (x, z) in points().step_by(10) {
            let mut ring = Vec::new();
            append_draped_ring(&mut ring, mesh, HALF_CM, x, z, 13.0, 0.2, 0.08, [1.0; 4]);
            for edge in ring.as_chunks::<{ LINE_FLOATS_PER_VERT * 6 }>().0 {
                let end = |i: usize| Vec3::from_slice(&edge[i * LINE_FLOATS_PER_VERT..]);
                let middle = (end(0) + end(2)) * 0.5;
                all += 1;
                buried += usize::from(middle.y < ground.height(middle.x, middle.z));
            }
        }
        assert!(
            buried * 1_000 < all,
            "{buried} of {all} stretches are buried"
        );
    }
}
