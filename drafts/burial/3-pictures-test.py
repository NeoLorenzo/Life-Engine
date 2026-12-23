P = "C:/Econ-Engine/.claude/worktrees/wear-and-burial-533d4e/crates/valley-app/src/renderer.rs"
t = open(P, encoding="utf-8", newline="").read()
mark = "    /// Pictures of each kind of bed, empty and slept on"
assert t.count(mark) == 1
new = '''    /// Someone dies and their friends bury them, as it happens in the valley, saved as
    /// `target/pictures/burial-*.png`. Only the death and the friendships are made up.
    /// `cargo test --release -p valley-app burial_pictures -- --ignored --nocapture`
    #[test]
    #[ignore = "pictures to look at; needs a graphics card"]
    fn burial_pictures() {
        use valley_core::ties::{NO_TIE, Tie};
        use valley_core::units::{Kcal, MINUTES_PER_DAY};
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(8 * 60), &mut workspace);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut studio = Studio::new(&mut world);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/pictures");
        std::fs::create_dir_all(&dir).expect("folder");

        // Somebody grown with three others at their hearth.
        let grown = |state: &ValleyState, id: usize| {
            let p = &state.foragers[id];
            p.alive && p.nature.weight_kg.0 > 40
        };
        let beside = |state: &ValleyState, id: usize| -> Vec<usize> {
            let hearth = state.foragers[id].hearth;
            (0..state.foragers.len())
                .filter(|&k| k != id && grown(state, k) && state.foragers[k].hearth == hearth)
                .take(3)
                .collect()
        };
        let dead = (0..state.foragers.len())
            .filter(|&id| grown(&state, id))
            .max_by_key(|&id| beside(&state, id).len())
            .expect("people");
        let friends = beside(&state, dead);
        println!("{dead} dies, friends {friends:?}");
        for &id in &friends {
            let tie = Tie {
                familiarity: 30_000,
                ..NO_TIE
            };
            state.foragers[id].ties.insert(dead, tie);
            state.foragers[dead].ties.insert(id, tie);
        }
        state.totals.initial_kcal -= i64::from(state.foragers[dead].energy_kcal.0);
        state.foragers[dead].energy_kcal = Kcal(0);
        state.foragers[dead].carried.clear();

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

'''
t = t.replace(mark, new + mark)
open(P, "w", encoding="utf-8", newline="").write(t)
print("ok")
