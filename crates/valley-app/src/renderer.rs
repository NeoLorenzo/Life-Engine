//! Custom `wgpu` 3D pipeline rendered inside egui via `egui_wgpu::CallbackTrait`.
//!
//! Renders into an offscreen 4x MSAA colour target + `Depth32Float` depth buffer
//! (sized cleanly to the viewport rect), resolves to a single-sample texture, and
//! blits directly into egui's render pass with zero stretching or UI bleed.

use std::collections::BTreeMap;
use std::sync::Arc;

use bytemuck::cast_slice;
use eframe::egui::PaintCallbackInfo;
use eframe::egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::wgpu;
use eframe::wgpu::util::DeviceExt;
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use valley_core::clothes::Garment;
use valley_core::mesh::{GROUND_AREA, GroundMesh, mesh_height, plane_height, triangle_at};
use valley_core::tasks::TaskKind;
use valley_core::terrain::{Terrain, height_at};

use crate::camera::Camera;
use crate::camp::{Camps, YARD_M, plan, right_of};
use crate::camp_care::{GROUND_M, LOG_R, at_the_ground, draw_grounds};
use crate::cape::{self, CAPE_VERTS};
use crate::deer::{DeerView, draw_deer};
use crate::ducks::{beside_the_nest, draw_ducks};
use crate::evening::{LAP_M, RING_M, look, on_lap, seat};
use crate::fibre::{draw_fibre, draw_wound};
use crate::flora;
use crate::geometry::{
    INSTANCE_FLOATS, LINE_FLOATS_PER_VERT, MODEL_FLOATS_PER_VERT, ModelMeshData, SharedMesh,
    TERRAIN_FLOATS_PER_VERT, append_draped_ring, mesh_flame, mesh_hearth, push_instance,
    push_line_segment, terrain_basis,
};
use crate::goods::{THINGS, Thing, bed_lift, draw_camps, draw_roast, thing_meshes};
use crate::graves::{self, Body, draw_graves};
use crate::ground::Ground;
use crate::hares::{HareView, coat, draw_hares};
use crate::hunt::draw_hunt;
use crate::inspect::Found;
use crate::landscape::{COVER_RADIUS_M, Land, ShoreMap, ground_cover};
use crate::people::{
    Act, Animator, Carrying, Figure, Goal, Motion, PARTS, Part, Tick, asleep_at, chop_reach_m,
    ease, half_lying, lie_down, limp, part_mesh, place_parts, pose_for, roast_turn, spell, step_m,
    work_spot,
};
use crate::pick::Drawn;
use crate::plants::{
    PLANT_FLOATS, PlantDraw, PlantKind, PlantView, SHAPE, is_felled, plant_meshes,
};
use crate::season::{
    AtmosphereState, atmosphere_at, bracken_at, group_rgb_f32, visual_hash01, year_fraction,
};
use crate::sets::{self, SetSnap, draw_sets};
use crate::shelter::draw_hut;
use crate::sky_look::{SKY_FLOATS, SkyLook};
use crate::snapshot::{HutSnap, LiveSnapshot, PersonSnap, StaticWorld, by_the_water};
use crate::snow;
use crate::traps::{self, draw_traps};
use crate::work::{Doing, Works};

const MSAA_SAMPLES: u32 = 4;
/// Layout in `SceneUniforms`: 248 floats up to the end of the camps, then the leaves of hazel and bilberry.
/// Where the weather starts in the uniforms, and the breaths after it.
const SKY_AT: usize = 256;
const BREATH_AT: usize = SKY_AT + SKY_FLOATS;
const MAX_BREATHS: usize = 12;
/// The look of bracken after them.
const BRACKEN_AT: usize = BREATH_AT + 4 * MAX_BREATHS;
const UNIFORM_FLOATS: usize = BRACKEN_AT + 4;
/// Below this many degrees breath shows.
const BREATH_SHOWS: f32 = 7.0;
/// How far off the camera sees it, in metres.
const BREATH_SEEN_M: f32 = 40.0;
/// The first flake and the first puff of breath among what falls, and puffs to a breath. The shader
/// knows these numbers too.
const FIRST_FLAKE: u32 = 20_000;
const FIRST_PUFF: u32 = 60_000;
const PUFFS: u32 = 6;
/// Marks a thing that lies under the open sky, for snow to settle on.
const OPEN_SKY: f32 = -1.25;
const MAX_CAMPS: usize = 32;
const SHADOW_MAP_PX: u32 = 4096;
const MESH_COUNT: usize = 3 + PARTS.len() + THINGS;

#[repr(usize)]
#[derive(Clone, Copy)]
enum MeshSlot {
    Hearth = 0,
    Flame = 1,
    Grass = 2,
    /// First of the body parts, in the order of [`PARTS`].
    Person = 3,
    /// First of the things of a camp, by [`Thing::slot`].
    Things = 3 + PARTS.len(),
}

struct GpuMesh {
    vb: wgpu::Buffer,
    corners: wgpu::Buffer,
    corner_count: u32,
}

impl GpuMesh {
    fn new(device: &wgpu::Device, label: &str, mesh: &SharedMesh) -> Self {
        let upload = |contents: &[u8], usage: wgpu::BufferUsages| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        Self {
            vb: upload(cast_slice(&mesh.floats), wgpu::BufferUsages::VERTEX),
            corners: upload(cast_slice(&mesh.corners), wgpu::BufferUsages::INDEX),
            corner_count: mesh.corners.len() as u32,
        }
    }

    fn bind(&self, rpass: &mut wgpu::RenderPass<'_>) {
        rpass.set_vertex_buffer(0, self.vb.slice(..));
        rpass.set_index_buffer(self.corners.slice(..), wgpu::IndexFormat::Uint32);
    }
}

struct OffscreenTargets {
    width: u32,
    height: u32,
    _msaa_color: wgpu::Texture,
    msaa_color_view: wgpu::TextureView,
    _resolve_color: wgpu::Texture,
    resolve_color_view: wgpu::TextureView,
    _depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    blit_bind_group: wgpu::BindGroup,
}

pub struct ValleyGpuState {
    target_format: wgpu::TextureFormat,
    uniform_buf: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    terrain_pipeline: wgpu::RenderPipeline,
    instanced_pipeline: wgpu::RenderPipeline,
    plant_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    instanced_shadow_pipeline: wgpu::RenderPipeline,
    plant_shadow_pipeline: wgpu::RenderPipeline,
    shadow_view: wgpu::TextureView,
    shadow_bind_group: wgpu::BindGroup,
    shore_layout: wgpu::BindGroupLayout,
    shore_bind_group: Option<wgpu::BindGroup>,
    plant_meshes: Vec<GpuMesh>,
    /// Where each plant stands and how it lies, then its shape, which changes.
    plant_vb: Option<[wgpu::Buffer; 2]>,
    line_pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    fall_pipeline: wgpu::RenderPipeline,
    blit_pipeline: wgpu::RenderPipeline,
    blit_layout: wgpu::BindGroupLayout,
    blit_sampler: wgpu::Sampler,
    meshes: Vec<GpuMesh>,
    terrain: Option<GpuMesh>,
    loaded_run_id: u64,
    instance_vb: wgpu::Buffer,
    instance_cap_bytes: u64,
    cape_vb: wgpu::Buffer,
    cape_cap_bytes: u64,
    cape_corners: wgpu::Buffer,
    cape_corner_count: u32,
    line_vb: wgpu::Buffer,
    line_cap_bytes: u64,
    overlay_vb: wgpu::Buffer,
    overlay_cap_bytes: u64,
    offscreen: Option<OffscreenTargets>,
}

/// Reusable CPU staging buffers held across frames to avoid per-frame heap churn.
pub struct FrameScratch {
    buckets: [Vec<f32>; MESH_COUNT],
    instances: Vec<f32>,
    capes: Vec<f32>,
    line_verts: Vec<f32>,
    overlay_verts: Vec<f32>,
    cached_ring_run_id: u64,
    cached_ring_key: Vec<(usize, u32, u32, i32)>,
    cached_ring_verts: Vec<f32>,
    person_pos: Vec<Vec3>,
    person_slot_by_id: Vec<usize>,
    people_run_id: u64,
    animator: Animator,
    /// Whose company each person is in, and their place in it, kept until they leave.
    seats: BTreeMap<usize, (Spot, usize)>,
    /// Where each person at the water stands, for a bank, seat and spell.
    waterside: BTreeMap<usize, (BankKey, Vec3, Vec3)>,
    cover_key: (u64, i32, i32, i32, usize),
    cover: Vec<(MeshSlot, Vec<f32>)>,
    pub camps: Camps,
    /// Tasks on their way, and what they have changed so far.
    pub works: Works,
    /// The things of the camps near `goods_at`, one list per [`Thing::slot`].
    goods: Vec<Vec<f32>>,
    goods_at: Option<(i32, i32)>,
    /// The weather as last drawn, for which run and when.
    sky: Option<(u64, f32, SkyLook)>,
    /// Who can be pointed at, as they were last drawn.
    pub drawn: Drawn,
}

/// Depth of the water at a point, or `None` on land.
pub fn water_depth_m(world: &StaticWorld, x: f32, z: f32) -> Option<f32> {
    Shallows::of(world).depth_m(x, z)
}

impl FrameScratch {
    /// Everyone as last drawn.
    pub fn figures(&self) -> impl Iterator<Item = (usize, &Figure)> {
        self.animator.iter()
    }

    /// Where a person was last drawn, which for someone at work is beside the plant of their place.
    pub fn drawn_pos(&self, id: usize) -> Option<Vec3> {
        let slot = *self.person_slot_by_id.get(id)?;
        self.person_pos.get(slot).copied()
    }

    /// Move everyone on to where the simulation has them. Call once before drawing each frame.
    pub fn move_people(
        &mut self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        display_minute: f64,
        allow_smooth: bool,
        tick: Tick,
    ) {
        if self.people_run_id != world.run_id {
            self.people_run_id = world.run_id;
            self.animator.clear();
            self.seats.clear();
            self.waterside.clear();
        }
        let new = self.camps.update(world, snap);
        let pace = if allow_smooth {
            tick.pace
        } else {
            f32::INFINITY
        };
        let camps = &self.camps;
        if self.works.update(world, snap, camps, display_minute, pace) || new {
            self.goods_at = None;
        }
        let max_id = snap.persons.iter().map(|p| p.id).max().unwrap_or(0);
        self.person_slot_by_id.clear();
        self.person_slot_by_id.resize(max_id + 1, usize::MAX);
        for (i, p) in snap.persons.iter().enumerate() {
            self.person_slot_by_id[p.id] = i;
        }
        let slots = &self.person_slot_by_id;
        self.animator
            .keep(|id| slots.get(id).is_some_and(|&s| s != usize::MAX));

        self.take_seats(world, snap);
        let fires: Vec<Vec3> = self
            .camps
            .fires
            .iter()
            .map(|f| Vec3::new(f.at.x, 0.0, f.at.y))
            .collect();
        let tick = self.animator.begin(tick);
        for person in &snap.persons {
            let mut goal = self.goal(world, snap, person, display_minute, allow_smooth);
            if let (Some(tick), Some(shown)) = (tick, self.animator.get(person.id)) {
                let (from, to) = (plan(shown.pos), plan(goal.pos));
                // Nobody has worked out the way from where they worked to where their path starts.
                if !tick.place && from.distance(to) > step_m(tick) {
                    let next = from + (to - from).clamp_length_max(8.0);
                    goal.trunks.extend(trunks_between(world, from, next));
                }
            }
            self.animator.step(person.id, &goal, tick, &fires);
        }
        for person in &snap.persons {
            let carrier = self.animator.get(person.id).and_then(|f| f.carried_by);
            if let Some(carrier) = carrier {
                self.animator.ride(person.id, carrier);
            }
        }
        self.person_pos.clear();
        for person in &snap.persons {
            let pos = self.animator.get(person.id).map_or(Vec3::ZERO, |f| f.pos);
            let mut y = Shallows::of(world).foot_height_m(pos.x, pos.z);
            if person.route.is_none() && self.on_a_log(person, pos) {
                y += 2.0 * LOG_R;
            }
            self.person_pos.push(Vec3::new(pos.x, y, pos.z));
        }
    }

    /// Everyone sharing a hut, fire or bank gets the lowest free place and keeps it until they go, so
    /// nobody shuffles along when others come and leave.
    fn take_seats(&mut self, world: &StaticWorld, snap: &LiveSnapshot) {
        let mut taken: BTreeMap<Spot, Vec<usize>> = BTreeMap::new();
        let mut new = Vec::new();
        let mut kept = BTreeMap::new();
        for p in &snap.persons {
            let working = p.plant.is_some_and(|i| world.plants.get(i).is_some());
            if p.route.is_some() || p.carried_by.is_some() || working {
                continue;
            }
            let spot = spot_of(p);
            match self.seats.get(&p.id) {
                Some(&(old, seat)) if old == spot => {
                    taken.entry(spot).or_default().push(seat);
                    kept.insert(p.id, (spot, seat));
                }
                _ => new.push((p.id, spot)),
            }
        }
        for (id, spot) in new {
            let used = taken.entry(spot).or_default();
            let seat = (0..).find(|s| !used.contains(s)).unwrap_or(0);
            used.push(seat);
            kept.insert(id, (spot, seat));
        }
        self.seats = kept;
    }

    /// The engine gives one point per place, hut or bank. This spreads people out around it: workers
    /// beside the plant of their place, fishers in the water off their bank, everyone else side by
    /// side.
    fn goal(
        &mut self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        person: &PersonSnap,
        display_minute: f64,
        allow_smooth: bool,
    ) -> Goal {
        let base = Vec3::from_array(person.world_pos);
        let facing = Vec3::new(person.facing_xz[0], 0.0, person.facing_xz[1]).normalize_or(Vec3::Z);
        let height = person.height_cm as f32 * 0.01;
        let shown = self.animator.get(person.id);
        let cycle = shown.map_or(0.0, |f| f.motion.cycle);
        let wet = shown.map_or(0.0, |f| {
            Shallows::of(world).depth_m(f.pos.x, f.pos.z).unwrap_or(0.0)
        });
        let doing = self.works.of(person.id).cloned().unwrap_or(Doing {
            with: person.carrying.clone(),
            plant: person.plant,
            ..Doing::default()
        });
        // Whoever warms up in bed lies under the leaves as sleepers do.
        let in_bed = person.warming && self.camps.bed(person).is_some();
        let mut goal = Goal {
            pos: base,
            facing,
            walking: false,
            task: if in_bed {
                Some(TaskKind::Sleep)
            } else {
                person.task
            },
            with: doing.with,
            carried_by: person.carried_by,
            height: height / 1.7,
            // Wading is slow going.
            ease: 1.0 - (wet / height * 1.6).min(0.6),
            hut: None,
            beat: doing.beat,
            trunks: (doing.trunk.iter())
                .map(|t| Vec3::new(t.x, 0.0, t.y))
                .collect(),
        };
        let on_them = |c: &PersonSnap| c.carried_by == Some(person.id);
        goal.with.child = snap.persons.iter().any(on_them);
        if person.carried_by.is_some() {
            return goal;
        }
        if let Some(lap) = person.on_lap_of.and_then(|id| self.animator.get(id))
            && !lap.motion.moving
        {
            (goal.pos, goal.facing) = on_lap(lap.pos, lap.facing());
            return goal;
        }
        if let Some(route) = &person.route {
            let here = route.sample(display_minute).filter(|_| allow_smooth);
            goal.pos = here.map_or(base, Vec3::from_array);
            goal.facing = route.heading(display_minute).unwrap_or(facing);
            goal.walking = person.walking;
            return goal;
        }
        if person.at_grave {
            let k = self.seats.get(&person.id).map_or(0, |s| s.1);
            if let Some((at, face)) = graves::work_place(&snap.graves, plan(base), k) {
                goal.pos = Vec3::new(at.x, base.y, at.y);
                goal.facing = Vec3::new(face.x, 0.0, face.y);
                return goal;
            }
        }
        if let Some((at, face)) = doing.stand {
            goal.pos = Vec3::new(at.x, base.y, at.y);
            goal.facing = Vec3::new(face.x, 0.0, face.y);
            return goal;
        }
        if let Some(plant) = doing.plant.and_then(|p| world.plants.get(p)) {
            let size = plant.size.max(0.9);
            let reach = match plant.kind {
                PlantKind::Berry => 0.95 * size,
                PlantKind::Hazel => 1.45 * size,
                PlantKind::Tree if person.task == Some(TaskKind::Gather) => 1.5 * size,
                PlantKind::Tree if person.task == Some(TaskKind::Leaves) => 1.35 * size,
                PlantKind::Tree => chop_reach_m(plant.size),
                PlantKind::WoodPile | PlantKind::Stone => 0.6 * size,
                PlantKind::Burdock => 1.05 * size,
                PlantKind::Reedmace => 1.95 * size,
                PlantKind::Acorns => 1.6 * size,
                PlantKind::Mushrooms => 1.0 * size,
                PlantKind::Bracken => 1.5 * size,
            };
            let spell = spell(person.task, cycle);
            (goal.pos, goal.facing) = work_spot(plant.pos, reach, person.id, spell);
            return goal;
        }

        if person.task == Some(TaskKind::Trap)
            && let Some((at, face)) = traps::work_place(&snap.traps, plan(base))
        {
            goal.pos = Vec3::new(at.x, base.y, at.y);
            goal.facing = Vec3::new(face.x, 0.0, face.y);
            return goal;
        }

        let sits = match goal.with.act {
            Act::Weave => Some(sets::beside_the_hazel(base, person.id)),
            Act::AtANest => beside_the_nest(&snap.ducks, base, world.half_cm),
            _ => None,
        };
        if person.task == Some(TaskKind::Tend)
            && let Some((at, face)) = sits
        {
            (goal.pos, goal.facing) = (at, face);
            return goal;
        }

        if person.task == Some(TaskKind::Tend) && goal.with.act == Act::AtTheWater {
            let water = Shallows::of(world);
            let (at, face) = sets::work_place(plan(base), |p| water.depth_m(p.x, p.y));
            goal.pos = Vec3::new(at.x, base.y, at.y);
            goal.facing = Vec3::new(face.x, 0.0, face.y);
            return goal;
        }

        // 0, 1, -1, 2, -2 ... places to the side of whoever is already here.
        let (spot, k) = self.seats.get(&person.id).copied().unwrap_or_default();
        let side = (k.div_ceil(2) as f32) * if k % 2 == 1 { 1.0 } else { -1.0 };
        let across = |way: Vec3| Vec3::Y.cross(way).normalize_or(Vec3::X);
        let asleep = goal.task == Some(TaskKind::Sleep);
        let at_water = by_the_water(person);
        let home = self.camps.home_at(plan(base)).filter(|_| !at_water);
        if let Some(home) = home {
            let flat = |p: Vec2| Vec3::new(p.x, base.y, p.y);
            let way = flat(home.way) - Vec3::Y * base.y;
            goal.facing = way;
            if let Some([(at, face), (mid, open)]) = self.camps.sheltering(person) {
                goal.pos = flat(at);
                goal.facing = flat(face) - Vec3::Y * base.y;
                goal.hut = Some((flat(mid), flat(open) - Vec3::Y * base.y));
            } else if asleep {
                let own = self.camps.home(person.id) == Some(home);
                let bed = if own { self.camps.bed(person) } else { None };
                goal.pos = flat(bed.unwrap_or_else(|| home.bed(k)).mid);
                let roof = if own { self.camps.roof(person) } else { None };
                goal.hut = roof.map(|(mid, open)| (flat(mid), flat(open) - Vec3::Y * base.y));
            } else if let Some(sitting) = goal.with.sitting {
                self.sit_down(&mut goal, flat(home.fire), sitting.place, person.id);
            } else if person.cares {
                (goal.pos, goal.facing) = self.clears(flat(home.fire), person.id, cycle);
            } else if let Some((at, face)) = self.camps.work_place(person, home) {
                goal.pos = flat(at);
                goal.facing = flat(face) - Vec3::Y * base.y;
            } else {
                let seat = home.at + home.way * YARD_M + right_of(home.way) * side * 0.85;
                goal.pos = flat(seat);
            }
            return goal;
        }
        if person.task == Some(TaskKind::Swim) {
            self.bathe(world, person, &mut goal, (base, k, side), height, cycle);
            return goal;
        }
        if at_water {
            let fishing = person.task == Some(TaskKind::Fish);
            let key = (spot, k, fishing, spell(person.task, cycle));
            let (pos, face) = match self.waterside.get(&person.id) {
                Some(&(old, pos, face)) if old == key => (pos, face),
                _ => {
                    let h = visual_hash01((person.id as u32 * 7_919) ^ (key.3 as u32 * 104_729));
                    let depth = match fishing {
                        true => wading_depth_m(height) * (0.85 + 0.25 * h),
                        false => 0.02,
                    };
                    // Room for a spear on either side, and a step along now and then.
                    let apart = if fishing { 1.6 } else { 0.95 };
                    let bank = base + across(facing) * (side * apart + (h - 0.5) * 0.8);
                    let at = wade(&Shallows::of(world), bank, facing, depth);
                    self.waterside.insert(person.id, (key, at.0, at.1));
                    at
                }
            };
            (goal.pos, goal.facing) = (pos, face);
            return goal;
        }
        let hearth = snap
            .groups
            .iter()
            .map(|g| Vec3::from_array(g.flag_pos))
            .find(|f| f.distance_squared(base) < 1.5 * 1.5);
        if let Some(fire) = hearth
            && let Some(sitting) = goal.with.sitting
        {
            self.sit_down(&mut goal, fire, sitting.place, person.id);
            return goal;
        }
        if let Some(fire) = hearth.filter(|_| person.cares) {
            (goal.pos, goal.facing) = self.clears(fire, person.id, cycle);
            return goal;
        }
        if let Some(fire) = hearth {
            let a = k as f32 * 2.4;
            let out = Vec3::new(a.sin(), 0.0, a.cos());
            goal.pos = fire + out * if asleep { 2.5 } else { 1.8 };
            goal.facing = -out;
            return goal;
        }
        goal.pos = base + across(facing) * side * 0.95;
        goal
    }
}

impl FrameScratch {
    /// Whether `person` has come to the log they sit on.
    fn on_a_log(&self, person: &PersonSnap, pos: Vec3) -> bool {
        let sits = person.carrying.sitting.filter(|s| s.on_a_log);
        sits.is_some_and(|_| {
            let mut fires = self.camps.fires.iter();
            fires.any(|f| f.at.distance(plan(pos)) < RING_M + 0.25)
        })
    }

    /// Puts someone who is in the water for fun where they are in it now.
    fn bathe(
        &mut self,
        world: &StaticWorld,
        person: &PersonSnap,
        goal: &mut Goal,
        (base, k, side): (Vec3, usize, f32),
        height: f32,
        cycle: f32,
    ) {
        let water = Shallows::of(world);
        // They stay where they can stand, and those with a child near the edge.
        let swims = height > 1.45 && !goal.with.child;
        let key = (spot_of(person), k, false, usize::MAX);
        let (at, way) = match self.waterside.get(&person.id) {
            Some(&(old, at, way)) if old == key => (at, way),
            _ => {
                let bank = base + Vec3::Y.cross(goal.facing).normalize_or(Vec3::X) * side * 1.4;
                let deep = height * if swims { 0.42 } else { 0.28 };
                let found = wade(&water, bank, goal.facing, deep);
                self.waterside.insert(person.id, (key, found.0, found.1));
                found
            }
        };
        let depth = |p: Vec3| water.depth_m(p.x, p.z);
        let who = (person.id, height, swims);
        let (pos, facing, strokes) = crate::swimming::place(depth, (at, way), who, cycle);
        (goal.pos, goal.facing) = (pos, facing);
        let shown = self.animator.get(person.id).map_or(pos, |f| f.pos);
        let deep_m = depth(shown).unwrap_or(0.0) / goal.height;
        let strokes = strokes && deep_m >= crate::swimming::AFLOAT_M;
        if strokes {
            goal.ease = crate::swimming::SWIMS_MPS / crate::people::STROLL_MPS;
        }
        // What they have on them lies on the bank.
        goal.with = Carrying {
            child: goal.with.child,
            bathes: Some(crate::swimming::Bathes { deep_m, strokes }),
            ..Carrying::default()
        };
    }

    /// Where someone clears the ground round `fire`, outside of all that stands on it.
    fn clears(&self, fire: Vec3, id: usize, cycle: f32) -> (Vec3, Vec3) {
        at_the_ground(fire, id, cycle, |p| self.camps.has_room(p))
    }

    /// Gives someone place `k` round `fire`, looking at whoever talks.
    fn sit_down(&self, goal: &mut Goal, fire: Vec3, k: usize, id: usize) {
        (goal.pos, goal.facing) = seat(fire, k, id);
        if let Some(sitting) = &mut goal.with.sitting
            && let Some(teller) = sitting.teller.and_then(|t| self.animator.get(t))
        {
            sitting.look = look(goal.pos, goal.facing, teller.pos);
        }
    }
}

/// The standing trees whose trunks are in the way from `a` to `b`.
fn trunks_between(world: &StaticWorld, a: Vec2, b: Vec2) -> impl Iterator<Item = Vec3> {
    let (mid, way) = (a.midpoint(b), b - a);
    let near = world.plants.near(mid, way.length() * 0.5 + 1.0);
    near.filter(move |p| {
        let at = plan(p.pos);
        let along = ((at - a).dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
        p.kind == PlantKind::Tree && !is_felled(p.state) && at.distance(a + way * along) < 1.0
    })
    .map(|p| p.pos)
}

/// A place shared by the people at it, to half a metre.
type Spot = (i32, i32);
/// A bank, the place taken there, whether they fish or drink, and how many times they have moved.
type BankKey = (Spot, usize, bool, usize);
fn spot_of(p: &PersonSnap) -> Spot {
    let at = |v: f32| (v * 2.0).round() as i32;
    (at(p.world_pos[0]), at(p.world_pos[2]))
}

/// Just over the knee for a grown-up, below it for a child.
fn wading_depth_m(height: f32) -> f32 {
    height * if height > 1.45 { 0.30 } else { 0.20 }
}

/// The water people can wade in: its surface from the mesh, and the real ground under it, which the
/// mesh flattens along many shores.
struct Shallows<'a> {
    mesh: &'a GroundMesh,
    bed: &'a Terrain,
    half_cm: f32,
}

impl Shallows<'_> {
    fn of(world: &StaticWorld) -> Shallows<'_> {
        Shallows {
            mesh: &world.nav.mesh,
            bed: &world.bed,
            half_cm: world.half_cm,
        }
    }

    /// Depth of the water at a point, or `None` on land.
    fn depth_m(&self, wx: f32, wz: f32) -> Option<f32> {
        let x = (wx * 100.0 + self.half_cm).round() as i32;
        let y = (wz * 100.0 + self.half_cm).round() as i32;
        let t = triangle_at(self.mesh, x, y).filter(|&t| self.mesh.area[t] != GROUND_AREA)?;
        let depth = plane_height(self.mesh, t, x, y, false) - height_at(self.bed, x, y);
        Some(depth.max(0) as f32 * 0.01)
    }

    /// Height of the ground or lake bed under someone's feet, however deep it is.
    fn foot_height_m(&self, wx: f32, wz: f32) -> f32 {
        let deep = self.depth_m(wx, wz).unwrap_or(0.0);
        sample_ground_height_m(self.mesh, self.half_cm, wx, wz) - deep
    }
}

/// Where something set in the water is drawn, along which way, and half its length and width.
pub fn set_plot(world: &StaticWorld, set: &SetSnap) -> (Vec2, Vec2, Vec2) {
    let water = Shallows::of(world);
    sets::plot(set, |p| water.depth_m(p.x, p.y))
}

/// Where someone going in from `bank` stops, and which way they went: the nearest water `want`
/// metres deep, over a bed that is never deeper on the way. On a steep shore that is the edge, and
/// where it stays shallow, the deepest water within reach.
fn wade(water: &Shallows<'_>, bank: Vec3, toward: Vec3, want: f32) -> (Vec3, Vec3) {
    const STEP_M: f32 = 0.1;
    const FAR_M: f32 = 12.0;
    let mut best = (f32::NEG_INFINITY, bank, toward);
    for turn in [0.0, 0.35, -0.35, 0.7, -0.7, 1.05, -1.05] {
        let way = Quat::from_rotation_y(turn) * toward;
        let mut deepest = (f32::NEG_INFINITY, bank);
        let mut out = 0.0;
        while out < FAR_M {
            let p = bank + way * out;
            match water.depth_m(p.x, p.z) {
                Some(d) if d > want => break,
                Some(d) if d > deepest.0 => deepest = (d, p),
                Some(_) => {}
                // Land again on the far side of the water.
                None if deepest.0 > f32::NEG_INFINITY => break,
                None => deepest.1 = p,
            }
            if deepest.0 >= want - 0.03 {
                break;
            }
            out += STEP_M;
        }
        // Reaching the depth counts most, then the shortest way there.
        let score = deepest.0.min(want - 0.03) * 100.0 - (deepest.1 - bank).length();
        if score > best.0 {
            best = (score, deepest.1, way);
        }
    }
    (best.1, best.2)
}

impl Default for FrameScratch {
    fn default() -> Self {
        Self {
            buckets: std::array::from_fn(|_| Vec::new()),
            instances: Vec::with_capacity(8192 * INSTANCE_FLOATS),
            capes: Vec::new(),
            line_verts: Vec::with_capacity(2048 * LINE_FLOATS_PER_VERT),
            overlay_verts: Vec::with_capacity(4096 * LINE_FLOATS_PER_VERT),
            cached_ring_run_id: 0,
            cached_ring_key: Vec::new(),
            cached_ring_verts: Vec::new(),
            camps: Camps::default(),
            works: Works::default(),
            goods: vec![Vec::new(); THINGS],
            goods_at: None,
            drawn: Drawn::default(),
            person_pos: Vec::new(),
            person_slot_by_id: Vec::new(),
            people_run_id: 0,
            animator: Animator::default(),
            seats: BTreeMap::new(),
            waterside: BTreeMap::new(),
            cover_key: (0, 0, 0, 0, 0),
            cover: Vec::new(),
            sky: None,
        }
    }
}

/// Static buffers sent to the GPU once per run.
pub struct Scenery {
    pub terrain: Arc<Land>,
    pub plants: Vec<f32>,
}

/// CPU-prepared frame payload handed to `ValleySceneCallback`.
pub struct FrameDrawData {
    pub run_id: u64,
    pub scenery: Option<Scenery>,
    pub uniforms: [f32; UNIFORM_FLOATS],
    pub clear_color: [f64; 3],
    pub instances: Vec<f32>,
    pub mesh_ranges: [(u32, u32); MESH_COUNT], // (first_instance, count)
    /// Capes as they hang on those near the eye, one after the other, and the instance that leaves
    /// them where they are.
    capes: Vec<f32>,
    capes_at: u32,
    pub line_verts: Vec<f32>,
    pub line_vert_count: u32,
    pub overlay_verts: Vec<f32>,
    pub overlay_vert_count: u32,
    /// Plants whose state changed: instance and its new contents.
    pub plant_writes: Vec<(u32, Vec<[f32; 4]>)>,
    plant_draws: Vec<PlantDraw>,
    plant_shadow_draws: Vec<PlantDraw>,
    cast_shadows: bool,
    /// Drops of rain and flakes of snow to draw.
    falling: [u32; 2],
    breaths: u32,
}

impl ValleyGpuState {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("valley-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("valley.wgsl").into()),
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("valley-uniforms"),
            size: (UNIFORM_FLOATS * std::mem::size_of::<f32>()) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("valley-uniform-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("valley-uniform-bg"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });

        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("valley-shadow-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let shadow_view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("valley-shadow-map"),
                size: wgpu::Extent3d {
                    width: SHADOW_MAP_PX,
                    height: SHADOW_MAP_PX,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("valley-shadow-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("valley-shadow-bg"),
            layout: &shadow_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });

        let scene_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("valley-scene-layout"),
            bind_group_layouts: &[Some(&uniform_layout), Some(&shadow_layout)],
            immediate_size: 0,
        });
        let shore_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("valley-shore-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let terrain_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("valley-terrain-layout"),
            bind_group_layouts: &[
                Some(&uniform_layout),
                Some(&shadow_layout),
                Some(&shore_layout),
            ],
            immediate_size: 0,
        });
        let shadow_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("valley-shadow-pass-layout"),
            bind_group_layouts: &[Some(&uniform_layout)],
            immediate_size: 0,
        });

        let model_vert_layout = wgpu::VertexBufferLayout {
            array_stride: (MODEL_FLOATS_PER_VERT * 4) as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 12,
                    shader_location: 1,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 24,
                    shader_location: 2,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32,
                    offset: 36,
                    shader_location: 3,
                },
            ],
        };

        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: (INSTANCE_FLOATS * 4) as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 4,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 16,
                    shader_location: 5,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 32,
                    shader_location: 6,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 48,
                    shader_location: 7,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 64,
                    shader_location: 8,
                },
            ],
        };

        let terrain_vert_layout = wgpu::VertexBufferLayout {
            array_stride: (TERRAIN_FLOATS_PER_VERT * 4) as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: model_vert_layout.attributes,
        };

        let line_vert_layout = wgpu::VertexBufferLayout {
            array_stride: (LINE_FLOATS_PER_VERT * 4) as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 12,
                    shader_location: 1,
                },
            ],
        };

        let depth_stencil = Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        });

        let terrain_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("valley-terrain-pipeline"),
            layout: Some(&terrain_pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_terrain"),
                buffers: &[Some(terrain_vert_layout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_terrain"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: depth_stencil.clone(),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLES,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let plant_layout = wgpu::VertexBufferLayout {
            array_stride: ((PLANT_FLOATS - SHAPE.len()) * 4) as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 4,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Uint32x4,
                    offset: 16,
                    shader_location: 6,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Uint32x4,
                    offset: 32,
                    shader_location: 7,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Uint32,
                    offset: 48,
                    shader_location: 8,
                },
            ],
        };
        let shape_layout = wgpu::VertexBufferLayout {
            array_stride: (SHAPE.len() * 4) as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 0,
                shader_location: 5,
            }],
        };
        // Solid geometry drawn into the scene, two-sided because leaves and blades are single sheets.
        let solid_pipeline =
            |label: &str, vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&scene_pipe_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vs),
                        buffers,
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fs),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: target_format,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: depth_stencil.clone(),
                    multisample: wgpu::MultisampleState {
                        count: MSAA_SAMPLES,
                        mask: !0,
                        alpha_to_coverage_enabled: false,
                    },
                    multiview_mask: None,
                    cache: None,
                })
            };
        let model_buffers = [Some(model_vert_layout.clone()), Some(instance_layout)];
        let plant_buffers = [
            Some(model_vert_layout),
            Some(plant_layout),
            Some(shape_layout),
        ];
        let instanced_pipeline = solid_pipeline(
            "valley-instanced-pipeline",
            "vs_instanced",
            "fs_instanced",
            &model_buffers,
        );
        let plant_pipeline = solid_pipeline(
            "valley-plant-pipeline",
            "vs_plant",
            "fs_instanced",
            &plant_buffers,
        );
        let sky_pipeline = solid_pipeline("valley-sky-pipeline", "vs_sky", "fs_sky", &[]);

        let shadow_pipeline =
            |label: &str, vs: &str, buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&shadow_pipe_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vs),
                        buffers,
                        compilation_options: Default::default(),
                    },
                    fragment: None,
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: Some(wgpu::DepthStencilState {
                        bias: wgpu::DepthBiasState {
                            constant: 2,
                            slope_scale: 1.5,
                            clamp: 0.0,
                        },
                        ..depth_stencil.clone().expect("depth is on")
                    }),
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let instanced_shadow_pipeline = shadow_pipeline(
            "valley-instanced-shadow-pipeline",
            "vs_instanced_shadow",
            &model_buffers,
        );
        let plant_shadow_pipeline = shadow_pipeline(
            "valley-plant-shadow-pipeline",
            "vs_plant_shadow",
            &plant_buffers,
        );

        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("valley-line-pipeline"),
            layout: Some(&scene_pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_line"),
                buffers: &[Some(line_vert_layout.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLES,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let overlay_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("valley-overlay-pipeline"),
            layout: Some(&scene_pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_line"),
                buffers: &[Some(line_vert_layout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: -2,
                    slope_scale: -1.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLES,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        // Rain, snow and breath: made in the shader, seen through, behind whatever is nearer.
        let fall_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("valley-fall-pipeline"),
            layout: Some(&scene_pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fall"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_fall"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_write_enabled: Some(false),
                ..depth_stencil.clone().expect("depth is on")
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLES,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("valley-blit-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let blit_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("valley-blit-pipe-layout"),
            bind_group_layouts: &[Some(&blit_layout)],
            immediate_size: 0,
        });

        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("valley-blit-pipeline"),
            layout: Some(&blit_pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_blit"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_blit"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let blit_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("valley-blit-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let upload = |label: &str, data: ModelMeshData| -> GpuMesh {
            GpuMesh::new(device, label, &SharedMesh::new(&data.floats))
        };

        let mut models = vec![
            ("mesh-hearth", mesh_hearth()),
            ("mesh-flame", mesh_flame()),
            ("mesh-grass", flora::grass_tuft()),
        ];
        models.extend(PARTS.map(|p| ("mesh-body-part", part_mesh(p))));
        models.extend(thing_meshes().into_iter().map(|m| ("mesh-thing", m)));
        let meshes: Vec<GpuMesh> = models.into_iter().map(|(l, d)| upload(l, d)).collect();
        assert_eq!(meshes.len(), MESH_COUNT);
        let plant_meshes = plant_meshes()
            .into_iter()
            .map(|d| upload("mesh-plant", d))
            .collect();

        let init_inst_bytes = 512 * 1024;
        let instance_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("valley-instances"),
            size: init_inst_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let init_cape_bytes = 64 * 1024;
        let cape_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("valley-capes"),
            size: init_cape_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let corners = cape::corners();
        let cape_corners = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("valley-cape-corners"),
            contents: cast_slice(&corners),
            usage: wgpu::BufferUsages::INDEX,
        });

        let init_line_bytes = 64 * 1024;
        let line_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("valley-lines"),
            size: init_line_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let init_overlay_bytes = 128 * 1024;
        let overlay_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("valley-overlays"),
            size: init_overlay_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            target_format,
            uniform_buf,
            uniform_bind_group,
            terrain_pipeline,
            instanced_pipeline,
            plant_pipeline,
            sky_pipeline,
            instanced_shadow_pipeline,
            plant_shadow_pipeline,
            shadow_view,
            shadow_bind_group,
            shore_layout,
            shore_bind_group: None,
            plant_meshes,
            plant_vb: None,
            line_pipeline,
            overlay_pipeline,
            fall_pipeline,
            blit_pipeline,
            blit_layout,
            blit_sampler,
            meshes,
            terrain: None,
            loaded_run_id: 0,
            instance_vb,
            instance_cap_bytes: init_inst_bytes,
            cape_vb,
            cape_cap_bytes: init_cape_bytes,
            cape_corners,
            cape_corner_count: corners.len() as u32,
            line_vb,
            line_cap_bytes: init_line_bytes,
            overlay_vb,
            overlay_cap_bytes: init_overlay_bytes,
            offscreen: None,
        }
    }

    fn upload_shore(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shore: &ShoreMap,
    ) -> wgpu::BindGroup {
        let map = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("valley-shore-map"),
                size: wgpu::Extent3d {
                    width: shore.side,
                    height: shore.side,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rg8Snorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            Default::default(),
            cast_slice(&shore.spots),
        );
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("valley-shore-bg"),
            layout: &self.shore_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &map.create_view(&Default::default()),
                    ),
                },
                // Smooth between spots and level past the edge, as for the final picture.
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.blit_sampler),
                },
            ],
        })
    }

    fn ensure_offscreen(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self
            .offscreen
            .as_ref()
            .is_some_and(|o| o.width == w && o.height == h)
        {
            return;
        }
        let msaa_color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("valley-msaa-color"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: MSAA_SAMPLES,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let msaa_color_view = msaa_color.create_view(&Default::default());

        let resolve_color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("valley-resolve-color"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let resolve_color_view = resolve_color.create_view(&Default::default());

        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("valley-depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: MSAA_SAMPLES,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth.create_view(&Default::default());

        let blit_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("valley-blit-bg"),
            layout: &self.blit_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&resolve_color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.blit_sampler),
                },
            ],
        });

        self.offscreen = Some(OffscreenTargets {
            width: w,
            height: h,
            _msaa_color: msaa_color,
            msaa_color_view,
            _resolve_color: resolve_color,
            resolve_color_view,
            _depth: depth,
            depth_view,
            blit_bind_group,
        });
    }
}

/// Wrapper callback carrying viewport pixel dimensions so `prepare` resizes & renders the
/// offscreen 4x MSAA + `Depth32Float` pass right onto `egui_encoder` before egui draws.
pub struct SizedValleyCallback {
    pub width_px: u32,
    pub height_px: u32,
    pub data: Arc<FrameDrawData>,
}

impl SizedValleyCallback {
    fn draw_models(&self, gpu: &ValleyGpuState, rpass: &mut wgpu::RenderPass<'_>) {
        rpass.set_vertex_buffer(1, gpu.instance_vb.slice(..));
        for (mesh, &(first, count)) in gpu.meshes.iter().zip(&self.data.mesh_ranges) {
            if count > 0 {
                mesh.bind(rpass);
                rpass.draw_indexed(0..mesh.corner_count, 0, first..first + count);
            }
        }
        let capes = self.data.capes.len() / (CAPE_VERTS * MODEL_FLOATS_PER_VERT);
        if capes > 0 {
            rpass.set_vertex_buffer(0, gpu.cape_vb.slice(..));
            rpass.set_index_buffer(gpu.cape_corners.slice(..), wgpu::IndexFormat::Uint32);
            let at = self.data.capes_at;
            for i in 0..capes {
                rpass.draw_indexed(
                    0..gpu.cape_corner_count,
                    (i * CAPE_VERTS) as i32,
                    at..at + 1,
                );
            }
        }
    }
}

fn draw_plants(gpu: &ValleyGpuState, rpass: &mut wgpu::RenderPass<'_>, draws: &[PlantDraw]) {
    let Some(vb) = &gpu.plant_vb else {
        return;
    };
    rpass.set_vertex_buffer(1, vb[0].slice(..));
    rpass.set_vertex_buffer(2, vb[1].slice(..));
    let mut bound = usize::MAX;
    for d in draws {
        let mesh = &gpu.plant_meshes[d.mesh];
        if bound != d.mesh {
            mesh.bind(rpass);
            bound = d.mesh;
        }
        rpass.draw_indexed(0..mesh.corner_count, 0, d.first..d.first + d.count);
    }
}

impl CallbackTrait for SizedValleyCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(gpu) = callback_resources.get_mut::<ValleyGpuState>() else {
            return Vec::new();
        };

        gpu.ensure_offscreen(device, self.width_px, self.height_px);

        if gpu.loaded_run_id != self.data.run_id
            && let Some(scenery) = &self.data.scenery
        {
            let upload = |label: &str, floats: &[f32]| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents: cast_slice(floats),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                })
            };
            gpu.terrain = Some(GpuMesh::new(
                device,
                "valley-terrain",
                &scenery.terrain.mesh,
            ));
            gpu.shore_bind_group = Some(gpu.upload_shore(device, queue, &scenery.terrain.shore));
            let plants = scenery.plants.as_chunks::<PLANT_FLOATS>().0;
            gpu.plant_vb = (!plants.is_empty()).then(|| {
                let mut places = Vec::with_capacity(plants.len() * (PLANT_FLOATS - SHAPE.len()));
                let mut shapes = Vec::with_capacity(plants.len() * SHAPE.len());
                for plant in plants {
                    places.extend_from_slice(&plant[..SHAPE.start]);
                    places.extend_from_slice(&plant[SHAPE.end..]);
                    shapes.extend_from_slice(&plant[SHAPE]);
                }
                [
                    upload("valley-plant-vb", &places),
                    upload("valley-plant-shape-vb", &shapes),
                ]
            });
            gpu.loaded_run_id = self.data.run_id;
        }

        if let Some([_, shapes]) = &gpu.plant_vb {
            for (slot, run) in &self.data.plant_writes {
                let at = *slot as usize * SHAPE.len() * 4;
                queue.write_buffer(shapes, at as u64, cast_slice(run));
            }
        }

        queue.write_buffer(&gpu.uniform_buf, 0, cast_slice(&self.data.uniforms));

        let inst_bytes: &[u8] = cast_slice(&self.data.instances);
        if !inst_bytes.is_empty() {
            if inst_bytes.len() as u64 > gpu.instance_cap_bytes {
                let new_cap = (inst_bytes.len() as u64).next_power_of_two().max(64 * 1024);
                gpu.instance_vb = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("valley-instances"),
                    size: new_cap,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.instance_cap_bytes = new_cap;
            }
            queue.write_buffer(&gpu.instance_vb, 0, inst_bytes);
        }

        let cape_bytes: &[u8] = cast_slice(&self.data.capes);
        if !cape_bytes.is_empty() {
            if cape_bytes.len() as u64 > gpu.cape_cap_bytes {
                let new_cap = (cape_bytes.len() as u64).next_power_of_two();
                gpu.cape_vb = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("valley-capes"),
                    size: new_cap,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.cape_cap_bytes = new_cap;
            }
            queue.write_buffer(&gpu.cape_vb, 0, cape_bytes);
        }

        let line_bytes: &[u8] = cast_slice(&self.data.line_verts);
        if !line_bytes.is_empty() {
            if line_bytes.len() as u64 > gpu.line_cap_bytes {
                let new_cap = (line_bytes.len() as u64).next_power_of_two().max(64 * 1024);
                gpu.line_vb = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("valley-lines"),
                    size: new_cap,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.line_cap_bytes = new_cap;
            }
            queue.write_buffer(&gpu.line_vb, 0, line_bytes);
        }

        let overlay_bytes: &[u8] = cast_slice(&self.data.overlay_verts);
        if !overlay_bytes.is_empty() {
            if overlay_bytes.len() as u64 > gpu.overlay_cap_bytes {
                let new_cap = (overlay_bytes.len() as u64)
                    .next_power_of_two()
                    .max(128 * 1024);
                gpu.overlay_vb = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("valley-overlays"),
                    size: new_cap,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                gpu.overlay_cap_bytes = new_cap;
            }
            queue.write_buffer(&gpu.overlay_vb, 0, overlay_bytes);
        }

        let Some(offscreen) = &gpu.offscreen else {
            return Vec::new();
        };

        let clear = wgpu::Color {
            r: self.data.clear_color[0],
            g: self.data.clear_color[1],
            b: self.data.clear_color[2],
            a: 1.0,
        };

        {
            let mut rpass = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("valley-shadow-pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &gpu.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if self.data.cast_shadows {
                rpass.set_bind_group(0, &gpu.uniform_bind_group, &[]);
                rpass.set_pipeline(&gpu.instanced_shadow_pipeline);
                self.draw_models(gpu, &mut rpass);
                rpass.set_pipeline(&gpu.plant_shadow_pipeline);
                draw_plants(gpu, &mut rpass, &self.data.plant_shadow_draws);
            }
        }

        {
            let mut rpass = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("valley-3d-offscreen-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &offscreen.msaa_color_view,
                    depth_slice: None,
                    resolve_target: Some(&offscreen.resolve_color_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &offscreen.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            rpass.set_bind_group(0, &gpu.uniform_bind_group, &[]);
            rpass.set_bind_group(1, &gpu.shadow_bind_group, &[]);

            if let Some(terrain) = &gpu.terrain
                && let Some(shore) = &gpu.shore_bind_group
                && terrain.corner_count > 0
            {
                rpass.set_pipeline(&gpu.terrain_pipeline);
                rpass.set_bind_group(2, shore, &[]);
                terrain.bind(&mut rpass);
                rpass.draw_indexed(0..terrain.corner_count, 0, 0..1);
            }

            rpass.set_pipeline(&gpu.instanced_pipeline);
            self.draw_models(gpu, &mut rpass);
            rpass.set_pipeline(&gpu.plant_pipeline);
            draw_plants(gpu, &mut rpass, &self.data.plant_draws);

            // Last of the solids, so that only open sky is shaded.
            rpass.set_pipeline(&gpu.sky_pipeline);
            rpass.draw(0..3, 0..1);

            if self.data.overlay_vert_count >= 3 {
                rpass.set_pipeline(&gpu.overlay_pipeline);
                rpass.set_vertex_buffer(0, gpu.overlay_vb.slice(..));
                rpass.draw(0..self.data.overlay_vert_count, 0..1);
            }

            if self.data.line_vert_count >= 2 {
                rpass.set_pipeline(&gpu.line_pipeline);
                rpass.set_vertex_buffer(0, gpu.line_vb.slice(..));
                rpass.draw(0..self.data.line_vert_count, 0..1);
            }

            let [drops, flakes] = self.data.falling;
            let breaths = self.data.breaths * PUFFS;
            if drops + flakes + breaths > 0 {
                rpass.set_pipeline(&gpu.fall_pipeline);
                rpass.draw(0..6, 0..drops);
                rpass.draw(0..6, FIRST_FLAKE..FIRST_FLAKE + flakes);
                rpass.draw(0..6, FIRST_PUFF..FIRST_PUFF + breaths);
            }
        }

        Vec::new()
    }

    fn paint(
        &self,
        info: PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(gpu) = callback_resources.get::<ValleyGpuState>() else {
            return;
        };
        let Some(offscreen) = &gpu.offscreen else {
            return;
        };
        let vp = info.viewport_in_pixels();
        if vp.width_px <= 0 || vp.height_px <= 0 {
            return;
        }
        render_pass.set_pipeline(&gpu.blit_pipeline);
        render_pass.set_bind_group(0, &offscreen.blit_bind_group, &[]);
        render_pass.draw(0..3, 0..1);
    }
}

/// Build an interpolated world position for a living person at `display_minute`.
pub fn interpolated_person_pos(
    person: &PersonSnap,
    all_persons: &[PersonSnap],
    display_minute: f64,
    allow_smooth: bool,
) -> Vec3 {
    if let Some(carrier_id) = person.carried_by
        && let Some(carrier) = all_persons.iter().find(|p| p.id == carrier_id)
    {
        let cpos = if allow_smooth
            && let Some(r) = &carrier.route
            && let Some(pt) = r.sample(display_minute)
        {
            Vec3::from_array(pt)
        } else {
            Vec3::from_array(carrier.world_pos)
        };
        // Position carried child snugly on the carrier's side/hip.
        return cpos + Vec3::new(0.45, 0.52, -0.22);
    }
    if allow_smooth
        && let Some(r) = &person.route
        && let Some(pt) = r.sample(display_minute)
    {
        return Vec3::from_array(pt);
    }
    Vec3::from_array(person.world_pos)
}

#[inline]
fn sample_ground_height_m(mesh: &GroundMesh, half_cm: f32, wx: f32, wz: f32) -> f32 {
    let x_cm = (wx * 100.0 + half_cm).round() as i32;
    let y_cm = (wz * 100.0 + half_cm).round() as i32;
    mesh_height(mesh, x_cm, y_cm) as f32 * 0.01
}

/// Build the complete per-frame GPU uniform + instance + draped overlay + line payload.
/// Reuses `scratch` buffers across frames so steady-state rendering avoids heap churn.
#[allow(clippy::too_many_arguments)]
pub fn build_frame_data(
    world: &StaticWorld,
    scenery: Option<Scenery>,
    plant_writes: Vec<(u32, Vec<[f32; 4]>)>,
    snap: &LiveSnapshot,
    camera: &Camera,
    aspect: f32,
    display_minute: f64,
    fast_mode: bool,
    followed_id: Option<usize>,
    scene_sec: f32,
    target_is_srgb: bool,
    scratch: &mut FrameScratch,
) -> FrameDrawData {
    let sky = match scratch.sky {
        Some((run, then, shown)) if run == world.run_id && scene_sec > then => {
            shown.eased(&snap.sky, scene_sec - then)
        }
        _ => snap.sky,
    };
    scratch.sky = Some((world.run_id, scene_sec, sky));
    let mut atmo = atmosphere_at(world.sky, display_minute);
    sky.dim(&mut atmo);
    let vp = camera.view_proj(aspect);
    let eye = camera.eye();
    let sun_dir = atmo.sun.direction_world();

    // Collect up to 8 closest lit campfires for warm local night glow.
    let mut ground = Ground::new(&world.nav.mesh, world.half_cm);
    let mut fires: Vec<(f32, Vec3, f32)> = scratch
        .camps
        .fires
        .iter()
        .filter(|f| f.lit)
        .map(|f| {
            let p = Vec3::new(f.at.x, ground.height(f.at.x, f.at.y) + 0.55, f.at.y);
            let flicker = 0.92 + 0.16 * (scene_sec * 6.0 + f.at.x * 1.7).sin();
            (p.distance_squared(eye), p, flicker)
        })
        .collect();
    fires.sort_by(|a, b| a.0.total_cmp(&b.0));
    fires.truncate(8);

    let mut uniforms = [0.0_f32; UNIFORM_FLOATS];
    uniforms[0..16].copy_from_slice(&vp.to_cols_array());
    uniforms[16..20].copy_from_slice(&[eye.x, eye.y, eye.z, scene_sec]);
    uniforms[20..24].copy_from_slice(&[sun_dir.x, sun_dir.y, sun_dir.z, atmo.sun_intensity]);
    let fog_density = 0.000050 + 0.000060 * (1.0 - atmo.sun.light) + sky.haze();
    uniforms[24..28].copy_from_slice(&[
        atmo.sun_color[0],
        atmo.sun_color[1],
        atmo.sun_color[2],
        fog_density,
    ]);
    let encode_srgb = if target_is_srgb { 0.0 } else { 1.0 };
    uniforms[28..32].copy_from_slice(&[
        atmo.sky_color[0],
        atmo.sky_color[1],
        atmo.sky_color[2],
        encode_srgb,
    ]);
    uniforms[32..36].copy_from_slice(&[
        atmo.ambient_sky[0],
        atmo.ambient_sky[1],
        atmo.ambient_sky[2],
        1.0,
    ]);
    uniforms[36..40].copy_from_slice(&[
        atmo.ambient_ground[0],
        atmo.ambient_ground[1],
        atmo.ambient_ground[2],
        atmo.sun.light,
    ]);
    uniforms[40..44].copy_from_slice(&[
        atmo.grass_tint[0],
        atmo.grass_tint[1],
        atmo.grass_tint[2],
        fires.len() as f32,
    ]);
    let fire_boost = if atmo.sun.light < 0.5 { 2.45 } else { 1.15 };
    for (i, &(_, pos, inten)) in fires.iter().enumerate() {
        let base = 44 + i * 4;
        uniforms[base..base + 4].copy_from_slice(&[pos.x, pos.y, pos.z, fire_boost * inten]);
    }

    let light = SunCamera::new(sun_dir, camera);
    uniforms[76..92].copy_from_slice(&light.view_proj.to_cols_array());
    uniforms[92..108].copy_from_slice(&vp.inverse().to_cols_array());
    let look = camera.target;
    uniforms[108..112].copy_from_slice(&[look.x, look.y, look.z, camera.distance]);
    let leaf = atmo.birch;
    uniforms[112..116].copy_from_slice(&[leaf.color[0], leaf.color[1], leaf.color[2], leaf.cover]);
    // The nearest, should there be too many.
    let mut grounds: Vec<_> = snap.grounds.iter().filter(|g| g.bare > 0.02).collect();
    grounds.sort_by(|a, b| {
        plan(eye)
            .distance(a.at)
            .total_cmp(&plan(eye).distance(b.at))
    });
    let camps = grounds.len().min(MAX_CAMPS);
    uniforms[116..120].copy_from_slice(&[
        camps as f32,
        light.strength,
        light.texel_m,
        world.valley_size_m * 0.5,
    ]);
    for (i, g) in grounds.iter().take(MAX_CAMPS).enumerate() {
        let base = 120 + i * 4;
        uniforms[base..base + 4].copy_from_slice(&[g.at.x, g.bare, g.at.y, GROUND_M]);
    }

    for (base, leaf, ripe) in [
        (248, atmo.hazel, snap.hazel_in_season),
        (252, atmo.bilberry, snap.berries_in_season),
    ] {
        let [r, g, b] = leaf.color;
        uniforms[base..base + 4].copy_from_slice(&[r, g, b, f32::from(u8::from(ripe))]);
    }

    uniforms[SKY_AT..BREATH_AT].copy_from_slice(&sky.uniforms());
    uniforms[BRACKEN_AT..].copy_from_slice(&bracken_at(&world.config, snap.minute));

    let (plant_draws, plant_shadow_draws) = world.plants.draws(&PlantView {
        eye,
        frustum: frustum_planes(vp),
        shade: (light.strength > 0.0).then_some((look, light.radius)),
    });

    // Clear reusable buckets while keeping allocated capacity across frames.
    for b in &mut scratch.buckets {
        b.clear();
    }
    scratch.drawn.clear();
    scratch.instances.clear();
    scratch.capes.clear();
    scratch.line_verts.clear();
    scratch.overlay_verts.clear();

    let mut breaths = 0;
    let target = camera.target;
    if camera.distance < COVER_RADIUS_M * 2.0 {
        scratch.refresh_cover(world, snap, target, &atmo);
        let FrameScratch { buckets, cover, .. } = scratch;
        for (slot, floats) in cover {
            buckets[*slot as usize].extend_from_slice(floats);
        }
    }

    // Group campfires (real-metre ~0.84 m stone ring + ~0.55 m flame) and cached draped rings.
    let mesh = &world.nav.mesh;
    let ring_width_m = (0.14 + camera.distance * 0.0018).clamp(0.14, 2.2);
    let ring_width_q = (ring_width_m * 20.0).round() as i32;
    let mut ring_key_matches = scratch.cached_ring_run_id == world.run_id
        && scratch.cached_ring_key.len() == snap.groups.len();
    if ring_key_matches {
        for (i, g) in snap.groups.iter().enumerate() {
            let r_cm = (camp_ring_radius_m(g, snap) * 100.0).round() as u32;
            let key = (g.id, r_cm, g.living_members as u32, ring_width_q);
            if scratch.cached_ring_key[i] != key {
                ring_key_matches = false;
                break;
            }
        }
    }
    if !ring_key_matches {
        scratch.cached_ring_run_id = world.run_id;
        scratch.cached_ring_key.clear();
        scratch.cached_ring_verts.clear();
        for g in &snap.groups {
            let radius_m = camp_ring_radius_m(g, snap);
            let r_cm = (radius_m * 100.0).round() as u32;
            scratch
                .cached_ring_key
                .push((g.id, r_cm, g.living_members as u32, ring_width_q));
            let col = group_rgb_f32(Some(g.id));
            append_draped_ring(
                &mut scratch.cached_ring_verts,
                mesh,
                world.half_cm,
                g.flag_pos[0],
                g.flag_pos[2],
                radius_m,
                ring_width_m,
                0.08,
                [col[0], col[1], col[2], 0.58],
            );
        }
    }
    scratch
        .overlay_verts
        .extend_from_slice(&scratch.cached_ring_verts);

    for f in &scratch.camps.fires {
        push_instance(
            &mut scratch.buckets[MeshSlot::Hearth as usize],
            ground.lay(f.at.x, f.at.y, 0.45),
            [1.0; 3],
            0.0,
        );
        if f.lit {
            let flame_s = 0.85 + (f.wood_kg.clamp(0, 60) as f32 / 60.0) * 0.50;
            let p = Vec3::new(f.at.x, ground.height(f.at.x, f.at.y), f.at.y);
            push_instance(
                &mut scratch.buckets[MeshSlot::Flame as usize],
                Mat4::from_scale_rotation_translation(Vec3::splat(flame_s), Quat::IDENTITY, p),
                [1.0, 1.0, 1.0],
                0.0,
            );
        }
    }

    scratch.refresh_goods(world, snap, eye, &mut ground);
    for (slot, floats) in scratch.goods.iter().enumerate() {
        scratch.buckets[MeshSlot::Things as usize + slot].extend_from_slice(floats);
    }

    let hares = HareView {
        config: &world.config,
        half_cm: world.half_cm,
        display_minute,
        watched: scene_sec,
        coat: coat(year_fraction(world.sky, display_minute)),
        eye,
    };
    let buckets = &mut scratch.buckets[MeshSlot::Things as usize..];
    for (&tree, &bare) in &scratch.works.bare {
        let wound = (tree, bare);
        draw_wound(world, &snap.fibre, wound, display_minute, eye, |t, m, c| {
            push_thing(buckets, t, m, c);
        });
    }
    let drawn = &mut scratch.drawn;
    draw_hares(&snap.hares, &hares, &mut ground, |id, thing, m, c| {
        drawn.put_thing(Found::Hare(id), thing, m);
        push_thing(buckets, thing, m, c);
    });
    draw_traps(snap, &hares, &mut ground, |thing, m, c| {
        push_thing(buckets, thing, m, c);
    });
    draw_graves(snap, &scratch.camps, eye, &mut ground, |thing, m, c| {
        push_thing(buckets, thing, m, c);
    });
    draw_ducks(&snap.ducks, &hares, &mut ground, |thing, m, c| {
        push_thing(buckets, thing, m, c);
    });
    let year = year_fraction(world.sky, display_minute);
    let water = Shallows::of(world);
    let depth = |at: Vec2| water.depth_m(at.x, at.y);
    draw_sets(snap, eye, &mut ground, depth, |thing, m, c| {
        push_thing(buckets, thing, m, c);
    });
    draw_hunt(
        &snap.hunt,
        &hares,
        year,
        &mut ground,
        depth,
        |thing, m, c| {
            push_thing(buckets, thing, m, c);
        },
    );

    let deer = DeerView {
        config: &world.config,
        half_cm: world.half_cm,
        display_minute,
        watched: scene_sec,
        year,
        eye,
    };
    // They wade with their hooves on the bed.
    let floor = |x: f32, z: f32| ground.height(x, z) - water.depth_m(x, z).unwrap_or(0.0);
    draw_deer(&snap.deer, &deer, floor, |id, part, m, c| {
        drawn.put_thing(Found::Deer(id), Thing::Deer(part), m);
        push_thing(buckets, Thing::Deer(part), m, c);
    });

    // People. NEVER swap characters to Sims diamonds at 1 day/s!
    // Exact 1:1 real-metre scale up close (<= 80 m), gentle boost only at wide valley overview.
    let person_visual_boost = if camera.distance <= 80.0 {
        1.0
    } else {
        (1.0 + (camera.distance - 80.0) * 0.0048).clamp(1.0, 11.5)
    };
    let mut followed_pos: Option<Vec3> = None;

    for (i, person) in snap.persons.iter().enumerate() {
        let Some(figure) = scratch.animator.get(person.id).cloned() else {
            continue;
        };
        let mut draw_pos = scratch.person_pos[i];
        let facing = figure.facing();
        if let Some(carrier) = figure.carried_by
            && let Some(&slot) = scratch.person_slot_by_id.get(carrier)
            && slot != usize::MAX
        {
            let up = snap.persons[slot].height_cm as f32 / 170.0 * person_visual_boost;
            let back = scratch.person_pos[slot] + Vec3::Y * (0.98 * up) - facing * (0.21 * up);
            let left = Vec3::new(figure.left.x, draw_pos.y, figure.left.z);
            draw_pos = left.lerp(back, ease(figure.riding));
            scratch.person_pos[i] = draw_pos;
        }
        let col = group_rgb_f32(person.group_id);

        if followed_id == Some(person.id) {
            followed_pos = Some(draw_pos);
            let sel_r = (1.35 + camera.distance * 0.012).clamp(1.35, 22.0);
            let sel_w = (0.16 + camera.distance * 0.0020).clamp(0.16, 2.2);
            append_draped_ring(
                &mut scratch.overlay_verts,
                mesh,
                world.half_cm,
                draw_pos.x,
                draw_pos.z,
                sel_r,
                sel_w,
                0.09,
                [1.0, 0.85, 0.28, 0.95],
            );
        }

        let h_scale = (person.height_cm as f32 / 170.0).clamp(0.30, 1.16) * person_visual_boost;
        // Weight for height: someone starving is thinner, not shorter.
        let build =
            (person.weight_kg as f32 / 64.0).sqrt() / (person.height_cm as f32 / 170.0).sqrt();
        let w_scale = h_scale * build.clamp(0.78, 1.20);
        let scale = Mat4::from_scale(Vec3::new(w_scale, h_scale, w_scale));
        let yaw = Quat::from_rotation_y(facing.x.atan2(facing.z));
        let mut root = Mat4::from_rotation_translation(yaw, draw_pos) * scale;
        if figure.lying > 0.0 {
            let n = ground.normal(draw_pos.x, draw_pos.z, 0.8);
            let lying = lie_down(Quat::from_mat3(&terrain_basis(n, facing)));
            let own = person.goods.in_bed_of.unwrap_or(person.id);
            let bed = snap.persons.iter().find(|p| p.id == own);
            let soft = match person.on_lap_of {
                Some(_) => LAP_M * person_visual_boost,
                None => bed.map_or(0.0, |p| bed_lift(p.goods.bed_share)),
            };
            let down = asleep_at(draw_pos, n, lying, [w_scale, h_scale], soft);
            let size = Vec3::new(w_scale, h_scale, w_scale);
            root = half_lying(&figure, (yaw, draw_pos), (lying, down), n, size, soft);
        }
        let with = &figure.with;
        let moving = figure.motion.moving;
        if let Some(cooking) = &person.goods.cooking
            && figure.task == Some(TaskKind::Cook)
            && !moving
            && let Some(spit) = scratch.camps.spit_of(person.id)
        {
            let turn = roast_turn(figure.motion.cycle);
            let buckets = &mut scratch.buckets;
            draw_roast(&mut ground, spit, &cooking.food, turn, |thing, m, c| {
                push_thing(&mut buckets[MeshSlot::Things as usize..], thing, m, c);
            });
        }
        // Children have larger heads for their height.
        let head = 1.0 + 0.55 * (1.0 - person.height_cm as f32 / 160.0).clamp(0.0, 0.6);
        let FrameScratch {
            buckets,
            drawn,
            capes,
            ..
        } = scratch;
        // Close up it hangs as they hold themselves.
        let cape = with.worn[Garment::Cape as usize];
        let hangs = cape.filter(|_| draw_pos.distance(eye) < cape::NEAR_M);
        let mut limbs = cape::Limbs::default();
        let standing = figure.lying == 0.0 && figure.riding == 0.0;
        let breathes = sky.air < BREATH_SHOWS
            && (breaths as usize) < MAX_BREATHS
            && draw_pos.distance(eye) < BREATH_SEEN_M;
        place_parts(
            &figure.pose,
            root,
            figure.task,
            figure.motion,
            with,
            head,
            |part, m| {
                // What has been put down beside someone rests on the ground there, not at their feet.
                let foot = m.w_axis;
                let prop = part as usize > Part::Foot as usize;
                let m = if standing && prop && (foot.y - draw_pos.y).abs() < 0.01 {
                    let mut turned = m;
                    turned.w_axis = Vec4::W;
                    ground.lay(foot.x, foot.z, 0.15) * turned
                } else {
                    m
                };
                if part == Part::Head && breathes {
                    let mouth = m.transform_point3(Vec3::new(0.0, 0.08, 0.16));
                    let base = BREATH_AT + 4 * breaths as usize;
                    let turn = visual_hash01(person.id as u32);
                    uniforms[base..base + 4].copy_from_slice(&[mouth.x, mouth.y, mouth.z, turn]);
                    breaths += 1;
                }
                drawn.put_part(person.id, part, m);
                if hangs.is_some() {
                    limbs.note(part, m);
                    if matches!(part, Part::Cape | Part::CapeOfHare) {
                        return;
                    }
                }
                let slot = MeshSlot::Person as usize + part as usize;
                push_instance(&mut buckets[slot], m, col, -1.0);
            },
        );
        if let Some(of_hare) = hangs {
            let foot = figure.riding < 0.5;
            let flat = if foot {
                (draw_pos, ground.normal(draw_pos.x, draw_pos.z, 0.8))
            } else {
                (draw_pos - Vec3::Y * 5.0, Vec3::Y)
            };
            let gait = (moving, figure.motion.strides);
            cape::drape(root, &limbs, flat, gait, of_hare, capes);
        }
    }

    // The dead lie still, or over the shoulders of whoever carries them.
    for grave in &snap.graves {
        let Some(body) = grave.body(&scratch.camps) else {
            continue;
        };
        let up = (grave.height_cm as f32 / 170.0).clamp(0.30, 1.16) * person_visual_boost;
        let build =
            (grave.weight_kg as f32 / 64.0).sqrt() / (grave.height_cm as f32 / 170.0).sqrt();
        let wide = up * build.clamp(0.78, 1.20);
        let scale = Mat4::from_scale(Vec3::new(wide, up, wide));
        let still = Motion::default();
        let (root, pose) = match body {
            Body::Lying(at) => {
                let along = grave.along();
                let n = ground.normal(at.x, at.y, 0.8);
                let facing = Vec3::new(along.x, 0.0, along.y);
                let lying = lie_down(Quat::from_mat3(&terrain_basis(n, facing)));
                let at = Vec3::new(at.x, ground.height(at.x, at.y), at.y);
                let feet = asleep_at(at, n, lying, [wide, up], 0.0);
                let asleep = pose_for(
                    Some(TaskKind::Sleep),
                    still,
                    grave.person,
                    &Carrying::default(),
                );
                (Mat4::from_rotation_translation(lying, feet), asleep)
            }
            Body::On(carrier) => {
                let slot = scratch.person_slot_by_id.get(carrier).copied();
                let Some(slot) = slot.filter(|&s| s != usize::MAX) else {
                    continue;
                };
                let Some(figure) = scratch.animator.get(carrier) else {
                    continue;
                };
                let facing = figure.facing();
                let high = snap.persons[slot].height_cm as f32 / 170.0 * person_visual_boost;
                let at =
                    scratch.person_pos[slot] + Vec3::Y * (1.50 * high) + facing * (0.06 * high);
                let turn = Quat::from_rotation_y(facing.x.atan2(facing.z))
                    * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
                    * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
                let feet = at - turn * (Vec3::Y * (1.02 * up));
                (Mat4::from_rotation_translation(turn, feet), limp())
            }
        };
        let head = 1.0 + 0.55 * (1.0 - grave.height_cm as f32 / 160.0).clamp(0.0, 0.6);
        let color = group_rgb_f32(grave.group_id);
        let nothing = Carrying::default();
        let buckets = &mut scratch.buckets;
        place_parts(
            &pose,
            root * scale,
            None,
            still,
            &nothing,
            head,
            |part, m| {
                push_instance(
                    &mut buckets[MeshSlot::Person as usize + part as usize],
                    m,
                    color,
                    -1.0,
                );
            },
        );
    }

    // Flatten instance buckets into one contiguous GPU buffer.
    let mut mesh_ranges = [(0u32, 0u32); MESH_COUNT];
    for (slot, bucket) in scratch.buckets.iter().enumerate() {
        let first = (scratch.instances.len() / INSTANCE_FLOATS) as u32;
        let count = (bucket.len() / INSTANCE_FLOATS) as u32;
        mesh_ranges[slot] = (first, count);
        scratch.instances.extend_from_slice(bucket);
    }
    let capes_at = (scratch.instances.len() / INSTANCE_FLOATS) as u32;
    push_instance(&mut scratch.instances, Mat4::IDENTITY, [1.0; 3], -1.0);

    // 3D Line Overlays: ground-draped active walking trails + followed person overlays.
    let trail_alpha = if fast_mode { 0.38 } else { 0.22 };
    for trail in &snap.active_trails {
        for w in trail.windows(2) {
            push_line_segment(
                &mut scratch.line_verts,
                w[0],
                w[1],
                [0.96, 0.90, 0.72, trail_alpha],
            );
        }
    }
    if let Some(detail) = &snap.followed {
        for way in &detail.remembered_ways {
            for w in way.windows(2) {
                push_line_segment(
                    &mut scratch.line_verts,
                    w[0],
                    w[1],
                    [0.42, 0.78, 0.96, 0.48],
                );
            }
        }
        for w in detail.active_route_line.windows(2) {
            push_line_segment(&mut scratch.line_verts, w[0], w[1], [1.0, 0.84, 0.24, 0.95]);
        }
        if let Some(fp) = followed_pos {
            let origin = [fp.x, fp.y + 1.4, fp.z];
            for tie in &detail.top_ties {
                if !tie.other_alive {
                    continue;
                }
                let g_t = (tie.grievance as f32 / 120.0).clamp(0.0, 1.0);
                let color = [
                    0.22 + 0.76 * g_t,
                    0.78 - 0.56 * g_t,
                    0.68 - 0.50 * g_t,
                    0.88,
                ];
                let dest = scratch
                    .person_slot_by_id
                    .get(tie.other_id)
                    .copied()
                    .filter(|&s| s != usize::MAX)
                    .map(|s| {
                        let op = scratch.person_pos[s];
                        [op.x, op.y + 1.4, op.z]
                    })
                    .unwrap_or(tie.other_pos);
                push_line_segment(&mut scratch.line_verts, origin, dest, color);
            }
        }
    }

    let line_vert_count = (scratch.line_verts.len() / LINE_FLOATS_PER_VERT) as u32;
    let overlay_vert_count = (scratch.overlay_verts.len() / LINE_FLOATS_PER_VERT) as u32;
    let to_clear = |c: f32| {
        if target_is_srgb {
            f64::from(c.clamp(0.0, 1.0).powf(2.2))
        } else {
            f64::from(c.clamp(0.0, 1.0))
        }
    };
    let clear_color = [
        to_clear(atmo.sky_color[0]),
        to_clear(atmo.sky_color[1]),
        to_clear(atmo.sky_color[2]),
    ];

    // Swap out filled staging vectors and replace with fresh empties? No, clone into FrameDrawData
    // Wait: clone avoids losing capacity on `scratch`, while `std::mem::take` drops it! Actually
    // `to_vec()` matches exact GPU size; `copy` is ~400 KB memcpy (~25 us on DDR5).
    FrameDrawData {
        run_id: world.run_id,
        scenery,
        uniforms,
        clear_color,
        instances: scratch.instances.clone(),
        mesh_ranges,
        capes: scratch.capes.clone(),
        capes_at,
        line_verts: scratch.line_verts.clone(),
        line_vert_count,
        overlay_verts: scratch.overlay_verts.clone(),
        overlay_vert_count,
        plant_writes,
        plant_draws,
        plant_shadow_draws,
        cast_shadows: light.strength > 0.0,
        falling: sky.falling(),
        breaths,
    }
}

/// Orthographic view from the sun over what the camera is looking at.
struct SunCamera {
    view_proj: Mat4,
    radius: f32,
    texel_m: f32,
    /// Shadows fade out as the sun sets.
    strength: f32,
}

impl SunCamera {
    fn new(sun: Vec3, camera: &Camera) -> Self {
        let radius = (camera.distance * 1.15).clamp(45.0, 1_700.0);
        let texel_m = radius * 2.0 / SHADOW_MAP_PX as f32;
        let right = Vec3::Y.cross(sun).normalize_or(Vec3::X);
        let up = sun.cross(right);
        let snap = |v: f32| (v / texel_m).round() * texel_m;
        let reach = radius / sun.y.max(0.10) + 120.0;
        let rows = [
            (right / radius).extend(-snap(right.dot(camera.target)) / radius),
            (up / radius).extend(-snap(up.dot(camera.target)) / radius),
            (-sun / (2.0 * reach)).extend(0.5 + sun.dot(camera.target) / (2.0 * reach)),
            Vec4::W,
        ];
        Self {
            view_proj: Mat4::from_cols(rows[0], rows[1], rows[2], rows[3]).transpose(),
            radius,
            texel_m,
            strength: ((sun.y - 0.02) / 0.08).clamp(0.0, 1.0),
        }
    }
}

/// Planes of the view volume, pointing inward.
fn frustum_planes(vp: Mat4) -> [Vec4; 5] {
    let [x, y, z, w] = [0, 1, 2, 3].map(|i| vp.row(i));
    [w + x, w - x, w + y, w - y, z].map(|p| p / p.truncate().length())
}

fn push_thing(lists: &mut [Vec<f32>], thing: Thing, at: Mat4, color: [f32; 3]) {
    // Not foliage, however it is tinted. Below -1.5 it is left out of the picture with its tree.
    let flags = match thing {
        Thing::Scar => -2.0,
        _ if snow::whitens(thing, at) => OPEN_SKY,
        _ => -1.0,
    };
    push_instance(&mut lists[thing.slot()], at, color, flags);
}

impl FrameScratch {
    /// Lays out the things of the camps again when the simulation or the camera has moved on.
    fn refresh_goods(
        &mut self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        eye: Vec3,
        ground: &mut Ground<'_>,
    ) {
        let cell = [eye.x, eye.z].map(|v| (v / 10.0).round() as i32);
        if self.goods_at == Some(cell.into()) {
            return;
        }
        self.goods_at = Some(cell.into());
        let goods = &mut self.goods;
        goods.iter_mut().for_each(Vec::clear);
        let camp = |thing: Thing, m: Mat4, c: [f32; 3]| {
            if snow::whitens_in_camp(thing, m) {
                push_instance(&mut goods[thing.slot()], m, c, OPEN_SKY);
            } else {
                push_thing(goods, thing, m, c);
            }
        };
        draw_camps(&self.camps, snap, &self.works.goods, ground, eye, camp);
        draw_grounds(world, &self.camps, snap, ground, eye, |thing, m, c| {
            push_thing(goods, thing, m, c);
        });
        let lit = || self.camps.fires.iter().filter(|f| f.lit).map(|f| f.at);
        for (i, hut) in snap.huts.iter().enumerate() {
            if !hut.seen() {
                continue;
            }
            let covered = self.works.covers.get(&i).copied().unwrap_or(hut.covered);
            let hut = HutSnap { covered, ..*hut };
            let depth = snap.sky.snow_at(hut.world_pos[1]);
            let mut layers = Vec::new();
            draw_hut(ground, &hut, |thing, m, c| {
                push_thing(goods, thing, m, c);
                layers.extend(snow::layer(thing, m, depth, lit()));
            });
            snow::level(&mut layers);
            for at in layers {
                push_thing(goods, Thing::Snow, at, snow::WHITE);
            }
        }
        let mut put = |thing: Thing, m: Mat4, c: [f32; 3]| push_thing(goods, thing, m, c);
        draw_fibre(
            world,
            &snap.fibre,
            &self.works.fibre,
            &self.works.bare,
            snap.minute as f64,
            ground,
            eye,
            &mut put,
        );
    }

    /// Regrows the small plants round the camera's target when it has moved or the season turned.
    fn refresh_cover(
        &mut self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        target: Vec3,
        atmo: &AtmosphereState,
    ) {
        let leaf = atmo.hazel.cover;
        let key = (
            world.run_id,
            (target.x / 10.0).round() as i32,
            (target.z / 10.0).round() as i32,
            (leaf * 16.0) as i32,
            self.camps.homes.len()
                + self.camps.places().count()
                + (snap.grounds.iter())
                    .map(|g| (g.bare * 16.0) as usize * 1_000)
                    .sum::<usize>(),
        );
        if self.cover_key == key {
            return;
        }
        self.cover_key = key;
        let flat = |p: [f32; 3]| Vec2::new(p[0], p[2]);
        let fires = snap.groups.iter().map(|g| flat(g.flag_pos));
        let clear: Vec<(Vec2, f32)> = (fires.map(|at| (at, 1.0)))
            .chain(self.camps.homes.iter().map(|h| (h.at, 2.5)))
            .chain(self.camps.places().map(|(_, plot)| (plot.mid, 1.2)))
            .collect();
        let bare: Vec<(Vec2, f32)> = snap.grounds.iter().map(|g| (g.at, g.bare)).collect();
        let mix = |a: Vec3, b: Vec3, t: f32| a + (b - a) * t;
        let tint = Vec3::from_array(atmo.grass_tint);
        // The same greens and browns as the ground in `valley.wgsl`.
        let winter = Vec3::new(0.50, 0.45, 0.30);
        let (lush, dry) = (Vec3::new(0.36, 0.47, 0.20), Vec3::new(0.55, 0.53, 0.29));
        let mut tufts = Vec::new();
        let around = Vec2::new(key.1 as f32, key.2 as f32) * 10.0;
        for plant in ground_cover(&world.nav, world.half_cm, around, &clear, &bare) {
            let vary = (plant.yaw * 7.0).fract();
            let color = mix(winter, mix(lush, dry, vary), 0.3 + 0.7 * leaf) * tint;
            // Blades grow straight up from sloping ground.
            let [sx, sz] = plant.slope;
            let m = Mat4::from_cols(
                Vec4::new(1.0, sx, 0.0, 0.0),
                Vec4::Y,
                Vec4::new(0.0, sz, 1.0, 0.0),
                (plant.pos - Vec3::Y * 0.02).extend(1.0),
            ) * Mat4::from_scale_rotation_translation(
                Vec3::splat(plant.scale),
                Quat::from_rotation_y(plant.yaw),
                Vec3::ZERO,
            );
            push_instance(&mut tufts, m, color.to_array(), -1.0);
        }
        self.cover = vec![(MeshSlot::Grass, tufts)];
    }
}

fn camp_ring_radius_m(g: &crate::snapshot::GroupSnap, snap: &LiveSnapshot) -> f32 {
    let mut max_d = (7.0 + g.living_members as f32 * 0.55).min(13.5);
    let fx = g.flag_pos[0];
    let fz = g.flag_pos[2];
    for p in &snap.persons {
        if p.group_id == Some(g.id) {
            let dx = p.hearth_pos[0] - fx;
            let dz = p.hearth_pos[2] - fz;
            let d = (dx * dx + dz * dz).sqrt() + 1.5;
            if d > max_d && d < 32.0 {
                max_d = d;
            }
        }
    }
    max_d
}

#[cfg(test)]
mod tests {
    mod films;

    use super::*;
    use crate::camp::{Goods, Item};
    use crate::goods::Flesh;
    use crate::hares::{Stance, lying_dead, place_hare};
    use crate::plants::{PlantState, PlantsSeen, plant_states};
    use crate::ruin::{Ruin, Wear};
    use crate::settings::RunSettings;
    use crate::snapshot::{HistoryCache, extract_live_snapshot, extract_static_world, take_bed};
    use crate::traps::TrapSnap;
    use std::f32::consts::{PI, TAU};
    use std::path::Path;
    use std::time::Instant;
    use valley_core::calendar::day_of;
    use valley_core::engine::{
        Forager, ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley_with_shore,
    };
    use valley_core::food::FoodKind;
    use valley_core::hares::Doing;
    use valley_core::lore::{Lore, Skill};
    use valley_core::mesh::{GROUND_AREA, triangle_at};
    use valley_core::store_tiers::StoreTier;
    use valley_core::units::{Cm, Minute, PointCm};
    use valley_core::view::PlaceKind;
    use valley_core::wading::DEEP;

    const WIDTH: u32 = 1440;
    const HEIGHT: u32 = 900;
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
    const KM: u32 = 7;

    fn block_on<F: Future>(future: F) -> F::Output {
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        let mut future = std::pin::pin!(future);
        loop {
            if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
                return out;
            }
        }
    }

    #[test]
    fn fishers_wade_in_from_every_bank_and_never_out_of_their_depth() {
        let km = 2;
        let settings = RunSettings {
            world_km: km,
            ..RunSettings::default()
        };
        let cfg = settings.to_valley_config().expect("valid");
        let plain = create_valley_with_shore(cfg.clone(), false).expect("valley");
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        assert!(
            format!("{state:?}") == format!("{plain:?}"),
            "taking the bed changed the simulation"
        );
        let mesh = &state.nav.mesh;
        let half_cm = km as f32 * 50_000.0;
        let half_m = half_cm * 0.01;
        let water = Shallows {
            mesh,
            bed: &bed,
            half_cm,
        };
        let mut depths = [const { Vec::new() }; 2];
        let mut steepest = 0.0_f32;
        let holds_fish = |body| (state.fish.iter()).any(|f| f.body_id == body && f.capacity > 0);
        for b in state.nav.access_banks.iter() {
            if !holds_fish(b.body_id) {
                continue;
            }
            let bank = Vec3::new(
                b.point.x.0 as f32 * 0.01 - half_m,
                0.0,
                b.point.y.0 as f32 * 0.01 - half_m,
            );
            let depth = |p: Vec3| water.depth_m(p.x, p.z);
            let (one, two) = (b.id, b.id / 3 * 3 + (b.id + 1) % 3);
            let corner = |e: usize| mesh.tv[e] as usize;
            let along = Vec3::new(
                (mesh.vx[corner(two)] - mesh.vx[corner(one)]) as f32,
                0.0,
                (mesh.vy[corner(two)] - mesh.vy[corner(one)]) as f32,
            );
            let toward = Vec3::Y.cross(along).normalize_or(Vec3::X);
            for (who, height) in [1.7_f32, 1.1].into_iter().enumerate() {
                let want = wading_depth_m(height);
                let (at, _) = wade(&water, bank, toward, want);
                let far = at.distance(bank);
                assert!(far <= 12.1);
                let way = (at - bank).normalize_or_zero();
                let mut before = 0.0;
                for step in 0..=(far * 10.0) as usize {
                    let deep = depth(bank + way * step as f32 * 0.1).unwrap_or(0.0);
                    assert!(deep <= want, "{deep} m deep on the way in from {bank}");
                    steepest = steepest.max((deep - before).abs());
                    before = deep;
                }
                let deep = depth(at).expect("in the water");
                depths[who].push((deep * 100.0) as i32);
                let foot = water.foot_height_m(at.x, at.z);
                let top = sample_ground_height_m(mesh, half_cm, at.x, at.z);
                assert!((top - foot - deep).abs() < 0.02, "feet off the bed");
            }
        }
        let [adult, child] = depths.map(|mut d| {
            d.sort_unstable();
            [5, 25, 50, 75, 95].map(|pct| d[d.len() * pct / 100])
        });
        println!("adult {adult:?} child {child:?} cm deep; steepest step {steepest:.2} m");
        assert!(adult[2] >= 40, "most grown-ups fish knee deep: {adult:?}");
        assert!(child[4] < 25, "children stay shallow: {child:?}");
        assert!(steepest < 0.25, "a {steepest} m drop within 10 cm");
    }

    #[test]
    fn walkers_tread_on_the_bed_and_pass_beside_the_trunks_as_drawn() {
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let water = Shallows::of(&world);

        // They stand on the bed wherever anybody wades.
        let mesh = &world.nav.mesh;
        for t in (0..mesh.triangles).filter(|&t| (1..=DEEP).contains(&world.nav.wade[t])) {
            let (x, z) = (mesh.cx[t] as f32 - half_cm, mesh.cy[t] as f32 - half_cm);
            let (x, z) = (x * 0.01, z * 0.01);
            let deep = water.depth_m(x, z).unwrap_or(0.0);
            let top = sample_ground_height_m(mesh, half_cm, x, z);
            let foot = water.foot_height_m(x, z);
            assert!(
                (top - deep - foot).abs() < 0.02,
                "{deep} m deep: {}",
                top - foot
            );
        }

        let places = &state.layout.places;
        let cell = |v: f32| (v / 4.0).floor() as i32;
        let mut trees = BTreeMap::<(i32, i32), Vec<(usize, Vec2)>>::new();
        for id in (0..places.count).filter(|&id| places.kind[id] == PlaceKind::WoodStand) {
            for tree in places.plants(id) {
                let at = places.plant_point(tree);
                let at = Vec2::new(at.x.0 as f32 - half_cm, at.y.0 as f32 - half_cm) * 0.01;
                let near = trees.entry((cell(at.x), cell(at.y))).or_default();
                near.push((tree, at));
            }
        }

        let (mut deepest, mut floating, mut late) = (0.0_f32, 0.0_f32, Vec::new());
        // Of their height, for whoever is where they are drawn.
        let mut covered = 0.0_f32;
        let mut gaps = Vec::new();
        // Close up at ten seconds a second, then as most people watch it, at a minute a second.
        for (pace, from, until) in [(10.0, 600, 660), (60.0, 660, 1_080)] {
            let mut scratch = FrameScratch::default();
            let mut on_the_way = BTreeMap::new();
            for minute in from..until {
                advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
                let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
                let frames = (60.0 / pace * 30.0) as u32;
                for frame in 0..frames {
                    let tick = Tick {
                        dt: 1.0 / 30.0,
                        pace,
                        place: minute == from && frame == 0,
                    };
                    let now = minute as f64 + f64::from(frame) / f64::from(frames);
                    scratch.move_people(&world, &snap, now, true, tick);
                    for p in &snap.persons {
                        let Some(route) = p.route.as_ref().filter(|_| p.walking) else {
                            continue;
                        };
                        let at = scratch.drawn_pos(p.id).expect("drawn");
                        let there = Vec3::from_array(route.sample(now).expect("on the way"));
                        let deep = water.depth_m(at.x, at.z).unwrap_or(0.0);
                        let top = sample_ground_height_m(&world.nav.mesh, half_cm, at.x, at.z);
                        deepest = deepest.max(deep);
                        floating = floating.max((at.y - (top - deep)).abs());
                        // Someone who fished away from the bank first has to come back to it.
                        let gap = Vec2::new(at.x - there.x, at.z - there.z).length();
                        if gap < 0.1 {
                            on_the_way.insert(p.id, route.origin_minute);
                        }
                        if gap < 0.1 {
                            covered = covered.max(deep / (p.height_cm as f32 * 0.01));
                        }
                        if deep > 0.1 && on_the_way.get(&p.id) == Some(&route.origin_minute) {
                            late.push(gap);
                        }
                        let here = Vec2::new(at.x, at.z);
                        for col in cell(at.x - 1.0)..=cell(at.x + 1.0) {
                            for row in cell(at.z - 1.0)..=cell(at.z + 1.0) {
                                for &(tree, trunk) in trees.get(&(col, row)).into_iter().flatten() {
                                    let gap = here.distance(trunk);
                                    if gap < 1.0
                                        && state.stocks.tree(&state.config, tree).felled.is_none()
                                    {
                                        gaps.push((gap, pace, p.id, now, there.distance(at)));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
        late.sort_by(f32::total_cmp);
        println!(
            "deepest {deepest:.2} m, {covered:.2} of a person; nearest to a trunk {:?}",
            gaps.first()
        );
        assert!((0.2..0.52).contains(&covered), "in up to {covered} of them");
        assert!(floating < 0.02, "feet {floating} m off the bed");
        let behind = late.last().expect("someone wades");
        assert!(*behind < 0.5, "{behind} m behind where they are");
        // The thickest trunks are 23 cm from their middle.
        let nearest = gaps.first().expect("someone passes a tree");
        assert!(nearest.0 > 0.23, "through a trunk: {nearest:?}");
    }

    fn save_picture(gpu: &ValleyGpuState, device: &wgpu::Device, queue: &wgpu::Queue, path: &Path) {
        let rows = read_picture(gpu, device, queue);
        image::save_buffer(path, &rows, WIDTH, HEIGHT, image::ColorType::Rgba8).expect("saved");
    }

    fn read_picture(gpu: &ValleyGpuState, device: &wgpu::Device, queue: &wgpu::Queue) -> Vec<u8> {
        let size = wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        };
        let picture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let row = (WIDTH * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let pixels = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * HEIGHT),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let view = picture.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let offscreen = gpu.offscreen.as_ref().expect("drawn");
            pass.set_pipeline(&gpu.blit_pipeline);
            pass.set_bind_group(0, &offscreen.blit_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            picture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &pixels,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        pixels
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("mapped"));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let bytes = pixels.slice(..).get_mapped_range().expect("range").to_vec();
        bytes
            .chunks(row as usize)
            .flat_map(|r| &r[..WIDTH as usize * 4])
            .copied()
            .collect()
    }

    /// Draws a simulation without a window.
    struct Studio {
        device: wgpu::Device,
        queue: wgpu::Queue,
        resources: CallbackResources,
        scenery: Option<Scenery>,
        scratch: FrameScratch,
        /// Seconds since everyone was put in place.
        passed: f64,
        /// How people are shown whatever they do in the valley.
        staged: Vec<(usize, Figure)>,
    }

    impl Studio {
        fn new(world: &mut StaticWorld) -> Self {
            let instance = wgpu::Instance::default();
            let adapter =
                block_on(instance.request_adapter(&Default::default())).expect("graphics");
            let (device, queue) =
                block_on(adapter.request_device(&Default::default())).expect("device");
            let mut resources = CallbackResources::default();
            resources.insert(ValleyGpuState::new(&device, FORMAT));
            Self {
                device,
                queue,
                resources,
                scenery: Some(Scenery {
                    terrain: Arc::clone(&world.terrain),
                    plants: std::mem::take(&mut world.plant_instances),
                }),
                scratch: FrameScratch::default(),
                passed: 0.0,
                staged: Vec::new(),
            }
        }

        /// Draws one frame, `dt` seconds of watching after the last. With 0 everyone is put in place.
        fn frame(
            &mut self,
            world: &mut StaticWorld,
            snap: &LiveSnapshot,
            camera: &Camera,
            dt: f32,
        ) {
            let tick = Tick {
                dt,
                pace: 1.0,
                place: dt == 0.0,
            };
            self.passed = if dt == 0.0 {
                0.0
            } else {
                self.passed + f64::from(dt)
            };
            let minute = snap.minute as f64 + self.passed / 60.0;
            self.scratch.move_people(world, snap, minute, true, tick);
            for (id, figure) in &self.staged {
                self.scratch.animator.stage(*id, figure.clone());
            }
            world.plants.show_midway(&self.scratch.works.plants);
            let writes = world.plants.take_writes();
            let data = build_frame_data(
                world,
                self.scenery.take(),
                writes,
                snap,
                camera,
                WIDTH as f32 / HEIGHT as f32,
                minute,
                false,
                None,
                1.0,
                false,
                &mut self.scratch,
            );
            let callback = SizedValleyCallback {
                width_px: WIDTH,
                height_px: HEIGHT,
                data: Arc::new(data),
            };
            let screen = ScreenDescriptor {
                size_in_pixels: [WIDTH, HEIGHT],
                pixels_per_point: 1.0,
            };
            let mut encoder = self.device.create_command_encoder(&Default::default());
            callback.prepare(
                &self.device,
                &self.queue,
                &screen,
                &mut encoder,
                &mut self.resources,
            );
            self.queue.submit([encoder.finish()]);
        }

        fn picture(&self) -> Vec<u8> {
            let gpu = self.resources.get::<ValleyGpuState>().expect("state");
            read_picture(gpu, &self.device, &self.queue)
        }
    }

    /// Where to look: a point on the plan, how high above the ground, from which side, how far off
    /// and how steeply down.
    struct View {
        at: Vec2,
        up: f32,
        from: Vec2,
        distance: f32,
        pitch: f32,
        /// Look at this person, wherever they stand for their work.
        who: Option<usize>,
    }

    fn view(at: Vec2, up: f32, from: Vec2, distance: f32, pitch: f32) -> Option<View> {
        Some(View {
            at,
            up,
            from,
            distance,
            pitch,
            who: None,
        })
    }

    type Wish = fn(&Camps, &LiveSnapshot) -> Option<View>;

    fn by_day(snap: &LiveSnapshot) -> bool {
        (9 * 60..16 * 60).contains(&(snap.minute % 1440))
    }

    /// Someone doing a task at their place, seen from the left a little to the front.
    fn at_work(camps: &Camps, snap: &LiveSnapshot, is: fn(&PersonSnap) -> bool) -> Option<View> {
        let mut busy = snap.persons.iter().filter(|p| by_day(snap) && is(p));
        busy.find_map(|p| {
            let home = camps.home_at(plan(Vec3::from_array(p.world_pos)))?;
            let (at, way) = camps.work_place(p, home)?;
            view(at + way * 0.4, 0.6, right_of(way) + way * 0.4, 4.2, 0.32)
        })
    }

    fn at_plant(_: &Camps, snap: &LiveSnapshot, task: TaskKind) -> Option<View> {
        let mut busy = snap.persons.iter();
        let p = busy.find(|p| by_day(snap) && p.task == Some(task) && !p.walking)?;
        let at = plan(Vec3::from_array(p.world_pos));
        let who = Some(p.id);
        view(at, 1.0, Vec2::new(1.0, 0.4), 5.0, 0.2).map(|v| View { who, ..v })
    }

    fn whose<'a>(snap: &'a LiveSnapshot, trap: &TrapSnap) -> Option<&'a PersonSnap> {
        let here = |p: &&PersonSnap| plan(Vec3::from_array(p.world_pos)).distance(trap.at) < 0.1;
        let mut busy = snap.persons.iter().filter(here);
        busy.find(|p| p.task == Some(TaskKind::Trap) && !p.walking)
    }

    /// A trap from the end that is propped up.
    fn at_trap(snap: &LiveSnapshot, mut is: impl FnMut(&TrapSnap) -> bool) -> Option<View> {
        let trap = snap.traps.iter().find(|t| by_day(snap) && is(t))?;
        let right = right_of(trap.way);
        view(
            trap.at + right * 0.4,
            0.3,
            trap.way + right * 0.5,
            3.4,
            0.35,
        )
    }

    /// A shelter from its open side.
    fn at_hut(h: &HutSnap) -> Option<View> {
        let way = plan(Vec3::from_array(h.door_dir));
        let mid = plan(Vec3::from_array(h.world_pos));
        view(mid, 0.6, way + right_of(way) * 0.7, 5.5, 0.30)
    }

    fn a_store(camps: &Camps, id: usize) -> Option<View> {
        let plot = camps.place(Item::Store(id))?;
        view(
            plot.mid,
            0.1,
            plot.way + right_of(plot.way) * 0.6,
            3.6,
            0.62,
        )
    }

    /// Pictures of the things of a camp as they come about in a run, saved as
    /// `target/pictures/camp-*.png`. Tasks are strips of one movement. `SHOTS=store,rack` takes only
    /// those.
    /// `cargo test --release -p valley-app camp_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn camp_pictures() {
        use crate::goods::Flesh;
        use valley_core::cooking::Structure;
        let wishes: [(&str, i64, Wish); 63] = [
            ("pick-berries", 10, |c, s| {
                let v = at_plant(c, s, TaskKind::Pick)?;
                Some(View {
                    from: Vec2::new(-0.4, 1.0),
                    distance: 3.2,
                    pitch: 0.45,
                    up: 0.4,
                    ..v
                })
            }),
            ("strip-berries", 90, |c, s| {
                let v = at_plant(c, s, TaskKind::Pick)?;
                Some(View {
                    from: Vec2::new(-0.4, 1.0),
                    distance: 4.0,
                    pitch: 0.75,
                    up: 0.3,
                    ..v
                })
            }),
            ("strip-hazel", 13, |c, s| {
                let v = at_plant(c, s, TaskKind::Store)?;
                Some(View {
                    distance: 4.0,
                    pitch: 0.15,
                    up: 1.2,
                    ..v
                })
            }),
            ("land-fish", 1, |_, s| {
                let mut people = s.persons.iter();
                let p = people.find(|p| {
                    let next = p.work.as_ref().and_then(|w| w.catches.first());
                    by_day(s) && next.is_some_and(|(at, _)| *at == s.minute + 1)
                })?;
                let at = plan(Vec3::from_array(p.world_pos));
                let who = Some(p.id);
                view(at, 0.7, Vec2::new(1.0, 0.4), 5.0, 0.3).map(|v| View { who, ..v })
            }),
            ("couple", 60, |c, s| by_day(s).then(|| a_couple(c, s))?),
            ("hare-home", 3, |_, s| {
                walking(s, |p| {
                    p.carrying.strung.iter().any(|f| f.flesh == Flesh::Hare) && p.carrying.skins
                })
            }),
            ("hare-spit", 3, |c, s| {
                let mut people = s.persons.iter();
                let p = people.find(|p| {
                    (p.goods.cooking.as_ref())
                        .is_some_and(|k| k.on_spit && k.food[0].flesh == Flesh::Hare)
                })?;
                let (at, way) = c.cook_seat(p.id)?;
                view(at + way * 0.8, 0.5, right_of(way), 3.6, 0.30)
            }),
            ("trap-build", 1, |_, s| {
                at_trap(s, |t| {
                    (0.3..0.95).contains(&t.built) && whose(s, t).is_some()
                })
            }),
            ("trap-set", 1, |_, s| at_trap(s, |t| t.set)),
            ("trap-hare", 3, |_, s| at_trap(s, |t| t.holds.is_some())),
            ("trap-pinned", 3, |_, s| {
                at_trap(s, |t| t.holds.is_some_and(|c| c.alive(Minute(s.minute))))
            }),
            ("skinning", 3, |_, s| {
                at_trap(s, |t| {
                    t.holds.is_some() && whose(s, t).is_some_and(|p| p.carrying.skinning)
                })
            }),
            ("scrape", 3, |c, s| {
                at_work(c, s, |p| {
                    p.task == Some(TaskKind::Skins) && !p.carrying.rubbing
                })
            }),
            ("soften", 3, |c, s| {
                let p = s.persons.iter().find(|p| p.carrying.rubbing)?;
                let (at, way) = c.cook_seat(p.id)?;
                view(at + way * 0.3, 0.5, right_of(way) + way * 0.6, 3.6, 0.25)
            }),
            ("skins", 5, |c, s| {
                let mut people = s.persons.iter();
                let p = people.find(|p| by_day(s) && p.goods.outside().skins.drying > 1)?;
                let plot = c.place(Item::Skins(p.id))?;
                view(plot.mid, 0.0, plot.way, 3.2, 0.75)
            }),
            ("bed-skins", 20, |c, s| {
                let mut people = s.persons.iter();
                let p = people.find(|p| by_day(s) && p.goods.skins.soft > 4 && p.roof.is_none())?;
                let bed = c.bed(p)?;
                view(bed.mid, 0.1, bed.way + right_of(bed.way) * 0.5, 3.4, 0.7)
            }),
            ("hare-rack", 5, |c, s| {
                let mut people = s.persons.iter();
                let p = people.find(|p| {
                    by_day(s) && {
                        let hung = p
                            .goods
                            .hanging
                            .iter()
                            .filter(|h| h.piece.flesh == Flesh::Hare);
                        hung.map(|h| h.piece.kg).sum::<f32>() > 1.4
                    }
                })?;
                let plot = c.place(Item::Rack(p.id, 0))?;
                let from = right_of(plot.way) * 0.5 - plot.way;
                view(plot.mid, 0.9, from, 2.6, 0.35)
            }),
            ("gather", 0, |c, s| {
                let v = at_plant(c, s, TaskKind::Gather)?;
                Some(View {
                    distance: 6.0,
                    pitch: 0.35,
                    up: 0.5,
                    ..v
                })
            }),
            ("heap", 2, |c, s| {
                let p = s.persons.iter().find(|p| {
                    by_day(s)
                        && p.goods.tier == StoreTier::Heap
                        && p.goods.food_kg.iter().any(|&kg| kg > 1.0)
                })?;
                a_store(c, p.id)
            }),
            ("loose", 5, |c, s| {
                let p = s
                    .persons
                    .iter()
                    .find(|p| by_day(s) && p.goods.loose_kg > 12)?;
                let plot = c.place(Item::Loose(p.id))?;
                view(plot.mid, 0.1, plot.way, 4.5, 0.6)
            }),
            ("store", 20, |c, s| {
                let full = |p: &&PersonSnap| {
                    let g = &p.goods;
                    by_day(s) && g.tier == StoreTier::Floor && g.food_kg.iter().any(|&kg| kg > 10.0)
                };
                let p = s
                    .persons
                    .iter()
                    .filter(full)
                    .find(|p| p.goods.stacked_kg > 8)?;
                a_store(c, p.id)
            }),
            ("store-full", 60, |c, s| {
                let most = |p: &&PersonSnap| (p.goods.food_kg.iter().sum::<f32>() * 10.0) as i32;
                let p = s.persons.iter().filter(|_| by_day(s)).max_by_key(most)?;
                a_store(c, p.id)
            }),
            ("rack", 10, |c, s| {
                let full = |p: &&PersonSnap| {
                    by_day(s)
                        && p.goods.racks > 0
                        && p.goods.hanging.iter().map(|h| h.piece.kg).sum::<f32>() > 7.0
                };
                let p = s.persons.iter().find(full)?;
                let plot = c.place(Item::Rack(p.id, 0))?;
                view(
                    plot.mid,
                    0.8,
                    plot.way + right_of(plot.way) * 0.6,
                    4.2,
                    0.25,
                )
            }),
            ("spit", 10, |c, s| {
                let p = s.persons.iter().find(|p| {
                    by_day(s)
                        && (p.goods.cooking.as_ref()).is_some_and(|k| k.on_spit && k.food.len() > 3)
                })?;
                let (at, way) = c.cook_seat(p.id)?;
                view(at + way * 0.8, 0.5, right_of(way), 4.6, 0.30)
            }),
            ("cook-by-hand", 1, |c, s| {
                at_work(c, s, |p| {
                    p.goods.cooking.as_ref().is_some_and(|k| !k.on_spit)
                })
            }),
            ("hang", 10, |c, s| {
                let hangs = |p: &PersonSnap| p.task == Some(TaskKind::Hang);
                let who = s.persons.iter().find(|p| hangs(p)).map(|p| p.id);
                at_work(c, s, hangs).map(|v| View { who, ..v })
            }),
            ("tidy", 5, |c, s| {
                at_work(c, s, |p| p.task == Some(TaskKind::Tidy))
            }),
            ("nuts-to-store", 20, |c, s| at_plant(c, s, TaskKind::Store)),
            ("pick-leaves", 5, |c, s| at_plant(c, s, TaskKind::Leaves)),
            ("picked-tree", 8, |c, s| {
                let v = at_plant(c, s, TaskKind::Leaves)?;
                Some(View {
                    up: 4.5,
                    distance: 15.0,
                    pitch: 0.05,
                    ..v
                })
            }),
            ("lay", 5, |c, s| {
                at_work(c, s, |p| p.task == Some(TaskKind::Lay))
            }),
            ("build-rack", 5, |c, s| {
                at_work(c, s, |p| {
                    matches!(p.goods.building, Some((Structure::Rack, 0.3..0.8)))
                        && p.task == Some(TaskKind::Build)
                })
            }),
            ("build-floor", 5, |c, s| {
                at_work(c, s, |p| {
                    matches!(p.goods.building, Some((Structure::Floor, 0.3..0.8)))
                        && p.task == Some(TaskKind::Build)
                })
            }),
            ("crib", 20, |c, s| {
                let full = |p: &&PersonSnap| {
                    let g = &p.goods;
                    by_day(s) && g.tier == StoreTier::Crib && g.taken > 0.5
                };
                a_store(c, s.persons.iter().find(full)?.id)
            }),
            ("build-crib", 5, |c, s| {
                at_work(c, s, |p| {
                    matches!(p.goods.building, Some((Structure::Crib, 0.3..0.8)))
                        && p.task == Some(TaskKind::Build)
                })
            }),
            ("build-spit", 5, |c, s| {
                at_work(c, s, |p| {
                    matches!(p.goods.building, Some((Structure::Spit, 0.3..0.8)))
                        && p.task == Some(TaskKind::Build)
                })
            }),
            ("bed", 15, |c, s| {
                let home = |p: &PersonSnap| p.roof.is_none();
                let p = s.persons.iter().find(|p| {
                    (6 * 60..9 * 60).contains(&(s.minute % 1440))
                        && p.task == Some(TaskKind::Sleep)
                        && p.goods.bed_share > 0.7
                        && home(p)
                })?;
                let bed = c.bed(p)?;
                view(bed.mid, 0.1, right_of(bed.way) + bed.way * 0.5, 4.2, 0.50)
            }),
            ("bed-hut", 25, |c, s| {
                let p = s.persons.iter().find(|p| {
                    (6 * 60..9 * 60).contains(&(s.minute % 1440))
                        && p.task == Some(TaskKind::Sleep)
                        && p.goods.bed_share > 0.7
                        && p.roof.is_some()
                })?;
                let bed = c.bed(p)?;
                view(bed.mid, 0.3, bed.way, 5.5, 0.30)
            }),
            ("hut-poles", 0, |_, s| {
                a_hut(s, |h| h.sleeps == 0 && h.up < 0.1 && h.wood_kg > 8)
            }),
            ("hut-half", 0, |_, s| {
                a_hut(s, |h| h.sleeps == 0 && (0.4..0.8).contains(&h.up))
            }),
            ("hut-wider", 0, |_, s| {
                a_hut(s, |h| h.sleeps > 0 && (0.3..0.9).contains(&h.up))
            }),
            ("hut-part", 0, |_, s| {
                a_hut(s, |h| (0.35..0.75).contains(&h.covered))
            }),
            ("hut-1", 0, |_, s| {
                a_hut(s, |h| h.sleeps == 1 && h.covered > 0.9)
            }),
            ("hut-2", 0, |_, s| {
                a_hut(s, |h| h.sleeps == 2 && h.covered > 0.9)
            }),
            ("hut-3", 0, |_, s| {
                a_hut(s, |h| h.sleeps == 3 && h.covered > 0.9)
            }),
            ("hut-4", 0, |_, s| {
                a_hut(s, |h| h.sleeps == 4 && h.covered > 0.9)
            }),
            ("hut-old", 5, |_, s| {
                let h = s
                    .huts
                    .iter()
                    .find(|h| h.abandoned && h.wood_kg > 0 && by_day(s))?;
                at_hut(h)
            }),
            ("camp", 45, |c, s| {
                by_day(s).then(|| a_camp(c, s, 17.0, 0.55))?
            }),
            ("camp-low", 46, |c, s| {
                by_day(s).then(|| a_camp(c, s, 12.0, 0.22))?
            }),
            ("night", 47, |c, s| {
                (s.minute % 1440 > 21 * 60).then(|| a_camp(c, s, 11.0, 0.35))?
            }),
            ("leaves", 5, |_, s| {
                walking(s, |p| p.carrying.leaves_kg > 0.0)
            }),
            ("fish", 5, |_, s| {
                walking(s, |p| p.carrying.strung.len() > 3)
            }),
            ("peel", 0, |_, s| fibre(s, true)),
            ("nettles", 0, |_, s| fibre(s, false)),
            ("knap", 0, |_, s| {
                let is = |p: &&PersonSnap| by_day(s) && p.task == Some(TaskKind::Knap);
                let p = s.persons.iter().find(is)?;
                let at = plan(Vec3::from_array(p.world_pos));
                let who = Some(p.id);
                view(at, 0.5, Vec2::new(1.0, 0.4), 4.0, 0.3).map(|v| View { who, ..v })
            }),
            ("twist", 0, |_, s| {
                let is = |p: &&PersonSnap| {
                    let w = p.work.as_ref();
                    p.task == Some(TaskKind::Twist) && w.is_some_and(|w| w.kg > 1.5) && by_day(s)
                };
                let p = s.persons.iter().find(is)?;
                let at = plan(Vec3::from_array(p.world_pos));
                let who = Some(p.id);
                view(at, 0.5, Vec2::new(1.0, 0.4), 4.0, 0.3).map(|v| View { who, ..v })
            }),
            ("tie-hut", 5, |c, s| {
                // From outside the hut, over their shoulder.
                let ties = |p: &&PersonSnap| {
                    matches!(p.goods.building, Some((Structure::Hut, 0.2..0.9)))
                        && p.task == Some(TaskKind::Build)
                };
                let p = s.persons.iter().filter(|_| by_day(s)).find(ties)?;
                let home = c.home_at(plan(Vec3::from_array(p.world_pos)))?;
                let (at, way) = c.work_place(p, home)?;
                view(at + way * 0.4, 1.0, right_of(way) - way * 0.9, 4.2, 0.25)
            }),
            ("tray", 1, |_, s| {
                walking(s, |p| {
                    p.carrying.tray && p.carrying.nuts_kg + p.carrying.berries_kg > 1.0
                })
            }),
            ("child", 0, |_, s| {
                let with_child =
                    |p: &&PersonSnap| s.persons.iter().any(|c| c.carried_by == Some(p.id));
                let walks = |p: &&PersonSnap| by_day(s) && p.walking;
                passing(s, s.persons.iter().filter(walks).find(with_child)?)
            }),
            ("strap", 1, |_, s| walking(s, |p| p.carrying.on_back > 8)),
            ("cord-at-home", 1, |c, s| {
                let p = s.persons.iter().find(|p| {
                    by_day(s) && p.goods.tied_m > 1.0 && p.goods.flakes > 0 && p.goods.trays > 0
                })?;
                a_store(c, p.id)
            }),
            ("stones", 1, |c, s| {
                let many = |p: &&PersonSnap| by_day(s) && p.goods.stones >= 4;
                a_store(c, s.persons.iter().find(many)?.id)
            }),
            ("stones-left", 1, |_, s| {
                // Where no roof hides them.
                let open = |at: Vec2| {
                    let hut = |h: &HutSnap| plan(Vec3::from_array(h.world_pos)).distance(at) < 4.0;
                    !s.huts.iter().any(hut)
                };
                let is = |l: &&crate::goods::LeftSnap| by_day(s) && l.stones > 0 && open(l.at);
                view(s.left_food.iter().find(is)?.at, 0.1, Vec2::ONE, 3.0, 0.62)
            }),
        ];
        fn fibre(s: &LiveSnapshot, tree: bool) -> Option<View> {
            // A tree has metres of strip on it, a clump some tens of nettles.
            let is = |p: &&PersonSnap| {
                let w = p.work.as_ref();
                p.task == Some(TaskKind::Strip)
                    && !p.walking
                    && w.is_some_and(|w| (w.full > 100) == tree)
            };
            let p = s.persons.iter().find(|p| by_day(s) && is(p))?;
            let (at, who) = (plan(Vec3::from_array(p.world_pos)), Some(p.id));
            let way = Vec2::from_array(p.facing_xz);
            let from = right_of(way) - way * 0.6;
            view(at, 0.9, from, 3.8, 0.2).map(|v| View { who, ..v })
        }
        /// All a couple keeps at their hearth, from above.
        fn a_couple(c: &Camps, s: &LiveSnapshot) -> Option<View> {
            s.persons.iter().find_map(|p| {
                let home = c.home(p.id)?;
                let same = |o: &&PersonSnap| {
                    o.id != p.id && o.household == p.id && c.home(o.id) == Some(home)
                };
                let other = s.persons.iter().find(same)?.id;
                let of = |id| [Item::Store(id), Item::Rack(id, 0), Item::Rack(id, 1)];
                let all = of(p.id).into_iter().chain(of(other));
                let at: Vec<Vec2> = all.filter_map(|i| Some(c.place(i)?.mid)).collect();
                let mid = at.iter().sum::<Vec2>() / at.len().max(1) as f32;
                (!at.is_empty()).then(|| view(mid, 0.2, Vec2::new(0.3, 1.0), 9.0, 0.75))?
            })
        }
        fn a_hut(s: &LiveSnapshot, is: fn(&HutSnap) -> bool) -> Option<View> {
            let fits = |h: &&HutSnap| by_day(s) && !h.abandoned && is(h);
            at_hut(s.huts.iter().find(fits)?)
        }
        fn a_camp(c: &Camps, s: &LiveSnapshot, distance: f32, pitch: f32) -> Option<View> {
            let homes = |g: &&crate::snapshot::GroupSnap| {
                let at = plan(Vec3::from_array(g.flag_pos));
                c.homes.iter().filter(|h| h.fire == at).count()
            };
            let g = s.groups.iter().max_by_key(homes)?;
            view(
                plan(Vec3::from_array(g.flag_pos)),
                0.5,
                Vec2::new(0.5, 0.85),
                distance,
                pitch,
            )
        }
        fn walking(s: &LiveSnapshot, is: fn(&PersonSnap) -> bool) -> Option<View> {
            passing(
                s,
                s.persons.iter().find(|p| by_day(s) && p.walking && is(p))?,
            )
        }
        fn passing(s: &LiveSnapshot, p: &PersonSnap) -> Option<View> {
            let r = p.route.as_ref()?;
            let at = r.sample(s.minute as f64)?;
            let way = plan(r.heading(s.minute as f64)?);
            view(
                plan(Vec3::from_array(at)),
                0.8,
                right_of(way) + way * 0.7,
                4.0,
                0.2,
            )
        }
        /// Pictures in the strip, and frames of a fortieth of a second between them.
        const STRIPS: [(&str, usize, usize); 32] = [
            ("pick-berries", 8, 30),
            ("strip-berries", 8, 1_200),
            ("strip-hazel", 8, 3_000),
            ("land-fish", 8, 10),
            ("peel", 6, 300),
            ("nettles", 6, 300),
            ("knap", 3, 30),
            ("twist", 4, 30),
            ("tie-hut", 4, 30),
            ("tray", 4, 8),
            ("child", 6, 8),
            ("strap", 4, 8),
            ("gather", 8, 60),
            ("spit", 4, 30),
            ("cook-by-hand", 4, 30),
            ("hang", 6, 200),
            ("tidy", 8, 90),
            ("nuts-to-store", 4, 30),
            ("pick-leaves", 5, 380),
            ("lay", 5, 380),
            ("build-rack", 4, 30),
            ("build-floor", 4, 30),
            ("build-crib", 4, 30),
            ("build-spit", 4, 30),
            ("leaves", 4, 30),
            ("fish", 4, 30),
            ("hare-home", 4, 30),
            ("hare-spit", 4, 30),
            ("trap-build", 4, 30),
            ("skinning", 4, 30),
            ("scrape", 4, 30),
            ("soften", 4, 30),
        ];

        let only = std::env::var("SHOTS").unwrap_or_default();
        let only: Vec<&str> = only.split(',').filter(|s| !s.is_empty()).collect();
        let mut wishes: Vec<_> = wishes
            .into_iter()
            .filter(|w| only.is_empty() || only.contains(&w.0))
            .collect();
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        for step in 1..=140 * 1440 / 7 {
            advance_valley_with_cache(&mut state, Minute(step * 7), &mut workspace);
            let day = day_of(state.minute);
            if !wishes.iter().any(|w| w.1 <= day) {
                continue;
            }
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            studio.scratch.camps.update(&world, &snap);
            wishes.retain(|&(name, from, wish)| {
                if from > day {
                    return true;
                }
                let Some(v) = wish(&studio.scratch.camps, &snap) else {
                    return true;
                };
                // Everything keeps its place, and people are put in theirs.
                studio.scratch = FrameScratch {
                    camps: std::mem::take(&mut studio.scratch.camps),
                    ..Default::default()
                };
                let camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                studio.frame(&mut world, &snap, &camera, 0.0);
                let stands = v.who.and_then(|id| studio.scratch.animator.get(id));
                let v = View {
                    at: stands.map_or(v.at, |f| plan(f.pos)),
                    ..v
                };
                let mut camera = camera;
                let y = Ground::new(&world.nav.mesh, half_cm).height(v.at.x, v.at.y);
                camera.target = Vec3::new(v.at.x, y + v.up, v.at.y);
                (camera.distance, camera.pitch) = (v.distance, v.pitch);
                // From the first side without a trunk in the way.
                let yaw = v.from.x.atan2(v.from.y);
                let clear = |yaw: f32| {
                    let ray = Vec2::from_angle(-yaw).perp();
                    world.plants.near(v.at, v.distance).all(|p| {
                        let d = plan(p.pos) - v.at;
                        let near = d.dot(ray).clamp(0.0, v.distance) * ray;
                        p.kind != PlantKind::Tree || (d - near).length() > 0.9 || d.length() < 0.9
                    })
                };
                let turns = [0.0, 0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.4, -2.4, PI];
                let turn = turns.into_iter().find(|t| clear(yaw + t));
                camera.yaw = yaw + turn.unwrap_or(0.0);
                studio.frame(&mut world, &snap, &camera, 0.0);
                let path = dir.join(format!("camp-{name}.png"));
                let who = v
                    .who
                    .and_then(|id| snap.persons.iter().find(|p| p.id == id));
                println!(
                    "{name}: day {day}, minute {}, {:?}",
                    snap.minute % 1440,
                    who.map(|p| &p.work)
                );
                if let Some(&(_, n, frames)) = STRIPS.iter().find(|s| s.0 == name) {
                    const W: usize = 460;
                    const H: usize = 640;
                    let mut sheet = vec![0u8; W * n * H * 4];
                    // A fish is landed on the minute.
                    let wait = if name == "land-fish" { 2_350 } else { 0 };
                    for _ in 0..wait {
                        studio.frame(&mut world, &snap, &camera, 1.0 / 40.0);
                    }
                    for k in 0..n {
                        for _ in 0..frames {
                            studio.frame(&mut world, &snap, &camera, 1.0 / 40.0);
                        }
                        let all = studio.picture();
                        for row in 0..H {
                            let from =
                                ((row + 130) * WIDTH as usize + (WIDTH as usize - W) / 2) * 4;
                            let to = (row * W * n + k * W) * 4;
                            sheet[to..to + W * 4].copy_from_slice(&all[from..from + W * 4]);
                        }
                    }
                    let size = ((W * n) as u32, H as u32);
                    image::save_buffer(&path, &sheet, size.0, size.1, image::ColorType::Rgba8)
                        .expect("saved");
                } else {
                    studio.frame(&mut world, &snap, &camera, 0.0);
                    let all = studio.picture();
                    image::save_buffer(&path, &all, WIDTH, HEIGHT, image::ColorType::Rgba8)
                        .expect("saved");
                }
                if name == "picked-tree" {
                    // The same with the trees round there picked almost bare.
                    let picked: Vec<usize> = (0..plant_states(&state).count())
                        .filter(|&i| {
                            world.plants.get(i).is_some_and(|p| {
                                let near = plan(p.pos).distance(v.at) < 25.0;
                                near && p.state == PlantState::Standing
                            })
                        })
                        .collect();
                    for i in picked {
                        world.plants.set_state(i, PlantState::Picked(95));
                    }
                    studio.frame(&mut world, &snap, &camera, 0.0);
                    let path = dir.join("camp-picked-tree-after.png");
                    image::save_buffer(
                        &path,
                        &studio.picture(),
                        WIDTH,
                        HEIGHT,
                        image::ColorType::Rgba8,
                    )
                    .expect("saved");
                }
                false
            });
            if wishes.is_empty() {
                break;
            }
        }
        let missed: Vec<&str> = wishes.iter().map(|w| w.0).collect();
        println!("never seen: {missed:?}");
    }

    /// One frame of something at `at`, saved as `target/pictures/hunt-{name}.png`, or a strip of
    /// frames at these seconds after the minute of the snapshot.
    #[allow(clippy::too_many_arguments)]
    fn hunt_shot(
        studio: &mut Studio,
        world: &mut StaticWorld,
        snap: &LiveSnapshot,
        at: Vec2,
        (up, far, pitch, yaw): (f32, f32, f32, f32),
        seconds: &[f32],
        name: &str,
    ) {
        let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
        let y = Ground::new(&world.nav.mesh, world.half_cm).height(at.x, at.y);
        camera.target = Vec3::new(at.x, y + up, at.y);
        (camera.distance, camera.pitch) = (far, pitch);
        // From the first side without a trunk in the way.
        let clear = |yaw: f32| {
            let ray = Vec2::from_angle(-yaw).perp();
            world.plants.near(at, far).all(|p| {
                let d = plan(p.pos) - at;
                let near = d.dot(ray).clamp(0.0, far) * ray;
                !matches!(p.kind, PlantKind::Tree | PlantKind::Hazel) || (d - near).length() > 1.6
            })
        };
        let turns =
            (0..21).map(|k| 0.15 * (k as f32 * 0.5).ceil() * if k % 2 == 0 { 1.0 } else { -1.0 });
        let turns = turns.collect::<Vec<_>>();
        let turn = turns.into_iter().find(|t| clear(yaw + t));
        camera.yaw = yaw + turn.unwrap_or(0.0);
        let mut now = 0.0;
        let mut sheet: Vec<u8> = Vec::new();
        for &second in seconds {
            while second - now > 1e-4 {
                let dt = (second - now).min(1.0 / 30.0);
                studio.frame(world, snap, &camera, dt);
                now += dt;
            }
            sheet.extend(studio.picture());
        }
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        let high = HEIGHT * seconds.len() as u32;
        let path = dir.join(format!("hunt-{name}.png"));
        image::save_buffer(path, &sheet, WIDTH, high, image::ColorType::Rgba8).expect("saved");
    }

    fn know(p: &mut Forager, skills: &[Skill]) {
        let known = skills
            .iter()
            .fold(p.lore.known_set(), |set, &s| set.with(s));
        p.lore = Lore::arriving_with(known, Minute(0));
    }

    /// People who know spears and deer hunting go about it for some days, saved as
    /// `target/pictures/hunt-*.png`: every kind of work of a hunt as it first comes about.
    /// `SHOTS=wait,throw` takes only those.
    /// `cargo test --release -p valley-app hunt_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn hunt_pictures() {
        use crate::people::Act;
        use valley_core::shots::Struck;
        use valley_core::tasks::ActionReason as R;
        type Wish = fn(&ValleyState, &Forager) -> bool;
        fn is(p: &Forager, reason: R) -> bool {
            p.task.as_ref().is_some_and(|t| t.reason == reason)
        }
        fn left(s: &ValleyState, p: &Forager) -> Option<i64> {
            let c = s.carcasses.list.iter().find(|c| {
                is(p, R::CuttingUpADeer)
                    && valley_core::geometry::distance(c.at, p.position).0 < 200
            })?;
            let since = s.minute.0 - p.task.as_ref()?.start_minute.0;
            let room = valley_core::carcass::meat_room(&s.config, p);
            Some(i64::from(c.after(since, room).1.0) * 100 / i64::from(c.whole.0.max(1)))
        }
        let shot = |s: &ValleyState, p: &Forager| {
            let now = s.minute.0 * 6_000;
            s.arms
                .log
                .iter()
                .rev()
                .find(|l| l.who == p.id && l.cs >= now)
                .copied()
        };
        fn shoots(s: &ValleyState, p: &Forager, hit: bool) -> bool {
            let now = s.minute.0 * 6_000;
            let hits = |h: Struck| matches!(h, Struck::Animal { .. });
            let shot = |l: &valley_core::shots::Shot| {
                l.who == p.id && l.cs >= now && (hits(l.hit) || !hit)
            };
            is(p, R::ShootingAnArrow) && s.arms.log.iter().any(shot)
        }
        let wishes: [(&str, Wish); 41] = [
            ("stave", |_, p| is(p, R::CuttingAStave)),
            ("bow-scrape", |_, p| is(p, R::MakingABow)),
            ("shafts", |_, p| is(p, R::CuttingShafts)),
            ("arrow-scrape", |s, p| {
                is(p, R::MakingAnArrow) && Act::of(s, p) == Act::ScrapeAnArrow
            }),
            ("arrow-heat", |s, p| {
                is(p, R::MakingAnArrow) && Act::of(s, p) == Act::HeatAnArrow
            }),
            ("bow-mark", |_, p| {
                is(p, R::PractisingShooting)
                    && p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Throw)
            }),
            ("bow-look", |_, p| {
                is(p, R::LookingForDeer) && p.weapons.bows > 0
            }),
            ("bow-stalk", |_, p| {
                is(p, R::StalkingDeer) && p.weapons.bows > 0
            }),
            ("bow-wait", |_, p| {
                is(p, R::WaitingForDeer) && p.weapons.bows > 0
            }),
            ("bow-shoot", |s, p| shoots(s, p, false)),
            ("bow-hit", |s, p| shoots(s, p, true)),
            ("bow-fetch", |_, p| is(p, R::FetchingAnArrow)),
            ("bow-carry", |_, p| {
                is(p, R::CarryingMeatHome) && p.weapons.bows > 0
            }),
            ("bow-kept", |_, p| {
                p.weapons.bows > 0
                    && p.weapons.arrows > 2
                    && p.position == p.hearth
                    && p.task.as_ref().is_some_and(|t| t.kind != TaskKind::Walk)
            }),
            ("pole", |_, p| is(p, R::CuttingAPole)),
            ("hare-throw", |s, p| {
                is(p, R::ThrowingASpear)
                    && s.arms.log.iter().any(|l| {
                        let by = |at| valley_core::geometry::distance(at, l.to).0 < 250;
                        l.who == p.id
                            && l.cs >= s.minute.0 * 6_000
                            && s.hares
                                .poses(&s.config, l.cs / 100)
                                .any(|(_, pose)| by(pose.point))
                    })
            }),
            ("scrape", |s, p| {
                is(p, R::MakingASpear) && Act::of(s, p) == Act::ScrapeASpear
            }),
            ("harden", |s, p| {
                is(p, R::MakingASpear) && Act::of(s, p) == Act::HardenASpear
            }),
            ("look", |_, p| is(p, R::LookingForDeer)),
            ("stalk", |_, p| is(p, R::StalkingDeer)),
            ("wait", |_, p| is(p, R::WaitingForDeer)),
            ("stalk-hare", |_, p| is(p, R::StalkingAHare)),
            ("drive", |_, p| is(p, R::DrivingDeer)),
            ("practice", |_, p| {
                is(p, R::PractisingThrows)
                    && p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Throw)
            }),
            ("throw", |s, p| {
                s.arms.log.iter().any(|l| {
                    l.who == p.id && l.cs >= s.minute.0 * 6_000 && is(p, R::ThrowingASpear)
                })
            }),
            ("hit", |s, p| {
                s.arms.log.iter().any(|l| {
                    l.who == p.id
                        && l.cs >= s.minute.0 * 6_000
                        && matches!(
                            l.hit,
                            Struck::Animal {
                                mark: valley_core::shots::Mark::Deer(_),
                                ..
                            }
                        )
                })
            }),
            ("hare-hit", |s, p| {
                s.arms.log.iter().any(|l| {
                    l.who == p.id
                        && l.cs >= s.minute.0 * 6_000
                        && matches!(
                            l.hit,
                            Struck::Animal {
                                mark: valley_core::shots::Mark::Hare(_),
                                ..
                            }
                        )
                })
            }),
            ("fetch", |_, p| is(p, R::FetchingASpear)),
            ("trail", |_, p| is(p, R::FollowingATrail)),
            ("search", |_, p| is(p, R::SearchingForATrail)),
            ("to-carcass", |_, p| is(p, R::GoingToACarcass)),
            ("butcher-hide", |s, p| left(s, p).is_some_and(|l| l > 97)),
            ("butcher-legs", |s, p| {
                left(s, p).is_some_and(|l| (45..80).contains(&l))
            }),
            ("butcher-ribs", |s, p| left(s, p).is_some_and(|l| l < 20)),
            ("carry", |_, p| {
                is(p, R::CarryingMeatHome)
                    && p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Walk)
            }),
            ("broken", |s, p| {
                s.arms
                    .log
                    .iter()
                    .any(|l| l.broke && l.who == p.id && l.lands <= s.minute.0 * 6_000)
            }),
            ("roast", |_, p| {
                p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Cook)
                    && p.carried.iter().any(|l| l.food == FoodKind::Venison)
            }),
            ("hang", |_, p| {
                p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Hang)
                    && p.carried.iter().any(|l| l.food == FoodKind::Venison)
            }),
            ("kept", |_, p| {
                p.hunting.kept.hides > 0
                    && p.weapons.spears > 0
                    && p.position == p.hearth
                    && p.task.as_ref().is_some_and(|t| t.kind != TaskKind::Walk)
            }),
            ("carcass", |s, p| {
                s.carcasses
                    .list
                    .iter()
                    .any(|c| c.by.contains(&p.id) && c.worked == 0)
            }),
            ("bones", |s, p| {
                s.carcasses
                    .list
                    .iter()
                    .any(|c| c.by.contains(&p.id) && c.left.0 == 0)
            }),
        ];
        let only = std::env::var("SHOTS").ok();
        let mut wanted: Vec<(&str, Wish)> = wishes
            .into_iter()
            .filter(|w| only.as_ref().is_none_or(|o| o.split(',').any(|n| n == w.0)))
            .collect();

        let mut cfg = RunSettings::default()
            .to_valley_config()
            .expect("valid")
            .skilled();
        cfg.founders = 24;
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        for p in &mut state.foragers {
            know(p, &[Skill::Spear, Skill::Hunting]);
            p.weapons.thrown = 400;
            // What hunting has brought them so far.
            for ledger in &mut p.hunting.ledgers {
                ledger.kcal = 400_000;
            }
            p.stone += 2;
            state.totals.initial_stones += 2;
            // Every other one has done better with a bow, and half of those have one.
            if p.id % 2 == 1 {
                know(p, &[Skill::Bow, Skill::Arrows]);
                for ledger in &mut p.hunting.with_bow {
                    ledger.kcal = 800_000;
                }
            }
            if p.id % 4 == 1 {
                know(p, &[Skill::Shooting]);
                p.weapons.shot = 400;
                (p.weapons.bows, p.weapons.arrows) = (1, 8);
                state.arms.bows.made += 1;
                state.arms.staves_cut += 1;
                state.arms.shafts_cut += 8;
                state.arms.of_mut(valley_core::shots::Missile::Arrow).made += 8;
            }
        }
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let days: i64 = std::env::var("DAYS").map_or(20, |d| d.parse().expect("days"));
        for minute in state.minute.0..days * 1_440 {
            advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
            if !(6 * 60..20 * 60).contains(&(minute % 1_440)) {
                continue;
            }
            if minute > 3 * 1_440 && minute % 1_440 == 9 * 60 {
                // Somebody has hit the deer nearest to them in the chest.
                let cs = minute * 6_000 + 100;
                let free = |p: &&Forager| {
                    p.alive && p.nature.work_per_mille.0 >= 1_000 && p.hunting.trail.is_none()
                };
                let deer = |p: &Forager| {
                    let far = |d: &valley_core::deer::Deer| {
                        let at = state.deer.pose(d, minute * 60).point;
                        (
                            valley_core::geometry::distance(at, p.position).0,
                            d.id,
                            (at.x.0, at.y.0),
                        )
                    };
                    let grown =
                        |d: &&valley_core::deer::Deer| !d.is_calf(&state.config, state.minute);
                    state.deer.list.iter().filter(grown).map(far).min()
                };
                let near = state
                    .foragers
                    .iter()
                    .filter(free)
                    .filter_map(|p| Some((deer(p)?, p.id)));
                if let Some(((_, id, at), who)) = near.min() {
                    use valley_core::shots::{Missile, Part as Hit};
                    let at = PointCm::new(Cm(at.0), Cm(at.1));
                    valley_core::wounds::wound(
                        &mut state,
                        id,
                        cs,
                        Hit::Chest,
                        who,
                        Missile::Spear,
                        at,
                    );
                    let trail = valley_core::hunting::Trail::new(id, Hit::Chest, cs, at);
                    state.foragers[who].hunting.trail = Some(trail);
                }
            }
            let mut found = Vec::new();
            wanted.retain(|&(name, wish)| {
                let who = state.foragers.iter().find(|p| p.alive && wish(&state, p));
                found.extend(who.map(|p| (name, p.id)));
                who.is_none()
            });
            if found.is_empty() {
                if wanted.is_empty() {
                    break;
                }
                continue;
            }
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            let metres =
                |p: PointCm| Vec2::new(p.x.0 as f32 - half_cm, p.y.0 as f32 - half_cm) * 0.01;
            for (name, id) in found {
                let p = &state.foragers[id];
                println!(
                    "{name}: minute {minute}, person {id}, {:?}",
                    p.task.as_ref().map(|t| t.reason)
                );
                studio.scratch = FrameScratch {
                    camps: std::mem::take(&mut studio.scratch.camps),
                    ..Default::default()
                };
                let far = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                studio.frame(&mut world, &snap, &far, 0.0);
                let stands = studio.scratch.animator.get(id).map(|f| plan(f.pos));
                let mut at = stands.unwrap_or_else(|| metres(p.position));
                let mut from = (0.8, 4.6, 0.22, 0.9);
                let mut seconds: Vec<f32> = vec![1.0, 2.0];
                match name {
                    "carcass" | "bones" => {
                        let mut all = state.carcasses.list.iter();
                        let c = all.find(|c| c.by.contains(&id)).expect("it lies there");
                        at = metres(c.at);
                        from = (0.2, 4.5, 0.55, 0.9);
                        seconds = vec![1.0];
                    }
                    "broken" => {
                        let mut log = state.arms.log.iter();
                        let l = log
                            .find(|l| l.broke && l.who == id && l.lands <= minute * 6_000)
                            .expect("it broke");
                        at = metres(l.to);
                        from = (0.0, 2.6, 0.75, 0.9);
                        seconds = vec![1.0];
                    }
                    "kept" | "bow-kept" => {
                        let plot = studio.scratch.camps.place(Item::Store(id)).copied();
                        at = plot.map_or(at, |p| p.mid);
                        from = (0.1, 5.0, 0.7, 0.9);
                        seconds = vec![1.0];
                    }
                    // Past the hut behind them.
                    "roast" => from = (0.6, 3.4, 0.30, 3.6),
                    "throw" | "hit" | "hare-hit" | "hare-throw" | "practice" | "bow-mark"
                    | "bow-shoot" | "bow-hit" => {
                        let l = shot(&state, p).expect("they throw");
                        let (a, b) = (metres(l.from), metres(l.to));
                        println!("  {l:?}");
                        let way = b - a;
                        // Over the shoulder of whoever throws.
                        at = a + way.normalize_or(Vec2::Y) * 1.5;
                        let back = right_of(way) * 0.8 - way;
                        from = (0.9, 5.0, 0.2, back.x.atan2(back.y));
                        let let_go = (l.cs - minute * 6_000) as f32 * 0.01;
                        let lands = (l.lands - minute * 6_000) as f32 * 0.01;
                        let fly = lands - let_go;
                        seconds = [-0.7, -0.12, 0.0].map(|t| let_go + t).to_vec();
                        seconds.extend([0.25, 0.6, 0.95].map(|t| let_go + t * fly + 0.01));
                        seconds.extend([0.3, 1.5].map(|t| lands + t));
                    }
                    _ if p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Walk) => {
                        // They walk through the picture.
                        let snap_p = snap.persons.iter().find(|s| s.id == id).expect("lives");
                        let route = snap_p.route.as_ref();
                        let here = route.and_then(|r| r.sample(minute as f64 + 1.5 / 60.0));
                        at = here.map_or(at, |h| plan(Vec3::from_array(h)));
                        let way = route.and_then(|r| r.heading(minute as f64 + 1.5 / 60.0));
                        let side = right_of(way.map_or(Vec2::Y, plan));
                        from.3 = side.x.atan2(side.y);
                    }
                    _ => {}
                }
                hunt_shot(&mut studio, &mut world, &snap, at, from, &seconds, name);
            }
        }
        println!(
            "never seen: {:?}",
            wanted.iter().map(|w| w.0).collect::<Vec<_>>()
        );
        println!("{:?}", state.arms.of(valley_core::shots::Missile::Spear));
        println!("{:?}", state.arms.of(valley_core::shots::Missile::Arrow));
    }

    /// Someone wading a stream and someone passing a tree, from the side and from above.
    ///
    /// `cargo test --release -p valley-app walking_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a graphics card, and takes a while"]
    fn walking_pictures() {
        const EACH: usize = 3;
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/walking");
        std::fs::create_dir_all(&dir).expect("folder");
        let places = &state.layout.places;
        let trunks: Vec<(usize, Vec2)> = (0..places.count)
            .filter(|&id| places.kind[id] == PlaceKind::WoodStand)
            .flat_map(|id| places.plants(id))
            .map(|tree| {
                let at = places.plant_point(tree);
                let at = Vec2::new(at.x.0 as f32 - half_cm, at.y.0 as f32 - half_cm) * 0.01;
                (tree, at)
            })
            .collect();
        let mut taken = [0; 2];
        let mut shown = std::collections::BTreeSet::new();
        // By now people know the land across the nearest streams.
        for minute in (12 * 1_440 + 9 * 60)..(14 * 1_440) {
            advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            let moments = snap
                .persons
                .iter()
                .flat_map(|p| (0..60).step_by(3).map(move |s| (p, s)));
            for (p, second) in moments {
                let Some(route) = p.route.as_ref().filter(|_| p.walking) else {
                    continue;
                };
                let now = minute as f64 + f64::from(second) / 60.0;
                let at = Vec3::from_array(route.sample(now).expect("there"));
                let way = route.heading(now).unwrap_or(Vec3::X);
                let water = Shallows::of(&world);
                let deep = water.depth_m(at.x, at.z).unwrap_or(0.0);
                let banks = [15.0, -15.0].map(|far| {
                    let p = at + way * far;
                    water.depth_m(p.x, p.z).is_none()
                });
                let here = Vec2::new(at.x, at.z);
                let trunk = trunks.iter().find(|&&(tree, trunk)| {
                    here.distance(trunk) < 0.75
                        && state.stocks.tree(&state.config, tree).felled.is_none()
                        && now - route.origin_minute > 1.0
                });
                let (what, name) = match trunk {
                    _ if deep > 0.25 && banks == [true; 2] => (0, "stream"),
                    Some(_) => (1, "tree"),
                    _ => continue,
                };
                if taken[what] == EACH || !shown.insert((what, p.id)) {
                    continue;
                }
                taken[what] += 1;
                let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                camera.target = Vec3::new(at.x, at.y + 0.6 - deep, at.z);
                let gap = trunk.map(|t| t.1.distance(here));
                println!(
                    "{name} {}: minute {minute}, {} in {deep:.2} m, trunk {gap:?}",
                    taken[what], p.id
                );
                for (view, turn, pitch, distance) in [
                    ("side", 0.0, 0.20, 9.0),
                    ("above", 0.0, 1.0, 4.5),
                    ("close", 0.6, 0.15, 5.0),
                ] {
                    camera.yaw = (-way.z).atan2(way.x) + turn;
                    (camera.pitch, camera.distance) = (pitch, distance);
                    studio.frame(&mut world, &snap, &camera, 0.0);
                    for _ in 0..second * 5 {
                        studio.frame(&mut world, &snap, &camera, 0.2);
                    }
                    let path = dir.join(format!("{name}-{}-{view}.png", taken[what]));
                    let rows = studio.picture();
                    image::save_buffer(&path, &rows, WIDTH, HEIGHT, image::ColorType::Rgba8)
                        .expect("saved");
                }
            }
            if taken == [EACH; 2] {
                break;
            }
        }
        assert!(taken[0] > 0 && taken[1] > 0, "{taken:?}");
    }

    /// Pictures of dressed people, saved as `target/pictures/clothes-*.png`: founders at work on a
    /// spring day, dressed by hand, from a cape alone to everything there is.
    ///
    /// `cargo test --release -p valley-app clothes_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn clothes_pictures() {
        /// Cape, leggings, shoes and tunic, and whether they are of hares' skins.
        const WORN: [([i64; 4], u8); 6] = [
            ([500, 0, 0, 0], 0),
            ([500, 0, 0, 0], 1),
            ([500, 500, 500, 0], 0),
            ([0, 500, 500, 500], 0),
            ([0, 500, 500, 500], 8),
            ([500, 500, 500, 500], 0),
        ];
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        let mut shown = std::collections::BTreeSet::new();
        for minute in (1_440 + 9 * 60)..(3 * 1_440) {
            advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
            let air = state.sky.now.air;
            state.sky.now.air = 200;
            let people = state
                .foragers
                .iter_mut()
                .filter(|p| p.nature.weight_kg.0 > 40);
            for (p, (hours, of_hare)) in people.zip(WORN) {
                (p.clothes.hours, p.clothes.of_hare) = (hours, of_hare);
            }
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            state.sky.now.air = air;
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            let dressed = state.foragers.iter().filter(|p| p.clothes.hours != [0; 4]);
            for (look, person) in dressed.enumerate() {
                let p = &snap.persons[person.id];
                let way = match p.route.as_ref().filter(|_| p.walking) {
                    Some(route) => route.heading(minute as f64).unwrap_or(Vec3::X),
                    None => continue,
                };
                if !shown.insert(look) {
                    continue;
                }
                let route = p.route.as_ref().expect("walking");
                let at = Vec3::from_array(route.sample(minute as f64).expect("there"));
                let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                camera.target = at + Vec3::Y * 0.8;
                (camera.pitch, camera.distance) = (0.18, 4.0);
                for (view, turn) in [("side", 0.3), ("back", 1.9)] {
                    camera.yaw = (-way.z).atan2(way.x) + turn;
                    studio.frame(&mut world, &snap, &camera, 0.0);
                    let path = dir.join(format!("clothes-{look}-{view}.png"));
                    let rows = studio.picture();
                    image::save_buffer(&path, &rows, WIDTH, HEIGHT, image::ColorType::Rgba8)
                        .expect("saved");
                }
            }
            if shown.len() == WORN.len() {
                break;
            }
        }
        assert_eq!(shown.len(), WORN.len(), "all of them seen walking");
    }

    /// Pictures of capes in the poses people have, saved as `target/pictures/cape-*.png`. The people
    /// are put there for the picture only.
    ///
    /// `cargo test --release -p valley-app cape_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn cape_pictures() {
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(1_440 + 5 * 60), &mut workspace);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        snap.huts.clear();
        // By a fire with few trees round it.
        let trees = |at: [f32; 3]| world.plants.near(plan(Vec3::from_array(at)), 7.0).count();
        let fire = snap.groups.iter().map(|g| g.flag_pos);
        let fire = fire.min_by_key(|&at| trees(at)).expect("a camp");
        let mut grown = snap.persons.clone();
        grown.retain(|p| p.age_years > 16.0);
        grown.truncate(4);
        assert_eq!(grown.len(), 4);
        snap.persons = grown;

        let worn = |of_hare: bool, all: bool| {
            let rest = all.then_some(false);
            let mut worn = [rest; Garment::COUNT];
            worn[Garment::Cape as usize] = Some(of_hare);
            worn
        };
        let with = |change: fn(&mut Carrying)| {
            let mut with = Carrying::default();
            change(&mut with);
            with
        };
        let bare = || with(|_| {});
        let thrown = |t: f32| {
            let mut with = with(|w| w.spears = 1);
            with.throwing = Some(t);
            with
        };
        type Shown = (Option<TaskKind>, bool, f32, Carrying);
        let rows: [(&str, [Shown; 4]); 5] = [
            (
                "stand",
                [
                    (None, false, 0.0, bare()),
                    (Some(TaskKind::Walk), true, 0.0, bare()),
                    (Some(TaskKind::Walk), true, 0.25, bare()),
                    (Some(TaskKind::Wait), false, 0.3, with(|w| w.spears = 2)),
                ],
            ),
            (
                "sit",
                [
                    (Some(TaskKind::Rest), false, 0.2, bare()),
                    (Some(TaskKind::Rest), false, 12.2, bare()),
                    (Some(TaskKind::Rest), false, 24.2, bare()),
                    (Some(TaskKind::Rest), false, 0.3, with(|w| w.huddled = true)),
                ],
            ),
            (
                "carry",
                [
                    (Some(TaskKind::Walk), true, 0.1, with(|w| w.sticks = 9)),
                    (Some(TaskKind::Walk), true, 0.4, with(|w| w.log = true)),
                    (
                        Some(TaskKind::Walk),
                        true,
                        0.6,
                        with(|w| w.venison_kg = 14.0),
                    ),
                    (
                        Some(TaskKind::Walk),
                        true,
                        0.9,
                        with(|w| (w.nuts_kg, w.tray) = (2.0, true)),
                    ),
                ],
            ),
            (
                "throw",
                [
                    (Some(TaskKind::Throw), false, 0.0, thrown(-0.5)),
                    (Some(TaskKind::Throw), false, 0.0, thrown(-0.1)),
                    (Some(TaskKind::Throw), false, 0.0, thrown(0.1)),
                    (Some(TaskKind::Throw), false, 0.0, thrown(0.5)),
                ],
            ),
            (
                "work",
                [
                    (Some(TaskKind::Sleep), false, 0.2, bare()),
                    (Some(TaskKind::Gather), false, 0.3, bare()),
                    (Some(TaskKind::Cut), false, 0.2, with(|w| w.axe = true)),
                    (Some(TaskKind::Cook), false, 0.3, bare()),
                ],
            ),
        ];
        let ground = |x: f32, z: f32| Ground::new(&world.nav.mesh, half_cm).height(x, z);
        let middle = Vec2::new(fire[0], fire[2]) + Vec2::new(0.0, 2.4);
        for (i, p) in snap.persons.iter_mut().enumerate() {
            let at = middle + Vec2::X * (1.25 * (1.5 - i as f32));
            p.world_pos = [at.x, ground(at.x, at.y), at.y];
            p.facing_xz = [0.0, 1.0];
            (p.route, p.plant, p.work, p.on_lap_of) = (None, None, None, None);
            (p.carried_by, p.walking, p.task) = (None, false, None);
        }
        let target = Vec3::new(middle.x, ground(middle.x, middle.y) + 0.75, middle.y);
        for (name, row) in &rows {
            for (look, of_hare, all) in [
                ("hide", false, false),
                ("all", false, true),
                ("hare", true, true),
            ] {
                if look != "hide" && !matches!(*name, "stand" | "sit") {
                    continue;
                }
                studio.staged.clear();
                for (p, (task, moving, cycle, with)) in snap.persons.iter().zip(row) {
                    let mut with = with.clone();
                    with.worn = worn(of_hare, all);
                    let motion = Motion {
                        moving: *moving,
                        cycle: *cycle,
                        strides: *cycle,
                        stride: 1.35,
                        ..Motion::default()
                    };
                    studio
                        .staged
                        .push((p.id, Figure::staged(*task, motion, 3, with)));
                }
                for (view, minute, turn, pitch) in [
                    ("front", 11 * 60, 0.25_f32, 0.12),
                    ("side", 11 * 60, 1.15, 0.12),
                    ("back", 11 * 60, 2.8, 0.20),
                    ("night", 0, 0.45, 0.15),
                ] {
                    if look != "hide" && view == "night" {
                        continue;
                    }
                    snap.minute = 1_440 + minute;
                    let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                    (camera.target, camera.pitch, camera.distance) = (target, pitch, 4.6);
                    camera.yaw = turn;
                    studio.frame(&mut world, &snap, &camera, 0.0);
                    let path = dir.join(format!("cape-{name}-{look}-{view}.png"));
                    image::save_buffer(
                        &path,
                        &studio.picture(),
                        WIDTH,
                        HEIGHT,
                        image::ColorType::Rgba8,
                    )
                    .expect("saved");
                }
            }
        }
    }

    /// Pictures of hares, saved as `target/pictures/hare-*.png`: every way they hold themselves in a
    /// row, in summer and in winter coat, and real ones by day, at dusk and running from somebody.
    /// `cargo test --release -p valley-app hare_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn hare_pictures() {
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        let mut wanted = vec![
            Doing::Resting,
            Doing::Feeding,
            Doing::Hopping,
            Doing::Running,
        ];
        for minute in (10 * 60)..(30 * 60) {
            advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            let metres =
                |p: PointCm| Vec2::new(p.x.0 as f32 - half_cm, p.y.0 as f32 - half_cm) * 0.01;
            let found: Vec<(Doing, Vec2)> = state
                .hares
                .poses(&state.config, minute * 60)
                .map(|(_, p)| (p.doing, metres(p.point)))
                .filter(|(doing, _)| wanted.contains(doing))
                .collect();
            for (doing, at) in found {
                let Some(i) = wanted.iter().position(|&d| d == doing) else {
                    continue;
                };
                wanted.remove(i);
                let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                let y = Ground::new(&world.nav.mesh, half_cm).height(at.x, at.y);
                camera.target = Vec3::new(at.x, y + 0.15, at.y);
                (camera.distance, camera.pitch) = (2.6, 0.45);
                studio.frame(&mut world, &snap, &camera, 0.0);
                studio.frame(&mut world, &snap, &camera, 0.0);
                println!("{doing:?}: minute {minute} at {at}");
                let path = dir.join(format!("hare-{doing:?}.png"));
                image::save_buffer(
                    &path,
                    &studio.picture(),
                    WIDTH,
                    HEIGHT,
                    image::ColorType::Rgba8,
                )
                .expect("saved");
                if doing != Doing::Resting {
                    continue;
                }
                for (name, fraction) in [("summer", 0.25), ("winter", 0.75)] {
                    camera.distance = 3.4;
                    camera.yaw = 0.0;
                    camera.pitch = 0.22;
                    studio.frame(&mut world, &snap, &camera, 0.0);
                    let goods = &mut studio.scratch.goods;
                    let mut ground = Ground::new(&world.nav.mesh, half_cm);
                    for (k, stance) in Stance::all().iter().enumerate() {
                        let x = at.x + (k as f32 - 3.5) * 0.62;
                        let lay = ground.lay(x, at.y, 0.2);
                        let root = if k == 7 {
                            lying_dead(lay, 0.9)
                        } else {
                            lay * Mat4::from_rotation_y(1.1)
                        };
                        place_hare(root, stance, coat(fraction), |thing, m, c| {
                            push_thing(goods, thing, m, c);
                        });
                    }
                    studio.frame(&mut world, &snap, &camera, 0.0);
                    let path = dir.join(format!("hare-row-{name}.png"));
                    image::save_buffer(
                        &path,
                        &studio.picture(),
                        WIDTH,
                        HEIGHT,
                        image::ColorType::Rgba8,
                    )
                    .expect("saved");
                    studio.scratch.goods_at = None;
                }
            }
            if wanted.is_empty() {
                break;
            }
        }
        println!("never seen: {wanted:?}");
    }

    /// The wild foods and the work with them as they first come about, saved as
    /// `target/pictures/hunt-wild-*.png`. `SHOTS=dig,leach` takes only those.
    /// `cargo test --release -p valley-app wild_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn wild_pictures() {
        use valley_core::ducks::Doing;
        use valley_core::food::{FoodKind, FoodLot};
        use valley_core::nets::SetKind;
        use valley_core::tasks::ActionReason as R;
        use valley_core::view::PlaceKind;
        type Shot = (Option<usize>, Vec2, (f32, f32, f32, f32));
        type Wish = fn(&ValleyState, &LiveSnapshot) -> Option<Shot>;
        fn metres(s: &ValleyState, p: PointCm) -> Vec2 {
            let half = s.config.valley_size_cm.0 as f32 * 0.5;
            Vec2::new(p.x.0 as f32 - half, p.y.0 as f32 - half) * 0.01
        }
        fn growing(s: &ValleyState, kind: PlaceKind, far: f32) -> Option<Shot> {
            let places = &s.layout.places;
            // Mushrooms come and go within days, so few stand at once.
            let share = if kind == PlaceKind::Mushrooms { 10 } else { 2 };
            let enough = valley_core::places::laden_bush(&s.config, kind) / 1_000 / share;
            let at = (0..places.kind.len())
                .filter(|&i| places.kind[i] == kind)
                .flat_map(|i| places.plants(i))
                .find(|&plant| i64::from(s.stocks.food[plant]) > enough)?;
            Some((
                None,
                metres(s, places.plant_point(at)),
                (far * 0.12, far, 0.35, 0.8),
            ))
        }
        fn busy(s: &ValleyState, n: &LiveSnapshot, is: fn(R) -> bool) -> Option<Shot> {
            let at_it = |p: &&PersonSnap| {
                !p.walking && s.foragers[p.id].task.as_ref().is_some_and(|t| is(t.reason))
            };
            let p = n.persons.iter().find(at_it)?;
            Some((
                Some(p.id),
                plan(Vec3::from_array(p.world_pos)),
                (0.6, 3.6, 0.3, 0.9),
            ))
        }
        fn cooks(s: &ValleyState, n: &LiveSnapshot, is: fn(&FoodLot) -> bool) -> Option<Shot> {
            let cooking = |p: &&PersonSnap| {
                p.task == Some(TaskKind::Cook) && s.foragers[p.id].carried.iter().any(is)
            };
            let p = n.persons.iter().find(cooking)?;
            Some((
                Some(p.id),
                plan(Vec3::from_array(p.world_pos)),
                (0.5, 3.4, 0.3, 0.9),
            ))
        }
        fn rack(s: &ValleyState, is: fn(FoodKind) -> bool) -> Option<Shot> {
            let hangs = |p: &&Forager| p.larder.hanging.iter().any(|h| is(h.food));
            let p = s.foragers.iter().find(hangs)?;
            Some((None, metres(s, p.hearth), (0.8, 6.0, 0.4, 0.8)))
        }
        fn ducks(s: &ValleyState, doing: Doing, how: (f32, f32, f32, f32)) -> Option<Shot> {
            let second = s.minute.0 * 60;
            let mut poses = s
                .ducks
                .list
                .iter()
                .filter_map(|d| s.ducks.pose(&s.config, d, second));
            poses
                .find(|p| p.doing == doing)
                .map(|p| (None, metres(s, p.point), how))
        }
        fn in_water(_: &ValleyState, snap: &LiveSnapshot, kind: SetKind) -> Option<Shot> {
            let full = |t: &&SetSnap| {
                t.kind == kind && (kind == SetKind::Net || t.fish.len() + t.ducks > 0)
            };
            let set = snap.sets.iter().find(full)?;
            Some((None, set.at, (0.0, 6.5, 0.65, 0.8)))
        }
        fn goes(s: &ValleyState, n: &LiveSnapshot, is: fn(R) -> bool) -> Option<Shot> {
            let going = |p: &&PersonSnap| {
                p.walking && s.foragers[p.id].task.as_ref().is_some_and(|t| is(t.reason))
            };
            let p = n.persons.iter().find(going)?;
            Some((
                Some(p.id),
                plan(Vec3::from_array(p.world_pos)),
                (0.8, 4.4, 0.2, 0.9),
            ))
        }
        let wishes: Vec<(&str, i64, Wish)> = vec![
            ("burdock", 1, |s, _| growing(s, PlaceKind::Burdock, 3.2)),
            ("reedmace", 1, |s, _| growing(s, PlaceKind::Reedmace, 7.0)),
            ("dig", 1, |s, n| busy(s, n, |r| r == R::DiggingRoots)),
            ("roots-roast", 1, |s, n| {
                cooks(s, n, |l| {
                    l.food == FoodKind::Roots || l.food == FoodKind::CookedRoots
                })
            }),
            ("roots-rack", 1, |s, _| {
                rack(s, |f| matches!(f, FoodKind::Roots | FoodKind::DriedRoots))
            }),
            ("mushrooms", 1, |s, _| growing(s, PlaceKind::Mushrooms, 2.4)),
            ("pick-mushrooms", 1, |s, n| {
                busy(s, n, |r| r == R::PickingMushrooms)
            }),
            ("acorns", 1, |s, _| growing(s, PlaceKind::Oak, 9.0)),
            ("gather-acorns", 1, |s, n| {
                busy(s, n, |r| r == R::GatheringAcorns)
            }),
            ("leach", 1, |s, n| busy(s, n, |r| r == R::LeachingAcorns)),
            ("nest", 8, |s, _| {
                let sat = |n: &&valley_core::ducks::Nest| s.minute.0 - n.begun.0 > 4 * 1_440;
                let nest = s.ducks.nests.iter().find(sat)?;
                Some((None, metres(s, nest.at), (0.1, 1.9, 0.75, 0.6)))
            }),
            ("eggs", 6, |s, n| busy(s, n, |r| r == R::TakingEggs)),
            ("ducks", 2, |s, _| {
                ducks(s, Doing::Feeding, (0.1, 5.0, 0.35, 0.8))
            }),
            ("ducks-fly", 1, |s, _| {
                // Where one well up in the air will be when the picture is taken.
                let second = s.minute.0 * 60;
                let flies = |d: &valley_core::ducks::Duck, at: i64| {
                    let pose = s.ducks.pose(&s.config, d, at);
                    pose.filter(|p| p.doing == Doing::Flying)
                };
                let up = |d| flies(d, second - 7).and(flies(d, second + 8));
                let duck = s.ducks.list.iter().find(|d| up(*d).is_some())?;
                let point = flies(duck, second + 1)?.point;
                Some((None, metres(s, point), (21.0, 6.0, 0.5, 0.5)))
            }),
            ("weave", 0, |s, n| {
                busy(s, n, |r| r == R::Making(SetKind::Basket))
            }),
            ("knot", 0, |s, n| {
                busy(s, n, |r| r == R::Making(SetKind::Net))
            }),
            ("nooses", 0, |s, n| {
                let (who, at, _) = busy(s, n, |r| r == R::Making(SetKind::Nooses))?;
                Some((who, at, (0.6, 3.6, 0.5, 4.0)))
            }),
            ("carry-basket", 0, |s, n| {
                goes(s, n, |r| r == R::GoingToSet(SetKind::Basket))
            }),
            ("carry-net", 0, |s, n| {
                goes(s, n, |r| r == R::GoingToSet(SetKind::Net))
            }),
            ("pull-bracken", 0, |s, n| {
                let pulls = |p: &&PersonSnap| {
                    let task = s.foragers[p.id].task.as_ref();
                    !p.walking
                        && task.is_some_and(|t| {
                            t.kind == TaskKind::Leaves
                                && s.minute.0 > t.start_minute.0
                                && t.place_id.is_some_and(|id| {
                                    s.layout.places.kind[id] == PlaceKind::Bracken
                                })
                        })
                };
                let p = n.persons.iter().find(pulls)?;
                let at = plan(Vec3::from_array(p.world_pos));
                Some((Some(p.id), at, (0.6, 4.4, 0.35, 0.9)))
            }),
            ("carry-bracken", 0, |s, n| {
                let carries = |p: &&PersonSnap| p.walking && s.foragers[p.id].bracken.0 > 2;
                let p = n.persons.iter().find(carries)?;
                let at = plan(Vec3::from_array(p.world_pos));
                Some((Some(p.id), at, (0.8, 4.0, 0.2, 0.9)))
            }),
            ("set", 0, |s, n| busy(s, n, |r| matches!(r, R::Setting(_)))),
            ("empty", 0, |s, n| {
                busy(s, n, |r| matches!(r, R::Emptying(_)))
            }),
            ("apart", 0, |s, n| {
                let (who, at, _) = busy(s, n, |r| r == R::TakingApartAShelter)?;
                Some((who, at, (0.8, 6.0, 0.35, 0.9)))
            }),
            ("laid-bark", 0, |s, _| {
                let laid = |h: &&valley_core::huts::Hut| {
                    h.ruined() && h.fallen.is_some_and(|f| f.sleeps == 0)
                };
                let heap = s.huts.iter().find(laid)?;
                Some((None, metres(s, heap.position), (0.3, 6.0, 0.45, 0.8)))
            }),
            ("clear-camp", 0, |s, n| {
                let (who, at, _) = busy(s, n, |r| r == R::ClearingTheCamp)?;
                Some((who, at, (0.8, 5.0, 0.45, 0.9)))
            }),
            ("lay-log", 0, |s, n| {
                let (who, at, _) = busy(s, n, |r| r == R::LayingALog)?;
                Some((who, at, (0.8, 5.0, 0.45, 0.9)))
            }),
            ("kept-camp", 12, |s, _| {
                let kept = |g: &&valley_core::camp_care::CampGround| {
                    (0..10).filter(|&k| g.seats(k)).count() > 4
                };
                let ground = s.grounds.iter().find(kept)?;
                Some((None, metres(s, ground.at), (0.5, 9.0, 0.6, 0.9)))
            }),
            ("basket", 0, |s, n| in_water(s, n, SetKind::Basket)),
            ("net", 0, |s, n| in_water(s, n, SetKind::Net)),
            ("duck-noosed", 0, |s, n| in_water(s, n, SetKind::Nooses)),
            ("bucket-peel", 0, |s, n| {
                busy(s, n, |r| r == R::PeelingBirch)
            }),
            ("bucket", 0, |s, _| {
                let full = |p: &&Forager| p.bucket.is_some_and(|b| b.water.0 > 0);
                let p = s.foragers.iter().find(full)?;
                Some((None, metres(s, p.hearth), (0.4, 5.0, 0.45, 0.8)))
            }),
            ("bucket-drink", 0, |s, n| {
                // From the side, clear of the shelter they sit by.
                let (who, at, _) = busy(s, n, |r| r == R::DrinkingFromABucket)?;
                Some((who, at, (0.3, 2.6, 0.45, 5.6)))
            }),
            ("bucket-fetch", 0, |s, n| {
                goes(s, n, |r| r == R::FetchingWater)
            }),
            ("bucket-fill", 0, |s, n| {
                busy(s, n, |r| r == R::FillingABucket)
            }),
            ("bucket-carry", 0, |s, n| {
                goes(s, n, |r| r == R::TakingWaterHome)
            }),
            ("duck-roast", 0, |s, n| {
                cooks(s, n, |l| {
                    l.food == FoodKind::Duck || l.food == FoodKind::CookedDuck
                })
            }),
        ];
        let only = std::env::var("SHOTS").ok();
        let mut wanted: Vec<_> = wishes
            .into_iter()
            .filter(|w| only.as_ref().is_none_or(|o| o.split(',').any(|n| n == w.0)))
            .collect();
        let cfg = RunSettings::default()
            .to_valley_config()
            .expect("valid")
            .skilled();
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        for step in 1..=85 * 1440 / 7 {
            advance_valley_with_cache(&mut state, Minute(step * 7), &mut workspace);
            let day = day_of(state.minute);
            let light = (9 * 60..17 * 60).contains(&(state.minute.0 % 1440));
            if !light || !wanted.iter().any(|w| w.1 <= day) {
                continue;
            }
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            studio.scratch.camps.update(&world, &snap);
            wanted.retain(|&(name, from, wish)| {
                let Some((who, at, how)) = (from <= day).then(|| wish(&state, &snap)).flatten()
                else {
                    return true;
                };
                studio.scratch = FrameScratch {
                    camps: std::mem::take(&mut studio.scratch.camps),
                    ..Default::default()
                };
                let camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                studio.frame(&mut world, &snap, &camera, 0.0);
                let stands = who.and_then(|id| studio.scratch.animator.get(id));
                let at = stands.map_or(at, |f| plan(f.pos));
                println!(
                    "{name}: day {day}, minute {}, {who:?} at {at}",
                    snap.minute % 1440
                );
                let name = format!("wild-{name}");
                hunt_shot(&mut studio, &mut world, &snap, at, how, &[0.0, 0.8], &name);
                false
            });
            if wanted.is_empty() {
                break;
            }
        }
        let missed: Vec<&str> = wanted.iter().map(|w| w.0).collect();
        println!("never seen: {missed:?}");
    }

    /// Saves what the camera sees from `far` metres off `at`.
    #[allow(clippy::too_many_arguments)]
    fn deer_shot(
        studio: &mut Studio,
        world: &mut StaticWorld,
        snap: &LiveSnapshot,
        at: Vec2,
        (far, pitch, yaw, lens): (f32, f32, f32, f32),
        after: f32,
        name: &str,
    ) {
        let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
        let y = Ground::new(&world.nav.mesh, world.half_cm).height(at.x, at.y);
        camera.target = Vec3::new(at.x, y + 0.6, at.y);
        (camera.distance, camera.pitch, camera.yaw) = (far, pitch, yaw);
        camera.fov_y = lens.to_radians();
        studio.frame(world, snap, &camera, 0.0);
        studio.frame(world, snap, &camera, after);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        image::save_buffer(
            dir.join(format!("deer-{name}.png")),
            &studio.picture(),
            WIDTH,
            HEIGHT,
            image::ColorType::Rgba8,
        )
        .expect("saved");
    }

    /// Deer as they are in the valley `days` after its start, saved as `target/pictures/deer-*.png`:
    /// groups feeding, lying, drinking and walking by day, near and far, and running from somebody.
    fn deer_scenes(season: &str, days: i64) {
        use valley_core::deer::{Doing, Species, walk_past};
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        if days > 0 {
            // Without people the days go by quickly.
            for p in &mut state.foragers {
                p.alive = false;
            }
        }
        let start = days * 1_440 + 10 * 60;
        advance_valley_with_cache(&mut state, Minute(start), &mut workspace);
        let metres = |p: PointCm| Vec2::new(p.x.0 as f32 - half_cm, p.y.0 as f32 - half_cm) * 0.01;
        let mut wanted: Vec<(Species, Doing)> = Vec::new();
        for species in Species::ALL {
            for doing in [
                Doing::Feeding,
                Doing::Chewing,
                Doing::Drinking,
                Doing::Walking,
            ] {
                wanted.push((species, doing));
            }
        }
        for minute in (start..start + 3 * 1_440).step_by(2) {
            // Only by good light.
            if !(8 * 60..16 * 60).contains(&(minute % 1_440)) {
                continue;
            }
            advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
            let mut found = Vec::new();
            for &(species, doing) in &wanted {
                let least = if species == Species::Red && days > 0 {
                    4
                } else {
                    2
                };
                let same = |id: &&u32| {
                    let deer = state.deer.get(**id).expect("lives");
                    state.deer.pose(deer, minute * 60 + 1).doing == doing
                };
                let herd = state.deer.herds.iter().find(|h| {
                    let alike = h.members.iter().filter(same).count();
                    h.species == species
                        && h.members.len() >= least
                        && (alike * 3 >= h.members.len() * 2
                            || doing == Doing::Drinking && alike > 0)
                });
                if let Some(herd) = herd {
                    let who = herd.members.iter().find(same).expect("one of them");
                    let deer = state.deer.get(*who).expect("lives");
                    let at = state.deer.pose(deer, minute * 60 + 1).point;
                    found.push((species, doing, herd.members.len(), metres(at)));
                }
            }
            if found.is_empty() {
                continue;
            }
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            for (species, doing, many, at) in found {
                wanted.retain(|w| *w != (species, doing));
                println!("{season} {species:?} {doing:?}: {many} at minute {minute}, {at}");
                let name = format!("{season}-{species:?}-{doing:?}").to_lowercase();
                let shot = (13.0, 0.30, 0.6, 46.0);
                deer_shot(&mut studio, &mut world, &snap, at, shot, 0.0, &name);
                if (species, doing) == (Species::Red, Doing::Feeding) {
                    // From far off through a long lens.
                    for (far, lens) in [(45.0, 30.0), (140.0, 9.0), (420.0, 3.0)] {
                        let name = format!("{name}-{far}m");
                        let shot = (far, 0.75, 0.6, lens);
                        deer_shot(&mut studio, &mut world, &snap, at, shot, 0.0, &name);
                    }
                }
            }
            if wanted.is_empty() {
                break;
            }
        }
        println!("{season}, never seen: {wanted:?}");

        // Somebody walks up to the biggest group, the next morning.
        let next = (state.minute.0 / 1_440 + 1) * 1_440 + 10 * 60;
        advance_valley_with_cache(&mut state, Minute(next), &mut workspace);
        for species in Species::ALL {
            let now = state.minute.0 * 60;
            let herds = state.deer.herds.iter().filter(|h| h.species == species);
            let herd = herds.max_by_key(|h| h.members.len()).expect("a group");
            let (id, to) = (herd.members[0], state.deer.centre(herd, now));
            let from = PointCm::new(Cm(to.x.0 - 14_000), to.y);
            walk_past(&mut state, Minute(now / 60), &[(from, 0), (to, 120_000)]);
            let deer = state.deer.get(id).expect("lives");
            let first = |doing| (now..now + 600).find(|&s| state.deer.pose(deer, s).doing == doing);
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for (doing, wait) in [
                (Doing::Watching, 4),
                (Doing::Running, 3),
                (Doing::Trotting, 4),
            ] {
                let Some(second) = first(doing).map(|s| s + wait) else {
                    println!("{season} {species:?} never {doing:?}");
                    continue;
                };
                let at = metres(state.deer.pose(deer, second).point);
                let name = format!("{season}-{species:?}-{doing:?}").to_lowercase();
                let after = (second - now) as f32 + 0.3;
                let shot = (15.0, 0.30, 0.6, 46.0);
                deer_shot(&mut studio, &mut world, &snap, at, shot, after, &name);
            }
        }
    }

    /// `cargo test --release -p valley-app deer_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn deer_pictures_in_summer() {
        deer_scenes("summer", 0);
    }

    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn deer_pictures_in_the_rut() {
        deer_scenes("rut", 19);
    }

    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn deer_pictures_in_winter() {
        deer_scenes("winter", 40);
    }

    /// Sheets of the drawn deer alone: everything they do, and every kind of deer by season.
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn deer_pictures_of_models() {
        use crate::deer::{Stance, Stride, look_of, place_deer};
        use valley_core::deer::{Deer, Doing, Species};
        let cfg = RunSettings {
            world_km: 2,
            ..RunSettings::default()
        }
        .to_valley_config()
        .expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let year_minutes = i64::from(cfg.days_per_year) * 1_440;
        let mut state = create_valley_with_shore(cfg.clone(), true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(11 * 60), &mut workspace);
        let mut world = extract_static_world(1, &state, bed);
        // Nothing in the way.
        world.plant_instances = Default::default();
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        let herd = state.deer.herds.iter().max_by_key(|h| h.members.len());
        let middle = state.deer.centre(herd.expect("a group"), 0);
        let at = Vec2::new(middle.x.0 as f32 - half_cm, middle.y.0 as f32 - half_cm) * 0.01;
        let some = state.deer.list[0].clone();
        let deer = |species, female, months: i64, minute: i64| {
            let mut deer: Deer = some.clone();
            (deer.id, deer.species, deer.female) = (5, species, female);
            deer.birth = Minute(minute - months * year_minutes / 12);
            deer
        };
        let still = |doing| (Stance::of(doing), Stride::STILL);
        let going = |doing, speed: f32, phase: f32| {
            (Stance::of(doing), Stride::at(doing, speed, phase, 1.1))
        };
        // `year` counts from the spring equinox; the valley starts a third of the way through.
        let minute_of = |year: f32| ((year - 0.33).rem_euclid(1.0) * year_minutes as f32) as i64;
        let doings = [
            still(Doing::Standing),
            still(Doing::Watching),
            still(Doing::Feeding),
            still(Doing::Drinking),
            still(Doing::Lying),
            still(Doing::Chewing),
            going(Doing::Walking, 1.25, 0.1),
            going(Doing::Walking, 1.25, 0.6),
            going(Doing::Trotting, 4.0, 0.1),
            going(Doing::Trotting, 4.0, 0.45),
            going(Doing::Running, 11.0, 0.05),
            going(Doing::Running, 11.0, 0.40),
            going(Doing::Running, 11.0, 0.60),
            going(Doing::Running, 11.0, 0.90),
        ];
        let mut sheets = Vec::new();
        for (species, name) in [(Species::Red, "red"), (Species::Roe, "roe")] {
            let all: Vec<_> = (doings.iter())
                .map(|&(a, b)| (deer(species, true, 60, minute_of(0.3)), a, b, 0.3))
                .collect();
            sheets.push((format!("model-{name}-doing"), all));
            let kinds = [
                (true, 60),
                (false, 90),
                (false, 40),
                (false, 16),
                (true, 2),
                (true, 7),
            ];
            for (season, year) in [
                ("may", 0.12),
                ("july", 0.32),
                ("october", 0.55),
                ("january", 0.8),
            ] {
                let all: Vec<_> = (kinds.iter())
                    .map(|&(female, months)| {
                        let (stance, stride) = still(Doing::Standing);
                        let deer =
                            deer(species, female, months, minute_of(year) + 10 * year_minutes);
                        (deer, stance, stride, year)
                    })
                    .collect();
                sheets.push((format!("model-{name}-{season}"), all));
            }
        }
        for (name, all) in sheets {
            let small = if name.contains("roe") { 0.6 } else { 1.0 };
            let columns = if all.len() > 7 { 5 } else { 3 };
            let far = 1.75 * columns as f32 * small;
            // The scene once without them, to lay out the goods they are put with.
            deer_shot(
                &mut studio,
                &mut world,
                &snap,
                at,
                (far, 0.42, 0.0, 46.0),
                0.0,
                &name,
            );
            let goods = &mut studio.scratch.goods;
            let mut ground = Ground::new(&world.nav.mesh, half_cm);
            for (k, (deer, stance, stride, year)) in all.iter().enumerate() {
                let (column, row) = (k % columns, k / columns);
                let x = at.x + (column as f32 - (columns as f32 - 1.0) * 0.5) * 2.5 * small;
                let z = at.y + (0.5 - row as f32) * 3.0 * small;
                let minute = Minute(minute_of(*year) + 10 * year_minutes);
                let minute = if name.contains("doing") {
                    Minute(minute_of(*year))
                } else {
                    minute
                };
                let look = look_of(deer, &cfg, minute, *year);
                place_deer(
                    Vec2::new(x, z),
                    1.15,
                    stance,
                    stride,
                    &look,
                    |x, z| ground.height(x, z),
                    |part, m, c| push_thing(goods, Thing::Deer(part), m, c),
                );
            }
            deer_shot(
                &mut studio,
                &mut world,
                &snap,
                at,
                (far, 0.42, 0.0, 46.0),
                0.0,
                &name,
            );
            studio.scratch.goods_at = None;
        }
    }

    /// Frame times for a 7 km valley with all its plants.
    /// `cargo test --release -p valley-app million -- --ignored --nocapture`
    #[test]
    #[ignore = "measurement; needs a graphics card"]
    fn million_tree_frame_time() {
        let instance = wgpu::Instance::default();
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .expect("graphics card");
        let (device, queue) =
            block_on(adapter.request_device(&Default::default())).expect("device");
        println!("{}, {WIDTH}x{HEIGHT}", adapter.get_info().name);

        let cfg = RunSettings {
            world_km: KM,
            ..RunSettings::default()
        }
        .to_valley_config()
        .expect("valid");
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(12 * 60), &mut workspace);
        assert_eq!(day_of(state.minute), 0);
        let half_cm = KM as f32 * 50_000.0;
        let start = Instant::now();
        let mut world = extract_static_world(1, &state, bed);
        println!("build once: {:.1?}", start.elapsed());
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);

        let places = &state.layout.places;
        println!("{} plants, piles not counted", places.plant_x.len());
        let start = Instant::now();
        let changes = seen.changes(&state);
        println!("look for changes: {:.1?}", start.elapsed());
        assert!(changes.is_empty());
        let instances = std::mem::take(&mut world.plant_instances);

        let mut resources = CallbackResources::default();
        resources.insert(ValleyGpuState::new(&device, FORMAT));
        let mut scenery = Some(Scenery {
            terrain: Arc::clone(&world.terrain),
            plants: instances,
        });
        let screen = ScreenDescriptor {
            size_in_pixels: [WIDTH, HEIGHT],
            pixels_per_point: 1.0,
        };
        let camp = Vec3::from_array(snap.groups.first().map_or([0.0; 3], |g| g.flag_pos));
        let mut scratch = FrameScratch::default();
        for (name, distance, pitch) in [
            ("close", 22.0, 0.36),
            ("clearing", 120.0, 0.45),
            ("low", 300.0, 0.12),
            ("wood", 900.0, 0.52),
            ("valley", 4_000.0, 0.60),
            ("whole", 9_000.0, 0.90),
        ] {
            let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
            if distance < 4_000.0 {
                camera.target = camp;
            }
            camera.distance = distance;
            camera.pitch = pitch;
            let (mut cpu, mut all) = (Vec::new(), Vec::new());
            let mut draws = 0;
            for frame in 0..60 {
                // A hundred plants change every frame.
                for i in 0..100 {
                    let state = PlantState::Felled { logs_left: 1 };
                    world.plants.set_state(i * 9_973 + frame, state);
                }
                let start = Instant::now();
                let writes = world.plants.take_writes();
                let minute = state.minute.0 as f64;
                let tick = Tick {
                    dt: 1.0 / 60.0,
                    pace: 1.0,
                    place: false,
                };
                scratch.move_people(&world, &snap, minute, true, tick);
                let data = build_frame_data(
                    &world,
                    scenery.take(),
                    writes,
                    &snap,
                    &camera,
                    WIDTH as f32 / HEIGHT as f32,
                    minute,
                    false,
                    None,
                    frame as f32 / 60.0,
                    false,
                    &mut scratch,
                );
                draws = data.plant_draws.len() + data.plant_shadow_draws.len();
                let callback = SizedValleyCallback {
                    width_px: WIDTH,
                    height_px: HEIGHT,
                    data: Arc::new(data),
                };
                let mut encoder = device.create_command_encoder(&Default::default());
                callback.prepare(&device, &queue, &screen, &mut encoder, &mut resources);
                queue.submit([encoder.finish()]);
                cpu.push(start.elapsed());
                device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .expect("poll");
                all.push(start.elapsed());
            }
            cpu.sort();
            all.sort();
            println!(
                "{name:>9} ({distance} m): {:.1?} a frame, worst of 60 {:.1?}; {:.1?} of it on the processor; {draws} plant draws",
                all[30], all[59], cpu[30]
            );
            let gpu = resources.get::<ValleyGpuState>().expect("state");
            let file = format!("../../target/million-{name}.png");
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
            save_picture(gpu, &device, &queue, &path);
        }
    }

    /// A shelter of a kind for so many that they make another of, with all of it brought. It is
    /// there for the picture only.
    fn hut_for_a_picture(
        config: &valley_core::config::ValleyConfig,
        (tier, sleeps): (valley_core::huts::Tier, i32),
        (becomes, planned): (valley_core::huts::Tier, i32),
    ) -> HutSnap {
        use valley_core::huts::{hut_leaves, parts};
        let frames = [parts(config, tier, sleeps), parts(config, becomes, planned)];
        let bark_m2 = frames[1].bark.0 as f32 * 0.01 * crate::wound::STRIP_WIDE_M;
        HutSnap {
            builder_id: 7,
            world_pos: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            door_dir: [0.0, 0.0, 1.0],
            tier,
            becomes,
            sleeps: sleeps as usize,
            planned: planned as usize,
            wood_kg: frames[1].wood.0,
            frame_kg: frames.map(|f| f.wood.0),
            frame_ties_m: frames.map(|f| f.ties.0 as f32 * 0.01),
            bark_m2,
            logs: frames[1].logs as usize,
            whole: [bark_m2, frames[1].logs as f32],
            up: 0.0,
            covered: 1.0,
            cover_kg: hut_leaves(config, sleeps.max(1)).0,
            bracken: 0.0,
            abandoned: false,
            wear: Wear::default(),
            ruin: None,
        }
    }

    /// Pictures of a shelter of each kind with its people asleep in it, and half built, saved as
    /// `target/pictures/shelter-*.png`. They are put there for the picture only.
    /// `cargo test --release -p valley-app shelter_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn shelter_pictures() {
        use valley_core::huts::Tier::{BarkHut, LeanTo, PostHouse};
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let config = state.config.clone();
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(5 * 60), &mut workspace);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        snap.minute = 11 * 60;
        snap.huts.clear();
        // Beside the grown people who are furthest from trees.
        let bare = |p: &PersonSnap| {
            let at = plan(Vec3::from_array(p.hearth_pos));
            let trees = world.plants.near(at, 9.0);
            trees.filter(|p| p.kind == PlantKind::Tree).count()
        };
        let mut grown: Vec<usize> = (0..snap.persons.len())
            .filter(|&i| snap.persons[i].age_years > 16.0)
            .collect();
        grown.sort_by_key(|&i| bare(&snap.persons[i]));
        // What it is and will be, how much of the work and the cover is there.
        let shown = [
            ("1", (LeanTo, 1), (LeanTo, 1), 0.0, 1.0),
            ("2", (LeanTo, 2), (LeanTo, 2), 0.0, 1.0),
            ("4", (LeanTo, 4), (LeanTo, 4), 0.0, 1.0),
            ("bracken", (LeanTo, 2), (LeanTo, 2), 0.0, 1.0),
            ("bracken-half", (LeanTo, 2), (LeanTo, 2), 0.0, 1.0),
            ("half", (LeanTo, 0), (LeanTo, 2), 0.5, 0.0),
            ("wider", (LeanTo, 1), (LeanTo, 2), 0.6, 1.0),
            ("bark-1", (BarkHut, 1), (BarkHut, 1), 0.0, 1.0),
            ("bark-2", (BarkHut, 2), (BarkHut, 2), 0.0, 1.0),
            ("bark-4", (BarkHut, 4), (BarkHut, 4), 0.0, 1.0),
            ("bark-half", (LeanTo, 2), (BarkHut, 2), 0.8, 1.0),
            ("house-1", (PostHouse, 1), (PostHouse, 1), 0.0, 1.0),
            ("house-2", (PostHouse, 2), (PostHouse, 2), 0.0, 1.0),
            ("house-4", (PostHouse, 4), (PostHouse, 4), 0.0, 1.0),
            ("house-half", (BarkHut, 2), (PostHouse, 2), 0.4, 1.0),
            ("house-frame", (BarkHut, 2), (PostHouse, 2), 0.15, 1.0),
        ];
        let hearth = snap.persons[grown[0]].hearth_pos;
        // `SNOW_MM=60` lays that much snow, for pictures named `snowy-*`.
        let snow = std::env::var("SNOW_MM").ok();
        let kind = if snow.is_some() { "snowy" } else { "shelter" };
        if let Some(mm) = snow {
            snap.sky.snow_m = [mm.parse::<f32>().expect("a number") / 1e3; 2];
            snap.sky.air = -4.0;
        }
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        for (name, now, will, up, covered) in shown {
            let (sleeps, planned) = (now.1, will.1);
            snap.huts = vec![HutSnap {
                world_pos: hearth,
                up,
                covered,
                bracken: match name {
                    "bracken" => 1.0,
                    "bracken-half" => 0.5,
                    _ => 0.0,
                },
                ..hut_for_a_picture(&config, now, will)
            }];
            let builds = up > 0.0;
            for (k, &i) in grown.iter().take(4).enumerate() {
                let p = &mut snap.persons[i];
                p.hearth_pos = hearth;
                p.world_pos = hearth;
                p.group_id = None;
                (p.route, p.plant, p.work) = (None, None, None);
                (p.carried_by, p.walking) = (None, false);
                p.roof = (k < sleeps as usize).then_some(0);
                p.frame = (builds && k < 2).then_some(0);
                p.goods = Goods {
                    bed_kg: 10,
                    bed_share: 1.0,
                    ..Goods::default()
                };
                p.task = if p.frame.is_some() {
                    Some(TaskKind::Build)
                } else if k < planned as usize {
                    Some(TaskKind::Sleep)
                } else {
                    p.hearth_pos[0] += 40.0;
                    p.world_pos = p.hearth_pos;
                    Some(TaskKind::Rest)
                };
            }
            for (side, from, pitch) in [
                ("front", Vec2::new(0.5, 1.0), 0.32),
                ("back", Vec2::new(0.7, -1.0), 0.40),
            ] {
                studio.scratch = FrameScratch::default();
                studio.scratch.camps.update(&world, &snap);
                let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                camera.target = Vec3::from_array(hearth) + Vec3::Y * 0.6;
                let far = if will.0 == LeanTo { 5.2 } else { 6.4 };
                (camera.distance, camera.pitch) = (far, pitch);
                let from = right_of(Vec2::Y) * from.x + Vec2::Y * from.y;
                camera.yaw = from.x.atan2(from.y);
                studio.frame(&mut world, &snap, &camera, 0.0);
                let all = studio.picture();
                let path = dir.join(format!("{kind}-{name}-{side}.png"));
                image::save_buffer(&path, &all, WIDTH, HEIGHT, image::ColorType::Rgba8)
                    .expect("saved");
            }
        }
    }

    /// Pictures of a shelter of each kind as it wears, is mended, and lies there after it came down,
    /// saved as `target/pictures/wear-*.png`. They are put there for the picture only.
    /// `cargo test --release -p valley-app wear_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn wear_pictures() {
        use valley_core::huts::Tier::{BarkHut, LeanTo, PostHouse};
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let config = state.config.clone();
        let bed = take_bed(&mut state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        snap.minute = 11 * 60;
        let from = right_of(Vec2::Y) * 0.6 + Vec2::Y;
        // Nothing may grow where it stands or before the camera.
        let bare = |p: &&PersonSnap| {
            let at = plan(Vec3::from_array(p.hearth_pos));
            let plants = |at: Vec2, far: f32| world.plants.near(at, far).count();
            plants(at, 2.5) + plants(at + from * 3.5, 3.0) * 3 + plants(at + from * 6.5, 2.0) * 3
        };
        let hearth = snap
            .persons
            .iter()
            .min_by_key(bare)
            .expect("people")
            .hearth_pos;
        snap.persons.clear();
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        let all = |v: f32| [v; 4];
        let bad = |v: f32| Wear {
            bad: all(v),
            ..Wear::default()
        };
        let shown = [
            ("0-new", bad(0.0), 1.0, None),
            ("1-worn", bad(0.2), 0.75, None),
            ("2-old", bad(0.45), 0.35, None),
            (
                "3-mending",
                Wear {
                    gone: all(0.2),
                    renewed: all(0.0),
                    mending: Some(0.5),
                    ..Wear::default()
                },
                0.5,
                None,
            ),
            (
                "4-mended",
                Wear {
                    renewed: all(0.4),
                    ..Wear::default()
                },
                1.0,
                None,
            ),
            ("5-fell", bad(0.5), 0.0, Some(0.0)),
            ("6-ruin", bad(0.5), 0.0, Some(0.4)),
            ("7-gone", bad(0.5), 0.0, Some(0.8)),
        ];
        for (kind, tier) in [("lean-to", LeanTo), ("bark", BarkHut), ("house", PostHouse)] {
            for (name, wear, covered, rotted) in &shown {
                let hut = hut_for_a_picture(&config, (tier, 2), (tier, 2));
                let left = 1.0 - rotted.unwrap_or(0.0);
                let mut wear = *wear;
                if let Some(rotted) = rotted {
                    wear.gone = all(*rotted);
                }
                snap.huts = vec![HutSnap {
                    world_pos: hearth,
                    covered: *covered,
                    wear,
                    ruin: rotted.map(|r| Ruin {
                        places: 2,
                        days: r * 100.0,
                        laid: false,
                    }),
                    sleeps: if rotted.is_some() { 0 } else { 2 },
                    wood_kg: (hut.wood_kg as f32 * left) as i32,
                    ..hut
                }];
                studio.scratch = FrameScratch::default();
                studio.scratch.camps.update(&world, &snap);
                let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                camera.target = Vec3::from_array(hearth) + Vec3::Y * 0.5;
                let far = if tier == LeanTo { 5.2 } else { 6.4 };
                (camera.distance, camera.pitch) = (far, 0.32);
                camera.yaw = from.x.atan2(from.y);
                studio.frame(&mut world, &snap, &camera, 0.0);
                let path = dir.join(format!("wear-{kind}-{name}.png"));
                let all = studio.picture();
                image::save_buffer(&path, &all, WIDTH, HEIGHT, image::ColorType::Rgba8)
                    .expect("saved");
            }
        }
    }

    /// Someone dies and their friends bury them, as it happens in the valley, saved as
    /// `target/pictures/burial-*.png`. Only the death and the friendships are made up.
    /// `cargo test --release -p valley-app burial_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn burial_pictures() {
        use valley_core::ties::{NO_TIE, Tie};
        use valley_core::units::MINUTES_PER_DAY;
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        // Somebody grown with three others at their hearth.
        let grown = state.foragers.iter().filter(|p| p.nature.weight_kg.0 > 40);
        let grown: Vec<usize> = grown.map(|p| p.id).take(4).collect();
        let (dead, friends) = (grown[0], &grown[1..]);
        let (hearth, group_id) = (state.foragers[dead].hearth, state.foragers[dead].group_id);
        for &id in friends {
            let p = &mut state.foragers[id];
            (p.hearth, p.position, p.group_id) = (hearth, hearth, group_id);
        }
        advance_valley_with_cache(&mut state, Minute(8 * 60), &mut workspace);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");

        println!("{dead} dies, friends {friends:?}");
        for &id in friends {
            let tie = Tie {
                familiarity: 30_000,
                ..NO_TIE
            };
            state.foragers[id].ties.insert(dead, tie);
            state.foragers[dead].ties.insert(id, tie);
        }

        let p = &mut state.foragers[dead];
        p.water_deficit_ml.0 += 20_000;
        if let Some(task) = &mut p.task {
            task.start_water_ml.0 += 20_000;
        }

        let mut taken: Vec<&str> = Vec::new();
        let mut last = None;
        for minute in 8 * 60..6 * MINUTES_PER_DAY {
            advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
            let Some(d) = state.dead.iter().find(|d| d.person == dead) else {
                continue;
            };
            let share = d.way.map_or(0, |w| {
                let kg = state.foragers[dead].nature.weight_kg;
                d.worked * 100 / d.work(&state.config, kg, w).max(1)
            });
            let stage = match (d.buried, d.carrier, d.way) {
                (Some(m), ..) if minute < m.0 + 10 => "4-standing",
                (Some(_), ..) => "5-new-mound",
                (_, Some(_), _) => "1-carried",
                (_, _, Some(_)) if share >= 70 => "3-laid-in",
                (_, _, Some(_)) if share >= 25 => "2-digging",
                (_, _, Some(_)) => continue,
                _ => "0-lying",
            };
            let hour = minute % MINUTES_PER_DAY / 60;
            if taken.contains(&stage) || !(7..19).contains(&hour) {
                continue;
            }
            taken.push(stage);
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            println!("{stage} at {minute}: {:?}, by {:?}", d.way, d.hands);
            burial_picture(&mut studio, &mut world, &snap, dead, &dir, stage);
            last = Some(snap);
            if stage == "5-new-mound" {
                break;
            }
        }
        let mut snap = last.expect("they died");
        let i = (snap.graves.iter().position(|g| g.person == dead)).expect("a grave");
        for (name, years, wood) in [
            ("6-half-a-year", 0.5, 0),
            ("7-three-years", 3.0, 0),
            ("8-branches", 0.01, 40),
            ("9-old-branches", 2.5, 40),
        ] {
            snap.graves[i].buried = Some((years * 90.0, years));
            snap.graves[i].wood_kg = wood;
            snap.graves[i].done = 1.0;
            burial_picture(&mut studio, &mut world, &snap, dead, &dir, name);
        }
        assert!(taken.contains(&"5-new-mound"), "{taken:?}");
    }

    fn burial_picture(
        studio: &mut Studio,
        world: &mut StaticWorld,
        snap: &LiveSnapshot,
        dead: usize,
        dir: &Path,
        name: &str,
    ) {
        studio.scratch = FrameScratch::default();
        studio.scratch.camps.update(world, snap);
        let grave = snap.graves.iter().find(|g| g.person == dead).expect("dead");
        let at = match grave.body(&studio.scratch.camps) {
            Some(graves::Body::On(carrier)) => {
                let by = snap.persons.iter().find(|p| p.id == carrier);
                plan(Vec3::from_array(by.expect("them").world_pos))
            }
            Some(graves::Body::Lying(at)) => at,
            None => grave.at,
        };
        let half_cm = world.valley_size_m * 50.0;
        let y = Ground::new(&world.nav.mesh, half_cm).height(at.x, at.y);
        let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
        camera.target = Vec3::new(at.x, y + 0.5, at.y);
        (camera.distance, camera.pitch) = (5.5, 0.50);
        // From where the fewest plants stand in the way.
        let from = (0..16)
            .map(|k| Vec2::from_angle(k as f32 * std::f32::consts::TAU / 16.0))
            .min_by_key(|&way| {
                let plants = |m: f32| world.plants.near(at + way * m, 1.4).count();
                plants(1.5) + plants(3.0) + plants(4.5) + plants(6.0)
            })
            .expect("a side");
        camera.yaw = from.x.atan2(from.y);
        studio.frame(world, snap, &camera, 0.0);
        let path = dir.join(format!("burial-{name}.png"));
        let all = studio.picture();
        image::save_buffer(&path, &all, WIDTH, HEIGHT, image::ColorType::Rgba8).expect("saved");
    }

    /// The same patch of bracken through the year, uncut and half cut, saved as
    /// `target/pictures/deer-bracken-*.png`. Only the date is moved, and the fronds cut, for the picture.
    /// `cargo test --release -p valley-app bracken_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn bracken_pictures() {
        use valley_core::bracken::bracken_of_a_clump;
        use valley_core::calendar::run_day_of;
        use valley_core::view::PlaceKind;
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let places = Arc::clone(&state.layout.places);
        let id = (0..places.count)
            .filter(|&id| places.kind[id] == PlaceKind::Bracken)
            .max_by_key(|&id| places.plant_count(id))
            .expect("bracken");
        let clump = places.plant_point(places.plants(id).nth(4).expect("a clump"));
        let at = Vec2::new(clump.x.0 as f32 - half_cm, clump.y.0 as f32 - half_cm) * 0.01;
        for (name, per_mille, cut) in [
            ("may", 150, 0),
            ("summer", 400, 0),
            ("summer-cut", 400, 60),
            ("autumn", 665, 0),
            ("winter", 850, 0),
            ("winter-cut", 850, 60),
        ] {
            let days = i64::from(state.config.days_per_year);
            let day = run_day_of(&state.config, 1, days * per_mille / 1_000);
            state.minute = Minute(day * 1_440 + 13 * 60);
            let each = bracken_of_a_clump(&state.config, state.minute).0;
            state.stocks.bracken_cut = places
                .plants(id)
                .filter(|_| cut > 0)
                .map(|clump| (clump as u32, each * cut / 100))
                .collect();
            let mut snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            snap.persons.clear();
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            for (view, how) in [
                ("near", (5.0, 0.28, 0.8, 40.0)),
                ("wide", (24.0, 0.32, 0.8, 45.0)),
            ] {
                let name = format!("bracken-{name}-{view}");
                deer_shot(&mut studio, &mut world, &snap, at, how, 0.0, &name);
            }
        }
    }

    /// Pictures of each kind of bed, empty and slept on, saved as `target/pictures/beds-*.png`.
    /// `cargo test --release -p valley-app bed_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn bed_pictures() {
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(5 * 60), &mut workspace);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        snap.minute = 11 * 60;
        snap.huts.clear();
        let trees = |p: &PersonSnap| {
            let at = plan(Vec3::from_array(p.hearth_pos));
            let near = world.plants.near(at, 9.0);
            near.filter(|p| p.kind == PlantKind::Tree).count()
        };
        let i = (0..snap.persons.len())
            .filter(|&i| snap.persons[i].age_years > 16.0)
            .min_by_key(|&i| trees(&snap.persons[i]))
            .expect("grown people");
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        for (name, kg, bracken, soft, wet) in [
            ("ground", 0, 0.0, 0, 0.0),
            ("leaves", 10, 0.0, 0, 0.0),
            ("bracken", 10, 1.0, 0, 0.0),
            ("bracken-half", 10, 0.5, 0, 0.0),
            ("bracken-few", 4, 1.0, 0, 0.0),
            ("few-hides", 0, 0.0, 4, 0.0),
            ("hides", 0, 0.0, 10, 0.0),
            ("both-few", 10, 0.0, 4, 0.0),
            ("both", 10, 0.0, 10, 0.0),
            ("both-few-wet", 10, 0.0, 4, 1.0),
        ] {
            for (how, task) in [("empty", TaskKind::Rest), ("asleep", TaskKind::Sleep)] {
                let p = &mut snap.persons[i];
                p.world_pos = p.hearth_pos;
                p.group_id = None;
                (p.route, p.plant, p.work) = (None, None, None);
                (p.roof, p.frame, p.walking) = (None, None, false);
                p.task = Some(task);
                p.goods = Goods {
                    bed_kg: kg,
                    bed_share: kg as f32 / 10.0,
                    bed_bracken: bracken,
                    wet_bed: wet,
                    wet_bed_skins: wet,
                    ..Goods::default()
                };
                p.goods.skins.soft = soft;
                studio.scratch = FrameScratch::default();
                studio.scratch.camps.update(&world, &snap);
                let plot = studio.scratch.camps.bed(&snap.persons[i]).expect("a bed");
                let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                let y = Ground::new(&world.nav.mesh, half_cm).height(plot.mid.x, plot.mid.y);
                camera.target = Vec3::new(plot.mid.x, y + 0.1, plot.mid.y);
                (camera.distance, camera.pitch) = (3.0, 0.65);
                let from = plot.way + right_of(plot.way) * 0.7;
                camera.yaw = from.x.atan2(from.y);
                studio.frame(&mut world, &snap, &camera, 0.0);
                let path = dir.join(format!("beds-{name}-{how}.png"));
                image::save_buffer(
                    &path,
                    &studio.picture(),
                    WIDTH,
                    HEIGHT,
                    image::ColorType::Rgba8,
                )
                .expect("saved");
            }
        }
    }

    /// Pictures of sticks, logs, stones, a camp and people on steep ground, saved as
    /// `target/slope-*.png`. The camp is moved there and the trees felled for the picture only.
    /// `cargo test --release -p valley-app evening_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn evening_pictures() {
        use crate::evening::told_of;
        use valley_core::evenings::sitting_at;
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        state.record_events = true;
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        let mut wishes = vec![("small", 2..4), ("large", 6..99)];
        for step in 1..=90 * 1440 / 5 {
            advance_valley_with_cache(&mut state, Minute(step * 5), &mut workspace);
            let sits = |t: &valley_core::evenings::Talk| sitting_at(&state, t.fire).len();
            let Some((k, talk)) = (state.talks.iter())
                .find_map(|t| Some((wishes.iter().position(|w| w.1.contains(&sits(t)))?, t)))
            else {
                continue;
            };
            let (name, _) = wishes.remove(k);
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            println!(
                "{name}: day {}, minute {}, {} sit there, {} tells {:?}",
                day_of(state.minute),
                snap.minute % 1440,
                sits(talk),
                talk.teller,
                told_of(&state, &talk.tale, state.minute)
            );
            studio.scratch = FrameScratch::default();
            studio.scratch.camps.update(&world, &snap);
            let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
            studio.frame(&mut world, &snap, &camera, 0.0);
            studio.frame(&mut world, &snap, &camera, 0.0);
            let around: Vec<Vec3> = sitting_at(&state, talk.fire)
                .iter()
                .filter_map(|&id| studio.scratch.animator.get(id))
                .map(|f| f.pos)
                .collect();
            camera.target = around.iter().sum::<Vec3>() / around.len() as f32 + Vec3::Y * 0.5;
            for (shot, distance, pitch, yaw) in [
                ("round", 8.5, 0.62, 0.4),
                ("close", 5.0, 0.22, 2.2),
                ("camp", 24.0, 0.45, 1.2),
            ] {
                (camera.distance, camera.pitch, camera.yaw) = (distance, pitch, yaw);
                let frames = if shot == "camp" { 1 } else { 3 };
                for k in 0..frames {
                    for _ in 0..60 {
                        studio.frame(&mut world, &snap, &camera, 1.0 / 40.0);
                    }
                    let path = dir.join(format!("evening-{name}-{shot}-{k}.png"));
                    let all = studio.picture();
                    image::save_buffer(&path, &all, WIDTH, HEIGHT, image::ColorType::Rgba8)
                        .expect("saved");
                }
            }
            if wishes.is_empty() {
                return;
            }
        }
        panic!("no such evening: {wishes:?}");
    }

    /// `cargo test --release -p valley-app slope_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn slope_pictures() {
        use valley_core::huts::Tier::LeanTo;
        let instance = wgpu::Instance::default();
        let adapter = block_on(instance.request_adapter(&Default::default())).expect("graphics");
        let (device, queue) =
            block_on(adapter.request_device(&Default::default())).expect("device");
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(11 * 60), &mut workspace);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);

        let nav = Arc::clone(&world.nav);
        let ground = |p: Vec3| {
            let y = Ground::new(&nav.mesh, half_cm).height(p.x, p.z);
            Vec3::new(p.x, y, p.z)
        };
        // Rise per metre towards +x and +z.
        let slope = |p: Vec3| {
            let along = |d: Vec3| (ground(p + d).y - ground(p - d).y) / 6.0;
            Vec2::new(along(Vec3::X * 3.0), along(Vec3::Z * 3.0))
        };
        let spot = |world: &StaticWorld, kind: PlantKind, steep: std::ops::Range<f32>| {
            (0..plant_states(&state).count())
                .filter_map(|i| world.plants.get(i))
                .find(|p| {
                    let dry = (0..8).all(|k| {
                        let d = Vec2::from_angle(k as f32 * 0.785) * 12.0;
                        let q = p.pos + Vec3::new(d.x, 0.0, d.y);
                        let cm = |v: f32| (v * 100.0 + half_cm) as i32;
                        triangle_at(&nav.mesh, cm(q.x), cm(q.z))
                            .is_some_and(|t| nav.mesh.area[t] == GROUND_AREA)
                    });
                    p.kind == kind && dry && steep.contains(&slope(p.pos).length())
                })
                .expect("a steep spot")
                .pos
        };
        let wood = spot(&world, PlantKind::WoodPile, 0.38..0.46);
        let stone = spot(&world, PlantKind::Stone, 0.70..1.2);
        let bush = spot(&world, PlantKind::Berry, 0.35..0.6);
        let camp = spot(&world, PlantKind::Hazel, 0.35..0.45);
        for i in 0..plant_states(&state).count() {
            let p = *world.plants.get(i).expect("plant");
            let near = |at: Vec3, r: f32| p.pos.distance(at) < r;
            if p.kind == PlantKind::Tree && (near(wood, 16.0) || near(camp, 12.0)) {
                world
                    .plants
                    .set_state(i, PlantState::Felled { logs_left: 3 });
            }
            if p.kind == PlantKind::Hazel && near(camp, 9.0) {
                world.plants.set_state(i, PlantState::Stock(50));
            }
        }

        let downhill = -slope(camp).normalize();
        let down = Vec3::new(downhill.x, 0.0, downhill.y);
        let side = Vec3::Y.cross(down);
        let fire = ground(camp + side * 3.0);
        snap.groups[0].flag_pos = fire.to_array();
        snap.groups[0].fire_lit = true;
        let hut_at = ground(camp + side * 8.0);
        let normal = |p: Vec3| {
            let s = slope(p);
            Vec3::new(-s.x, 1.0, -s.y).normalize().to_array()
        };
        snap.huts.push(HutSnap {
            builder_id: 9_999,
            world_pos: hut_at.to_array(),
            normal: normal(hut_at),
            door_dir: (-side).to_array(),
            covered: 0.6,
            ..hut_for_a_picture(&state.config, (LeanTo, 2), (LeanTo, 2))
        });
        for (i, p) in snap
            .persons
            .iter_mut()
            .filter(|p| p.age_years > 16.0)
            .take(6)
            .enumerate()
        {
            let out = Vec2::from_angle(i as f32 * TAU / 6.0) * 8.0;
            let at = ground(fire + Vec3::new(out.x, 0.0, out.y));
            p.world_pos = at.to_array();
            p.hearth_pos = at.to_array();
            p.group_id = Some(snap.groups[0].id);
            let fish = crate::camp::Piece {
                kg: 0.5,
                flesh: Flesh::Fish,
            };
            p.goods = Goods {
                tier: StoreTier::Crib,
                stacked_kg: 20,
                loose_kg: 6,
                racks: 1,
                hanging: vec![
                    crate::camp::Hung {
                        piece: fish,
                        dry: 0.5
                    };
                    14
                ],
                dried: vec![fish; 24],
                bed_kg: 5,
                bed_share: 1.0,
                ..Goods::default()
            };
            // Some have more than there is room for.
            p.goods.beside_kg = [0.0, 25.0, 130.0][i % 3];
            p.goods.food_kg[FoodKind::Nuts.index()] = 14.0 + p.goods.beside_kg;
            p.goods.food_kg[FoodKind::DriedFish.index()] = 3.0;
            p.task = Some(if i % 2 == 0 {
                TaskKind::Sleep
            } else {
                TaskKind::Pick
            });
            (p.route, p.plant) = (None, None);
            (p.carried_by, p.walking) = (None, false);
            let face = if i % 4 < 2 { down } else { side };
            p.facing_xz = [face.x, face.z];
        }

        let mut resources = CallbackResources::default();
        resources.insert(ValleyGpuState::new(&device, FORMAT));
        let mut scenery = Some(Scenery {
            terrain: Arc::clone(&world.terrain),
            plants: std::mem::take(&mut world.plant_instances),
        });
        let screen = ScreenDescriptor {
            size_in_pixels: [WIDTH, HEIGHT],
            pixels_per_point: 1.0,
        };
        let mut scratch = FrameScratch::default();
        for (name, at, distance, pitch) in [
            ("wood-close", wood, 9.0, 0.30),
            ("wood-middle", wood, 32.0, 0.40),
            ("wood-far", wood, 130.0, 0.50),
            ("stone-close", stone, 4.0, 0.35),
            ("bush-close", bush, 7.0, 0.25),
            ("camp-close", fire, 9.0, 0.35),
            ("camp-middle", fire, 24.0, 0.45),
            ("camp-store", fire, 4.5, 0.35),
            ("camp-heaps", fire, 5.0, 0.45),
        ] {
            let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
            let mut stores = scratch.camps.places();
            let store = stores.find(|(item, _)| match item {
                Item::Heaps(id) => {
                    name == "camp-heaps" && {
                        let whose = snap.persons.iter().find(|p| p.id == *id);
                        whose.is_some_and(|p| p.goods.beside_kg > 100.0)
                    }
                }
                Item::Store(_) => name == "camp-store",
                _ => false,
            });
            let store = store.map(|(_, plot)| plot.mid);
            drop(stores);
            let at = match store {
                Some(p) => ground(Vec3::new(p.x, 0.0, p.y)),
                _ => at,
            };
            (camera.target, camera.distance, camera.pitch) = (at, distance, pitch);
            // Across the slope, which shows every gap.
            let s = slope(at);
            camera.yaw = (-s.y).atan2(s.x);
            println!("{name}: {at}, slope {:.2}", s.length());
            for frame in 0..2 {
                let writes = world.plants.take_writes();
                let tick = Tick {
                    dt: 0.0,
                    pace: 1.0,
                    place: true,
                };
                scratch.move_people(&world, &snap, state.minute.0 as f64, true, tick);
                let data = build_frame_data(
                    &world,
                    scenery.take(),
                    writes,
                    &snap,
                    &camera,
                    WIDTH as f32 / HEIGHT as f32,
                    state.minute.0 as f64,
                    false,
                    None,
                    1.0 + frame as f32,
                    false,
                    &mut scratch,
                );
                let callback = SizedValleyCallback {
                    width_px: WIDTH,
                    height_px: HEIGHT,
                    data: Arc::new(data),
                };
                let mut encoder = device.create_command_encoder(&Default::default());
                callback.prepare(&device, &queue, &screen, &mut encoder, &mut resources);
                queue.submit([encoder.finish()]);
            }
            let gpu = resources.get::<ValleyGpuState>().expect("state");
            let path = Path::new(env!("CARGO_MANIFEST_DIR"));
            let path = path.join(format!("../../target/slope-{name}.png"));
            save_picture(gpu, &device, &queue, &path);
        }
    }

    /// The weather as it comes in a run: each picture is taken the first time its weather is there,
    /// saved as `target/pictures/weather-*.png`. `SHOTS=rain-camp,ice` takes only those.
    /// `cargo test --release -p valley-app weather_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn weather_pictures() {
        type When = fn(&SkyLook, i64) -> bool;
        #[derive(Clone, Copy, PartialEq)]
        enum From {
            /// Beside the biggest camp, over it, a long way over the valley, and at a lake shore.
            Camp,
            Above,
            Valley,
            Lake,
            /// Close to its biggest shelter, from its door, from behind and from one end.
            Door,
            Behind,
            End,
            /// Into the open one with most in it.
            Indoors,
        }
        fn noon(m: i64) -> bool {
            (10 * 60..15 * 60).contains(&m)
        }
        fn night(m: i64) -> bool {
            !(5 * 60..22 * 60).contains(&m)
        }
        let mut wanted: Vec<(&str, From, When)> = vec![
            ("clear-camp", From::Camp, |s, m| noon(m) && s.cloud < 0.2),
            ("clear-valley", From::Valley, |s, m| {
                noon(m) && s.cloud < 0.2
            }),
            ("cloud-camp", From::Camp, |s, m| {
                noon(m) && s.cloud > 0.9 && s.rain < 0.05
            }),
            ("cloud-valley", From::Valley, |s, m| {
                noon(m) && s.cloud > 0.9 && s.rain < 0.05
            }),
            ("rain-camp", From::Camp, |s, m| noon(m) && s.rain > 1.5),
            ("rain-lake", From::Lake, |s, m| noon(m) && s.rain > 1.5),
            ("rain-valley", From::Valley, |s, m| noon(m) && s.rain > 1.5),
            ("rain-night", From::Camp, |s, m| night(m) && s.rain > 1.0),
            ("rain-indoors", From::Indoors, |s, m| {
                noon(m) && s.rain > 0.3
            }),
            ("after-rain-indoors", From::Indoors, |s, m| {
                noon(m) && m % 1440 > 12 * 60 && s.rain == 0.0 && s.cloud > 0.5
            }),
            ("rain-evening-indoors", From::Indoors, |s, m| {
                (21 * 60..23 * 60).contains(&m) && s.rain > 0.3
            }),
            ("snowfall-camp", From::Camp, |s, m| {
                noon(m) && s.snowfall > 0.4 && s.snow_m[0] > 0.01
            }),
            ("snowfall-valley", From::Valley, |s, m| {
                noon(m) && s.snowfall > 0.4
            }),
            ("thin-snow-camp", From::Camp, |s, m| {
                noon(m) && (0.008..0.03).contains(&s.snow_m[0]) && s.snowfall == 0.0
            }),
            ("snow-camp", From::Camp, |s, m| {
                noon(m) && s.snow_m[0] > 0.045 && s.snowfall == 0.0
            }),
            ("snow-roof-door", From::Door, |s, m| {
                noon(m) && s.snow_m[0] > 0.045 && s.snowfall == 0.0
            }),
            ("snow-roof-behind", From::Behind, |s, m| {
                noon(m) && s.snow_m[0] > 0.045 && s.snowfall == 0.0
            }),
            ("snow-roof-end", From::End, |s, m| {
                noon(m) && s.snow_m[0] > 0.045 && s.snowfall == 0.0
            }),
            ("snow-roof-night", From::End, |s, m| {
                night(m) && s.snow_m[0] > 0.045
            }),
            ("thin-snow-roof", From::Behind, |s, m| {
                noon(m) && (0.008..0.03).contains(&s.snow_m[0]) && s.snowfall == 0.0
            }),
            ("snow-above", From::Above, |s, m| {
                noon(m) && s.snow_m[0] > 0.045 && s.snowfall == 0.0
            }),
            ("snow-valley", From::Valley, |s, m| {
                noon(m) && s.snow_m[0] > 0.045 && s.snowfall == 0.0
            }),
            ("snow-night", From::Camp, |s, m| {
                night(m) && s.snow_m[0] > 0.045
            }),
            ("snow-dusk", From::Camp, |s, m| {
                (15 * 60..18 * 60).contains(&m) && s.snow_m[0] > 0.045
            }),
            ("ice-lake", From::Lake, |s, m| noon(m) && s.ice_mm[0] > 15.0),
            ("ice-snow-lake", From::Lake, |s, m| {
                noon(m) && s.ice_mm[0] > 40.0 && s.snow_m[0] > 0.03
            }),
        ];
        if let Ok(only) = std::env::var("SHOTS") {
            wanted.retain(|w| only.split(',').any(|name| name == w.0));
        }
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        state.record_events = false;
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");

        // The longest straight bit of shore of the first lake, and the way to the water.
        let nav = Arc::clone(&world.nav);
        let mesh = &nav.mesh;
        let lake = crate::sky_look::lake_ids(&state)[0];
        let shore = (0..mesh.triangles)
            .filter(|&t| mesh.area[t] != GROUND_AREA && mesh.body[t] == lake)
            .flat_map(|t| (0..3).map(move |e| (t, e)))
            .filter(|&(t, e)| mesh.shore[3 * t + e] != 0)
            .map(|(t, e)| {
                let at = |k: usize| {
                    let v = mesh.tv[3 * t + k % 3] as usize;
                    plan(Camera::cm_to_world(mesh.vx[v], 0, mesh.vy[v], half_cm))
                };
                let (a, b, c) = (at(e), at(e + 1), at(e + 2));
                let mid = (a + b) * 0.5;
                let way = (b - a).perp().normalize();
                (a.distance(b), mid, way * (c - mid).dot(way).signum())
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .expect("a shore");

        for hour in 1..=100 * 24 {
            advance_valley_with_cache(&mut state, Minute(hour * 60 - 30), &mut workspace);
            let look = SkyLook::of(&state);
            let of_day = state.minute.0 % 1440;
            if !wanted.iter().any(|w| (w.2)(&look, of_day)) {
                continue;
            }
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            wanted.retain(|&(name, from, when)| {
                if !when(&look, of_day) {
                    return true;
                }
                studio.scratch = FrameScratch::default();
                studio.scratch.camps.update(&world, &snap);
                let crowd = |g: &crate::snapshot::GroupSnap| {
                    let at = Vec3::from_array(g.flag_pos);
                    let near = |p: &&PersonSnap| Vec3::from_array(p.world_pos).distance(at) < 14.0;
                    snap.persons.iter().filter(near).count()
                };
                let camp = snap.groups.iter().max_by_key(|g| crowd(g)).expect("a camp");
                let camp = plan(Vec3::from_array(camp.flag_pos));
                let hut = (snap.huts.iter().filter(|h| h.ruin.is_none()))
                    .max_by(|a, b| {
                        (a.sleeps as f32 * a.covered).total_cmp(&(b.sleeps as f32 * b.covered))
                    })
                    .expect("a shelter");
                let lies_in = |i: &usize| {
                    let all = crate::indoors::Inside::of(&snap, &BTreeMap::new(), *i);
                    // One without a front can be looked into.
                    let open = snap.huts[*i].tier == valley_core::huts::Tier::LeanTo;
                    let most = all.wood_kg + all.food_kg() as i32 + all.skins as i32 * 10;
                    (open && most > 0, most)
                };
                let hut = match from {
                    From::Indoors => (0..snap.huts.len())
                        .max_by_key(lies_in)
                        .map_or(hut, |i| &snap.huts[i]),
                    _ => hut,
                };
                let hut_at = plan(Vec3::from_array(hut.world_pos));
                let door = plan(Vec3::from_array(hut.door_dir)).normalize();
                let (at, way, distance, pitch) = match from {
                    From::Door => (hut_at, door + right_of(door) * 0.4, 5.5, 0.35),
                    From::Behind => (hut_at, right_of(door) * 0.4 - door, 5.5, 0.35),
                    From::End => (hut_at, right_of(door) - door * 0.15, 5.0, 0.25),
                    From::Indoors => (hut_at, door + right_of(door) * 0.25, 3.6, 0.22),
                    From::Camp => (camp, Vec2::new(0.5, 1.0), 11.0, 0.24),
                    From::Above => (camp, Vec2::new(0.5, 1.0), 38.0, 0.75),
                    From::Valley => (camp, Vec2::new(0.3, 1.0), 900.0, 0.42),
                    From::Lake => (shore.1 + shore.2 * 3.0, -shore.2, 14.0, 0.24),
                };
                let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                let y = Ground::new(&world.nav.mesh, half_cm).height(at.x, at.y);
                camera.target = Vec3::new(at.x, y + 0.6, at.y);
                (camera.distance, camera.pitch) = (distance, pitch);
                camera.yaw = way.x.atan2(way.y);
                studio.frame(&mut world, &snap, &camera, 0.0);
                let path = dir.join(format!("weather-{name}.png"));
                let all = studio.picture();
                image::save_buffer(&path, &all, WIDTH, HEIGHT, image::ColorType::Rgba8)
                    .expect("saved");
                println!(
                    "{name}: day {}, {:02}:{:02}, {:.1} C, {}, snow {:.0} mm, ice up to {:.0} mm, wet {:.2}",
                    day_of(state.minute),
                    of_day / 60,
                    of_day % 60,
                    look.air,
                    look.words(),
                    look.snow_m[0] * 1e3,
                    look.ice_mm.iter().fold(0.0, |most: f32, &mm| most.max(mm)),
                    look.wet
                );
                false
            });
            if wanted.is_empty() {
                break;
            }
        }
        let missed: Vec<&str> = wanted.iter().map(|w| w.0).collect();
        println!("never seen: {missed:?}");
    }

    /// Each kind of tree from beside its foot, from 12 m, from 30 m and from 160 m, one under another
    /// on one sheet for each season, saved as `target/pictures/trees-*.png`. The last row is a
    /// broadleaf of which some leaves are picked.
    /// `cargo test --release -p valley-app tree_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn tree_pictures() {
        use crate::plants::PlantKind;
        use valley_core::places::TreeKind;
        let settings = RunSettings {
            world_km: 2,
            founders: 2,
            ..RunSettings::default()
        };
        let cfg = settings.to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        state.record_events = false;
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        // Of each kind the one with the most room round it.
        let trees: Vec<(usize, TreeKind, Vec3)> = (0..state.layout.places.plant_x.len())
            .filter_map(|i| Some((i, world.plants.get(i)?)))
            .filter(|(_, p)| p.kind == PlantKind::Tree && p.pos.x.abs().max(p.pos.z.abs()) < 700.0)
            .map(|(i, p)| (i, p.tree, p.pos))
            .collect();
        let room = |tree: &(usize, TreeKind, Vec3)| {
            let others = trees.iter().filter(|t| t.0 != tree.0);
            others
                .map(|t| t.2.distance(tree.2))
                .fold(f32::MAX, f32::min)
        };
        let of = |kind| {
            let some = trees.iter().filter(|t| t.1 == kind).take(400);
            let mut some: Vec<_> = some.map(|t| (room(t), *t)).collect();
            some.sort_by(|a, b| b.0.total_cmp(&a.0));
            some
        };
        let broad = of(TreeKind::Broadleaf);
        let rows = [
            (broad[0].1, false),
            (of(TreeKind::Birch)[0].1, false),
            (of(TreeKind::Pine)[0].1, false),
            (broad[1].1, true),
        ];
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");
        for (name, day) in [("summer", 1), ("autumn", 18), ("winter", 40)] {
            let noon = Minute(day * 1_440 + 12 * 60);
            advance_valley_with_cache(&mut state, noon, &mut workspace);
            let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            for &(index, state) in &snap.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            let (w, h) = (WIDTH / 2, HEIGHT / 2);
            let mut sheet = image::RgbaImage::new(4 * w, rows.len() as u32 * h);
            for (row, &((tree, _, at), picked)) in rows.iter().enumerate() {
                if picked {
                    world.plants.set_state(tree, PlantState::Picked(45));
                }
                for (column, (distance, up, pitch)) in [
                    (5.5, 1.9, 0.12),
                    (13.0, 5.0, 0.05),
                    (30.0, 5.0, 0.15),
                    (160.0, 5.0, 0.3),
                ]
                .into_iter()
                .enumerate()
                {
                    let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                    camera.target = at + Vec3::Y * up;
                    (camera.distance, camera.pitch, camera.yaw) = (distance, pitch, 0.6);
                    studio.frame(&mut world, &snap, &camera, 0.0);
                    let all = studio.picture();
                    let all = image::RgbaImage::from_raw(WIDTH, HEIGHT, all).expect("picture");
                    let small = image::imageops::thumbnail(&all, w, h);
                    let (x, y) = (column as u32 * w, row as u32 * h);
                    image::imageops::replace(&mut sheet, &small, x.into(), y.into());
                }
            }
            let path = dir.join(format!("trees-{name}.png"));
            sheet.save(path).expect("saved");
        }
    }

    /// The water's edge on a big lake, a small one and a river, near and far, at noon and in low sun,
    /// saved as `target/water/*.png` with strips of the movement, and what each view costs.
    /// `WATER_OUT` names another folder, `WATER_PICTURES=0` only takes the times.
    /// `cargo test --release -p valley-app water_edge_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn water_edge_pictures() {
        use valley_core::mesh::{LAKE_AREA, RIVER_AREA};

        let instance = wgpu::Instance::default();
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .expect("graphics card");
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: wgpu::Features::TIMESTAMP_QUERY
                | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
            ..Default::default()
        }))
        .expect("device");
        let stamps = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        });
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        let resolved = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
        let read = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);

        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(12 * 60), &mut workspace);
        let start = Instant::now();
        let mut world = extract_static_world(1, &state, bed);
        println!("build once: {:.1?}", start.elapsed());
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);

        // Shores as middle, way to the water and size of the water in square metres.
        let nav = Arc::clone(&world.nav);
        let mesh = &nav.mesh;
        let mut size = BTreeMap::<(u8, i32), f64>::new();
        for t in 0..mesh.triangles {
            *size.entry((mesh.area[t], mesh.body[t])).or_default() += mesh.area2[t] as f64 / 2e4;
        }
        let is_water = |p: Vec2| {
            let cm = |v: f32| (v * 100.0 + half_cm) as i32;
            triangle_at(mesh, cm(p.x), cm(p.y)).is_some_and(|t| mesh.area[t] != GROUND_AREA)
        };
        // The barest stretch with `reach` metres of water off it, for a clear view.
        let site = |kind: u8, area: std::ops::Range<f64>, reach: f32| {
            let mut best: Option<(usize, Vec2, Vec2)> = None;
            for t in (0..mesh.triangles).filter(|&t| mesh.area[t] == kind) {
                if !area.contains(&size[&(kind, mesh.body[t])]) {
                    continue;
                }
                for e in (0..3).filter(|&e| mesh.shore[3 * t + e] != 0) {
                    let at = |k: usize| {
                        let v = mesh.tv[3 * t + k % 3] as usize;
                        plan(Camera::cm_to_world(mesh.vx[v], 0, mesh.vy[v], half_cm))
                    };
                    let (a, b, c) = (at(e), at(e + 1), at(e + 2));
                    let mid = (a + b) * 0.5;
                    if a.distance(b) < 4.0 || mid.abs().max_element() > half_cm * 0.0085 {
                        continue;
                    }
                    let mut way = (b - a).perp().normalize();
                    way *= (c - mid).dot(way).signum();
                    let ground = |p: Vec2| Ground::new(mesh, half_cm).height(p.x, p.y);
                    if ground(mid - way * 8.0) - ground(mid) > 0.6 {
                        continue;
                    }
                    let steps = (reach / 2.0) as i32;
                    if !(1..=steps).all(|i| is_water(mid + way * (i * 2) as f32))
                        || (1..=8).any(|i| is_water(mid - way * (i * 2) as f32))
                    {
                        continue;
                    }
                    let trees = [2.0, 8.0, 15.0, 22.0]
                        .map(|back| world.plants.near(mid - way * back, 9.0))
                        .into_iter()
                        .flatten()
                        .filter(|p| p.kind == PlantKind::Tree || p.kind == PlantKind::Hazel)
                        .count();
                    if best.is_none_or(|b| trees < b.0) {
                        best = Some((trees, mid, way));
                    }
                }
            }
            best.expect("a bare shore")
        };
        let sites = [
            ("lake", site(LAKE_AREA, 1e5..1e12, 80.0)),
            ("pond", site(LAKE_AREA, 1e3..6e3, 16.0)),
            ("river", site(RIVER_AREA, 0.0..1e12, 4.0)),
        ];

        let out = std::env::var("WATER_OUT").unwrap_or("../../target/water".into());
        let out = Path::new(env!("CARGO_MANIFEST_DIR")).join(out);
        std::fs::create_dir_all(&out).expect("folder");
        let pictures = std::env::var("WATER_PICTURES").as_deref() != Ok("0");
        let low = (12 * 60..24 * 60)
            .find(|&m| atmosphere_at(world.sky, f64::from(m)).sun.up < 0.16)
            .expect("evening");
        let mut resources = CallbackResources::default();
        resources.insert(ValleyGpuState::new(&device, FORMAT));
        let mut scenery = Some(Scenery {
            terrain: Arc::clone(&world.terrain),
            plants: std::mem::take(&mut world.plant_instances),
        });
        let screen = ScreenDescriptor {
            size_in_pixels: [WIDTH, HEIGHT],
            pixels_per_point: 1.0,
        };
        let mut scratch = FrameScratch::default();
        let mut draw = |camera: &Camera, minute: i32, second: f32, place: bool| {
            let tick = Tick {
                dt: 0.0,
                pace: 1.0,
                place,
            };
            let minute = f64::from(minute);
            scratch.move_people(&world, &snap, minute, true, tick);
            let data = build_frame_data(
                &world,
                scenery.take(),
                Vec::new(),
                &snap,
                camera,
                WIDTH as f32 / HEIGHT as f32,
                minute,
                false,
                None,
                second,
                false,
                &mut scratch,
            );
            let callback = SizedValleyCallback {
                width_px: WIDTH,
                height_px: HEIGHT,
                data: Arc::new(data),
            };
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.write_timestamp(&stamps, 0);
            callback.prepare(&device, &queue, &screen, &mut encoder, &mut resources);
            encoder.write_timestamp(&stamps, 1);
            encoder.resolve_query_set(&stamps, 0..2, &resolved, 0);
            encoder.copy_buffer_to_buffer(&resolved, 0, &read, 0, 16);
            queue.submit([encoder.finish()]);
            read.slice(..)
                .map_async(wgpu::MapMode::Read, |r| r.expect("mapped"));
            device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("poll");
            let bytes = read.slice(..).get_mapped_range().expect("range").to_vec();
            read.unmap();
            let at = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().expect("8 bytes"));
            let took = (at(8) - at(0)) as f32 * queue.get_timestamp_period() * 1e-6;
            let gpu = resources.get::<ValleyGpuState>().expect("state");
            let picture = (pictures && place).then(|| read_picture(gpu, &device, &queue));
            (took, picture)
        };
        let save = |name: &str, picture: &[u8], w: u32, h: u32| {
            let path = out.join(format!("{name}.png"));
            image::save_buffer(path, picture, w, h, image::ColorType::Rgba8).expect("saved");
        };
        for (name, (trees, mid, way)) in sites {
            println!("{name}: {mid}, water towards {way}, {trees} trees near");
            for (from, distance, pitch) in [
                ("walking", 9.0, 0.19),
                ("above", 30.0, 1.0),
                ("middle", 110.0, 0.35),
                ("far", 700.0, 0.40),
                ("valley", 4_000.0, 0.60),
            ] {
                let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
                let mut ground = Ground::new(mesh, half_cm);
                camera.target = Vec3::new(mid.x, ground.height(mid.x, mid.y), mid.y);
                (camera.distance, camera.pitch) = (distance, pitch);
                camera.yaw = (-way.x).atan2(-way.y) + 0.5;
                for (light, minute) in [("noon", 12 * 60), ("low", low)] {
                    let mut times: Vec<f32> = (0..40)
                        .map(|i| draw(&camera, minute, 1.0 + i as f32 / 60.0, false).0)
                        .collect();
                    times.sort_by(f32::total_cmp);
                    println!("{name}-{from}-{light}: {:.3} ms", times[20]);
                    if let (_, Some(picture)) = draw(&camera, minute, 1.0, true) {
                        save(&format!("{name}-{from}-{light}"), &picture, WIDTH, HEIGHT);
                    }
                }
                if !pictures || !matches!(from, "walking" | "above" | "middle" | "far") {
                    continue;
                }
                // Eight moments, half a second apart, of the middle of the view.
                let (w, h) = (WIDTH / 4, HEIGHT / 3);
                let mut strip = vec![0; (w * 4 * h * 2 * 4) as usize];
                for i in 0..8 {
                    let picture = draw(&camera, 12 * 60, 1.0 + i as f32 * 0.5, true).1;
                    let picture = picture.expect("drawn");
                    for y in 0..h {
                        let from = ((HEIGHT / 3 + y) * WIDTH + (WIDTH - w) / 2) as usize * 4;
                        let to = ((i / 4 * h + y) * w * 4 + i % 4 * w) as usize * 4;
                        let row = w as usize * 4;
                        strip[to..to + row].copy_from_slice(&picture[from..from + row]);
                    }
                }
                save(&format!("{name}-{from}-strip"), &strip, w * 4, h * 2);
            }
        }
    }
}
