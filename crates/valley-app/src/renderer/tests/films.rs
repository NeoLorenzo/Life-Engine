//! Films of single movements and of peeled trunks, put there for the picture. They need no days of
//! simulation, so a movement can be looked at in seconds.

mod lake;
mod movements;

use super::*;
use crate::people::{Act, Carrying};
use crate::snapshot::RouteMotion;
use crate::work::Work;
use valley_core::engine::PlantShare;
use valley_core::places::TreeKind;

/// One picture of a sheet: what is cut out of the middle of the frame.
const W: usize = 360;
const H: usize = 430;

struct Set {
    state: ValleyState,
    world: StaticWorld,
    snap: LiveSnapshot,
    studio: Studio,
    half_cm: f32,
}

impl Set {
    /// A small valley in the morning of its first day, by noon light. `bare` leaves out the plants.
    fn new(bare: bool) -> Self {
        let cfg = RunSettings {
            world_km: 2,
            ..RunSettings::default()
        };
        let cfg = cfg.to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(60), &mut workspace);
        let mut world = extract_static_world(1, &state, bed);
        if bare {
            world.plant_instances = Default::default();
        }
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        snap.minute = 11 * 60;
        let studio = Studio::new(&mut world);
        Self {
            state,
            world,
            snap,
            studio,
            half_cm,
        }
    }

    fn height(&self, at: Vec2) -> f32 {
        Ground::new(&self.world.nav.mesh, self.half_cm).height(at.x, at.y)
    }

    /// Level dry ground without trunks within `room` metres, nearest to the middle.
    fn clearing(&self, room: f32) -> Vec2 {
        let water = Shallows::of(&self.world);
        let fits = |&at: &Vec2| {
            let round = (0..8).map(|k| at + Vec2::from_angle(k as f32 * TAU / 8.0) * room);
            let here = self.height(at);
            round.into_iter().chain([at]).all(|p| {
                water.depth_m(p.x, p.y).is_none() && (self.height(p) - here).abs() < 0.06 * room
            }) && self.world.plants.near(at, room).count() == 0
        };
        (0..40_000)
            .map(|k| Vec2::from_angle(k as f32 * 2.4) * (k as f32).sqrt() * 4.0)
            .find(fits)
            .expect("a clearing")
    }

    /// Someone of 1.70 m and nobody else, at `at` and facing `way`.
    fn only(&mut self, at: Vec2, way: Vec2) -> &mut PersonSnap {
        let grown = |p: &PersonSnap| p.age_years > 16.0;
        let i = self.snap.persons.iter().position(grown).expect("somebody");
        let mut p = self.snap.persons.swap_remove(i);
        let y = self.height(at);
        p.world_pos = [at.x, y, at.y];
        p.facing_xz = way.to_array();
        (p.height_cm, p.weight_kg) = (170, 64);
        (p.route, p.plant, p.work, p.carried_by) = (None, None, None, None);
        (p.walking, p.task) = (false, None);
        (p.carrying, p.goods) = (Carrying::default(), Goods::default());
        self.snap.persons = vec![p];
        self.studio.scratch = FrameScratch::default();
        &mut self.snap.persons[0]
    }

    /// Goes on for `seconds` with the camera on whoever is there. Several steps are one picture.
    fn go(&mut self, eye: (f32, f32, f32, f32), seconds: f32) {
        let steps = (seconds * 60.0).round().max(1.0) as usize;
        for k in 0..steps {
            let dt = if seconds == 0.0 { 0.0 } else { 1.0 / 60.0 };
            let id = self.snap.persons[0].id;
            let at = match self.studio.scratch.animator.get(id) {
                Some(f) => plan(f.pos),
                None => plan(Vec3::from_array(self.snap.persons[0].world_pos)),
            };
            let camera = self.camera(at, eye);
            // Everything between two pictures is only moved, not drawn.
            if k + 1 < steps {
                let tick = Tick {
                    dt,
                    pace: 1.0,
                    place: false,
                };
                self.studio.passed += f64::from(dt);
                let minute = self.snap.minute as f64 + self.studio.passed / 60.0;
                let Self {
                    studio,
                    world,
                    snap,
                    ..
                } = self;
                studio.scratch.move_people(world, snap, minute, true, tick);
            } else {
                self.studio.frame(&mut self.world, &self.snap, &camera, dt);
            }
        }
    }

    /// `up` above the ground at `at`, from `far` off, `pitch` down and from the side `yaw`.
    fn camera(&self, at: Vec2, (up, far, pitch, yaw): (f32, f32, f32, f32)) -> Camera {
        let mut camera = Camera::for_valley(self.world.valley_size_m, self.world.mean_height_m);
        camera.target = Vec3::new(at.x, self.height(at) + up, at.y);
        (camera.distance, camera.pitch, camera.yaw) = (far, pitch, yaw);
        camera
    }

    fn cut(&self) -> Vec<u8> {
        middle(&self.studio)
    }
}

/// The middle of the frame, `W` by `H`.
fn middle(studio: &Studio) -> Vec<u8> {
    let all = studio.picture();
    let (left, top) = ((WIDTH as usize - W) / 2, (HEIGHT as usize - H) / 2);
    let row = |y: usize| {
        let from = ((top + y) * WIDTH as usize + left) * 4;
        &all[from..from + W * 4]
    };
    (0..H).flat_map(row).copied().collect()
}

/// Saves pictures of `W` by `H`, `across` in a row.
fn save_sheet(name: &str, pictures: &[Vec<u8>], across: usize) {
    let down = pictures.len().div_ceil(across);
    let mut sheet = vec![0_u8; across * W * down * H * 4];
    for (i, picture) in pictures.iter().enumerate() {
        for y in 0..H {
            let to = ((i / across * H + y) * across + i % across) * W * 4;
            sheet[to..to + W * 4].copy_from_slice(&picture[y * W * 4..(y + 1) * W * 4]);
        }
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/films");
    std::fs::create_dir_all(&dir).expect("folder");
    let (wide, high) = ((across * W) as u32, (down * H) as u32);
    let path = dir.join(format!("{name}.png"));
    image::save_buffer(path, &sheet, wide, high, image::ColorType::Rgba8).expect("saved");
}

fn wanted(name: &str) -> bool {
    let only = std::env::var("FILMS").unwrap_or_default();
    only.is_empty() || only.split(',').any(|s| s == name)
}

/// Every movement as a strip of pictures, saved as `target/films/*.png`, four to a sheet.
/// `FILMS=sit,carry` makes only those sheets.
/// `cargo test --release -p valley-app films:: -- --ignored --nocapture`
#[test]
#[ignore = "pictures to look at; needs a graphics card"]
fn films_of_movements() {
    use TaskKind as T;
    type Scene = (T, fn(&mut Carrying), f32);
    let plain: fn(&mut Carrying) = |_| {};
    fn full(litres: f32) -> crate::bucket::Held {
        crate::bucket::Held { litres, ice: false }
    }
    let sheets: Vec<(&str, Vec<Scene>)> = vec![
        (
            "walk",
            vec![
                (T::Walk, plain, 0.18),
                (T::Walk, |c| c.sticks = 9, 0.18),
                (T::Walk, |c| c.log = true, 0.18),
                (T::Walk, |c| (c.act, c.spears) = (Act::Stalk, 1), 0.18),
            ],
        ),
        (
            "carry",
            vec![
                (
                    T::Walk,
                    |c| (c.strap, c.sticks, c.on_back) = (true, 14, 14),
                    0.18,
                ),
                (T::Walk, |c| (c.tray, c.berries_kg) = (true, 2.0), 0.18),
                (T::Walk, |c| c.bark = true, 0.18),
                (T::Walk, |c| (c.venison_kg, c.spears) = (30.0, 1), 0.18),
            ],
        ),
        (
            "hands",
            vec![
                (T::Pick, plain, 0.4),
                (T::Nuts, plain, 0.4),
                (T::Gather, plain, 0.5),
                (T::Leaves, plain, 0.4),
            ],
        ),
        (
            "craft",
            vec![
                (T::Cut, |c| c.axe = true, 0.2),
                (T::Knap, plain, 0.12),
                (T::Twist, |c| c.twisted_m = 3.0, 0.3),
                (T::Shape, |c| c.act = Act::ScrapeASpear, 0.15),
            ],
        ),
        (
            "home",
            vec![
                (T::Cook, plain, 1.5),
                (T::EatStore, plain, 0.5),
                (T::Build, movements::overhead, 0.4),
                (T::Build, |c| c.low = true, 0.4),
            ],
        ),
        (
            "more",
            vec![
                (T::Drink, plain, 0.5),
                (T::Skins, plain, 0.15),
                (T::Butcher, plain, 0.15),
                (T::Lay, |c| c.leaves_kg = 3.0, 0.3),
            ],
        ),
        (
            "bucket",
            vec![
                (T::Walk, |c| c.bucket = Some(full(4.0)), 0.18),
                (T::Fill, |c| c.bucket = Some(full(2.0)), 0.5),
                (T::Drink, |c| c.act = Act::AtABucket, 0.5),
            ],
        ),
        (
            "hunt",
            vec![
                (T::Throw, |c| c.spears = 1, 0.0),
                (
                    T::Throw,
                    |c| (c.bows, c.arrows, c.with_bow) = (1, 3, true),
                    0.0,
                ),
                (T::Wait, |c| (c.act, c.spears) = (Act::LieInWait, 1), 2.0),
                (T::Wait, |c| c.act = Act::Search, 1.0),
            ],
        ),
    ];
    let mut set = Set::new(true);
    let at = set.clearing(7.0);
    const N: usize = 6;
    for (name, scenes) in sheets {
        if !wanted(name) {
            continue;
        }
        let mut pictures = Vec::new();
        for (task, dress, step) in scenes {
            let far = Vec2::new(at.x - 3.0, at.y);
            let (from, to) = (set.height(far), at + Vec2::X * 9.0);
            let on = [to.x, set.height(to), to.y];
            let minute = set.snap.minute as f64;
            let p = set.only(at, Vec2::X);
            p.task = Some(task);
            dress(&mut p.carrying);
            if task == T::Walk {
                p.walking = true;
                p.route = Some(RouteMotion {
                    origin_minute: minute,
                    points: vec![([far.x, from, far.y], 0.0), (on, 12.0 / 75.0)],
                });
            }
            let eye = (0.86, 4.7, 0.16, 0.55);
            set.go(eye, 0.0);
            if task == T::Throw {
                let moments: [f32; N] = if set.snap.persons[0].carrying.with_bow {
                    [-2.6, -1.8, -1.0, -0.1, 0.1, 0.6]
                } else {
                    [-1.2, -0.7, -0.35, -0.1, 0.1, 0.4]
                };
                for t in moments {
                    set.snap.persons[0].carrying.throwing = Some(t);
                    set.go(eye, 0.0);
                    pictures.push(set.cut());
                }
                continue;
            }
            if task == T::Walk {
                set.go(eye, 1.0);
            }
            for _ in 0..N {
                set.go(eye, step);
                pictures.push(set.cut());
            }
        }
        save_sheet(name, &pictures, N);
    }
    // From one thing to the next.
    let changes: [(&str, [Option<T>; 4]); 3] = [
        ("sit", [None, Some(T::Rest), Some(T::Twist), None]),
        ("lie", [Some(T::Rest), Some(T::Sleep), None, Some(T::Build)]),
        (
            "turn",
            [
                Some(T::Knap),
                Some(T::Gather),
                Some(T::Pick),
                Some(T::Drink),
            ],
        ),
    ];
    for (name, tasks) in changes {
        if !wanted(name) {
            continue;
        }
        let eye = (0.80, 4.7, 0.22, 0.75);
        set.only(at, Vec2::X).task = tasks[3];
        set.go(eye, 0.0);
        let mut pictures = Vec::new();
        for task in tasks {
            set.snap.persons[0].task = task;
            for _ in 0..N {
                set.go(eye, if name == "lie" { 0.44 } else { 0.15 });
                pictures.push(set.cut());
            }
            set.go(eye, 1.5);
        }
        save_sheet(name, &pictures, N);
    }
}

/// Hares and deer going from one thing to the next, saved as `target/films/hares.png` and
/// `deer.png`.
/// `cargo test --release -p valley-app films_of_animals -- --ignored --nocapture`
#[test]
#[ignore = "pictures to look at; needs a graphics card"]
fn films_of_animals() {
    use valley_core::deer::{self, Doing as D, walk_past};
    use valley_core::hares::Doing as H;
    use valley_core::shots::{Missile, Part};
    use valley_core::wounds::Wound;
    const N: usize = 6;
    let mut set = Set::new(true);
    let half_cm = set.half_cm;
    let metres = move |p: PointCm| Vec2::new(p.x.0 as f32 - half_cm, p.y.0 as f32 - half_cm) * 0.01;
    let day = set.state.minute.0 * 60;
    let shoot = |set: &mut Set, second: f64, at: Vec2, eye: (f32, f32, f32, f32)| {
        set.studio.scratch = FrameScratch::default();
        let camera = set.camera(at, eye);
        let minute = (second / 60.0).floor();
        set.snap.minute = minute as _;
        set.studio.passed = second - minute * 60.0 - 1.0 / 60.0;
        set.studio
            .frame(&mut set.world, &set.snap, &camera, 1.0 / 60.0);
        set.cut()
    };
    if wanted("hares") {
        let config = &set.state.config;
        let hares = &set.state.hares;
        let mut strips = Vec::new();
        for (from, to) in [
            (H::Resting, H::Hopping),
            (H::Hopping, H::Feeding),
            (H::Feeding, H::Hopping),
            (H::Hopping, H::Resting),
        ] {
            let found = hares.list.iter().find_map(|h| {
                let doing = |s| hares.pose(config, h, s).doing;
                let change = (day..day + 86_400).find(|&s| doing(s - 1) == from && doing(s) == to);
                change.map(|s| (h, s))
            });
            let Some((h, s)) = found else {
                println!("no hare goes from {from:?} to {to:?}");
                continue;
            };
            for k in 0..N {
                let t = s as f64 - 1.0 + k as f64 * 0.4;
                let (a, b) = (t.floor() as i64, t.fract() as f32);
                let point = |s| metres(hares.pose(config, h, s).point);
                strips.push((t, point(a).lerp(point(a + 1), b)));
            }
        }
        let pictures: Vec<_> = strips
            .into_iter()
            .map(|(t, at)| {
                // By the light of noon.
                shoot(&mut set, t, at, (0.18, 1.5, 0.25, 0.8))
            })
            .collect();
        save_sheet("hares", &pictures, N);
    }
    if wanted("deer") {
        let mut pictures = Vec::new();
        let deers = set.state.deer.clone();
        let mut film = |set: &mut Set, deers: &deer::Deers, id: u32, s: f64, step: f64| {
            set.snap.deer = deers.clone();
            let deer = deers.get(id).expect("lives");
            for k in 0..N {
                let t = s + k as f64 * step;
                let point = |s| metres(deers.pose(deer, s).point);
                let (a, b) = (t.floor() as i64, t.fract() as f32);
                let at = point(a).lerp(point(a + 1), b);
                pictures.push(shoot(set, t, at, (0.7, 5.4, 0.16, 0.8)));
            }
        };
        let change = |from: D, to: D| {
            deers.list.iter().find_map(|d| {
                let doing = |s| deers.pose(d, s).doing;
                let s = (day..day + 40_000).find(|&s| doing(s - 1) == from && doing(s) == to)?;
                Some((d.id, s))
            })
        };
        for (from, to) in [
            (D::Feeding, D::Walking),
            (D::Chewing, D::Feeding),
            (D::Walking, D::Lying),
        ] {
            match change(from, to) {
                Some((id, s)) => film(&mut set, &deers, id, s as f64 - 1.0, 0.4),
                None => println!("no deer goes from {from:?} to {to:?}"),
            }
        }
        // One that feeds and one that runs, hit so that they die there.
        let dies = |mut deers: deer::Deers, id: u32, cs: i64| {
            let deer = deers.list.iter_mut().find(|d| d.id == id).expect("lives");
            deer.wound = Some(Wound {
                cs: cs - 300,
                part: Part::Chest,
                by: 0,
                missile: Missile::Spear,
                dies: Some(cs),
            });
            deers
        };
        if let Some((id, s)) = change(D::Walking, D::Feeding) {
            let deers = dies(deers.clone(), id, (s + 3) * 100 + 40);
            film(&mut set, &deers, id, s as f64 + 3.3, 0.32);
        }
        let now = set.state.minute.0 * 60;
        let herds = set.state.deer.herds.iter();
        let herd = herds.max_by_key(|h| h.members.len()).expect("a group");
        let (id, to) = (herd.members[0], set.state.deer.centre(herd, now));
        let from = PointCm::new(Cm(to.x.0 - 14_000), to.y);
        walk_past(
            &mut set.state,
            Minute(now / 60),
            &[(from, 0), (to, 120_000)],
        );
        let deers = set.state.deer.clone();
        let deer = deers.get(id).expect("lives");
        if let Some(s) = (now..now + 600).find(|&s| deers.pose(deer, s).doing == D::Running) {
            film(&mut set, &deers, id, s as f64 - 0.6, 0.3);
            let deers = dies(deers.clone(), id, (s + 4) * 100 + 60);
            film(&mut set, &deers, id, s as f64 + 4.4, 0.32);
        } else {
            println!("no deer runs");
        }
        save_sheet("deer", &pictures, N);
    }
}

/// Bark coming off trunks of three sizes, and old wounds, saved as `target/films/peel-*.png`.
/// `cargo test --release -p valley-app films::peeled -- --ignored --nocapture`
#[test]
#[ignore = "pictures to look at; needs a graphics card"]
fn peeled_trunks() {
    let mut set = Set::new(false);
    // Trunks with room round them for the camera.
    let mut trees: Vec<(usize, Vec3, f32)> = (0..)
        .map_while(|i| set.world.plants.get(i).map(|p| (i, *p)))
        .filter(|(_, p)| p.kind == PlantKind::Tree && p.tree == TreeKind::Broadleaf)
        .filter(|(_, p)| {
            let trunks = set.world.plants.near(plan(p.pos), 4.5);
            trunks
                .filter(|o| matches!(o.kind, PlantKind::Tree | PlantKind::Hazel))
                .count()
                == 1
        })
        .map(|(i, p)| (i, p.pos, p.size))
        .collect();
    trees.sort_by(|a, b| a.2.total_cmp(&b.2));
    assert!(trees.len() >= 3, "{}", trees.len());
    let some = [trees[0], trees[trees.len() / 2], trees[trees.len() - 1]];
    for (name, (tree, foot, size)) in ["thin", "middling", "thick"].into_iter().zip(some) {
        if !wanted(name) {
            continue;
        }
        println!("{name}: {size}");
        let had = 600;
        let minute = set.snap.minute;
        let p = set.only(plan(foot), Vec2::X);
        p.task = Some(TaskKind::Strip);
        p.plant = Some(tree);
        p.work = Some(Work {
            start: minute,
            end: minute + 2,
            takes: vec![PlantShare {
                plant: tree,
                holds: 2_000,
                takes: 400,
            }],
            full: 2_000,
            ..Work::default()
        });
        set.snap.fibre.taken.insert(tree, had);
        let stand = |set: &Set| {
            let id = set.snap.persons[0].id;
            let f = set.studio.scratch.animator.get(id).expect("there");
            f.facing()
        };
        set.go((1.0, 4.0, 0.12, 0.0), 0.0);
        let mut pictures = Vec::new();
        // From the side, then from behind the shoulder.
        for (turn, step) in [(1.35, 1.5), (2.2, 7.6)] {
            for _ in 0..6 {
                let way = stand(&set);
                let eye = (0.92, 4.4, 0.10, way.x.atan2(way.z) + turn);
                set.go(eye, step);
                pictures.push(set.cut());
            }
        }
        save_sheet(&format!("peel-{name}"), &pictures, 6);
        // The wound alone, from two sides.
        let way = stand(&set);
        set.snap.persons[0].world_pos[0] += 40.0;
        (set.snap.persons[0].work, set.snap.persons[0].plant) = (None, None);
        set.studio.scratch = FrameScratch::default();
        let mut pictures = Vec::new();
        let days = i64::from(set.snap.fibre.days_per_year as i32);
        for (cm, days) in [(750, 3), (1_350, days / 4), (2_000, days * 2)] {
            let minute = set.snap.minute;
            // Two strips are fresh every time.
            let ages = vec![(cm - 400, minute - days * 1_440), (cm, minute)];
            set.snap.fibre.peeled.insert(tree, ages);
            set.snap.fibre.taken.insert(tree, cm);
            for turn in [PI - 0.5, PI + 0.4] {
                set.studio.scratch = FrameScratch::default();
                let yaw = way.x.atan2(way.z) + turn;
                let camera = set.camera(plan(foot), (1.25, 4.6, 0.02, yaw));
                set.studio.frame(&mut set.world, &set.snap, &camera, 0.0);
                pictures.push(set.cut());
            }
        }
        save_sheet(&format!("wound-{name}"), &pictures, 6);
        set.snap.fibre.taken.remove(&tree);
    }
}
