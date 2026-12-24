A = "C:/Econ-Engine/.claude/worktrees/wear-and-burial-533d4e/crates/valley-app/src/"
def sub(f, pairs):
    t = open(A + f, encoding="utf-8", newline="").read()
    for a, b in pairs:
        assert t.count(a) == 1, (f, t.count(a), a)
        t = t.replace(a, b)
    open(A + f, "w", encoding="utf-8", newline="").write(t)

sub("main.rs", [("mod ground;\n", "mod graves;\nmod ground;\n")])
sub("snapshot.rs", [
    ("use crate::landscape::{Land, build_land};\n", "use crate::graves::{GraveSnap, graves_of};\nuse crate::landscape::{Land, build_land};\n"),
    ("    pub traps: Vec<TrapSnap>,\n", "    pub traps: Vec<TrapSnap>,\n    /// Everyone who died.\n    pub graves: Vec<GraveSnap>,\n"),
    ("        traps: traps_of(state, half_cm),\n", "        traps: traps_of(state, half_cm),\n        graves: graves_of(state, half_cm),\n"),
    ("    /// The shelter they have a place in, and the one they are building.\n", "    /// Whether they dig a grave or stand at one.\n    pub at_grave: bool,\n    /// The shelter they have a place in, and the one they are building.\n"),
    ("            roof: hut_over(state, p.id),\n", """            at_grave: p.task.as_ref().is_some_and(|t| {
                t.reason.is_burial() && t.kind != TaskKind::Walk
            }),
            roof: hut_over(state, p.id),
"""),
    ("""        Some(ActionReason::PeelingBark) => "Peeling bark to tie with",
""", """        Some(ActionReason::GoingToBuryTheDead) => "Going to bury someone",
        Some(ActionReason::CarryingTheDead) => "Carrying someone to their grave",
        Some(ActionReason::DiggingAGrave) => "Digging a grave",
        Some(ActionReason::CoveringTheDead) => "Covering someone with branches and earth",
        Some(ActionReason::GoingToAGrave) => "Going to a grave",
        Some(ActionReason::StandingAtAGrave) => "Standing at a grave",
        Some(ActionReason::PeelingBark) => "Peeling bark to tie with",
"""),
])
sub("icons.rs", [
    ("    Ill,\n    // The land.\n", "    Ill,\n    Grave,\n    // The land.\n"),
    ("        Icon::Leaf => {\n", """        Icon::Grave => {
            pen.line(&arc(8.0, 12.6, 5.4, PI, TAU));
            pen.line(&[(1.0, 12.6), (15.0, 12.6)]);
            pen.line(&[(8.0, 5.0), (8.0, 2.4)]);
        }
        Icon::Leaf => {
"""),
])
sub("feed.rs", [
    ("        R::CuttingNettles | R::TwistingCord | R::GoingHomeToTwistCord => Icon::Leaf,\n", """        R::GoingToBuryTheDead
        | R::CarryingTheDead
        | R::DiggingAGrave
        | R::CoveringTheDead
        | R::GoingToAGrave
        | R::StandingAtAGrave => Icon::Grave,
        R::CuttingNettles | R::TwistingCord | R::GoingHomeToTwistCord => Icon::Leaf,
"""),
    ("        ValleyEvent::Mended(e) => e.minute,\n", "        ValleyEvent::Mended(e) => e.minute,\n        ValleyEvent::Buried(e) => e.minute,\n"),
    ("        ValleyEvent::Skill(e) if e.how == How::Invented && e.first => Told {\n", """        ValleyEvent::Buried(e) => {
            let mut text = Vec::new();
            for (i, &id) in e.by.iter().enumerate() {
                match i {
                    0 => {}
                    _ if i + 1 == e.by.len() => text.push(say(" and ")),
                    _ => text.push(say(", ")),
                }
                text.push(who(id));
            }
            text.extend([say(" buried "), who(e.person)]);
            let camps = camps_of(homes, &e.by);
            Told {
                icon: Icon::Grave,
                text,
                camps,
                forager_id: e.by.first().copied(),
                at: state.dead.iter().find(|d| d.person == e.person).map(|d| d.at),
            }
        }
        ValleyEvent::Skill(e) if e.how == How::Invented && e.first => Told {
"""),
])
sub("work.rs", [
    ("        low: matches!(\n            goods.building,\n            Some((Structure::Floor | Structure::Crib, _))\n        ),\n",
     """        low: matches!(
            goods.building,
            Some((Structure::Floor | Structure::Crib, _))
        ) || doing(ActionReason::DiggingAGrave)
            || doing(ActionReason::CoveringTheDead),
        body: state.dead.iter().any(|d| d.carrier == Some(p.id)),
        antler: doing(ActionReason::DiggingAGrave)
            && p.hunting.bag.antlers + p.hunting.kept.antlers > 0,
"""),
])
sub("people.rs", [
    ("    /// Sheets of bark, rolled up.\n    pub bark: bool,\n", "    /// Someone dead over the shoulders.\n    pub body: bool,\n    /// Digs with an antler.\n    pub antler: bool,\n    /// Sheets of bark, rolled up.\n    pub bark: bool,\n"),
    ("    if carrying.log || carrying.bark {\n        p.lean = 0.12;\n", """    if carrying.body {
        // Bent under it, holding an arm and a leg of it in front.
        p.lean = 0.22;
        p.head_pitch = -0.05;
        p.twist = 0.0;
        p.shoulder = [0.75, 0.75];
        p.elbow = [1.75, 1.75];
        p.arm_out = [0.25, 0.25];
    } else if carrying.log || carrying.bark {
        p.lean = 0.12;
"""),
    ("        Some(TaskKind::Walk) => {\n            if with.skins && !with.armful() {\n", """        Some(TaskKind::Build) if working && with.antler => {
            out.push(Held::RightHand(Part::Antlers));
        }
        Some(TaskKind::Walk) if with.body => {}
        Some(TaskKind::Walk) => {
            if with.skins && !with.armful() {
"""),
    ("/// How often a task's movement repeats in life", """/// Hanging down on either side of the shoulders that carry them.
pub fn limp() -> Pose {
    Pose {
        hips: Some(THIGH + SHIN),
        lean: 0.55,
        head_pitch: 0.9,
        hip: [0.75, 0.70],
        knee: [0.45, 0.40],
        shoulder: [1.75, 1.65],
        elbow: [0.25, 0.30],
        ..STANDING
    }
}

/// How often a task's movement repeats in life"""),
])
sub("renderer.rs", [
    ("        if let Some((at, face)) = doing.stand {\n", """        if person.at_grave {
            let k = self.seats.get(&person.id).map_or(0, |s| s.1);
            if let Some((at, face)) = graves::work_place(&snap.graves, plan(base), k) {
                goal.pos = Vec3::new(at.x, base.y, at.y);
                goal.facing = Vec3::new(face.x, 0.0, face.y);
                return goal;
            }
        }
        if let Some((at, face)) = doing.stand {
"""),
    ("use crate::ground::Ground;\n", "use crate::graves::{self, Body, draw_graves};\nuse crate::ground::Ground;\n"),
    ("    let year = year_fraction(world.sky, display_minute);\n    let water = Shallows::of(world);\n", """    draw_graves(snap, &scratch.camps, eye, &mut ground, |thing, m, c| {
        push_thing(buckets, thing, m, c);
    });
    let year = year_fraction(world.sky, display_minute);
    let water = Shallows::of(world);
"""),
    ("    // Flatten instance buckets into one contiguous GPU buffer.\n", """    // The dead lie still, or over the shoulders of whoever carries them.
    for grave in &snap.graves {
        let Some(body) = grave.body(&scratch.camps) else {
            continue;
        };
        let up = (grave.height_cm as f32 / 170.0).clamp(0.30, 1.16) * person_visual_boost;
        let build = (grave.weight_kg as f32 / 64.0).sqrt() / (grave.height_cm as f32 / 170.0).sqrt();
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
                let asleep = pose_for(Some(TaskKind::Sleep), still, grave.person, &Carrying::default());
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
                let at = scratch.person_pos[slot] + Vec3::Y * (1.50 * high) + facing * (0.06 * high);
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
        place_parts(&pose, root * scale, None, still, &nothing, head, |part, m| {
            push_instance(&mut buckets[MeshSlot::Person as usize + part as usize], m, color, -1.0);
        });
    }

    // Flatten instance buckets into one contiguous GPU buffer.
"""),
])
sub("renderer.rs", [("    Animator, Goal, PARTS, Tick, asleep_at, chop_reach_m, ease, lie_down, part_mesh, place_parts,\n    roast_turn, spell, step_m, work_spot,\n", "    Animator, Carrying, Goal, Motion, PARTS, Tick, asleep_at, chop_reach_m, ease, lie_down, limp,\n    part_mesh, place_parts, pose_for, roast_turn, spell, step_m, work_spot,\n")])
sub("inspect.rs", [
    ("    Trap(i32, i32),\n}\n", "    Trap(i32, i32),\n    /// Someone dead, or their grave.\n    Grave(usize),\n}\n"),
    ("""                    half: Vec2::new(0.65, 0.30),
                };
                (plot, 0.5)
            }
""", """                    half: Vec2::new(0.65, 0.30),
                };
                (plot, 0.5)
            }
            Found::Grave(person) => {
                let grave = self.snap.graves.iter().find(|g| g.person == person)?;
                let plot = Plot {
                    mid: grave.shown(self.camps)?,
                    way: grave.along(),
                    half: grave.half(),
                };
                (plot, grave.high())
            }
"""),
    ("        all.extend(self.world.plants.near_index(near, 12.0)", "        all.extend(self.snap.graves.iter().map(|g| Found::Grave(g.person)));\n        all.extend(self.world.plants.near_index(near, 12.0)"),
    ("            Found::Fire(x, z) => {\n                let fire = self.camps.fires.iter().find(|f| key_of(f.at) == (x, z))?;\n                let state =", """            Found::Grave(person) => {
                let g = self.snap.graves.iter().find(|g| g.person == person)?;
                let names = |ids: Vec<usize>| {
                    let all: Vec<String> = ids.into_iter().map(of).collect();
                    all.join(", ")
                };
                line("Who", format!("{}, {:.0} years old", of(person), g.age_years.floor()));
                line("Died", days_ago(g.days_dead));
                match g.buried {
                    Some((days, _)) => {
                        line("Buried", days_ago(days));
                        line("By", names(g.hands.iter().map(|h| h.0).collect()));
                        let minutes: i64 = g.hands.iter().map(|h| h.1).sum();
                        line("Work", format!("{:.1} hours", minutes as f32 / 60.0));
                        for (giver, gift) in &g.gifts {
                            let what = match gift {
                                Offering::Antler => "a pair of antlers",
                                Offering::Axe(_) => "an axe",
                            };
                            line("Laid in", format!("{what}, by {}", of(*giver)));
                        }
                        if g.stood > 0 {
                            line("Stood here", count(g.stood, "person", "people"));
                        }
                    }
                    None if g.way.is_some() => {
                        line("Being buried by", names(g.hands.iter().map(|h| h.0).collect()));
                        line("Grave", format!("{:.0}% done", g.done * 100.0));
                    }
                    None => line("Buried", "not yet".to_string()),
                }
                if g.wood_kg > 0 {
                    line("Branches over it", kilos(g.wood_kg as f32));
                }
                let title = if g.way.is_some() { "Grave" } else { "Someone dead" };
                (title, of(person))
            }
            Found::Fire(x, z) => {
                let fire = self.camps.fires.iter().find(|f| key_of(f.at) == (x, z))?;
                let state ="""),
    ("use valley_core::food::FoodKind;\n", "use valley_core::burial::Offering;\nuse valley_core::food::FoodKind;\n"),
])
print("ok")
