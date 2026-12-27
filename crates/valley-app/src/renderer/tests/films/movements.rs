//! One person at every task and with every load, at chosen moments of the movement and from two
//! sides, close by: what to look at before and after changing how somebody moves.

use super::*;
use crate::camp::Piece;
use crate::people::{Motion, Reach};
use valley_core::carcass::Remains;
use valley_core::weapons::Craft;

type Dress = fn(&mut Carrying);

/// At work on a pole over their head, and on an upright one.
pub(super) fn overhead(c: &mut Carrying) {
    let (at, along) = (Vec3::new(0.0, 1.34, 0.42), Vec3::X);
    c.works_at = Some(Reach { at, along });
}

fn upright(c: &mut Carrying) {
    let (at, along) = (Vec3::new(0.0, 1.1, 0.42), Vec3::Y);
    c.works_at = Some(Reach { at, along });
}

/// How somebody is dressed for a picture, and at which moments of the movement they are shown: the
/// first, and how much later each of the others is.
struct Scene(TaskKind, Dress, f32, f32);

fn piece(flesh: Flesh, kg: f32) -> Piece {
    Piece { flesh, kg }
}

fn bathes(deep_m: f32, strokes: bool) -> Option<crate::swimming::Bathes> {
    Some(crate::swimming::Bathes { deep_m, strokes })
}

fn catch(c: &mut Carrying, fish: usize, halves: usize) {
    let fish = (0..fish).map(|_| piece(Flesh::Fish, 0.5));
    c.strung = fish
        .chain((0..halves).map(|_| piece(Flesh::Hare, 0.8)))
        .collect();
}

fn sheets() -> Vec<(&'static str, Vec<Scene>)> {
    use TaskKind as T;
    const WALK: f32 = 1.0 / 6.0;
    let plain: Dress = |_| {};
    let shape = |act: Dress| Scene(T::Shape, act, 0.1, 0.45);
    let walk = |load: Dress| Scene(T::Walk, load, 0.0, WALK);
    const FULL: crate::bucket::Held = crate::bucket::Held {
        litres: 4.0,
        ice: false,
    };
    vec![
        (
            "bucket",
            vec![
                walk(|c| c.bucket = Some(FULL)),
                walk(|c| (c.bucket, c.spear, c.axe) = (Some(FULL), true, true)),
            ],
        ),
        (
            "at-the-bucket",
            vec![
                Scene(T::Fill, |c| c.bucket = Some(FULL), 0.0, 0.17),
                Scene(T::Drink, |c| c.act = Act::AtABucket, 0.0, 0.17),
            ],
        ),
        (
            "cut-pole",
            vec![
                Scene(T::Shape, |c| c.made = 0.2, 0.1, 0.3),
                Scene(T::Shape, |c| c.made = 0.5, 0.1, 1.8),
            ],
        ),
        (
            "trim-pole",
            vec![
                Scene(T::Shape, |c| c.made = 0.7, 0.1, 0.3),
                Scene(
                    T::Shape,
                    |c| (c.craft, c.made) = (Some(Craft::Shafts), 0.95),
                    0.1,
                    1.8,
                ),
            ],
        ),
        (
            "scrape",
            vec![
                shape(|c| (c.act, c.made) = (Act::ScrapeASpear, 0.2)),
                Scene(
                    T::Shape,
                    |c| (c.act, c.made) = (Act::ScrapeASpear, 0.45),
                    8.2,
                    0.55,
                ),
            ],
        ),
        (
            "scrape-more",
            vec![
                shape(|c| (c.act, c.made) = (Act::ScrapeABow, 0.4)),
                shape(|c| (c.act, c.made) = (Act::ScrapeAnArrow, 0.3)),
            ],
        ),
        (
            "harden",
            vec![
                Scene(T::Shape, |c| c.act = Act::HardenASpear, 0.5, 2.3),
                Scene(T::Shape, |c| c.act = Act::HeatAnArrow, 0.5, 2.3),
            ],
        ),
        (
            "dig",
            vec![
                Scene(T::Pick, |c| c.act = Act::Dig, 1.0, 0.52),
                Scene(T::Drink, plain, 0.05, 0.16),
            ],
        ),
        (
            "build",
            vec![
                Scene(T::Build, overhead, 0.2, 0.95),
                Scene(T::Build, |c| c.low = true, 0.1, 0.5),
            ],
        ),
        (
            "tie",
            vec![
                Scene(T::Build, upright, 0.1, 0.9),
                Scene(T::Trap, plain, 0.2, 0.95),
            ],
        ),
        (
            "grave",
            vec![
                Scene(T::Build, |c| (c.digs, c.antler) = (true, true), 0.1, 0.3),
                Scene(T::Build, |c| c.digs = true, 0.1, 0.3),
            ],
        ),
        (
            "child",
            vec![
                walk(|c| c.child = true),
                walk(|c| (c.child, c.spears) = (true, 1)),
            ],
        ),
        (
            "roast",
            vec![
                Scene(T::Cook, |c| c.spit = true, 0.1, 0.16),
                Scene(
                    T::Cook,
                    |c| c.over_fire = vec![piece(Flesh::Fish, 0.5)],
                    0.1,
                    0.16,
                ),
            ],
        ),
        ("wood", vec![walk(|c| c.log = true), walk(|c| c.sticks = 9)]),
        (
            "wood-back",
            vec![
                walk(|c| (c.strap, c.sticks, c.on_back) = (true, 14, 14)),
                walk(|c| (c.log, c.spears, c.axe) = (true, 1, true)),
            ],
        ),
        (
            "food",
            vec![
                walk(|c| (c.tray, c.berries_kg) = (true, 2.0)),
                walk(|c| c.nuts_kg = 2.0),
            ],
        ),
        (
            "catch",
            vec![
                walk(|c| catch(c, 3, 0)),
                walk(|c| {
                    catch(c, 0, 2);
                    c.spears = 1;
                }),
            ],
        ),
        (
            "meat",
            vec![
                walk(|c| (c.venison_kg, c.spears) = (30.0, 1)),
                walk(|c| {
                    (c.venison_kg, c.spears) = (12.0, 2);
                    c.bag = Remains {
                        hides: 1,
                        antlers: 1,
                        ..Remains::default()
                    };
                }),
            ],
        ),
        (
            "weapons",
            vec![
                walk(|c| c.spears = 2),
                walk(|c| (c.bows, c.arrows) = (1, 4)),
            ],
        ),
        (
            "tools",
            vec![
                walk(|c| c.axe = true),
                walk(|c| (c.spear, c.skins) = (true, true)),
            ],
        ),
        (
            "bundles",
            vec![walk(|c| c.bark = true), walk(|c| c.leaves_kg = 4.0)],
        ),
        (
            "sets",
            vec![walk(|c| c.sets = [1, 6, 0]), walk(|c| c.sets = [0, 0, 1])],
        ),
        (
            "mixed",
            vec![
                walk(|c| {
                    (c.strap, c.sticks, c.on_back) = (true, 10, 10);
                    (c.spears, c.bows, c.arrows) = (1, 1, 3);
                    catch(c, 2, 0);
                }),
                walk(|c| {
                    (c.nuts_kg, c.spears, c.axe) = (1.5, 1, true);
                    (c.bows, c.arrows) = (1, 3);
                }),
            ],
        ),
        (
            "body",
            vec![
                walk(|c| c.body = true),
                walk(|c| (c.act, c.spears) = (Act::Stalk, 1)),
            ],
        ),
        (
            "track",
            vec![
                walk(|c| (c.act, c.spears) = (Act::Track, 1)),
                Scene(
                    T::Wait,
                    |c| (c.act, c.spears) = (Act::Search, 1),
                    0.05,
                    0.16,
                ),
            ],
        ),
        (
            "pick",
            vec![
                Scene(T::Pick, plain, 0.05, 0.16),
                Scene(T::Nuts, plain, 0.05, 0.16),
            ],
        ),
        (
            "gather",
            vec![
                Scene(T::Gather, |c| c.sticks = 4, 0.05, 0.16),
                Scene(T::Leaves, plain, 0.05, 0.16),
            ],
        ),
        (
            "strip",
            vec![
                Scene(T::Strip, |c| c.peeled_m = 0.8, 0.05, 0.16),
                Scene(T::Strip, plain, 0.05, 0.16),
            ],
        ),
        (
            "cord",
            vec![
                Scene(T::Twist, |c| c.twisted_m = 3.0, 0.05, 0.16),
                Scene(T::Leach, plain, 0.05, 0.16),
            ],
        ),
        (
            "sit-work",
            vec![
                Scene(T::Knap, plain, 0.05, 0.16),
                Scene(T::Tend, |c| (c.act, c.woven) = (Act::Weave, 0.6), 0.1, 0.48),
            ],
        ),
        (
            "net",
            vec![
                Scene(T::Tend, |c| (c.act, c.woven) = (Act::Knot, 0.6), 0.1, 0.33),
                Scene(T::Tend, |c| c.act = Act::TieNooses, 0.1, 0.33),
            ],
        ),
        (
            "skins",
            vec![
                Scene(T::Skins, plain, 0.05, 0.16),
                Scene(T::Skins, |c| c.rubbing = true, 0.05, 0.16),
            ],
        ),
        (
            "cutting",
            vec![
                Scene(T::Butcher, plain, 0.05, 0.16),
                Scene(T::Trap, |c| c.skinning = true, 0.05, 0.16),
            ],
        ),
        (
            "store",
            vec![
                Scene(
                    T::Hang,
                    |c| {
                        catch(c, 2, 0);
                        c.hangs = Some(piece(Flesh::Fish, 0.5));
                    },
                    0.05,
                    0.16,
                ),
                Scene(T::EatStore, plain, 0.05, 0.16),
            ],
        ),
        (
            "fish",
            vec![
                Scene(T::Fish, |c| c.spear = true, 0.05, 0.16),
                Scene(T::Fish, plain, 0.05, 0.16),
            ],
        ),
        (
            "swim",
            vec![
                Scene(T::Swim, |c| c.bathes = bathes(0.9, true), 0.0, 0.166),
                Scene(T::Swim, |c| c.bathes = bathes(0.7, false), 0.05, 0.34),
            ],
        ),
        (
            "ground",
            vec![
                Scene(T::Lay, |c| c.leaves_kg = 3.0, 0.05, 0.16),
                Scene(T::Cut, |c| c.axe = true, 0.05, 0.16),
            ],
        ),
        (
            "still",
            vec![
                Scene(T::Rest, plain, 0.05, 6.1),
                Scene(
                    T::Wait,
                    |c| (c.act, c.spears) = (Act::LieInWait, 1),
                    0.05,
                    0.16,
                ),
            ],
        ),
    ]
}

/// Two rows for each movement: six moments of it from the left in front, and the same from the
/// right. Saved as `target/films/near-*.png`; `FILMS=dig,wood` makes only those.
/// `cargo test --release -p valley-app movements_from_near -- --ignored --nocapture`
#[test]
#[ignore = "pictures to look at; needs a graphics card"]
fn movements_from_near() {
    const N: usize = 6;
    let mut set = Set::new(true);
    let at = set.clearing(7.0);
    for (name, scenes) in sheets() {
        if !wanted(name) {
            continue;
        }
        let mut pictures = Vec::new();
        for Scene(task, dress, from, step) in scenes {
            let p = set.only(at, Vec2::Y);
            p.task = Some(task);
            dress(&mut p.carrying);
            let (id, with) = (p.id, p.carrying.clone());
            let ground = Vec3::from_array(p.world_pos);
            for yaw in [0.65, -1.35] {
                for k in 0..N {
                    let along = from + k as f32 * step;
                    let moving = task == TaskKind::Walk;
                    let motion = Motion {
                        moving,
                        cycle: along,
                        strides: along,
                        stride: 1.35,
                        ..Motion::default()
                    };
                    let mut figure = Figure::staged(Some(task), motion, id, with.clone());
                    (figure.pos, figure.left) = (ground, ground);
                    set.studio.staged = vec![(id, figure)];
                    let up = if moving { 0.95 } else { 0.80 };
                    let camera = set.camera(at, (up, 4.4, 0.20, yaw));
                    set.studio.frame(&mut set.world, &set.snap, &camera, 0.0);
                    pictures.push(set.cut());
                }
            }
        }
        set.studio.staged.clear();
        save_sheet(&format!("near-{name}"), &pictures, N);
    }
}

/// Shelters, a rack and a spit at several moments of building them, with whoever builds. A row of
/// six from one side and one from the other for each, saved as `target/films/near-built-*.png`;
/// `FILMS=lean-to,rack` makes only those.
/// `cargo test --release -p valley-app half_built_from_near -- --ignored --nocapture`
#[test]
#[ignore = "pictures to look at; needs a graphics card"]
fn half_built_from_near() {
    use valley_core::cooking::Structure;
    use valley_core::huts::Tier::{BarkHut, LeanTo, PostHouse};
    let mut set = Set::new(true);
    let at = set.clearing(9.0);
    let shares = [0.02, 0.15, 0.30, 0.45, 0.65, 0.90];
    let shelters = [
        ("lean-to", (LeanTo, 0), (LeanTo, 1)),
        ("wide", (LeanTo, 0), (LeanTo, 3)),
        ("hut", (LeanTo, 2), (BarkHut, 2)),
        ("house", (BarkHut, 2), (PostHouse, 2)),
        ("new-house", (PostHouse, 0), (PostHouse, 2)),
    ];
    let things = [("rack", Structure::Rack), ("spit", Structure::Spit)];
    let names = shelters.map(|s| s.0).into_iter().chain(things.map(|t| t.0));
    for name in names.filter(|name| wanted(name)) {
        let mut pictures = Vec::new();
        for yaw in [0.55, 2.6] {
            for up in shares {
                let p = set.only(at, Vec2::Y);
                p.task = Some(TaskKind::Build);
                p.hearth_pos = p.world_pos;
                p.group_id = None;
                (p.roof, p.frame) = (None, None);
                p.work = Some(Work {
                    start: 11 * 60,
                    end: 12 * 60,
                    ..Work::default()
                });
                let foot = p.world_pos;
                set.snap.huts.clear();
                if let Some(&(_, now, will)) = shelters.iter().find(|s| s.0 == name) {
                    set.snap.persons[0].frame = Some(0);
                    set.snap.huts = vec![HutSnap {
                        world_pos: foot,
                        up,
                        covered: 0.0,
                        ..hut_for_a_picture(&set.state.config, now, will)
                    }];
                } else if let Some(&(_, what)) = things.iter().find(|t| t.0 == name) {
                    let goods = &mut set.snap.persons[0].goods;
                    goods.building = Some((what, up));
                    goods.rack_begun = (what == Structure::Rack).then_some(up);
                }
                set.studio.scratch.camps.update(&set.world, &set.snap);
                set.go((0.9, 6.0, 0.25, yaw), 1.5);
                let person = set.studio.scratch.animator.get(set.snap.persons[0].id);
                let person = plan(person.expect("somebody").pos);
                let house = name.contains("house");
                let mid = if set.snap.huts.is_empty() {
                    person
                } else {
                    (person + at) * 0.5
                };
                let far = if house { 8.0 } else { 6.2 };
                let camera = set.camera(mid, (0.8, far, 0.25, yaw));
                set.studio.frame(&mut set.world, &set.snap, &camera, 0.0);
                pictures.push(set.cut());
            }
        }
        save_sheet(&format!("near-built-{name}"), &pictures, 6);
    }
}
