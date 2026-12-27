//! People make spears, look for deer and hares, creep up on them or wait for them, and throw.

use crate::common::{idea, teach};
use crate::shared_land::create_valley;
use std::collections::BTreeSet;
use valley_core::carcass::meat_room;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::deer::{Doing, Species};
use valley_core::engine::{
    ValleyState, ValleyWorkspace, advance_valley, advance_valley_with_cache,
};
use valley_core::geometry::distance;
use valley_core::hunting::{Ledger, Trail};
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::Skill;
use valley_core::routes::walkable_triangle;
use valley_core::shots::{Mark, Missile, Part, Struck};
use valley_core::tasks::ActionReason;
use valley_core::units::{Cm, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};
use valley_core::weapons::let_go;
use valley_core::wounds::wound;

/// Dry flat land 3 km across.
fn meadow(founders: i32) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().sized(Cm(300_000));
    cfg.founders = founders;
    create_valley(cfg).expect("create valley")
}

/// Founders with full stomachs at their hearths at some hour, who know the land and have wood and
/// stone. This land has water to drink.
fn camp(founders: i32, seed: u32, day: i64, hour: i64) -> ValleyState {
    let start = Minute(day * MINUTES_PER_DAY + hour * 60);
    let mut cfg = ValleyConfig::default().sized(Cm(300_000)).skilled();
    cfg.founders = founders;
    cfg.seed = seed;
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = start;
    s.queue = WakeQueue::new();
    let mut fed = 0;
    let places = &s.layout.places;
    for p in &mut s.foragers {
        p.memory.own_knowledge().fill_all();
        for patch in 0..places.patches.pow(2) {
            p.memory.learn_patch(places, patch);
        }
        p.last_wake_minute = start;
        p.position = p.hearth;
        fed += i64::from(p.nature.reserve_max_kcal.0 - p.energy_kcal.0);
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.wood = Kg(40);
        s.queue.schedule(WakeEntry::new(
            start,
            WakePhase::Person,
            p.id as u32,
            WakeKind::End,
        ));
    }
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.totals.initial_kcal += fed;
    s.totals.initial_wood += 40 * i64::from(founders);
    s
}

fn broken(s: &ValleyState) -> Vec<String> {
    let all = check_valley_invariants(s).err().into_iter().flatten();
    all.map(|v| format!("{v:?}")).collect()
}

/// Gives somebody spears, as if they had made them.
fn arm(s: &mut ValleyState, id: usize, spears: i32) {
    teach(&mut s.foragers[id], Skill::Spear);
    s.foragers[id].weapons.spears += spears;
    s.arms.poles_cut += i64::from(spears);
    s.arms.of_mut(Missile::Spear).made += i64::from(spears);
}

/// Stones to strike flakes from.
fn stones(s: &mut ValleyState, id: usize) {
    s.foragers[id].stone += 3;
    s.totals.initial_stones += 3;
}

#[test]
fn founders_can_make_a_spear_but_have_none_and_have_never_hunted() {
    let s = meadow(8);
    for p in &s.foragers {
        assert!(p.knows(Skill::Spear) && !p.knows(Skill::Hunting));
        assert_eq!((p.weapons.spears, p.weapons.poles), (0, 0));
    }
}

#[test]
fn the_throws_of_a_minute_are_settled_in_order_of_time_and_then_of_person() {
    let mut s = meadow(4);
    let minute = s.minute.0 + 5;
    let mark = Mark::Place(PointCm::new(Cm(150_000), Cm(150_000)));
    for (id, spears) in [(0, 1), (1, 2), (2, 1)] {
        arm(&mut s, id, spears);
        s.foragers[id].position = PointCm::new(Cm(149_000 + 100 * id as i32), Cm(150_000));
    }
    let cs = minute * 6_000;
    let_go(&mut s, 2, cs + 700, Missile::Spear, mark);
    let_go(&mut s, 1, cs + 700, Missile::Spear, mark);
    let_go(&mut s, 0, cs + 900, Missile::Spear, mark);
    let_go(&mut s, 1, cs + 250, Missile::Spear, mark);
    assert!(s.arms.log.is_empty(), "nothing has flown yet");
    advance_valley(&mut s, Minute(minute + 1));

    let order: Vec<_> = s.arms.log.iter().map(|l| (l.cs - cs, l.who)).collect();
    assert_eq!(order, [(250, 1), (700, 1), (700, 2), (900, 0)]);
    for shot in &s.arms.log {
        let there = s.arms.lying.iter().any(|l| l.at == shot.to);
        assert!(there || s.arms.of(Missile::Spear).broken > 0, "{shot:?}");
    }
    assert_eq!(s.arms.of(Missile::Spear).thrown, 4);
    assert_eq!(s.foragers[1].weapons.thrown, 2);
    assert_eq!(broken(&s), [""; 0]);
}

#[test]
fn a_deer_that_a_thrown_spear_kills_lies_where_it_fell() {
    let mut start = meadow(2);
    // Between the hours at which the deer look about them.
    let minute = Minute(start.minute.0 + 50);
    advance_valley(&mut start, minute);
    let second = minute.0 * 60 + 60;
    let mut kills = 0;
    for seed in 1..60 {
        let mut s = start.clone();
        s.config.seed = seed;
        arm(&mut s, 0, 1);
        // They have thrown for years.
        s.foragers[0].weapons.thrown = 600;
        let calm = |d: &&valley_core::deer::Deer| {
            let pose = s.deer.pose(d, second);
            d.species == Species::Red
                && !d.is_calf(&s.config, s.minute)
                && matches!(pose.doing, Doing::Feeding | Doing::Standing)
        };
        let deer = s.deer.list.iter().find(calm).expect("a deer that feeds");
        let (id, at) = (deer.id, s.deer.pose(deer, second).point);
        s.foragers[0].position = PointCm::new(at.x, at.y + Cm(600));
        let_go(&mut s, 0, second * 100, Missile::Spear, Mark::Deer(id));
        let settled = Minute(second.div_euclid(60) + 3);
        advance_valley(&mut s, settled);
        if let Struck::Animal { .. } = s.arms.log[0].hit {
            let trail = s.foragers[0].hunting.trail.as_ref();
            let known = s.carcasses.list.iter().any(|c| c.by.contains(&0));
            assert!(trail.is_some() || known, "they saw that it was hit");
        }
        if let Some(carcass) = s.carcasses.list.first() {
            kills += 1;
            assert!(distance(carcass.at, at).0 < 30_000);
            assert!(s.deer.get(carcass.deer).is_none());
        }
        // It drops out of what it hit, but for a tree.
        let in_a_tree = matches!(s.arms.log[0].hit, Struck::Tree { .. });
        for lies in &s.arms.lying {
            assert_eq!(lies.up > 0, in_a_tree, "{:?}", s.arms.log);
        }
        assert_eq!(s.arms.log[0].broke, s.arms.lying.is_empty());
        assert_eq!(broken(&s), [""; 0]);
    }
    assert!(
        (5..50).contains(&kills),
        "{kills} of 59 throws from 6 m killed"
    );
}

/// Grown people who can walk far and work.
fn grown(s: &ValleyState) -> Vec<usize> {
    let grown = |p: &&valley_core::engine::Forager| p.nature.work_per_mille.0 >= 1_000;
    s.foragers.iter().filter(grown).map(|p| p.id).collect()
}

#[test]
fn someone_who_knows_spears_cuts_a_pole_and_sharpens_it_at_the_fire() {
    let mut s = camp(6, 20260813, 60, 8);
    let maker = grown(&s)[0];
    stones(&mut s, maker);
    teach(&mut s.foragers[maker], Skill::Hunting);
    s.foragers[maker].hunting.ledgers[0].kcal = 200_000;
    let start = s.minute.0;
    let mut steps = Vec::new();
    let mut workspace = ValleyWorkspace::new();
    for hour in 1..=6 * 24 {
        advance_valley_with_cache(&mut s, Minute(start + hour * 60), &mut workspace);
        assert_eq!(broken(&s), [""; 0]);
        let p = &s.foragers[maker];
        let now = (p.weapons.poles, p.weapons.spears);
        if steps.last() != Some(&now) {
            steps.push(now);
        }
    }
    assert!(steps.contains(&(1, 0)), "a pole comes first: {steps:?}");
    let made = s.arms.of(Missile::Spear).made;
    assert!((1..=6).contains(&made), "{made} spears: {steps:?}");
    assert!(s.totals.cord.flakes_blunt > 0 || s.foragers[maker].gear.cut_minutes > 0);
}

#[test]
fn whoever_sees_a_spear_at_home_knows_how_to_make_one() {
    let mut s = camp(6, 20260813, 60, 8);
    let hearth = s.foragers[0].hearth;
    let home = |s: &ValleyState| {
        let of = |p: &&valley_core::engine::Forager| p.hearth == hearth && p.knows(Skill::Spear);
        s.foragers.iter().filter(of).count()
    };
    assert_eq!(home(&s), 0);
    arm(&mut s, 0, 1);
    // Somebody else at the same fire.
    let other = grown(&s).into_iter().find(|&id| id != 0).unwrap();
    s.foragers[other].hearth = hearth;
    s.foragers[other].position = hearth;
    let start = s.minute.0;
    advance_valley(&mut s, Minute(start + 24 * 60));
    assert!(s.foragers[other].knows(Skill::Spear));
}

/// Hunters at a camp who know the work, with spears, stones and good hopes.
fn hunters(seed: u32, day: i64) -> ValleyState {
    let mut s = camp(8, seed, day, 7);
    for id in grown(&s) {
        arm(&mut s, id, 2);
        stones(&mut s, id);
        let p = &mut s.foragers[id];
        teach(p, Skill::Hunting);
        p.hunting.ledgers[0].kcal = 200_000;
        p.weapons.thrown = 400;
    }
    s
}

/// A deer dies of a spear `far` cm from somebody's hearth, thrown by them, who is there.
fn kill(s: &mut ValleyState, id: usize, part: Part) -> u32 {
    let hearth = s.foragers[id].hearth;
    let second = s.minute.0 * 60;
    let far = |s: &ValleyState, d: &valley_core::deer::Deer| {
        i64::from(distance(s.deer.pose(d, second).point, hearth).0)
    };
    let deer = s
        .deer
        .list
        .iter()
        .filter(|d| d.hides.is_none() && !d.is_calf(&s.config, s.minute))
        .filter(|d| {
            let known = Some(s.foragers[id].memory.knowledge.as_ref());
            walkable_triangle(&s.nav.mesh, known, s.deer.pose(d, second).point).is_some()
        })
        .min_by_key(|d| (far(s, d), d.id))
        .unwrap()
        .clone();
    let at = s.deer.pose(&deer, second).point;
    s.foragers[id].position = at;
    let cs = second * 100 + 100;
    wound(s, deer.id, cs, part, id, Missile::Spear, at);
    s.foragers[id].hunting.trail = Some(Trail::new(deer.id, part, cs, at));
    deer.id
}

#[test]
fn hunters_follow_a_deer_that_runs_off_with_a_wound() {
    let (mut found, mut lost) = (0, 0);
    for seed in 1..=12 {
        let mut s = hunters(seed, 60);
        let who = grown(&s)[0];
        let deer = kill(&mut s, who, Part::Liver);
        let start = s.minute.0;
        let mut workspace = ValleyWorkspace::new();
        for hour in 1..=24 {
            advance_valley_with_cache(&mut s, Minute(start + hour * 60), &mut workspace);
            let knows = |c: &valley_core::carcass::Carcass| {
                c.deer == deer && (c.known_to.contains(&who) || c.left < c.whole)
            };
            if s.carcasses.list.iter().any(knows) {
                found += 1;
                break;
            }
        }
        lost += 1;
        assert_eq!(broken(&s), [""; 0]);
    }
    assert!((5..=11).contains(&found), "{found} found of {lost}");
}

#[test]
fn a_dead_deer_is_cut_up_and_carried_home() {
    let mut s = hunters(20260813, 60);
    let who = grown(&s)[0];
    kill(&mut s, who, Part::Chest);
    let start = s.minute.0;
    let mut workspace = ValleyWorkspace::new();
    for hour in 1..=24 {
        advance_valley_with_cache(&mut s, Minute(start + hour * 60), &mut workspace);
        assert_eq!(broken(&s), [""; 0], "hour {hour}");
    }
    let cut = s.carcasses.cut;
    assert!(cut > 8_000, "{cut} kcal of {}", s.carcasses.fell);
    assert_eq!(s.totals.venison_kcal, cut);
    let kept = s.foragers[who].hunting.kept;
    assert_eq!(kept.hides, 1, "{kept:?}");
    let others = |p: &&valley_core::engine::Forager| p.id != who && p.knows(Skill::Hunting);
    assert!(s.foragers.iter().filter(others).count() > 0);
}

#[test]
fn a_carcass_can_be_looked_at_half_way_through_the_work_on_it() {
    let mut s = hunters(20260813, 60);
    let who = grown(&s)[0];
    kill(&mut s, who, Part::Chest);
    let mut seen = 0;
    let mut before = None;
    let mut workspace = ValleyWorkspace::new();
    for _ in 0..600 {
        let at = |s: &ValleyState| {
            let task = s.foragers[who].task.clone();
            let task = task.filter(|t| t.reason == ActionReason::CuttingUpADeer)?;
            let room = meat_room(&s.config, &s.foragers[who]);
            let c = s.carcasses.list.first()?.clone();
            Some((task.start_minute, task.end_minute, room, c))
        };
        let next = Minute(s.minute.0 + 1);
        if let Some((start, end, room, c)) = at(&s)
            && next == end
        {
            before = Some((c.after(end.0 - start.0, room), end));
        }
        advance_valley_with_cache(&mut s, next, &mut workspace);
        if let Some(((hide, left), end)) = before.take()
            && let Some(now) = s.carcasses.list.first()
            && end == s.minute
        {
            assert_eq!((hide, left), (now.remains.hides > 0, now.left));
            seen += 1;
        }
    }
    assert!(seen > 0, "nobody cut it up");
}

#[test]
fn hunters_get_near_deer_by_waiting_and_creeping_and_throw_from_close_by() {
    let mut at_deer = Vec::new();
    let mut thrown = 0;
    let mut reasons = std::collections::BTreeMap::new();
    for seed in [3, 5, 20260813] {
        let mut s = hunters(seed, 60);
        let start = s.minute.0;
        let mut workspace = ValleyWorkspace::new();
        for ten in 1..=6 * 24 * 6 {
            advance_valley_with_cache(&mut s, Minute(start + ten * 10), &mut workspace);
            for shot in s
                .arms
                .log
                .iter()
                .filter(|shot| shot.cs >= (start + ten * 10 - 10) * 6_000)
            {
                at_deer.push(distance(shot.from, shot.to).0);
            }
            for p in &s.foragers {
                if let Some(t) = p.task.as_ref().filter(|t| t.reason.is_hunting()) {
                    *reasons.entry(format!("{:?}", t.reason)).or_insert(0) += 1;
                }
            }
        }
        assert_eq!(broken(&s), [""; 0]);
        let tally = s.arms.of(Missile::Spear);
        println!(
            "{seed}: {tally:?} killed {:?} hares {}",
            s.deer.killed, s.arms.hares_hit
        );
        thrown += tally.at_animals;
    }
    println!("{reasons:?}");
    assert!(thrown > 0, "nobody threw at anything");
    for reason in ["WaitingForDeer", "StalkingDeer"] {
        assert!(reasons.contains_key(reason), "{reason}: {reasons:?}");
    }
    assert!(at_deer.iter().all(|&far| far < 2_500), "{at_deer:?}");
}

/// How many minutes of ten each reason for work took, and the reasons themselves.
fn reasons_over(s: &mut ValleyState, days: i64) -> std::collections::BTreeMap<String, i64> {
    let mut reasons = std::collections::BTreeMap::new();
    let start = s.minute.0;
    let mut workspace = ValleyWorkspace::new();
    for five in 1..=days * 24 * 12 {
        advance_valley_with_cache(s, Minute(start + five * 5), &mut workspace);
        for p in &s.foragers {
            if let Some(t) = p.task.as_ref().filter(|t| t.reason.is_hunting()) {
                *reasons.entry(format!("{:?}", t.reason)).or_insert(0) += 5;
            }
        }
    }
    assert_eq!(broken(s), [""; 0]);
    reasons
}

#[test]
fn people_practise_where_they_can_get_their_spears_back() {
    let (mut thrown, mut away) = (0, 0);
    for seed in 1..=8 {
        // In autumn, before the cold takes up their days. In winter a throw of these seeds goes wide and
        // out of reach, and is given up as in the next test.
        let mut s = hunters(seed, 25);
        for p in &mut s.foragers {
            p.weapons.thrown = 0;
            p.hunting.ledgers = [Ledger {
                minutes: 60_000,
                kcal: 0,
            }; 3];
        }
        reasons_over(&mut s, 2);
        thrown += s.arms.of(Missile::Spear).thrown;
        let reached =
            |l: &&valley_core::weapons::Lying| walkable_triangle(&s.nav.mesh, None, l.at).is_none();
        away += s.arms.lying.iter().filter(reached).count();
    }
    assert!(thrown > 100, "{thrown}");
    assert_eq!(away, 0, "spears out of reach after {thrown} throws");
}

/// A spear in the water stays there, and whoever threw it goes for the one that lies beyond. A
/// beginner's throw now and then ends out of reach like that.
#[test]
fn a_spear_that_nobody_can_reach_is_left_and_the_others_are_fetched() {
    let mut s = hunters(6, 25);
    let who = grown(&s)[0];
    let hearth = s.foragers[who].hearth;
    let steps = -120..=120;
    let mut spots: Vec<_> = steps
        .clone()
        .flat_map(|x| steps.clone().map(move |y| (x * 100, y * 100)))
        .map(|(x, y)| PointCm::new(Cm(hearth.x.0 + x), Cm(hearth.y.0 + y)))
        .filter(|&p| (2_000..12_000).contains(&distance(p, hearth).0))
        .collect();
    spots.sort_by_key(|&p| (distance(p, hearth).0, p.x, p.y));
    let on_land = |p: &PointCm| walkable_triangle(&s.nav.mesh, None, *p).is_some();
    let wet = spots.iter().position(|p| !on_land(p)).expect("water");
    let beyond = wet + spots[wet..].iter().position(on_land).expect("land");
    s.foragers[who].weapons.spears = 0;
    for (id, at) in [(9_000, spots[wet]), (9_001, spots[beyond])] {
        s.arms.lying.push(valley_core::weapons::Lying {
            id,
            owner: who,
            missile: Missile::Spear,
            at,
            stand: at,
            from: hearth,
            up: 0,
            since: s.minute,
            hidden: false,
        });
    }
    let start = s.minute.0;
    advance_valley(&mut s, Minute(start + 3 * 60));
    let lies = |id: u32| s.arms.lying.iter().any(|l| l.id == id);
    assert!(lies(9_000), "nobody can get at it");
    assert!(!lies(9_001), "it was there to fetch");
    assert_eq!(broken(&s), [""; 0]);
}

#[test]
fn hunters_practise_throwing_at_home_when_they_have_nothing_better_to_do() {
    // In autumn, before the cold takes up their days, and where no animal happens to come within a
    // throw of somebody at work.
    let mut s = hunters(1, 25);
    for p in &mut s.foragers {
        p.weapons.thrown = 0;
        p.hunting.ledgers = [Ledger {
            minutes: 60_000,
            kcal: 0,
        }; 3];
    }
    let grown = grown(&s);
    reasons_over(&mut s, 3);
    let thrown: Vec<i64> = grown
        .iter()
        .map(|&id| s.foragers[id].weapons.thrown)
        .collect();
    assert!(thrown.iter().any(|&n| n >= 20), "{thrown:?}");
    assert!(thrown.iter().all(|&n| n <= 80), "{thrown:?}");
    let tally = s.arms.of(Missile::Spear);
    assert!(tally.thrown > 0 && tally.at_animals == 0, "{tally:?}");
    assert!(tally.broken * 20 < tally.thrown, "{tally:?}");
}

/// Puts somebody near each hare of a morning in turn, and lets them do as they like for an hour.
#[test]
fn hares_near_by_are_hunted_with_spears_and_skinned() {
    let (mut thrown, mut hit, mut skinned) = (0, 0, 0);
    for seed in 1..=12 {
        let mut s = hunters(seed, 60);
        let who = grown(&s)[0];
        for p in &mut s.foragers {
            p.hunting.ledgers = [Ledger {
                minutes: 60_000,
                kcal: 0,
            }; 3];
        }
        s.foragers[who].hunting.ledgers[2] = Ledger {
            minutes: 0,
            kcal: 400_000,
        };
        let mut workspace = ValleyWorkspace::new();
        for hour in 1..=5 {
            let hearth = s.foragers[who].hearth;
            let second = s.minute.0 * 60;
            let hares: Vec<_> = s.hares.poses(&s.config, second).map(|h| h.1).collect();
            let known = |p: PointCm| {
                let known = Some(s.foragers[who].memory.knowledge.as_ref());
                walkable_triangle(&s.nav.mesh, known, p).is_some()
            };
            let near = hares
                .iter()
                .map(|h| PointCm::new(Cm(h.point.x.0 + 700), h.point.y));
            let near = near
                .filter(|&p| known(p))
                .min_by_key(|&p| distance(p, hearth).0);
            s.foragers[who].position = near.unwrap();
            let (soon, next) = (Minute(s.minute.0 + 1), Minute(s.minute.0 + 60));
            valley_core::wake::address(&mut s, who, soon);
            advance_valley_with_cache(&mut s, next, &mut workspace);
            assert_eq!(broken(&s), [""; 0], "seed {seed} hour {hour}");
            // Until the spear got there the hare was where its own way had it.
            for shot in &s.arms.log {
                let Struck::Animal {
                    mark: Mark::Hare(id),
                    ..
                } = shot.hit
                else {
                    continue;
                };
                if let Some(dead) = s.arms.hares.iter().find(|h| h.hare.id == id) {
                    let alive = s.hares.pose_cs(&s.config, &dead.hare, shot.lands);
                    assert!(distance(alive.point, dead.at).0 <= 15);
                }
            }
        }
        thrown += s.arms.of(Missile::Spear).at_animals;
        hit += s.arms.hares_hit;
        skinned += s.arms.hares_skinned;
    }
    println!("hares: thrown {thrown} hit {hit} skinned {skinned}");
    assert!(thrown >= 15 && hit > 0 && skinned > 0);
    assert!(hit * 2 < thrown, "{hit} of {thrown}");
}

#[test]
fn hunters_who_expect_more_of_it_go_in_pairs_and_one_drives_the_deer_to_the_other() {
    let (mut drove, mut threw) = (0, 0);
    for seed in 1..=6 {
        let mut s = hunters(seed, 60);
        for p in &mut s.foragers {
            p.hunting.ledgers[1].kcal = 600_000;
        }
        let reasons = reasons_over(&mut s, 4);
        drove += reasons.get("DrivingDeer").unwrap_or(&0);
        threw += s.arms.of(Missile::Spear).at_animals;
    }
    println!("driving {drove} min, {threw} thrown");
    assert!(drove > 0);
}

#[test]
fn a_spear_stays_in_the_hand_when_the_deer_is_already_dead() {
    let mut s = meadow(2);
    let second = s.minute.0 * 60 + 600;
    let deer = &s.deer.list[0];
    let (id, at) = (deer.id, s.deer.pose(deer, second).point);
    wound(&mut s, id, second * 100, Part::Chest, 1, Missile::Spear, at);
    let i = s.deer.list.iter().position(|d| d.id == id).unwrap();
    let dies = s.deer.list[i].wound.unwrap().dies.unwrap();
    let there = s.deer.pose_cs(&s.deer.list[i], dies).point;
    arm(&mut s, 0, 1);
    s.foragers[0].position = PointCm::new(there.x, there.y + Cm(500));
    let_go(&mut s, 0, dies + 1, Missile::Spear, Mark::Deer(id));
    advance_valley(&mut s, Minute(dies / 6_000 + 2));
    assert!(s.arms.log.is_empty(), "{:?}", s.arms.log);
    assert_eq!(
        (
            s.arms.of(Missile::Spear).thrown,
            s.foragers[0].weapons.thrown
        ),
        (0, 0)
    );
    assert_eq!(s.deer.killed.iter().sum::<i64>(), 1);
    assert_eq!(broken(&s), [""; 0]);
}

/// Working wood brings the thought of a spear, and only people with spears think of hunting deer.
#[test]
fn the_ideas_come_from_work_and_from_meeting_deer() {
    let know = |spears: i32, hunts: i32| {
        let mut s = camp(8, 20260813, 60, 7);
        idea(&mut s, Skill::Spear, PerMille(spears));
        idea(&mut s, Skill::Hunting, PerMille(hunts));
        let next = Minute(s.minute.0 + 6 * MINUTES_PER_DAY);
        advance_valley(&mut s, next);
        let of = |skill| s.foragers.iter().filter(|p| p.knows(skill)).count();
        (of(Skill::Spear), of(Skill::Hunting))
    };
    assert_eq!(know(0, 1_000), (0, 0), "no spears, so no hunting");
    let (spears, hunts) = know(1_000, 1_000);
    assert!(spears > 0 && hunts > 0, "{spears} {hunts}");
    assert_eq!(know(1_000, 0).1, 0);
}

/// Gives somebody a bow and arrows, as if they had made them.
fn arm_with_bow(s: &mut ValleyState, id: usize, arrows: i32) {
    teach(&mut s.foragers[id], Skill::Shooting);
    let w = &mut s.foragers[id].weapons;
    w.bows += 1;
    w.arrows += arrows;
    s.arms.bows.made += 1;
    s.arms.staves_cut += 1;
    s.arms.shafts_cut += i64::from(arrows);
    s.arms.of_mut(Missile::Arrow).made += i64::from(arrows);
}

/// Hunters who have nothing but bows, and who have shot a good deal.
fn archers(seed: u32, day: i64) -> ValleyState {
    let mut s = camp(8, seed, day, 7);
    for id in grown(&s) {
        arm_with_bow(&mut s, id, 8);
        stones(&mut s, id);
        let p = &mut s.foragers[id];
        p.weapons.shot = 400;
        p.hunting.with_bow[0].kcal = 200_000;
    }
    s
}

#[test]
fn founders_know_nothing_of_bows() {
    for p in &meadow(8).foragers {
        let w = &p.weapons;
        assert!(!p.knows(Skill::Bow) && !p.knows(Skill::Arrows) && !p.knows(Skill::Shooting));
        assert_eq!((w.bows, w.staves, w.arrows, w.shafts), (0, 0, 0, 0));
    }
}

/// A stave and cord for a string become a bow, shoots become arrows, and only then does somebody
/// try to shoot.
#[test]
fn someone_who_knows_how_makes_a_bow_and_arrows_and_learns_to_shoot() {
    let mut s = camp(6, 20260813, 60, 8);
    let maker = grown(&s)[0];
    stones(&mut s, maker);
    stones(&mut s, maker);
    let p = &mut s.foragers[maker];
    teach(p, Skill::Arrows);
    p.hunting.with_bow[0].kcal = 200_000;
    let start = s.minute.0;
    let (mut worked, mut first) = (0, None);
    let mut workspace = ValleyWorkspace::new();
    for hour in 1..=20 * 24 {
        advance_valley_with_cache(&mut s, Minute(start + hour * 60), &mut workspace);
        assert_eq!(broken(&s), [""; 0], "hour {hour}");
        let p = &s.foragers[maker];
        worked += i64::from(
            p.task
                .as_ref()
                .is_some_and(|t| t.reason == ActionReason::MakingABow),
        );
        if first.is_none() && p.weapons.bows > 0 {
            first = Some(hour);
            assert!(!p.knows(Skill::Shooting), "nobody shoots without arrows");
        }
        if p.knows(Skill::Shooting) && s.arms.of(Missile::Arrow).thrown >= 8 {
            break;
        }
    }
    let (p, arrows) = (&s.foragers[maker], s.arms.of(Missile::Arrow));
    println!("bow after {first:?} h, {worked} h of work, {arrows:?}");
    assert!((15..=35).contains(&worked), "{worked} hours for a bow");
    assert!(p.knows(Skill::Shooting) && p.weapons.shot >= 8 && arrows.made >= 2);
    assert!(s.totals.cord.cord_tied >= i64::from(s.config.bow_cord_cm.0));
}

/// The long scraping is work for the evening: it costs nobody an hour of light.
#[test]
fn a_stave_at_home_is_worked_on_by_firelight() {
    let mut s = camp(6, 20260813, 60, 8);
    // Nothing to make beds of, so that their cord does not go into a rack on the first day.
    s.config.bracken.clump_kg = Kg(0);
    let maker = grown(&s)[0];
    stones(&mut s, maker);
    let p = &mut s.foragers[maker];
    teach(p, Skill::Arrows);
    (p.weapons.staves, s.arms.staves_cut) = (1, 1);
    // Cord to spare, of nettles that have grown again since.
    let stems = i64::from(4 * s.config.bow_cord_cm.0 / s.config.nettle_cord_cm.0);
    let length = stems * i64::from(s.config.nettle_cord_cm.0);
    p.gear.cord.0 += length as i32;
    let t = &mut s.totals.cord;
    (t.nettles_cut, t.nettles_regrown) = (t.nettles_cut + stems, t.nettles_regrown + stems);
    (t.fibre_twisted, t.cord_made) = (t.fibre_twisted + length, t.cord_made + length);
    let (start, mut evenings) = (s.minute.0, 0);
    let mut pieces = BTreeSet::new();
    let mut workspace = ValleyWorkspace::new();
    for minute in 1..=4 * MINUTES_PER_DAY {
        advance_valley_with_cache(&mut s, Minute(start + minute), &mut workspace);
        let dark = !valley_core::forager::is_daylight(&s.config, s.minute);
        let task = s.foragers[maker].task.as_ref();
        let Some(work) = task.filter(|t| t.reason == ActionReason::MakingABow) else {
            continue;
        };
        evenings += i32::from(dark);
        pieces.insert((work.start_minute, work.end_minute));
        if minute % 15 == 0 {
            assert_eq!(broken(&s), [""; 0]);
        }
    }
    assert!(evenings >= 120, "{evenings} minutes by firelight");
    let short = pieces.iter().filter(|p| p.1.0 - p.0.0 <= 2).count();
    assert!(
        short * 4 < pieces.len(),
        "{short} of {} pieces are of a minute or two",
        pieces.len()
    );
}

/// A bow makes sense to those who hunt: others at the same fire see it and learn nothing from it.
#[test]
fn hunters_who_see_bows_and_arrows_at_home_know_of_them() {
    for hunts in [true, false] {
        let mut s = camp(6, 20260813, 60, 8);
        let hearth = s.foragers[0].hearth;
        arm_with_bow(&mut s, 0, 3);
        let other = grown(&s).into_iter().find(|&id| id != 0).unwrap();
        s.foragers[other].hearth = hearth;
        s.foragers[other].position = hearth;
        // Nobody takes up hunting that day.
        let rule = &mut s.config.skill_rules[Skill::Hunting as usize];
        rule.idea_per_million = 0;
        (rule.seen_per_mille, rule.shown_per_mille) = (PerMille(0), PerMille(0));
        if hunts {
            teach(&mut s.foragers[other], Skill::Hunting);
        }
        let next = Minute(s.minute.0 + 24 * 60);
        advance_valley(&mut s, next);
        for skill in [Skill::Bow, Skill::Arrows, Skill::Shooting] {
            assert_eq!(s.foragers[other].knows(skill), hunts, "{skill:?}");
        }
    }
}

/// Archers shoot from further off than anybody throws, fetch their arrows, and lose some.
#[test]
fn archers_shoot_at_deer_and_hares_and_fetch_their_arrows() {
    let (mut far, mut hits, mut picked) = (Vec::new(), 0, 0);
    for seed in 1..=6 {
        let mut s = archers(seed, 60);
        let mut workspace = ValleyWorkspace::new();
        for day in 0..6 {
            let end = Minute(s.minute.0 + MINUTES_PER_DAY - 1);
            let before = s.arms.lying.len();
            advance_valley_with_cache(&mut s, end, &mut workspace);
            assert_eq!(broken(&s), [""; 0], "seed {seed} day {day}");
            picked += before.saturating_sub(s.arms.lying.len());
            for shot in &s.arms.log {
                let practised = s.foragers[shot.who].hearth;
                if distance(shot.from, practised).0 > 5_000 {
                    far.push(distance(shot.from, shot.to).0);
                }
            }
            s.arms.log.clear();
        }
        let tally = s.arms.of(Missile::Arrow);
        hits += tally.hits;
        assert_eq!(s.arms.of(Missile::Spear).thrown, 0);
        assert!(tally.thrown == 0 || tally.at_animals <= tally.thrown);
    }
    println!(
        "{} shots away from home, {hits} hits, {picked} fetched, {far:?}",
        far.len()
    );
    assert!(far.len() >= 10 && hits > 0);
    assert!(
        far.iter().any(|&f| f > 1_300),
        "further than a spear is thrown"
    );
}

/// Only people who hunt think of a bow, and only those who know bows think of arrows for them.
#[test]
fn the_idea_of_a_bow_comes_to_hunters_and_that_of_arrows_to_those_with_the_idea_of_a_bow() {
    let know = |hunts: bool, bows: i32, arrows: i32| {
        let mut s = camp(8, 20260813, 60, 7);
        idea(&mut s, Skill::Spear, PerMille(0));
        idea(&mut s, Skill::Bow, PerMille(bows));
        idea(&mut s, Skill::Arrows, PerMille(arrows));
        for p in s.foragers.iter_mut().filter(|_| hunts) {
            teach(p, Skill::Hunting);
        }
        let next = Minute(s.minute.0 + 6 * MINUTES_PER_DAY);
        advance_valley(&mut s, next);
        let of = |skill| s.foragers.iter().filter(|p| p.knows(skill)).count();
        (of(Skill::Bow), of(Skill::Arrows))
    };
    assert_eq!(know(false, 1_000, 1_000), (0, 0));
    assert_eq!(know(true, 0, 1_000), (0, 0));
    let (bows, arrows) = know(true, 1_000, 1_000);
    assert!(bows >= arrows && arrows > 0, "{bows} {arrows}");
}

/// A bow is under strain at every shot and breaks some day, and then nobody shoots with it.
#[test]
fn bows_break_in_the_end() {
    let mut s = archers(3, 60);
    s.config.bow_lasts_shots = 5;
    for p in &mut s.foragers {
        p.weapons.shot = 0;
        p.hunting.with_bow = [Ledger {
            minutes: 60_000,
            kcal: 0,
        }; 3];
    }
    let next = Minute(s.minute.0 + 3 * MINUTES_PER_DAY);
    advance_valley(&mut s, next);
    assert!(s.arms.bows.broken > 0, "{:?}", s.arms.bows);
    assert_eq!(broken(&s), [""; 0]);
}

/// Ten years of people who start out able to make a spear and have never hunted: how many deer they
/// kill, what that gives them, how often they hit from how far, and how the herds do. People may hunt
/// a herd until none are left (the owner's choice, 25 December 2026).
/// `cargo test --release -p valley-core --test all ten_years -- --ignored --nocapture`
fn ten_years(seed: u32) {
    let mut s = create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("create valley");
    s.record_events = false;
    let mut workspace = ValleyWorkspace::new();
    let mesh = &s.nav.mesh;
    let km2 = mesh.region_area2[&mesh.main_region] as f64 / 2e10;
    let year = i64::from(s.config.days_per_year);
    // Shots and hits, at deer and hares, by missile and every 5 m; the last is for all from further.
    let mut by_distance = [[[(0, 0); 6]; 2]; 2];
    let (mut hunter_days, mut before) = (0, [0; 2]);
    let (mut venison, mut eaten) = (0, 0);
    for day in 1..=10 * year {
        let mut hunters = BTreeSet::new();
        for hour in 1..=24 {
            let end = Minute(((day - 1) * 24 + hour) * 60);
            advance_valley_with_cache(&mut s, end, &mut workspace);
            let hunts = |p: &&valley_core::engine::Forager| {
                p.alive && p.task.as_ref().is_some_and(|t| t.reason.is_hunting())
            };
            hunters.extend(s.foragers.iter().filter(hunts).map(|p| p.id));
        }
        hunter_days += hunters.len();
        let from = (day - 1) * MINUTES_PER_DAY * 6_000;
        for shot in s.arms.log.iter().filter(|l| l.cs >= from) {
            let mark = match shot.mark {
                Mark::Deer(_) => 0,
                Mark::Hare(_) => 1,
                Mark::Place(_) => continue,
            };
            let bin =
                &mut by_distance[mark][shot.missile as usize][(shot.far / 500).min(5) as usize];
            bin.0 += 1;
            bin.1 += i32::from(matches!(shot.hit, Struck::Animal { .. }));
        }
        if day % 10 == 0 {
            assert_eq!(broken(&s), [""; 0], "day {day}");
        }
        if day % year > 0 {
            continue;
        }
        let of = |species| s.deer.list.iter().filter(|d| d.species == species).count();
        let (red, roe) = (of(Species::Red), of(Species::Roe));
        let killed = s.deer.killed;
        let days = &s.days[s.days.len() - year as usize..];
        let sum = |of: fn(&valley_core::food::EatenTotals) -> i64| -> i64 {
            days.iter().map(|d| of(&d.eaten)).sum()
        };
        let meat = sum(|e| e.eaten_venison_kcal);
        let all = meat
            + sum(|e| e.eaten_berries_kcal + e.eaten_nuts_kcal)
            + sum(|e| e.eaten_fish_kcal + e.eaten_hare_kcal);
        println!(
            "seed {seed} year {}: {} people, killed {} red {} roe, {:.1}% of food, \
             red {:.2} roe {:.2} per km2, {} hares hit",
            day / year,
            s.foragers.iter().filter(|p| p.alive).count(),
            killed[0] - before[0],
            killed[1] - before[1],
            meat as f64 * 100.0 / all as f64,
            red as f64 / km2,
            roe as f64 / km2,
            s.arms.hares_hit,
        );
        (before, venison, eaten) = (killed, venison + meat, eaten + all);
    }
    println!(
        "seed {seed}: {} deer in {hunter_days} hunter-days, {:.2}% of food; {:?}; {:?}; bows {:?}; \
         deer and hares, spears and arrows, by 5 m {by_distance:?}",
        before[0] + before[1],
        venison as f64 * 100.0 / eaten as f64,
        s.arms.of(Missile::Spear),
        s.arms.of(Missile::Arrow),
        s.arms.bows,
    );
    assert!(
        before[0] + before[1] > 0,
        "somebody kills a deer in ten years"
    );
}

#[test]
#[ignore = "half an hour"]
fn ten_years_of_hunting() {
    ten_years(20_260_813);
}

#[test]
#[ignore = "half an hour"]
fn ten_years_of_hunting_on_another_valley() {
    ten_years(3);
}
