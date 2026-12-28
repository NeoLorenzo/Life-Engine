//! The list of things to find, which of them comes next, and the camera's way there.

use eframe::egui::{self, Align2, Color32, FontId, Sense, Ui};
use glam::{Vec2, Vec3};
use valley_core::deer::Species;
use valley_core::hares::Doing;
use valley_core::tasks::TaskKind;
use valley_core::units::PointCm;

use crate::camera::{Camera, MAX_PITCH, MIN_PITCH};
use crate::camp::{Item, plan};
use crate::ground::Ground;
use crate::inspect::{Found, Scene};
use crate::plants::{PlantKind, PlantState};
use crate::renderer::FrameScratch;

/// Seconds the camera takes to get there, and for how many what it found is marked.
const FLIGHT_S: f32 = 1.2;
pub const MARK_S: f64 = 6.0;
/// Looking further than this from the last thing found starts the round afresh from there.
const AWAY_M: f32 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Person,
    RedDeer,
    RoeDeer,
    Hare,
    Camp,
    Fire,
    Shelter,
    Store,
    Rack,
    Axe,
    Trap,
    Carcass,
    Berries,
    Hazel,
    Stone,
}

pub const GROUPS: [(&str, &[Kind]); 3] = [
    (
        "Living",
        &[Kind::Person, Kind::RedDeer, Kind::RoeDeer, Kind::Hare],
    ),
    (
        "In the camps",
        &[
            Kind::Camp,
            Kind::Fire,
            Kind::Shelter,
            Kind::Store,
            Kind::Rack,
            Kind::Axe,
        ],
    ),
    (
        "In the wild",
        &[
            Kind::Trap,
            Kind::Carcass,
            Kind::Berries,
            Kind::Hazel,
            Kind::Stone,
        ],
    ),
];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Person => "Person",
            Self::RedDeer => "Red deer",
            Self::RoeDeer => "Roe deer",
            Self::Hare => "Hare",
            Self::Camp => "Camp",
            Self::Fire => "Burning fire",
            Self::Shelter => "Shelter",
            Self::Store => "Food store",
            Self::Rack => "Drying rack",
            Self::Axe => "Axe being made",
            Self::Trap => "Hare trap",
            Self::Carcass => "Deer carcass",
            Self::Berries => "Berry bush",
            Self::Hazel => "Hazel",
            Self::Stone => "Loose stone",
        }
    }

    /// The kind whose name holds these words.
    pub fn named(words: &str) -> Option<Self> {
        let words = words.to_lowercase();
        let mut all = GROUPS.iter().flat_map(|(_, kinds)| kinds.iter().copied());
        all.find(|k| k.name().to_lowercase().contains(&words))
    }

    /// What to say when there is none.
    pub fn none(self) -> &'static str {
        match self {
            Self::Person => "nobody is left",
            Self::RedDeer | Self::RoeDeer | Self::Hare => "none in this valley",
            Self::Camp => "no camp now",
            Self::Fire => "no fire burns now",
            Self::Shelter => "no shelters yet",
            Self::Store => "no stores yet",
            Self::Rack => "no racks yet",
            Self::Axe => "nobody now",
            Self::Trap => "no traps yet",
            Self::Carcass => "none lies about now",
            Self::Berries | Self::Hazel | Self::Stone => "none in this valley",
        }
    }

    /// Metres to look at it from, how steeply down, and how high above its foot to look.
    fn view(self) -> (f32, f32, f32) {
        match self {
            Self::Person | Self::Axe => (7.0, 0.35, 0.6),
            Self::RedDeer => (7.0, 0.32, 0.8),
            Self::RoeDeer => (5.0, 0.35, 0.4),
            Self::Hare => (4.2, 0.60, 0.1),
            Self::Camp => (26.0, 0.50, 0.5),
            Self::Fire => (8.0, 0.55, 0.3),
            Self::Shelter => (9.0, 0.38, 0.8),
            Self::Store => (5.5, 0.65, 0.2),
            Self::Rack => (6.0, 0.45, 0.7),
            Self::Trap => (4.5, 0.60, 0.2),
            Self::Carcass => (6.0, 0.60, 0.3),
            Self::Berries | Self::Stone => (4.5, 0.65, 0.2),
            Self::Hazel => (9.0, 0.35, 1.2),
        }
    }

    fn plant(self) -> Option<PlantKind> {
        match self {
            Self::Berries => Some(PlantKind::Berry),
            Self::Hazel => Some(PlantKind::Hazel),
            Self::Stone => Some(PlantKind::Stone),
            _ => None,
        }
    }
}

/// The valley as it is shown, with everyone where they are drawn.
pub struct Shown<'a> {
    pub scene: Scene<'a>,
    pub scratch: &'a FrameScratch,
}

impl Shown<'_> {
    fn metres(&self, p: PointCm) -> Vec2 {
        (Vec2::new(p.x.0 as f32, p.y.0 as f32) - self.scene.world.half_cm) * 0.01
    }

    /// Between where something is at this second and at the next.
    fn between(&self, pose: impl Fn(i64) -> PointCm) -> Vec2 {
        let second = self.scene.second.floor();
        let part = (self.scene.second - second) as f32;
        let at = |s: i64| self.metres(pose(s));
        at(second as i64).lerp(at(second as i64 + 1), part)
    }

    /// Where it is on the plan just now, or nothing when it is gone.
    pub fn place(&self, thing: Found) -> Option<Vec2> {
        let (scene, snap) = (&self.scene, self.scene.snap);
        match thing {
            Found::Person(id) => {
                let p = snap.persons.iter().find(|p| p.id == id)?;
                let at = self.scratch.drawn_pos(id);
                Some(plan(at.unwrap_or(Vec3::from_array(p.world_pos))))
            }
            Found::Hare(id) => {
                let (hare, config) = (snap.hares.get(id)?, &scene.world.config);
                Some(self.between(|s| snap.hares.pose(config, hare, s).point))
            }
            Found::Deer(id) => {
                let deer = snap.deer.get(id)?;
                Some(self.between(|s| snap.deer.pose(deer, s).point))
            }
            Found::Camp(id) => {
                let group = snap.groups.iter().find(|g| g.id == id)?;
                Some(plan(Vec3::from_array(group.flag_pos)))
            }
            thing => scene.outline(thing).map(|(plot, _)| plot.mid),
        }
    }

    /// All there are of a kind that is not a plant.
    fn all(&self, kind: Kind) -> Vec<(Found, Vec2)> {
        let (scene, snap) = (&self.scene, self.scene.snap);
        let second = scene.second.floor() as i64;
        let deer = |species: Species| {
            let all = snap.deer.list.iter().filter(move |d| d.species == species);
            all.map(|d| Found::Deer(d.id)).collect()
        };
        let stands = |of: fn(Item) -> Option<Found>| {
            let all = scene.camps.places();
            all.filter_map(|(item, _)| of(item)).collect()
        };
        let things: Vec<Found> = match kind {
            Kind::Person => snap.persons.iter().map(|p| Found::Person(p.id)).collect(),
            Kind::Axe => (snap.persons.iter())
                .filter(|p| p.task == Some(TaskKind::Make))
                .map(|p| Found::Person(p.id))
                .collect(),
            Kind::RedDeer => deer(Species::Red),
            Kind::RoeDeer => deer(Species::Roe),
            // One in a trap is found with the trap.
            Kind::Hare => (snap.hares.poses(&scene.world.config, second))
                .filter(|(_, pose)| pose.doing != Doing::Caught)
                .map(|(hare, _)| Found::Hare(hare.id))
                .collect(),
            Kind::Camp => (snap.groups.iter())
                .filter(|g| g.living_members > 0)
                .map(|g| Found::Camp(g.id))
                .collect(),
            Kind::Fire => (scene.camps.fires.iter())
                .filter(|f| f.lit)
                .map(|f| Found::fire(f.at))
                .collect(),
            Kind::Shelter => (0..snap.huts.len()).map(Found::Hut).collect(),
            Kind::Store => stands(|item| match item {
                Item::Store(id) => Some(Found::Store(id)),
                _ => None,
            }),
            Kind::Rack => stands(|item| match item {
                Item::Rack(id, i) => Some(Found::Rack(id, i)),
                _ => None,
            }),
            Kind::Trap => snap.traps.iter().map(|t| Found::trap(t.at)).collect(),
            Kind::Carcass => (snap.hunt.carcasses.iter())
                .map(|c| Found::Carcass(c.carcass.deer))
                .collect(),
            Kind::Berries | Kind::Hazel | Kind::Stone => Vec::new(),
        };
        let placed = things.into_iter();
        placed.filter_map(|t| Some((t, self.place(t)?))).collect()
    }

    /// Whether there is still something of a plant or stone of this kind.
    fn grows(&self, i: usize, kind: PlantKind) -> bool {
        let plant = self.scene.world.plants.get(i);
        plant.is_some_and(|p| {
            p.kind == kind && (kind != PlantKind::Stone || p.state != PlantState::Stock(0))
        })
    }

    /// The nearest of a kind that is not among those seen.
    pub fn nearest(&self, kind: Kind, from: Vec2, seen: &[Found]) -> Option<(Found, Vec2)> {
        let nearest = |all: &mut dyn Iterator<Item = (Found, Vec2)>| {
            all.filter(|(t, _)| !seen.contains(t))
                .min_by(|a, b| a.1.distance(from).total_cmp(&b.1.distance(from)))
        };
        let Some(plant) = kind.plant() else {
            return nearest(&mut self.all(kind).into_iter());
        };
        let plants = &self.scene.world.plants;
        // There are very many of them, so not all at once.
        [15.0, 60.0, 250.0, 1_000.0, 1e6]
            .into_iter()
            .find_map(|reach| {
                let near = plants.near_index(from, reach);
                let here = near.filter(|&i| self.grows(i, plant));
                nearest(&mut here.filter_map(|i| Some((Found::Plant(i), plan(plants.get(i)?.pos)))))
            })
    }

    /// How many there are of a kind. Slow for plants.
    fn count(&self, kind: Kind) -> usize {
        match kind.plant() {
            Some(plant) => {
                let all = (0..).take_while(|&i| self.scene.world.plants.get(i).is_some());
                all.filter(|&i| self.grows(i, plant)).count()
            }
            None => self.all(kind).len(),
        }
    }

    /// From which side and how steeply to look at a place, so that nothing stands in the way.
    fn clear_view(&self, kind: Kind, thing: Found, at: Vec3, yaw_now: f32) -> (f32, f32) {
        let (distance, pitch, _) = kind.view();
        let plants = &self.scene.world.plants;
        let near: Vec<_> = (plants.near_index(plan(at), distance + 7.0))
            .filter(|&i| Found::Plant(i) != thing)
            .filter_map(|i| plants.get(i))
            .collect();
        let door = match thing {
            Found::Hut(i) => Some(plan(Vec3::from_array(self.scene.snap.huts[i].door_dir))),
            _ => None,
        };
        let mut ground = Ground::new(&self.scene.world.nav.mesh, self.scene.world.half_cm);
        let mut cost = |yaw: f32, pitch: f32| {
            let camera = Camera {
                target: at,
                yaw,
                pitch,
                distance,
                ..Camera::for_valley(self.scene.world.valley_size_m, 0.0)
            };
            let eye = camera.eye();
            let mut cost = 0.0;
            if door.is_none() && !self.scene.seen(&camera, at) {
                cost += 40.0;
            }
            if eye.y < ground.height(eye.x, eye.z) + 0.8 {
                cost += 40.0;
            }
            for plant in &near {
                cost += in_the_way(plant.kind, plant.state, plant.size, plant.pos, eye, at);
            }
            if let Some(door) = door {
                cost += 6.0
                    * (1.0
                        - door
                            .normalize_or_zero()
                            .dot(Vec2::new(yaw.sin(), yaw.cos())));
            }
            cost
        };
        let mut best = (f32::INFINITY, yaw_now, pitch);
        for steeper in [0.0, 0.2, 0.45] {
            for k in 0..16 {
                // The ways nearest to how one looks now come first.
                let turn = (k + 1) / 2;
                let turn = if k % 2 == 0 { turn } else { -turn } as f32;
                let yaw = yaw_now + turn * std::f32::consts::TAU / 16.0;
                let cost = cost(yaw, pitch + steeper) + turn.abs() * 0.05 + steeper * 1.5;
                if cost < best.0 {
                    best = (cost, yaw, pitch + steeper);
                }
            }
        }
        (best.1, best.2)
    }
}

/// How much a plant hides of the line from the eye to a place.
fn in_the_way(
    kind: PlantKind,
    state: PlantState,
    size: f32,
    foot: Vec3,
    eye: Vec3,
    at: Vec3,
) -> f32 {
    // Its height, how wide it is below and from which height on it is wide.
    let (high, stem, crown, wide) = match kind {
        PlantKind::Tree if matches!(state, PlantState::Felled { .. }) => return 0.0,
        PlantKind::Tree => (13.0, 0.35, 2.2, 3.6),
        PlantKind::Hazel => (3.0, 1.3, 0.0, 1.5),
        PlantKind::Berry => (0.5, 0.7, 0.0, 0.7),
        PlantKind::Burdock => (0.8, 0.5, 0.0, 0.5),
        PlantKind::Reedmace => (2.0, 0.7, 0.0, 0.7),
        PlantKind::Bracken => (1.2, 2.5, 0.0, 2.5),
        PlantKind::WoodPile | PlantKind::Stone | PlantKind::Acorns | PlantKind::Mushrooms => {
            return 0.0;
        }
    };
    let line = at - eye;
    let steps = 24;
    let mut hidden = 0.0_f32;
    for i in 0..steps {
        let p = eye + line * (i as f32 / steps as f32);
        let up = (p.y - foot.y) / size;
        let off = plan(p - foot).length() / size;
        if (0.0..high).contains(&up) {
            let trunk = off < stem;
            let leaves = up > crown && off < wide;
            hidden += if trunk {
                3.0
            } else if leaves {
                1.0
            } else {
                0.0
            };
        }
    }
    hidden
}

/// One line of the open list.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub kind: Kind,
    pub count: usize,
    /// How far the one is that a click goes to.
    pub away_m: f32,
}

#[derive(Debug, Clone, Copy)]
struct Flight {
    from: Camera,
    yaw: f32,
    pitch: f32,
    distance: f32,
    done: f32,
}

/// What was found, and how the camera looks at it.
#[derive(Debug, Clone, Copy)]
struct Goal {
    kind: Kind,
    thing: Found,
    flight: Option<Flight>,
    /// Where it was in the last frame, while the camera keeps it in view.
    held: Option<Vec3>,
    /// The camera as it was left, to notice when somebody moves it.
    left: Camera,
}

#[derive(Debug, Default)]
pub struct Finder {
    pub open: bool,
    kind: Option<Kind>,
    /// Where the round started and what was visited on it.
    from: Vec2,
    seen: Vec<Found>,
    goal: Option<Goal>,
    rows: Vec<Row>,
    rows_at: f64,
    /// The line to work out next.
    turn: usize,
    /// How many plants of each kind there are in a run, which is slow to count.
    plants: Option<(u64, [usize; 3])>,
}

impl Finder {
    /// Another run has begun.
    pub fn forget(&mut self) {
        *self = Self {
            open: self.open,
            ..Self::default()
        };
    }

    /// What the next click on a kind goes to. `here` is what is looked at already.
    fn next(
        &self,
        shown: &Shown<'_>,
        kind: Kind,
        look: Vec2,
        here: Option<Found>,
    ) -> (Vec2, Vec<Found>, Option<(Found, Vec2)>) {
        let flying = self.goal.is_some_and(|g| g.flight.is_some());
        let last = self.seen.last().and_then(|&t| shown.place(t));
        let near = last.is_some_and(|at| flying || at.distance(look) < AWAY_M);
        let (from, mut seen) = if self.kind == Some(kind) && near {
            (self.from, self.seen.clone())
        } else {
            let here = here.filter(|&t| shown.place(t).is_some_and(|at| at.distance(look) < 5.0));
            (look, here.into_iter().collect())
        };
        let mut next = shown.nearest(kind, from, &seen);
        if next.is_none() {
            // All were visited: round again.
            seen.clear();
            next = shown.nearest(kind, from, &seen);
        }
        (from, seen, next)
    }

    /// Goes to the next nearest of a kind, and tells what that is.
    pub fn go(
        &mut self,
        shown: &Shown<'_>,
        kind: Kind,
        camera: &Camera,
        here: Option<Found>,
    ) -> Option<Found> {
        let (from, seen, next) = self.next(shown, kind, plan(camera.target), here);
        let (thing, at) = next?;
        (self.kind, self.from, self.seen) = (Some(kind), from, seen);
        self.seen.push(thing);
        self.rows_at = f64::NEG_INFINITY;
        self.set_out(shown, kind, (thing, at), camera);
        Some(thing)
    }

    /// Goes to this one, if it is still there.
    pub fn go_to(&mut self, shown: &Shown<'_>, kind: Kind, thing: Found, camera: &Camera) {
        if let Some(at) = shown.place(thing) {
            self.set_out(shown, kind, (thing, at), camera);
        }
    }

    fn set_out(&mut self, shown: &Shown<'_>, kind: Kind, to: (Found, Vec2), camera: &Camera) {
        let (thing, at) = to;
        let (distance, _, lift) = kind.view();
        let world = shown.scene.world;
        let floor = Ground::new(&world.nav.mesh, world.half_cm).height(at.x, at.y);
        let target = Vec3::new(at.x, floor + lift, at.y);
        let (yaw, pitch) = shown.clear_view(kind, thing, target, camera.yaw);
        self.goal = Some(Goal {
            kind,
            thing,
            flight: Some(Flight {
                from: *camera,
                yaw,
                pitch,
                distance,
                done: 0.0,
            }),
            held: None,
            left: *camera,
        });
    }

    /// How many of the active kind were visited.
    pub fn visited(&self, kind: Kind) -> Option<usize> {
        (self.kind == Some(kind)).then_some(self.seen.len())
    }

    /// Moves the camera on towards what was found, and then along with it. Anybody else who moves
    /// the camera is let go first. Tells when it has just arrived.
    pub fn steer(&mut self, shown: &Shown<'_>, camera: &mut Camera, dt: f32) -> Option<Found> {
        let goal = self.goal.as_mut()?;
        let place = shown.place(goal.thing);
        let moved = goal.left.target != camera.target;
        let turned = goal.left.yaw != camera.yaw
            || goal.left.pitch != camera.pitch
            || goal.left.distance != camera.distance;
        let Some(at) = place.filter(|_| !moved && (goal.flight.is_none() || !turned)) else {
            self.goal = None;
            return None;
        };
        let world = shown.scene.world;
        let mut ground = Ground::new(&world.nav.mesh, world.half_cm);
        let (_, _, lift) = goal.kind.view();
        let at = Vec3::new(at.x, ground.height(at.x, at.y) + lift, at.y);
        let mut arrived = None;
        if let Some(flight) = &mut goal.flight {
            flight.done = (flight.done + dt / FLIGHT_S).min(1.0);
            let t = flight.done;
            let on = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
            let from = &flight.from;
            camera.target = from.target.lerp(at, on);
            // Over a long way it rises, so that one sees where it goes.
            let rise = 0.35 * from.target.distance(at) * (std::f32::consts::PI * on).sin();
            let ln = from.distance.ln() * (1.0 - on) + flight.distance.ln() * on;
            camera.distance = (ln.exp() + rise).min(camera.max_distance);
            let half = std::f32::consts::PI;
            let turn = (flight.yaw - from.yaw + half).rem_euclid(2.0 * half) - half;
            camera.yaw = (from.yaw + turn * on).rem_euclid(2.0 * half);
            camera.pitch = from.pitch + (flight.pitch - from.pitch) * on;
            // Not through a hill.
            while camera.pitch < MAX_PITCH - 0.02 && {
                let eye = camera.eye();
                eye.y < ground.height(eye.x, eye.z) + 0.6
            } {
                camera.pitch += 0.02;
            }
            camera.pitch = camera.pitch.clamp(MIN_PITCH, MAX_PITCH);
            if t >= 1.0 {
                goal.flight = None;
                goal.held = Some(at);
                arrived = Some(goal.thing);
            }
        } else if let Some(was) = goal.held {
            // Level with it however fast it goes, and drifting to the middle.
            camera.target = (camera.target + at - was).lerp(at, 0.15);
            goal.held = Some(at);
        }
        goal.left = *camera;
        // People are followed as if they had been clicked on.
        if matches!(arrived, Some(Found::Person(_))) {
            self.goal = None;
        }
        arrived
    }

    /// Works out the lines of the list, each a few times a second.
    pub fn refresh(&mut self, shown: &Shown<'_>, look: Vec2, here: Option<Found>, now: f64) {
        let run = shown.scene.world.run_id;
        let plants = match self.plants {
            Some((r, n)) if r == run => n,
            _ => [Kind::Berries, Kind::Hazel, Kind::Stone].map(|k| shown.count(k)),
        };
        self.plants = Some((run, plants));
        let all = GROUPS.iter().flat_map(|(_, kinds)| kinds.iter().copied());
        // All at once when it opens or something was clicked, and after that a line at a time, so
        // that no single frame has to wait for the whole list.
        let whole = self.rows.is_empty() || self.rows_at == f64::NEG_INFINITY;
        if !whole && now - self.rows_at < 0.02 {
            return;
        }
        let row = |kind: Kind| {
            let (_, _, next) = self.next(shown, kind, look, here);
            Row {
                kind,
                count: match kind {
                    Kind::Berries => plants[0],
                    Kind::Hazel => plants[1],
                    Kind::Stone => plants[2],
                    _ => shown.count(kind),
                },
                away_m: next.map_or(0.0, |(_, at)| at.distance(look)),
            }
        };
        if whole {
            self.rows = all.map(row).collect();
        } else {
            let i = self.turn % self.rows.len();
            self.rows[i] = row(self.rows[i].kind);
            self.turn += 1;
        }
        self.rows_at = now;
    }
}

pub const LIST_W: f32 = 236.0;

/// The open list. Returns what was clicked on.
pub fn list(ui: &mut Ui, finder: &Finder) -> Option<Kind> {
    let ink = |bright: u8| Color32::from_rgb(bright, bright.saturating_add(5), bright + 12);
    let font = FontId::proportional(12.5);
    ui.spacing_mut().item_spacing.y = 1.0;
    let wide = ui.available_width();
    let mut picked = None;
    let mut rows = finder.rows.iter();
    for (group, kinds) in GROUPS {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(wide, 18.0), Sense::hover());
        let small = FontId::proportional(11.0);
        let painter = ui.painter();
        painter.text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            group,
            small,
            ink(135),
        );
        for row in rows.by_ref().take(kinds.len()) {
            let any = row.count > 0;
            let sense = if any { Sense::click() } else { Sense::hover() };
            let (rect, response) = ui.allocate_exact_size(egui::Vec2::new(wide, 19.0), sense);
            let active = finder.visited(row.kind).filter(|_| any);
            let painter = ui.painter();
            if any && response.hovered() {
                painter.rect_filled(rect, 3.0, Color32::from_white_alpha(28));
            } else if active.is_some() {
                painter.rect_filled(rect, 3.0, Color32::from_white_alpha(14));
            }
            let (name, told) = if any {
                (ink(232), ink(170))
            } else {
                (ink(120), ink(120))
            };
            let left = rect.left_center() + egui::Vec2::new(6.0, 0.0);
            let right = rect.right_center() - egui::Vec2::new(6.0, 0.0);
            painter.text(
                left,
                Align2::LEFT_CENTER,
                row.kind.name(),
                font.clone(),
                name,
            );
            let small = FontId::proportional(11.5);
            let tell = |at: egui::Pos2, words: String| {
                painter.text(at, Align2::RIGHT_CENTER, words, small.clone(), told);
            };
            if any {
                let count = match active {
                    Some(n) => format!("{n} of {}", many(row.count)),
                    None => many(row.count),
                };
                tell(right, far(row.away_m));
                tell(right - egui::Vec2::new(52.0, 0.0), count);
            } else {
                tell(right, row.kind.none().to_string());
            }
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
                && any
            {
                picked = Some(row.kind);
            }
        }
        ui.add_space(3.0);
    }
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(wide, 16.0), Sense::hover());
    let hint = "Click for the nearest, again for the next";
    let small = FontId::proportional(11.0);
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        hint,
        small,
        ink(135),
    );
    picked
}

/// "85 m" or "1.4 km".
pub fn far(metres: f32) -> String {
    if metres < 995.0 {
        format!("{metres:.0} m")
    } else {
        format!("{:.1} km", metres / 1_000.0)
    }
}

/// A number with its thousands apart.
pub fn many(n: usize) -> String {
    if n < 1_000 {
        return n.to_string();
    }
    format!("{},{:03}", many(n / 1_000), n % 1_000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pick::tests::{SIZE, draw, valley};
    use crate::snapshot::{LiveSnapshot, StaticWorld};

    fn kinds() -> impl Iterator<Item = Kind> {
        GROUPS.iter().flat_map(|(_, kinds)| kinds.iter().copied())
    }

    fn shown<'a>(
        world: &'a StaticWorld,
        snap: &'a LiveSnapshot,
        scratch: &'a FrameScratch,
        second: f64,
    ) -> Shown<'a> {
        let scene = Scene {
            world,
            snap,
            camps: &scratch.camps,
            works: &scratch.works,
            second,
        };
        Shown { scene, scratch }
    }

    fn start(world: &StaticWorld, snap: &LiveSnapshot) -> (Camera, FrameScratch) {
        let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
        camera.target = Vec3::from_array(snap.persons[0].world_pos) + Vec3::new(4.0, 0.0, 7.0);
        camera.distance = 80.0;
        let mut scratch = FrameScratch::default();
        draw(world, snap, &camera, &mut scratch);
        (camera, scratch)
    }

    #[test]
    fn clicking_again_goes_to_the_next_nearest_until_all_were_visited() {
        let (world, snap) = valley();
        let (mut camera, scratch) = start(&world, &snap);
        let shown = shown(&world, &snap, &scratch, snap.minute as f64 * 60.0);
        let from = plan(camera.target);
        let mut there = 0;
        for kind in kinds() {
            let mut finder = Finder::default();
            let count = shown.count(kind);
            assert_eq!(
                count == 0,
                shown.nearest(kind, from, &[]).is_none(),
                "{kind:?}"
            );
            there += usize::from(count > 0);
            let mut visited: Vec<(Found, f32)> = Vec::new();
            camera.target = Vec3::new(from.x, camera.target.y, from.y);
            for _ in 0..count.min(12) {
                let thing = finder.go(&shown, kind, &camera, None).expect("one more");
                let at = shown.place(thing).expect("a place");
                assert!(visited.iter().all(|(t, _)| *t != thing), "{kind:?} twice");
                visited.push((thing, at.distance(from)));
                assert_eq!(finder.visited(kind), Some(visited.len()));
                while finder.steer(&shown, &mut camera, 0.05).is_none() {}
            }
            assert!(
                visited.is_sorted_by(|a, b| a.1 <= b.1 + 1e-3),
                "{visited:?}"
            );
            if (1..=12).contains(&count) {
                let again = finder.go(&shown, kind, &camera, None);
                assert_eq!(again, Some(visited[0].0), "round again");
            }
        }
        assert!(there >= 7, "only {there} kinds in this valley");
    }

    #[test]
    fn looking_elsewhere_starts_from_there_and_what_is_looked_at_already_is_passed_over() {
        let (world, snap) = valley();
        let (mut camera, scratch) = start(&world, &snap);
        let shown = shown(&world, &snap, &scratch, snap.minute as f64 * 60.0);
        let mut finder = Finder::default();
        finder.go(&shown, Kind::Hazel, &camera, None);
        while finder.steer(&shown, &mut camera, 0.05).is_none() {}
        let was = plan(camera.target);
        camera.target.x += if was.x > 0.0 { -300.0 } else { 300.0 };
        let look = plan(camera.target);
        let next = finder
            .go(&shown, Kind::Hazel, &camera, None)
            .expect("hazel");
        let nearest = shown.nearest(Kind::Hazel, look, &[]).expect("hazel").0;
        assert_eq!(next, nearest);

        let first = Found::Person(snap.persons[1].id);
        let at = shown.place(first).expect("there");
        camera.target = Vec3::new(at.x, camera.target.y, at.y);
        let next = finder.go(&shown, Kind::Person, &camera, Some(first));
        assert!(next.is_some() && next != Some(first), "{next:?}");
    }

    #[test]
    fn the_camera_arrives_close_with_nothing_in_the_way_and_lets_go_when_moved() {
        let (world, snap) = valley();
        let (from, mut scratch) = start(&world, &snap);
        let second = snap.minute as f64 * 60.0;
        let mut ground = Ground::new(&world.nav.mesh, world.half_cm);
        for kind in kinds() {
            let mut finder = Finder::default();
            let mut camera = from;
            for _ in 0..3 {
                let now = shown(&world, &snap, &scratch, second);
                let Some(thing) = finder.go(&now, kind, &camera, None) else {
                    break;
                };
                let mut frames = 0;
                while finder.steer(&now, &mut camera, 1.0 / 60.0).is_none() {
                    frames += 1;
                    let eye = camera.eye();
                    assert!(
                        eye.y > ground.height(eye.x, eye.z) + 0.3,
                        "{kind:?} in a hill"
                    );
                }
                assert!((60..90).contains(&frames), "{frames}");
                assert!(
                    now.scene.facts(thing).is_some(),
                    "{thing:?} has nothing to tell"
                );
                assert!((camera.distance - kind.view().0).abs() < 0.01);
                assert!(
                    now.scene.seen(&camera, camera.target),
                    "{thing:?} is hidden"
                );
                draw(&world, &snap, &camera, &mut scratch);
                if let Some((low, high)) = scratch.drawn.bounds(thing) {
                    let mid = (low + high) * 0.5;
                    let (px, _) = camera.project_to_screen(mid, SIZE).expect("in view");
                    assert!(px.distance(SIZE * 0.5) < 200.0, "{thing:?} at {px}");
                    let up = |y: f32| camera.project_to_screen(Vec3::new(mid.x, y, mid.z), SIZE);
                    let tall = up(low.y).expect("in view").0.y - up(high.y).expect("in view").0.y;
                    assert!(tall > 30.0, "{thing:?} is {tall} px tall");
                }
            }
        }
        let now = shown(&world, &snap, &scratch, second);
        let mut finder = Finder::default();
        let mut camera = from;
        finder.go(&now, Kind::Hazel, &camera, None).expect("hazel");
        finder.steer(&now, &mut camera, 0.1);
        camera.target.x += 1.0;
        let before = camera.target;
        finder.steer(&now, &mut camera, 0.1);
        assert_eq!(camera.target, before);
    }

    #[test]
    fn an_animal_is_kept_in_view_as_it_goes() {
        let (world, snap) = valley();
        let (mut camera, scratch) = start(&world, &snap);
        let second = snap.minute as f64 * 60.0;
        let mut finder = Finder::default();
        let now = shown(&world, &snap, &scratch, second);
        let Some(Found::Deer(id)) = finder.go(&now, Kind::RoeDeer, &camera, None) else {
            panic!("no roe deer");
        };
        while finder.steer(&now, &mut camera, 0.05).is_none() {}
        let was = camera.target;
        let mut furthest = 0.0_f32;
        for i in 0..36_000 {
            let later = shown(&world, &snap, &scratch, second + f64::from(i) * 0.5);
            finder.steer(&later, &mut camera, 1.0 / 60.0);
            let at = later.place(Found::Deer(id)).expect("alive");
            assert!(plan(camera.target).distance(at) < 0.5);
            furthest = furthest.max(camera.target.distance(was));
        }
        assert!(furthest > 5.0, "it never went anywhere: {furthest}");
    }

    #[test]
    fn a_click_on_a_line_of_the_list_asks_for_that_kind_and_one_without_any_does_nothing() {
        let (world, snap) = valley();
        let (camera, scratch) = start(&world, &snap);
        let shown = shown(&world, &snap, &scratch, snap.minute as f64 * 60.0);
        let mut finder = Finder::default();
        finder.refresh(&shown, plan(camera.target), None, 0.0);
        let told: Vec<Kind> = finder.rows.iter().map(|r| r.kind).collect();
        assert_eq!(told, kinds().collect::<Vec<_>>());
        let ctx = egui::Context::default();
        let run = |events| {
            let mut picked = None;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(LIST_W, 600.0),
                )),
                events,
                ..Default::default()
            };
            let mut drawn = ctx.run_ui(input, |ui| picked = picked.or(list(ui, &finder)));
            drawn.textures_delta.clear();
            picked
        };
        let mut picked = Vec::new();
        for y in (0..500).step_by(4) {
            let pos = egui::Pos2::new(LIST_W * 0.5, y as f32);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            run(vec![egui::Event::PointerMoved(pos)]);
            run(vec![button(true)]);
            picked.extend(run(vec![button(false)]));
        }
        picked.dedup();
        let there: Vec<Kind> = kinds().filter(|&k| shown.count(k) > 0).collect();
        assert_eq!(picked, there);
        assert!(there.len() < told.len());
    }

    /// What pointing and the open list cost in a whole valley.
    /// `cargo test --release -p valley-app what_finding_costs -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn what_finding_costs() {
        use crate::snapshot::{
            HistoryCache, extract_live_snapshot, extract_static_world, take_bed,
        };
        use std::time::Instant;
        let cfg = crate::settings::RunSettings::default().to_valley_config();
        let cfg = cfg.expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = valley_core::engine::create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let world = extract_static_world(1, &state, bed);
        let mut seen = crate::plants::PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        let (mut camera, mut scratch) = start(&world, &snap);
        for distance in [6.0, 40.0, 300.0, 2_000.0] {
            camera.distance = distance;
            draw(&world, &snap, &camera, &mut scratch);
            let time = |what: &str, times: u32, f: &mut dyn FnMut()| {
                f();
                let start = Instant::now();
                (0..times).for_each(|_| f());
                let ms = start.elapsed().as_secs_f64() * 1_000.0 / f64::from(times);
                println!("{distance:6} m  {what:28} {ms:.3} ms");
            };
            time("frame data", 50, &mut || {
                draw(&world, &snap, &camera, &mut scratch);
            });
            let shown = shown(&world, &snap, &scratch, snap.minute as f64 * 60.0);
            let who = Found::Person(snap.persons[0].id);
            time("pointing", 50, &mut || {
                let middle = SIZE * 0.5;
                std::hint::black_box(shown.scene.pointed(&scratch.drawn, &camera, middle, SIZE));
            });
            time("outline", 50, &mut || {
                std::hint::black_box(scratch.drawn.rim(who, &camera, SIZE));
            });
            let mut finder = Finder::default();
            time("list, first time", 1, &mut || {
                finder.forget();
                finder.refresh(&shown, plan(camera.target), None, 0.0);
            });
            let mut now = 0.0;
            time("list, one line", 60, &mut || {
                now += 1.0;
                finder.refresh(&shown, plan(camera.target), None, now);
            });
            time("setting out", 5, &mut || {
                finder.go(&shown, Kind::RedDeer, &camera, None);
            });
        }
    }

    #[test]
    fn numbers_are_easy_to_read() {
        assert_eq!(far(84.6), "85 m");
        assert_eq!(far(1_420.0), "1.4 km");
        assert_eq!(many(212), "212");
        assert_eq!(many(1_002_033), "1,002,033");
    }
}
