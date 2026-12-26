//! People build deadfall traps on the runs of hares. A hare that goes under one is caught, and
//! whoever built it skins it, or it rots.

use crate::shared_land::create_valley;
use valley_core::calendar::{dusk_minute, year_start_minute};
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cord::food_room_kcal;
use valley_core::engine::{ValleyEvent, ValleyState, advance_valley};
use valley_core::food::{FoodKind, FoodLot};
use valley_core::geometry::distance;
use valley_core::hares::{Doing, HEARTH_CLEARANCE_CM};
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::{How, Skill, learn};
use valley_core::tasks::ActionReason;
use valley_core::traps::{Caught, Sign, Trap, notice_signs};
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};
use valley_core::view::PlaceKind;

/// Dry flat land 2 km across.
fn meadow(founders: i32) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().skilled().sized(Cm(200_000));
    cfg.founders = founders;
    create_valley(cfg).expect("create valley")
}

/// The same land with nobody in it.
fn empty_meadow() -> ValleyState {
    let mut s = meadow(2);
    for p in &mut s.foragers {
        p.alive = false;
    }
    s
}

/// Founders with full stomachs at their hearths, who know the land, with plenty of wood. This
/// land has water to drink.
fn camp(founders: i32, day: i64, hour: i64) -> ValleyState {
    let start = Minute(day * MINUTES_PER_DAY + hour * 60);
    let mut cfg = ValleyConfig::default().skilled().sized(Cm(300_000));
    cfg.founders = founders;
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
    check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .map(|v| format!("{v:?}"))
        .collect()
}

/// Halfway along a run.
fn middle(s: &ValleyState, run: (u16, u16)) -> PointCm {
    let spot = |i: u16| s.hares.land.spots[usize::from(i)];
    let (a, b) = (spot(run.0), spot(run.1));
    PointCm::new(Cm((a.x.0 + b.x.0) / 2), Cm((a.y.0 + b.y.0) / 2))
}

/// A trap of `owner` in the middle of the run between two spots.
fn put_trap(s: &mut ValleyState, owner: usize, run: (u16, u16), set: bool) -> u32 {
    let at = middle(s, run);
    let id = s.traps.next_id;
    s.traps.next_id += 1;
    s.traps.list.push(Trap {
        id,
        owner,
        at,
        run,

        checked: s.minute,
        set,
        holds: None,
    });
    s.totals.initial_wood += i64::from(s.config.trap_wood.0);
    id
}

/// A trap on every run that hares use, from the middle of the first day.
fn trap_all_runs(s: &mut ValleyState, set: bool) {
    run_until(s, 12 * 60);
    let runs: std::collections::BTreeSet<(u16, u16)> =
        s.hares.list.iter().flat_map(|h| h.runs()).collect();
    for run in runs {
        put_trap(s, 0, run, set);
    }
}

fn run_until(s: &mut ValleyState, minute: i64) {
    advance_valley(s, Minute(minute));
}

fn next_hour(s: &mut ValleyState) {
    let next = s.minute.0 + 60;
    run_until(s, next);
}

#[test]
fn hares_that_go_under_a_set_trap_are_caught() {
    let mut s = empty_meadow();
    s.config.trap_catch_per_mille = PerMille(1_000);
    let before = s.hares.list.len() as i64;
    trap_all_runs(&mut s, true);
    run_until(&mut s, MINUTES_PER_DAY + 12 * 60);

    let held = s.traps.list.iter().filter(|t| t.holds.is_some()).count() as i64;
    assert!(held > 10, "{held} traps hold a hare");
    assert_eq!(s.traps.trapped, held + s.traps.rotted);
    assert_eq!(
        s.hares.list.len() as i64,
        before + s.hares.born + s.hares.came
            - before
            - s.hares.left
            - s.hares.died
            - s.traps.trapped
    );
    // A trap that has fallen catches nothing more until somebody sets it.
    assert!(s.traps.list.iter().all(|t| !t.set || t.holds.is_none()));
    let killed = |t: &&Trap| t.holds.as_ref().is_some_and(|c| c.killed);
    let killed = s.traps.list.iter().filter(killed).count() as i64;
    assert!(killed * 2 > held && killed < held, "{killed} of {held}");
    assert_eq!(broken(&s), Vec::<String>::new());
}

#[test]
fn a_trap_that_is_not_set_catches_nothing() {
    let mut s = empty_meadow();
    s.config.trap_catch_per_mille = PerMille(1_000);
    trap_all_runs(&mut s, false);
    run_until(&mut s, MINUTES_PER_DAY + 12 * 60);
    assert_eq!(s.traps.trapped, 0);
}

#[test]
fn few_of_the_hares_that_come_by_are_caught() {
    let mut s = empty_meadow();
    trap_all_runs(&mut s, true);
    let traps = s.traps.list.len() as i64;
    run_until(&mut s, MINUTES_PER_DAY + 12 * 60);
    let caught = s.traps.trapped;
    assert!(
        caught > 0 && caught * 4 < traps,
        "{caught} in {traps} traps"
    );
}

#[test]
fn a_hare_walks_up_to_the_trap_that_catches_it() {
    let mut s = empty_meadow();
    s.config.trap_catch_per_mille = PerMille(1_000);
    trap_all_runs(&mut s, true);
    let evening = dusk_minute(&s.config, Minute(0));
    run_until(&mut s, evening + 90);
    let mut seen = 0;
    for hare in &s.hares.list {
        let Some(snare) = hare.snare else { continue };
        let just_before = s.hares.pose(&s.config, hare, snare.second - 1);
        let after = s.hares.pose(&s.config, hare, snare.second);
        assert!(distance(just_before.point, snare.at).0 < 400);
        assert_eq!((after.point, after.doing), (snare.at, Doing::Caught));
        seen += 1;
    }
    assert!(seen > 0);
}

#[test]
fn a_catch_left_too_long_rots_and_an_untended_trap_falls_apart() {
    let mut s = empty_meadow();
    s.config.trap_catch_per_mille = PerMille(1_000);
    trap_all_runs(&mut s, true);
    let wood = i64::from(s.config.trap_wood.0) * s.traps.list.len() as i64;
    run_until(&mut s, 8 * MINUTES_PER_DAY);
    assert!(s.traps.rotted > 10);
    assert_eq!(s.totals.hare_kcal, 0);
    assert_eq!(broken(&s), Vec::<String>::new());
    let days = i64::from(s.config.trap_stands_days) + 2;
    run_until(&mut s, days * MINUTES_PER_DAY);
    assert!(s.traps.list.is_empty());
    assert_eq!(s.totals.left_wood, wood);
    assert_eq!(broken(&s), Vec::<String>::new());
}

#[test]
fn nobody_sees_tracks_inside_a_tree() {
    let mut s = camp(2, 0, 8);
    s.config.trap_idea_per_mille = PerMille(0);
    let clear = f64::from(s.config.trunk_clearance_cm.0);
    let places = &s.layout.places;
    let trees: Vec<PointCm> = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::WoodStand)
        .flat_map(|id| places.plants(id).map(|tree| places.plant_point(tree)))
        .collect();
    let runs: Vec<_> = s.hares.list.iter().flat_map(|h| h.runs()).collect();
    let mut crossed = 0;
    for run in runs {
        let spot = |i: u16| s.hares.land.spots[usize::from(i)];
        let (a, b) = (spot(run.0), spot(run.1));
        let (dx, dy) = (f64::from(b.x.0 - a.x.0), f64::from(b.y.0 - a.y.0));
        let long = dx.hypot(dy).max(1.0);
        let on_the_run = |t: &&PointCm| {
            let (x, y) = (f64::from(t.x.0 - a.x.0), f64::from(t.y.0 - a.y.0));
            let along = (x * dx + y * dy) / long;
            along > 200.0 && along < long - 200.0 && ((x * dy - y * dx) / long).abs() < 20.0
        };
        let Some(&tree) = trees.iter().find(on_the_run) else {
            continue;
        };
        // A walk straight across the run where that tree stands.
        let by = |far: f64| {
            let (x, y) = ((-dy * far / long) as i32, (dx * far / long) as i32);
            PointCm::new(Cm(tree.x.0 + x), Cm(tree.y.0 + y))
        };
        let way = [(by(200.0), 0), (by(-200.0), 5_000)];
        s.foragers[0].hearth = way[0].0;
        s.foragers[0].trapping.signs.clear();
        notice_signs(&mut s, 0, Minute(600), &way, &mut Vec::new());
        for sign in &s.foragers[0].trapping.signs {
            assert!(f64::from(distance(sign.at, tree).0) >= clear - 1.0);
        }
        crossed += 1;
    }
    assert!(crossed > 0, "no tree stands on a run");
}

#[test]
fn walkers_notice_the_runs_they_cross() {
    let mut s = meadow(2);
    let runs = s.hares.list[0].runs();
    let hare_spot = |i: u16| s.hares.land.spots[usize::from(i)];
    let (a, b) = (hare_spot(runs[0].0), hare_spot(runs[0].1));
    let middle = middle(&s, runs[0]);
    // A walk straight across that run.
    let (dx, dy) = ((b.y.0 - a.y.0) / 4, (a.x.0 - b.x.0) / 4);
    let from = PointCm::new(Cm(middle.x.0 - dx), Cm(middle.y.0 - dy));
    let to = PointCm::new(Cm(middle.x.0 + dx), Cm(middle.y.0 + dy));
    s.foragers[0].hearth = from;
    s.config.trap_idea_per_mille = PerMille(0);
    let mut found = Vec::new();
    notice_signs(
        &mut s,
        0,
        Minute(600),
        &[(from, 0), (to, 300_000)],
        &mut found,
    );
    let trapping = &s.foragers[0].trapping;
    assert!(trapping.signs.iter().any(|g| g.run == runs[0]));
    assert!(!s.foragers[0].knows(Skill::Traps) && found.is_empty());
    s.config.trap_idea_per_mille = PerMille(1_000);
    s.foragers[0].trapping.signs.clear();
    notice_signs(
        &mut s,
        0,
        Minute(600),
        &[(from, 0), (to, 300_000)],
        &mut found,
    );
    let how = |s: &ValleyState, id: usize| {
        s.foragers[id]
            .lore
            .learned(Skill::Traps)
            .map(|l| (l.how, l.from))
    };
    assert_eq!(how(&s, 0), Some((How::Invented, None)));
    assert_eq!(found.len(), 1);

    // Whoever passes a trap sees how it works, and that this run is taken.
    s.config.trap_idea_per_mille = PerMille(0);
    put_trap(&mut s, 0, runs[0], true);
    s.foragers[1].hearth = from;
    notice_signs(
        &mut s,
        1,
        Minute(700),
        &[(from, 0), (to, 300_000)],
        &mut found,
    );
    assert_eq!(how(&s, 1), Some((How::Seen, Some(0))));
    let trapping = &s.foragers[1].trapping;
    assert!(trapping.signs.iter().all(|g| g.run != runs[0]));
}

/// Somebody who knows of traps and of a run near home with wood by it.
fn trapper() -> (ValleyState, Sign) {
    let mut s = camp(2, 12, 8);
    learn(
        &mut s,
        0,
        Skill::Traps,
        How::Invented,
        None,
        Minute(0),
        &mut Vec::new(),
    );
    let hearth = s.foragers[0].hearth;
    let places = &s.layout.places;
    let wood_by = |p: PointCm| {
        (0..places.count).any(|id| {
            places.kind[id] == PlaceKind::WoodStand
                && s.stocks.wood_stock[id] >= 2 * s.config.trap_wood.0
                && distance(PointCm::new(Cm(places.x[id]), Cm(places.y[id])), p).0 < 5_000
        })
    };
    let sign = s
        .hares
        .list
        .iter()
        .flat_map(|h| h.runs())
        .map(|run| Sign {
            run,
            at: middle(&s, run),
            minute: s.minute,
        })
        .filter(|g| distance(g.at, hearth).0 > HEARTH_CLEARANCE_CM && wood_by(g.at))
        .min_by_key(|g| distance(g.at, hearth))
        .expect("a run by some wood");
    s.foragers[0].trapping.signs = vec![sign];
    // Enough food that there are hours with nothing to do.
    // Whatever they have fits, on the ground as well.
    let c = &mut s.config;
    (c.heap_litres, c.floor_litres, c.crib_litres) = (1_000, 1_000, 1_000);
    let nuts = FoodLot::new(FoodKind::Nuts, Kcal(400_000), s.minute);
    s.foragers[0].store = vec![nuts];
    s.totals.initial_kcal += 400_000;
    (s, sign)
}

#[test]
fn someone_who_knows_a_run_builds_a_trap_there() {
    let (mut s, sign) = trapper();
    let until = s.minute.0 + 3 * MINUTES_PER_DAY;
    let there = |t: &&Trap| t.run == sign.run;
    // On the way they may notice another run and put one there first.
    while s.minute.0 < until && !s.traps.list.iter().any(|t| there(&t)) {
        next_hour(&mut s);
        assert_eq!(broken(&s), Vec::<String>::new());
    }
    let trap = s.traps.list.iter().find(there).expect("a trap");
    assert_eq!((trap.at, trap.run, trap.owner), (sign.at, sign.run, 0));
    assert!(trap.set);
    let signs = &s.foragers[0].trapping.signs;
    assert!(signs.iter().all(|g| g.run != sign.run));
}

/// Pick up five short logs, cut three sticks to hold them, lay it together and set it.
#[test]
fn a_trap_stands_within_a_quarter_of_an_hour_of_beginning_it() {
    let (mut s, _) = trapper();
    let until = s.minute.0 + 3 * MINUTES_PER_DAY;
    let mut at_work = 0;
    while s.minute.0 < until && s.traps.list.is_empty() {
        let next = Minute(s.minute.0 + 1);
        advance_valley(&mut s, next);
        let task = s.foragers[0].task.as_ref();
        at_work += i64::from(task.is_some_and(|t| t.reason == ActionReason::BuildingATrap));
    }
    assert!(!s.traps.list.is_empty(), "no trap");
    assert!((5..=15).contains(&at_work), "{at_work} minutes");
}

#[test]
fn a_trapper_brings_the_catch_home_and_cooks_it() {
    let (mut s, sign) = trapper();
    s.config.trap_catch_per_mille = PerMille(1_000);
    put_trap(&mut s, 0, sign.run, true);
    let until = s.minute.0 + 7 * MINUTES_PER_DAY;
    let mut skinned_at = None;
    while s.minute.0 < until && (skinned_at.is_none() || s.totals.cooked_kcal == 0) {
        next_hour(&mut s);
        assert_eq!(broken(&s), Vec::<String>::new());
        if s.traps.skinned > 0 && skinned_at.is_none() {
            skinned_at = Some(s.minute);
        }
    }
    assert!(skinned_at.is_some(), "nobody fetched a hare");
    let each = s.totals.hare_kcal / s.traps.skinned;
    assert!((500..=2_400).contains(&each), "{each} kcal from a hare");
    assert!(s.totals.cooked_kcal > 0);
    // They expect more of a trap now that one has worked.
    assert!(s.foragers[0].trapping.caught > 0);
}

/// A trapper with a hare lying in their trap since yesterday, and what they then did.
fn with_a_hare_to_fetch(set_up: impl Fn(&mut ValleyState, Sign), hours: i64) -> Fetched {
    let (mut s, sign) = trapper();
    put_trap(&mut s, 0, sign.run, false);
    s.foragers[0].trapping.signs.clear();
    s.hares.list.pop();
    s.traps.trapped += 1;
    let trap = &mut s.traps.list[0];
    trap.checked = Minute(s.minute.0 - MINUTES_PER_DAY);
    trap.holds = Some(Caught {
        second: (s.minute.0 - 60) * 60,
        killed: true,
        grams: s.config.hare_grams,
    });
    // A trap that has worked is worth going to.
    s.foragers[0].trapping.nights = 200;
    s.foragers[0].trapping.caught = 200;
    s.foragers[0].trapping.year = year_start_minute(&s.config, s.minute);
    s.record_events = true;
    set_up(&mut s, sign);
    let mut done = Vec::new();
    for _ in 0..hours {
        next_hour(&mut s);
        assert_eq!(broken(&s), Vec::<String>::new());
        done.extend(s.last_interval.iter().filter_map(|e| match e {
            ValleyEvent::TaskEnd(e) if e.forager_id == 0 => Some(e.task.reason),
            _ => None,
        }));
    }
    (s, done)
}

type Fetched = (ValleyState, Vec<ActionReason>);

#[test]
fn a_hare_is_skinned_with_a_flake() {
    let (s, done) = with_a_hare_to_fetch(
        |s, _| {
            s.foragers[0].stone = 1;
            s.totals.initial_stones += 1;
        },
        6,
    );
    let first = |what: ActionReason| done.iter().position(|&r| r == what);
    let (strike, go, skin) = (
        first(ActionReason::StrikingAFlake).expect("no flake"),
        first(ActionReason::CheckingTraps).expect("no round"),
        first(ActionReason::SkinningAHare).expect("no skinning"),
    );
    // They made sure of an edge before they set out.
    assert!(strike < go && go < skin, "{done:?}");
    let t = &s.totals.cord;
    let gear = &s.foragers[0].gear;
    let cut = gear.cut_minutes + t.flakes_blunt * s.config.flake_cut_minutes.0;
    assert!(cut >= s.config.skin_hare_minutes.0, "cut for {cut} minutes");
}

#[test]
fn without_a_stone_a_hare_stays_in_its_trap() {
    let (s, done) = with_a_hare_to_fetch(
        |s, sign| {
            let places = &s.layout.places;
            for id in 0..places.kind.len() {
                if places.kind[id] == PlaceKind::StoneOutcrop {
                    s.totals.initial_stones -= i64::from(s.stocks.stone_stock[id]);
                    s.stocks.stone_stock[id] = 0;
                    let stones = places.plants(id).map(|stone| stone as u32);
                    s.stocks.taken_stones.extend(stones);
                }
            }
            s.foragers[0].position = sign.at;
        },
        4,
    );
    assert_eq!(s.traps.skinned, 0, "{done:?}");
    assert!(s.traps.list[0].holds.is_some());
}

#[test]
fn nobody_goes_round_their_traps_with_their_hands_full() {
    let (s, done) = with_a_hare_to_fetch(
        |s, sign| {
            let p = &mut s.foragers[0];
            p.gear.flakes = 1;
            s.totals.cord.stones_flaked += 1;
            p.gear.core = s.config.flakes_per_stone - 1;
            s.totals.initial_stones += 1;
            // Out beyond the trap with all the nuts they can hold.
            let (h, t) = (p.hearth, sign.at);
            p.position = PointCm::new(Cm(2 * t.x.0 - h.x.0), Cm(2 * t.y.0 - h.y.0));
            let kcal = food_room_kcal(&s.config, p, FoodKind::Nuts);
            p.carried = vec![FoodLot::new(FoodKind::Nuts, Kcal(kcal as i32), s.minute)];
            s.totals.initial_kcal += kcal;
        },
        6,
    );
    let first = |what: ActionReason| done.iter().position(|&r| r == what);
    let round = first(ActionReason::CheckingTraps).expect("no round");
    let home = done[..round].iter().any(|r| {
        matches!(
            r,
            ActionReason::GoingHome
                | ActionReason::TakingALoadHome
                | ActionReason::TakingLeavesHome
                | ActionReason::TakingFoodHomeToTheFamily
        )
    });
    assert!(home, "{done:?}");
    assert!(s.traps.skinned > 0);
}
