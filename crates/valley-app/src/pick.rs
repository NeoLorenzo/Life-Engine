//! People and animals under the pointer, found on their bodies as the last frame drew them.

use std::ops::Range;
use std::sync::LazyLock;

use glam::{Mat4, Vec2, Vec3};

use crate::camera::Camera;
use crate::geometry::MODEL_FLOATS_PER_VERT;
use crate::goods::{Thing, thing_meshes};
use crate::inspect::Found;
use crate::people::{PARTS, Part, part_mesh};

/// How near the pointer has to be to someone too small to hit.
const NEAR_PX: f32 = 22.0;
/// The same for a body that is easily hit.
const CLOSE_PX: f32 = 4.0;
/// No part of a body, nor what it has in hand, is further from the first part.
const BODY_M: f32 = 3.0;

/// The outermost points of every mesh, those of people by `Part` and then the things by slot.
static SHAPES: LazyLock<Vec<Vec<Vec3>>> = LazyLock::new(|| {
    let mut shapes = vec![Vec::new(); PARTS.len()];
    for part in PARTS {
        shapes[part as usize] = outermost(&part_mesh(part).floats);
    }
    shapes.extend(thing_meshes().iter().map(|mesh| outermost(&mesh.floats)));
    shapes
});

/// The vertices furthest out along the 26 ways from the middle of a cube to its faces, edges and
/// corners.
fn outermost(floats: &[f32]) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::new();
    for i in 0..27 {
        let way = Vec3::new((i % 3) as f32, (i / 3 % 3) as f32, (i / 9) as f32) - Vec3::ONE;
        let all = floats.as_chunks::<MODEL_FLOATS_PER_VERT>().0.iter();
        let furthest = all
            .map(|v| Vec3::new(v[0], v[1], v[2]))
            .max_by(|a, b| a.dot(way).total_cmp(&b.dot(way)));
        out.extend(furthest.filter(|p| way != Vec3::ZERO && !out.contains(p)));
    }
    out
}

/// The outline of a set of points, all the way round.
fn hull(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let mut out: Vec<Vec2> = Vec::new();
    let back: Vec<Vec2> = points.iter().rev().copied().collect();
    for side in [points, back] {
        let start = out.len();
        for p in side {
            while out.len() >= start + 2 {
                let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
                if (b - a).perp_dot(p - b) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
    }
    out
}

fn sides(hull: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    (0..hull.len()).map(|i| (hull[i], hull[(i + 1) % hull.len()]))
}

/// How far `p` is from a hull, 0 when it is in it.
fn gap(hull: &[Vec2], p: Vec2) -> f32 {
    if hull.len() > 2 && sides(hull).all(|(a, b)| (b - a).perp_dot(p - a) >= 0.0) {
        return 0.0;
    }
    let to_side = sides(hull).map(|(a, b)| {
        let along = (p - a).dot(b - a) / (b - a).length_squared().max(1e-6);
        p.distance(a.lerp(b, along.clamp(0.0, 1.0)))
    });
    to_side.fold(f32::INFINITY, f32::min)
}

/// From where to where along the way from `a` to `b` one is well inside a hull.
fn within(hull: &[Vec2], a: Vec2, b: Vec2) -> Option<(f32, f32)> {
    let (mut from, mut to) = (0.0_f32, 1.0_f32);
    for (p, q) in sides(hull) {
        let inward = (q - p).perp().normalize_or_zero();
        // So that the same side of two hulls is kept.
        let (at_a, at_b) = (inward.dot(a - p) - 0.2, inward.dot(b - p) - 0.2);
        if at_a < 0.0 && at_b < 0.0 {
            return None;
        }
        let cross = at_a / (at_a - at_b);
        if at_a < 0.0 {
            from = from.max(cross);
        } else if at_b < 0.0 {
            to = to.min(cross);
        }
    }
    (hull.len() > 2 && from < to).then_some((from, to))
}

/// The camera, worked out once for many points.
struct View {
    to_screen: Mat4,
    size: Vec2,
}

impl View {
    fn new(camera: &Camera, size: Vec2) -> Self {
        Self {
            to_screen: camera.view_proj(size.x / size.y.max(1.0)),
            size,
        }
    }

    /// Where a point is in the view and how far in front of the eye.
    fn px(&self, at: Vec3) -> Option<(Vec2, f32)> {
        let clip = self.to_screen * at.extend(1.0);
        if clip.w <= 0.001 || clip.z < 0.0 {
            return None;
        }
        let x = (clip.x / clip.w * 0.5 + 0.5) * self.size.x;
        let y = (0.5 - clip.y / clip.w * 0.5) * self.size.y;
        Some((Vec2::new(x, y), clip.w))
    }

    fn hull(&self, &(shape, at): &(usize, Mat4)) -> Vec<Vec2> {
        let points = SHAPES[shape].iter();
        let all: Option<Vec<Vec2>> = points
            .map(|&p| Some(self.px(at.transform_point3(p))?.0))
            .collect();
        hull(all.unwrap_or_default())
    }
}

/// Somebody found under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub who: Found,
    /// The part of them that was hit.
    pub at: Vec3,
}

/// Everyone and every animal of the last frame, part by part, with all that people had in hand.
#[derive(Debug, Default)]
pub struct Drawn {
    bodies: Vec<(Found, Range<usize>)>,
    parts: Vec<(usize, Mat4)>,
}

impl Drawn {
    pub fn clear(&mut self) {
        self.bodies.clear();
        self.parts.clear();
    }

    pub fn put_part(&mut self, id: usize, part: Part, at: Mat4) {
        self.put(Found::Person(id), part as usize, at);
    }

    pub fn put_thing(&mut self, who: Found, thing: Thing, at: Mat4) {
        self.put(who, PARTS.len() + thing.slot(), at);
    }

    /// The parts of a body come one after the other.
    fn put(&mut self, who: Found, shape: usize, at: Mat4) {
        self.parts.push((shape, at));
        let end = self.parts.len();
        match self.bodies.last_mut() {
            Some((last, parts)) if *last == who => parts.end = end,
            _ => self.bodies.push((who, end - 1..end)),
        }
    }

    fn parts_of(&self, who: Found) -> &[(usize, Mat4)] {
        let body = self.bodies.iter().find(|(w, _)| *w == who);
        body.map_or(&[], |(_, parts)| &self.parts[parts.clone()])
    }

    /// The lowest and the highest that anything of someone reaches.
    pub fn bounds(&self, who: Found) -> Option<(Vec3, Vec3)> {
        let points = self.parts_of(who).iter().flat_map(|&(shape, at)| {
            let points = SHAPES[shape].iter();
            points.map(move |&p| at.transform_point3(p))
        });
        points.fold(None, |all: Option<(Vec3, Vec3)>, p| {
            let (low, high) = all.unwrap_or((p, p));
            Some((low.min(p), high.max(p)))
        })
    }

    /// Who is under the pointer: the one nearest to the eye of those it is on, or else the one it
    /// is closest to, with more room the smaller they look. `seen` tells whether nothing hides a
    /// place.
    pub fn under(
        &self,
        camera: &Camera,
        px: Vec2,
        size: Vec2,
        mut seen: impl FnMut(Vec3) -> bool,
    ) -> Option<Hit> {
        let view = View::new(camera, size);
        let eye = camera.eye();
        let px_at_1m = size.y * 0.5 / (camera.fov_y * 0.5).tan();
        let mut best: Option<((f32, f32), Hit)> = None;
        for (who, parts) in &self.bodies {
            let parts = &self.parts[parts.clone()];
            let first = parts[0].1;
            let Some((mid, far)) = view.px(first.w_axis.truncate()) else {
                continue;
            };
            // People are drawn larger from high up.
            let reach = BODY_M * first.y_axis.length().max(1.0) * px_at_1m / far;
            if mid.distance(px) > reach + NEAR_PX {
                continue;
            }
            let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
            let mut nearest = (f32::INFINITY, f32::INFINITY, Vec3::ZERO);
            for part in parts {
                let hull = view.hull(part);
                for p in &hull {
                    (top, bottom) = (top.min(p.y), bottom.max(p.y));
                }
                let points = SHAPES[part.0].iter().sum::<Vec3>() / SHAPES[part.0].len() as f32;
                let at = part.1.transform_point3(points);
                let (gap, deep) = (gap(&hull, px), at.distance(eye));
                if (gap, deep) < (nearest.0, nearest.1) {
                    nearest = (gap, deep, at);
                }
            }
            let (gap, deep, at) = nearest;
            let margin = (NEAR_PX - (bottom - top) * 0.5).max(CLOSE_PX);
            if gap <= margin && best.is_none_or(|(b, _)| (gap, deep) < b) && seen(at) {
                best = Some(((gap, deep), Hit { who: *who, at }));
            }
        }
        best.map(|(_, hit)| hit)
    }

    /// The outline of someone in the view, as lines from one point to another.
    pub fn rim(&self, who: Found, camera: &Camera, size: Vec2) -> Vec<[Vec2; 2]> {
        let view = View::new(camera, size);
        let hulls: Vec<Vec<Vec2>> = self.parts_of(who).iter().map(|p| view.hull(p)).collect();
        let mut rim = Vec::new();
        for (i, own) in hulls.iter().enumerate() {
            for (a, b) in sides(own) {
                let others = hulls.iter().enumerate().filter(|&(j, _)| j != i);
                let mut hidden: Vec<_> = others.filter_map(|(_, h)| within(h, a, b)).collect();
                hidden.sort_by(|x, y| x.0.total_cmp(&y.0));
                let mut from = 0.0_f32;
                for (start, end) in hidden.into_iter().chain([(1.0, 1.0)]) {
                    if start > from {
                        rim.push([a.lerp(b, from), a.lerp(b, start)]);
                    }
                    from = from.max(end);
                }
            }
        }
        rim
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::people::Tick;
    use crate::plants::PlantsSeen;
    use crate::renderer::{FrameScratch, build_frame_data};
    use crate::settings::RunSettings;
    use crate::snapshot::{
        HistoryCache, LiveSnapshot, StaticWorld, extract_live_snapshot, extract_static_world,
        take_bed,
    };
    use valley_core::engine::create_valley_with_shore;
    use valley_core::tasks::TaskKind;

    pub const SIZE: Vec2 = Vec2::new(1_200.0, 800.0);

    /// Two kilometres with twelve people, 12 m apart on open ground, each busy with something else.
    pub fn valley() -> (StaticWorld, LiveSnapshot) {
        let settings = RunSettings {
            world_km: 2,
            founders: 12,
            ..RunSettings::default()
        };
        let cfg = settings.to_valley_config().expect("valid").skilled();
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        let busy = [
            None,
            Some(TaskKind::Rest),
            Some(TaskKind::Sleep),
            Some(TaskKind::Cook),
            Some(TaskKind::Make),
            Some(TaskKind::Fish),
            Some(TaskKind::Drink),
            Some(TaskKind::Tidy),
            Some(TaskKind::Knap),
            Some(TaskKind::Skins),
            Some(TaskKind::Gather),
        ];
        let mut ground = crate::ground::Ground::new(&world.nav.mesh, half_cm);
        let mid = Vec3::from_array(snap.persons[0].world_pos);
        for (i, p) in snap.persons.iter_mut().enumerate() {
            let (x, z) = (mid.x + (i % 4) as f32 * 12.0, mid.z + (i / 4) as f32 * 12.0);
            p.world_pos = [x, ground.height(x, z), z];
            (p.task, p.plant, p.work, p.route) = (busy.get(i).copied().flatten(), None, None, None);
            (p.roof, p.walking) = (None, false);
        }
        // The last of them is on the back of the first.
        let small = snap.persons.last_mut().expect("someone");
        (small.carried_by, small.height_cm) = (Some(0), 80);
        (world, snap)
    }

    pub fn draw(
        world: &StaticWorld,
        snap: &LiveSnapshot,
        camera: &Camera,
        scratch: &mut FrameScratch,
    ) {
        let minute = snap.minute as f64;
        let tick = Tick {
            dt: 0.0,
            pace: 1.0,
            place: true,
        };
        scratch.move_people(world, snap, minute, true, tick);
        build_frame_data(
            world,
            None,
            Vec::new(),
            snap,
            camera,
            SIZE.x / SIZE.y,
            minute,
            false,
            None,
            1.0,
            false,
            scratch,
        );
    }

    /// The middle of a part's mesh.
    fn middle(part: Part) -> Vec3 {
        let mesh = part_mesh(part);
        let all = mesh.floats.chunks(MODEL_FLOATS_PER_VERT);
        let (low, high) = all.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), v| {
            let v = Vec3::new(v[0], v[1], v[2]);
            (low.min(v), high.max(v))
        });
        (low + high) * 0.5
    }

    #[test]
    fn people_are_picked_on_any_part_of_the_body_in_any_pose_and_at_any_zoom() {
        let (world, snap) = valley();
        let mut scratch = FrameScratch::default();
        let body = [
            Part::Torso,
            Part::Head,
            Part::UpperArm,
            Part::Forearm,
            Part::Thigh,
            Part::Shin,
        ];
        let (mut missed, mut all) = (Vec::new(), 0);
        for p in &snap.persons {
            // They ride on a back, where the two overlap.
            if p.carried_by.is_some() {
                continue;
            }
            for distance in [4.0, 8.0, 20.0, 60.0, 200.0] {
                let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                camera.target = Vec3::from_array(p.world_pos) + Vec3::Y * 0.6;
                (camera.distance, camera.pitch) = (distance, 0.7);
                draw(&world, &snap, &camera, &mut scratch);
                let (who, parts) = (scratch.drawn.bodies.iter())
                    .find(|(who, _)| *who == Found::Person(p.id))
                    .expect("drawn");
                for &(shape, at) in &scratch.drawn.parts[parts.clone()] {
                    let Some(part) = body.into_iter().find(|&b| b as usize == shape) else {
                        continue;
                    };
                    let at = at.transform_point3(middle(part));
                    let Some((px, _)) = camera.project_to_screen(at, SIZE) else {
                        continue;
                    };
                    all += 1;
                    let hit = scratch.drawn.under(&camera, px, SIZE, |_| true);
                    let got = hit.map(|h| h.who);
                    // The first of them carries a child, who may be in front.
                    let child = p.id == snap.persons[0].id && got == Some(Found::Person(11));
                    if got != Some(*who) && !child {
                        missed.push((p.task, distance, part, got));
                    }
                }
            }
        }
        assert!(all > 500, "{all}");
        for m in &missed {
            println!("{m:?}");
        }
        assert!(missed.is_empty(), "missed {} of {all}", missed.len());
    }

    /// Looks at a place from `yaw`, from this far away.
    fn look(world: &StaticWorld, at: Vec3, yaw: f32, distance: f32) -> Camera {
        let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
        (camera.target, camera.yaw) = (at, yaw);
        (camera.distance, camera.pitch) = (distance, 0.5);
        camera
    }

    #[test]
    fn of_two_in_a_line_the_nearer_is_picked_and_a_carried_child_on_its_own_body() {
        let (world, mut snap) = valley();
        let mut scratch = FrameScratch::default();
        // One right behind the other, both standing.
        let [x, y, z] = snap.persons[4].world_pos;
        snap.persons[4].task = None;
        snap.persons[5].task = None;
        snap.persons[5].world_pos = [x, y, z - 0.6];
        let at = Vec3::new(x, y + 1.2, z);
        for (yaw, nearer) in [(0.0, 4), (std::f32::consts::PI, 5)] {
            let mut camera = look(&world, at - Vec3::Z * 0.3, yaw, 6.0);
            camera.pitch = 0.1;
            draw(&world, &snap, &camera, &mut scratch);
            let hit = scratch.drawn.under(&camera, SIZE * 0.5, SIZE, |_| true);
            assert_eq!(
                hit.expect("someone").who,
                Found::Person(snap.persons[nearer].id)
            );
        }
        // The child is on the back of the first, so it is in front from behind.
        let camera = look(
            &world,
            Vec3::from_array(snap.persons[0].world_pos),
            0.0,
            5.0,
        );
        draw(&world, &snap, &camera, &mut scratch);
        let small = Found::Person(snap.persons[11].id);
        let (low, high) = scratch.drawn.bounds(small).expect("drawn");
        let mid = (low + high) * 0.5;
        let own = scratch
            .drawn
            .bounds(Found::Person(snap.persons[0].id))
            .expect("drawn");
        let back = mid - (own.0 + own.1) * 0.5;
        let camera = look(&world, mid, back.x.atan2(back.z), 5.0);
        draw(&world, &snap, &camera, &mut scratch);
        let hit = scratch.drawn.under(&camera, SIZE * 0.5, SIZE, |_| true);
        assert_eq!(hit.map(|h| h.who), Some(small));
    }

    #[test]
    fn hares_and_deer_can_be_pointed_at_near_and_far_and_have_something_to_tell() {
        let (world, snap) = valley();
        let mut scratch = FrameScratch::default();
        let second = snap.minute * 60;
        let place = |p: valley_core::units::PointCm| {
            let at = Vec3::new(p.x.0 as f32, 0.0, p.y.0 as f32) * 0.01;
            let at = at - Vec3::new(world.half_cm, 0.0, world.half_cm) * 0.01;
            let mut ground = crate::ground::Ground::new(&world.nav.mesh, world.half_cm);
            Vec3::new(at.x, ground.height(at.x, at.z), at.z)
        };
        let hares = snap.hares.poses(&world.config, second).take(8);
        let mut all: Vec<_> = hares
            .map(|(h, pose)| (Found::Hare(h.id), place(pose.point)))
            .collect();
        let deer = snap.deer.list.iter().take(8);
        all.extend(deer.map(|d| (Found::Deer(d.id), place(snap.deer.pose(d, second).point))));
        assert!(all.len() > 8, "{}", all.len());
        for &(who, at) in &all {
            for distance in [4.5, 12.0, 60.0] {
                let camera = look(&world, at, 0.4, distance);
                draw(&world, &snap, &camera, &mut scratch);
                let (low, high) = scratch.drawn.bounds(who).expect("drawn");
                let mid = (low + high) * 0.5;
                let (px, _) = camera.project_to_screen(mid, SIZE).expect("in view");
                let hit = scratch
                    .drawn
                    .under(&camera, px, SIZE, |_| true)
                    .expect("hit");
                // Others of a group may stand in front.
                let same = std::mem::discriminant(&hit.who) == std::mem::discriminant(&who);
                assert!(
                    hit.who == who || same && hit.at.distance(mid) < 6.0,
                    "{who:?} {hit:?}"
                );
            }
            let (camps, works) = (&scratch.camps, &scratch.works);
            let scene = crate::inspect::Scene {
                world: &world,
                snap: &snap,
                camps,
                works,
                second: second as f64,
            };
            let facts = scene.facts(who).expect("facts");
            let told: Vec<_> = facts.lines.iter().map(|(what, _)| what.as_str()).collect();
            for what in ["Sex", "Age", "Now"] {
                assert!(told.contains(&what), "{facts:?}");
            }
        }
    }

    #[test]
    fn the_outline_of_a_body_goes_round_it_and_not_through_it() {
        let (world, snap) = valley();
        let mut scratch = FrameScratch::default();
        let who = Found::Person(snap.persons[1].id);
        let at = Vec3::from_array(snap.persons[1].world_pos);
        let camera = look(&world, at, 0.4, 6.0);
        draw(&world, &snap, &camera, &mut scratch);
        let rim = scratch.drawn.rim(who, &camera, SIZE);
        assert!(rim.len() > 12);
        let view = View::new(&camera, SIZE);
        let parts = scratch.drawn.parts_of(who);
        let hulls: Vec<_> = parts.iter().map(|p| view.hull(p)).collect();
        for [a, b] in rim {
            let mid = (a + b) * 0.5;
            // Half a pixel to either side, one of which is outside of everything.
            let side = (b - a).perp().normalize_or_zero() * 0.5;
            let out = |p: Vec2| hulls.iter().all(|h| gap(h, p) > 0.0);
            assert!(a.distance(b) < 0.5 || out(mid + side) || out(mid - side));
        }
    }
}
