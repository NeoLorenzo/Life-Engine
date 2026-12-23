//! People make spears, look for deer and hares, creep up on them or wait for them, and throw.

use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::deer::{Doing, Species};
use valley_core::engine::{ValleyState, advance_valley, create_valley};
use valley_core::hunting::Trail;
use valley_core::routes::walkable_triangle;
use valley_core::geometry::distance;
use valley_core::invariants::check_valley_invariants;
use valley_core::shots::{Mark, Missile, Part, Struck};
use valley_core::units::{Cm, Kg, MINUTES_PER_DAY, Minute, PointCm};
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
    let mut cfg = ValleyConfig::default().sized(Cm(300_000));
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
    s.foragers[id].weapons.knows_spears = true;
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
fn founders_know_nothing_of_weapons_or_hunting() {
    let s = meadow(8);
    for p in &s.foragers {
        assert!(!p.weapons.knows_spears && !p.hunting.knows);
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
        assert_eq!(broken(&s), [""; 0]);
    }
    assert!((5..50).contains(&kills), "{kills} of 59 throws from 6 m killed");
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
    s.foragers[maker].weapons.knows_spears = true;
    s.foragers[maker].hunting.knows = true;
    s.foragers[maker].hunting.ledgers[0].kcal = 200_000;
    let start = s.minute.0;
    let mut steps = Vec::new();
    for hour in 1..=6 * 24 {
        advance_valley(&mut s, Minute(start + hour * 60));
        assert_eq!(broken(&s), [""; 0]);
        let p = &s.foragers[maker];
        let now = (p.weapons.poles, p.weapons.spears);
        if steps.last() != Some(&now) {
            steps.push(now);
        }
    }
    assert!(steps.contains(&(1, 0)), "a pole comes first: {steps:?}");
    let made = s.arms.of(Missile::Spear).made;
    assert!((1..=3).contains(&made), "{made} spears: {steps:?}");
    assert!(s.totals.cord.flakes_blunt > 0 || s.foragers[maker].gear.cut_minutes > 0);
}

#[test]
fn whoever_sees_a_spear_at_home_knows_how_to_make_one() {
    let mut s = camp(6, 20260813, 60, 8);
    let hearth = s.foragers[0].hearth;
    let home = |s: &ValleyState| {
        let of = |p: &&valley_core::engine::Forager| p.hearth == hearth && p.weapons.knows_spears;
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
    assert!(s.foragers[other].weapons.knows_spears);
}

/// Hunters at a camp who know the work, with spears, stones and good hopes.
fn hunters(seed: u32, day: i64) -> ValleyState {
    let mut s = camp(8, seed, day, 7);
    for id in grown(&s) {
        arm(&mut s, id, 2);
        stones(&mut s, id);
        let p = &mut s.foragers[id];
        p.hunting.knows = true;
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
        for hour in 1..=24 {
            advance_valley(&mut s, Minute(start + hour * 60));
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
    for hour in 1..=24 {
        advance_valley(&mut s, Minute(start + hour * 60));
        assert_eq!(broken(&s), [""; 0], "hour {hour}");
    }
    let cut = s.carcasses.cut;
    assert!(cut > 8_000, "{cut} kcal of {}", s.carcasses.fell);
    assert_eq!(s.totals.venison_kcal, cut);
    let kept = s.foragers[who].hunting.kept;
    assert_eq!(kept.hides, 1, "{kept:?}");
    let others = |p: &&valley_core::engine::Forager| p.id != who && p.hunting.knows;
    assert!(s.foragers.iter().filter(others).count() > 0);
}

#[test]
fn hunters_get_near_deer_by_waiting_and_creeping_and_throw_from_close_by() {
    let mut at_deer = Vec::new();
    let mut thrown = 0;
    let mut reasons = std::collections::BTreeMap::new();
    for seed in [3, 5, 20260813] {
        let mut s = hunters(seed, 60);
        let start = s.minute.0;
        for ten in 1..=6 * 24 * 6 {
            advance_valley(&mut s, Minute(start + ten * 10));
            for shot in s.arms.log.iter().filter(|shot| shot.cs >= (start + ten * 10 - 10) * 6_000) {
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
        println!("{seed}: {tally:?} killed {:?} hares {}", s.deer.killed, s.arms.hares_hit);
        thrown += tally.at_animals;
    }
    println!("{reasons:?}");
    assert!(thrown > 0, "nobody threw at anything");
    for reason in ["WaitingForDeer", "StalkingDeer"] {
        assert!(reasons.contains_key(reason), "{reason}: {reasons:?}");
    }
    assert!(at_deer.iter().all(|&far| far < 2_500), "{at_deer:?}");
}

#[test]
#[ignore = "a look at one hunter"]
fn look_at_one() {
    let mut s = hunters(20260813, 60);
    let who = grown(&s)[0];
    kill(&mut s, who, Part::Chest);
    let start = s.minute.0;
    let mut last = String::new();
    for m in 1..=8 * 60 {
        advance_valley(&mut s, Minute(start + m));
        let p = &s.foragers[who];
        let now = format!("{:?} hungry {} trail {:?} carcass {:?} here {:?}", p.task.as_ref().map(|t| t.reason), p.hungry, p.hunting.trail.map(|t| (t.upto - t.hit, t.next, t.lost, t.misses)), s.carcasses.list.iter().map(|c| (c.deer, p.hunting.trail.map(|t| t.deer), distance(c.at, p.position).0, c.known_to.clone())).collect::<Vec<_>>(), (p.weapons.spears, p.gear.flakes, p.stone));
        if now != last { eprintln!("L {m} {now}"); last = now; }
    }
}

#[test]
#[ignore = "how near deer come to those who wait"]
fn look_at_waiting() {
    let mut s = hunters(3, 60);
    let start = s.minute.0;
    let mut hist = std::collections::BTreeMap::new();
    let mut waits = 0;
    for m in 1..=4 * 1440 {
        advance_valley(&mut s, Minute(start + m));
        for p in &s.foragers {
            if p.task.as_ref().is_some_and(|t| t.reason == valley_core::tasks::ActionReason::WaitingForDeer) {
                waits += 1;
                let near = s.deer.list.iter().map(|d| (distance(s.deer.pose(d, s.minute.0 * 60).point, p.position).0, s.deer.pose(d, s.minute.0*60).doing)).min_by_key(|x| x.0).unwrap();
                *hist.entry(near.0 / 1000).or_insert(0) += 1;
            }
        }
    }
    eprintln!("L waits {waits} {hist:?}");
    let moves: usize = s.deer.herds.iter().map(|h| h.members.len()).sum();
    eprintln!("L herds {} deer {moves}", s.deer.herds.len());
}

#[test]
#[ignore = "how often deer use a way"]
fn look_at_ways() {
    let mut s = hunters(3, 60);
    for p in &mut s.foragers { p.hunting.knows = false; }
    let start = s.minute.0;
    let mut passes: std::collections::BTreeMap<(u16, u16), Vec<i64>> = Default::default();
    let mut by_hour = [0; 24];
    for day in 1..=8 {
        advance_valley(&mut s, Minute(start + day * 1440));
        let now = s.minute.0 * 60;
        for h in &s.deer.herds {
            for (a, b, t) in h.went(now - 86_400, now) {
                passes.entry((a.min(b), a.max(b))).or_default().push(t);
                by_hour[(t / 3600 % 24) as usize] += 1;
            }
        }
    }
    let total: usize = passes.values().map(|v| v.len()).sum();
    eprintln!("L herds {} passes/herd/day {:.1} ways used {} by hour {by_hour:?}", s.deer.herds.len(), total as f64 / 8.0 / s.deer.herds.len() as f64, passes.len());
    // After a pass, within 24 h: chance of one more pass in a given 3-hour wait from dawn or dusk.
    let mut counts: Vec<usize> = passes.values().map(|v| v.len()).collect();
    counts.sort_unstable_by(|a, b| b.cmp(a));
    eprintln!("L passes per way over 8 days: {:?}", &counts[..counts.len().min(40)]);
    let hearth = s.foragers[0].hearth;
    let mut near: Vec<_> = passes.iter().map(|(w, v)| (distance(s.deer.land.node(w.0), hearth).0 / 100, v.len())).collect();
    near.sort_unstable();
    eprintln!("L (metres, passes) near home {:?}", &near[..near.len().min(40)]);
}

#[test]
#[ignore = "whether deer use the ways people wait by"]
fn look_at_hides() {
    let mut s = hunters(3, 60);
    let start = s.minute.0;
    let mut hides: std::collections::BTreeMap<(usize, (u16, u16)), (i64, i64, i64, i64)> = Default::default();
    for m in 1..=4 * 1440 {
        advance_valley(&mut s, Minute(start + m));
        for p in &s.foragers {
            if p.task.as_ref().is_some_and(|t| t.reason == valley_core::tasks::ActionReason::WaitingForDeer)
                && let Some(x) = p.hunting.sights.iter().find(|x| x.at == p.position) {
                let e = hides.entry((p.id, x.way)).or_insert((m, m, x.times, x.minute.0 - start));
                e.1 = m;
            }
        }
        if m % 1440 == 0 {
            for ((id, way), (a, b, times, seen)) in &hides {
                let mut passes = vec![];
                for h in &s.deer.herds {
                    for (x, y, t) in h.went((start + m - 1440) * 60, (start + m) * 60) {
                        if (x.min(y), x.max(y)) == *way { passes.push(t / 60 - start); }
                    }
                }
                passes.sort_unstable();
                eprintln!("L {id} {way:?} waited {a}-{b} times {times} last {seen} passes {passes:?}");
            }
            hides.clear();
        }
    }
}
