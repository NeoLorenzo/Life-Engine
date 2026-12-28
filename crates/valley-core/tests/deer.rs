//! Deer live in groups by the feeding grounds of the valley, breed, die, and run from people.

use std::collections::{BTreeMap, BTreeSet};

use crate::shared_land::create_valley;
use valley_core::calendar::day_of_year;
use valley_core::config::ValleyConfig;
use valley_core::deer::{Antlers, Deer, Doing, GROUND_RADIUS_CM, Herd, Species, walk_past};
use valley_core::engine::{ValleyState, ValleyWorkspace, advance_valley_with_cache, valley_digest};
use valley_core::geometry::distance;
use valley_core::huts::Hut;
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::{BROUGHT, Skill, SkillSet};
use valley_core::mesh::{mesh_height, plane_height, triangle_at, walkable_at};
use valley_core::outside::OutsideRules;
use valley_core::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};
use valley_core::view::PlaceKind;

/// Dry flat land 3 km across, with one couple of founders.
fn meadow() -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().sized(Cm(300_000));
    cfg.founders = 2;
    create_valley(cfg).expect("create valley")
}

fn valley(seed: u32) -> ValleyState {
    create_valley(ValleyConfig {
        seed,
        ..ValleyConfig::default()
    })
    .expect("create valley")
}

/// Takes the people away, so that years go by quickly.
fn emptied(mut s: ValleyState) -> ValleyState {
    for p in &mut s.foragers {
        p.alive = false;
    }
    s
}

fn go_on(s: &mut ValleyState, workspace: &mut ValleyWorkspace, days: i64) {
    let to = Minute(s.minute.0 + days * MINUTES_PER_DAY);
    advance_valley_with_cache(s, to, workspace);
}

fn broken(s: &ValleyState) -> Vec<String> {
    check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .map(|v| format!("{v:?}"))
        .collect()
}

fn of(s: &ValleyState, species: Species) -> Vec<&Deer> {
    let deer = s.deer.list.iter();
    deer.filter(|d| d.species == species).collect()
}

fn members<'a>(s: &'a ValleyState, herd: &'a Herd) -> impl Iterator<Item = &'a Deer> + 'a {
    herd.members
        .iter()
        .map(|&id| s.deer.get(id).expect("a member that lives"))
}

fn land_km2(s: &ValleyState) -> f64 {
    let mesh = &s.nav.mesh;
    mesh.region_area2[&mesh.main_region] as f64 / 2e10
}

fn water_depth_cm(s: &ValleyState, p: PointCm) -> i32 {
    let mesh = &s.nav.mesh;
    if walkable_at(mesh, p) {
        return 0;
    }
    let t = triangle_at(mesh, p.x.0, p.y.0).expect("a point of the valley");
    mesh_height(mesh, p.x.0, p.y.0) - plane_height(mesh, t, p.x.0, p.y.0, true)
}

#[test]
fn both_kinds_live_in_the_valley_from_the_start() {
    let s = valley(20260813);
    let km2 = land_km2(&s);
    for species in [Species::Red, Species::Roe] {
        let there = of(&s, species);
        let per_km2 = there.len() as f64 / km2;
        assert!((2.7..=3.3).contains(&per_km2), "{species:?} {per_km2}");
        let hinds = there.iter().filter(|d| d.female).count();
        assert!(
            hinds * 3 > there.len() && hinds * 3 < there.len() * 2 + 6,
            "{hinds} females"
        );
        let ages: BTreeSet<i32> = there
            .iter()
            .map(|d| d.age_per_mille(&s.config, s.minute) / 1_000)
            .collect();
        assert!(ages.len() >= 6, "{species:?} of ages {ages:?}");
    }
    assert_eq!(broken(&s), Vec::<String>::new());
}

#[test]
fn deer_move_without_jumps_through_day_and_midnight() {
    let mut s = emptied(meadow());
    let mut workspace = ValleyWorkspace::new();
    let ids: Vec<u32> = s.deer.list.iter().map(|d| d.id).step_by(3).collect();
    let mut last: BTreeMap<u32, PointCm> = BTreeMap::new();
    for hour in 0..52 {
        let to = Minute(s.minute.0 + 60);
        advance_valley_with_cache(&mut s, to, &mut workspace);
        for second in (hour * 3_600 + 1)..=(hour + 1) * 3_600 {
            for &id in &ids {
                let Some(d) = s.deer.get(id) else { continue };
                let now = s.deer.pose(d, second).point;
                if let Some(before) = last.insert(id, now) {
                    let step = distance(before, now).0;
                    assert!(
                        step <= 1_300,
                        "{:?} {id} went {step} cm in second {second}",
                        d.species
                    );
                }
            }
        }
    }
}

#[test]
fn deer_face_the_way_they_go() {
    let s = emptied(valley(3));
    let mut moving = 0;
    for second in (0..86_400).step_by(613) {
        for deer in &s.deer.list {
            let pose = s.deer.pose(deer, second);
            assert_ne!(pose.facing, (0, 0), "deer {} faces nowhere", deer.id);
            let next = s.deer.pose(deer, second + 1).point;
            let step = (next.x.0 - pose.point.x.0, next.y.0 - pose.point.y.0);
            // Going round a tree they may step sideways.
            if step.0.abs() + step.1.abs() < 90 || s.deer.pose(deer, second + 1).doing != pose.doing
            {
                continue;
            }
            moving += 1;
            let ahead = i64::from(step.0) * i64::from(pose.facing.0)
                + i64::from(step.1) * i64::from(pose.facing.1);
            assert!(ahead > 0, "deer {} walks backwards at {second}", deer.id);
        }
    }
    assert!(moving > 100, "{moving} steps looked at");
}

#[test]
fn deer_feed_chew_drink_and_move_on_in_a_day() {
    let mut s = emptied(meadow());
    let mut workspace = ValleyWorkspace::new();
    go_on(&mut s, &mut workspace, 1);
    let day = s.minute.0 * 60;
    let mut drank = 0;
    let mut grounds = 0;
    let (mut fed, mut lay) = (0, 0);
    let grown: Vec<&Deer> = s.deer.list.iter().filter(|d| d.hides.is_none()).collect();
    for deer in &grown {
        let mut seen = BTreeSet::new();
        let mut drinks = false;
        for minute in 0..MINUTES_PER_DAY {
            let pose = s.deer.pose(deer, day + minute * 60);
            match pose.doing {
                Doing::Feeding => fed += 1,
                Doing::Lying | Doing::Chewing => lay += 1,
                Doing::Drinking => drinks = true,
                _ => {}
            }
            if pose.doing == Doing::Feeding {
                seen.insert(s.deer.land.nearest_ground(pose.point));
            }
        }
        drank += i32::from(drinks);
        grounds += seen.len();
    }
    let n = grown.len() as i64;
    let (fed, lay) = (fed / n, lay / n);
    assert!((9 * 60..=15 * 60).contains(&fed), "fed {fed} minutes");
    assert!((7 * 60..=13 * 60).contains(&lay), "lay {lay} minutes");
    assert!(grounds >= 3 * grown.len(), "{grounds} grounds");
    // Flat land has no water. In the valley they go to it.
    assert_eq!(drank, 0);
    let mut s = emptied(valley(3));
    go_on(&mut s, &mut workspace, 1);
    let day = s.minute.0 * 60;
    let red = of(&s, Species::Red);
    let drank = red
        .iter()
        .filter(|d| {
            (0..MINUTES_PER_DAY).any(|m| s.deer.pose(d, day + m * 60).doing == Doing::Drinking)
        })
        .count();
    assert!(drank * 2 > red.len(), "{drank} of {} drank", red.len());
}

#[test]
fn groups_hold_together_and_calves_stay_beside_their_mothers() {
    let mut s = emptied(valley(20260813));
    let mut workspace = ValleyWorkspace::new();
    let mut calves = 0;
    for _ in 0..12 {
        go_on(&mut s, &mut workspace, 8);
        for hour in 0..24 {
            // Five past: a young one that got up at midnight has reached its mother by then.
            let second = (s.minute.0 + hour * 60 + 5) * 60;
            for herd in &s.deer.herds {
                let centre = s.deer.centre(herd, second);
                for deer in members(&s, herd) {
                    if deer.hides.is_some() {
                        continue;
                    }
                    let here = s.deer.pose(deer, second).point;
                    let off = distance(here, centre).0;
                    assert!(off <= 9_000, "deer {} is {off} cm from its group", deer.id);
                    if !deer.is_calf(&s.config, s.minute) {
                        continue;
                    }
                    let Some(mother) = deer.mother.and_then(|m| s.deer.get(m)) else {
                        continue;
                    };
                    calves += 1;
                    assert!(herd.members.contains(&mother.id));
                    let away = distance(here, s.deer.pose(mother, second).point).0;
                    assert!(away <= 600, "calf {} is {away} cm from its mother", deer.id);
                }
            }
        }
        assert_eq!(broken(&s), Vec::<String>::new());
    }
    assert!(calves > 1_000, "{calves} looks at calves");
}

#[test]
fn deer_drink_when_thirsty_and_not_by_the_clock() {
    let mut s = emptied(valley(3));
    let mut workspace = ValleyWorkspace::new();
    go_on(&mut s, &mut workspace, 4);
    let day = s.minute.0 - MINUTES_PER_DAY;
    let mut quarters = [0; 4];
    for m in (0..MINUTES_PER_DAY).step_by(2) {
        for d in &s.deer.list {
            let doing = s.deer.pose(d, (day + m) * 60).doing;
            quarters[(m / 360) as usize] += i32::from(doing == Doing::Drinking);
        }
    }
    let all: i32 = quarters.iter().sum();
    for q in quarters {
        assert!(q * 10 > all && q * 2 < all, "{quarters:?} by quarter day");
    }
}

#[test]
fn deer_drink_with_the_water_before_them() {
    let s = emptied(valley(3));
    let mut drinking = 0;
    for second in (0..86_400).step_by(97) {
        for deer in &s.deer.list {
            let pose = s.deer.pose(deer, second);
            if pose.doing != Doing::Drinking {
                continue;
            }
            drinking += 1;
            let (dx, dy) = (i64::from(pose.facing.0), i64::from(pose.facing.1));
            let long = (dx * dx + dy * dy).isqrt();
            let ahead = |cm: i64| {
                PointCm::new(
                    Cm(pose.point.x.0 + (dx * cm / long) as i32),
                    Cm(pose.point.y.0 + (dy * cm / long) as i32),
                )
            };
            assert!(
                !walkable_at(&s.nav.mesh, ahead(100)),
                "deer {} drinks from the ground at {second}: {pose:?}",
                deer.id
            );
        }
    }
    assert!(drinking > 20, "{drinking} seen drinking");
}

#[test]
fn no_deer_stands_in_deep_water_in_a_plant_or_in_a_hut() {
    let mut s = create_valley(ValleyConfig {
        seed: 3,
        founder_skills: SkillSet::of(&[Skill::Fire, Skill::Flakes, Skill::Bark, Skill::LeanTo]),
        ..ValleyConfig::default()
    })
    .expect("create valley");
    let mut workspace = ValleyWorkspace::new();
    let mut huts = 0;
    // What a deer goes round. It walks through burdock, reedmace, acorns and mushrooms.
    let places = s.layout.places.clone();
    let stands = [
        PlaceKind::WoodStand,
        PlaceKind::HazelThicket,
        PlaceKind::BerryThicket,
        PlaceKind::StoneOutcrop,
    ];
    let clear = |p: PointCm| {
        [(-40, -40), (40, -40), (-40, 40), (40, 40)]
            .into_iter()
            .flat_map(|(x, y)| places.places_in(places.patch_at(p.x.0 + x, p.y.0 + y)))
            .filter(|&id| stands.contains(&places.kind[id]))
            .flat_map(|id| places.plants(id))
            .all(|q| {
                distance(
                    PointCm::new(Cm(places.plant_x[q]), Cm(places.plant_y[q])),
                    p,
                )
                .0 >= 40
            })
    };
    // Looked at as it happens: a deer remembers only where it last set out from, not the times before.
    let ends = s.minute.0 + 12 * 1_440;
    while s.minute.0 < ends {
        let minute = s.minute.0 + 7;
        advance_valley_with_cache(&mut s, Minute(minute), &mut workspace);
        huts = huts.max(s.huts.len());
        for deer in &s.deer.list {
            let pose = s.deer.pose(deer, minute * 60);
            let here = pose.point;
            let depth = water_depth_cm(&s, here);
            // They wade on their way, up to the chest, and do everything else on land.
            let most = match (pose.doing, deer.species) {
                (Doing::Walking | Doing::Trotting | Doing::Running, Species::Red) => 80,
                (Doing::Walking | Doing::Trotting | Doing::Running, Species::Roe) => 40,
                _ => 0,
            };
            assert!(
                depth <= most,
                "deer {} {:?} in {depth} cm of water",
                deer.id,
                pose.doing
            );
            assert!(clear(here), "deer {} in a plant at {here:?}", deer.id);
            let standing = |h: &&Hut| h.stands() && h.begun_minute.0 < minute;
            for hut in s.huts.iter().filter(standing) {
                let off = distance(hut.position, here).0;
                assert!(off > 400, "deer {} {off} cm from a hut", deer.id);
            }
        }
    }
    assert!(huts > 0, "no huts to keep out of");
}

/// A group that stands on its ground from `second` for a while, and the middle of it.
fn standing_group(s: &ValleyState, species: Species, second: i64) -> (u32, PointCm) {
    let herd = s
        .deer
        .herds
        .iter()
        .filter(|h| h.species == species && h.members.len() > 1)
        .find(|h| {
            (0..20).all(|m| {
                members(s, h).all(|d| {
                    let doing = s.deer.pose(d, second + m * 60).doing;
                    matches!(
                        doing,
                        Doing::Feeding | Doing::Standing | Doing::Lying | Doing::Chewing
                    )
                })
            })
        })
        .expect("a group at rest or feeding");
    (herd.id, s.deer.centre(herd, second))
}

/// Somebody walks straight from `from` to `to` at 1.25 m/s.
fn way(from: PointCm, to: PointCm) -> Vec<(PointCm, i64)> {
    vec![
        (from, 0),
        (to, i64::from(distance(from, to).0) * 1_000 / 125),
    ]
}

fn beside(p: PointCm, x: i32, y: i32) -> PointCm {
    PointCm::new(Cm(p.x.0 + x), Cm(p.y.0 + y))
}

#[test]
fn deer_run_from_somebody_who_walks_up_to_them() {
    for species in [Species::Red, Species::Roe] {
        let mut s = emptied(meadow());
        let mut workspace = ValleyWorkspace::new();
        go_on(&mut s, &mut workspace, 1);
        let start = s.minute.0 * 60;
        let (id, centre) = standing_group(&s, species, start);
        let before = s.deer.clone();
        let from = beside(centre, 40_000, 0);
        let minute = s.minute;
        walk_past(&mut s, minute, &way(from, centre));

        let herd = s.deer.herd(id).expect("the group");
        let mut nearest = i32::MAX;
        let mut ran = false;
        let mut watched = false;
        for t in 0..320 {
            let walker = beside(from, -125 * t, 0);
            for deer in members(&s, herd).filter(|d| d.hides.is_none()) {
                let pose = s.deer.pose(deer, start + i64::from(t));
                nearest = nearest.min(distance(pose.point, walker).0);
                ran |= pose.doing == Doing::Running;
                watched |= pose.doing == Doing::Watching;
            }
        }
        assert!(watched, "{species:?} never looked up");
        assert!(ran, "{species:?} did not run");
        assert!(nearest >= 1_500, "somebody came within {nearest} cm");
        let away = s.deer.centre(herd, start + 420);
        assert!(distance(away, centre).0 >= 15_000);

        // The other groups never noticed.
        for other in &before.herds {
            let gone = distance(before.centre(other, start), centre).0;
            if other.id != id && gone > 100_000 {
                assert_eq!(Some(other), s.deer.herd(other.id));
            }
        }
        assert_eq!(broken(&s), Vec::<String>::new());
    }
}

#[test]
fn deer_do_not_mind_somebody_far_off() {
    let mut s = emptied(meadow());
    let start = s.minute.0 * 60;
    let (id, centre) = standing_group(&s, Species::Red, start);
    let before = s.deer.clone();
    let minute = s.minute;
    walk_past(
        &mut s,
        minute,
        &way(beside(centre, 40_000, 0), beside(centre, 41_000, 0)),
    );
    assert_eq!(before.herd(id), s.deer.herd(id));
}

#[test]
fn plants_between_hide_somebody() {
    let mut cfg = ValleyConfig::flat_land().sized(Cm(300_000));
    let wooded = create_valley(cfg.clone()).expect("create valley");
    cfg.trees_per_hectare = 0;
    cfg.hazels_per_hectare = 0;
    let bare = create_valley(cfg).expect("create valley");
    let mean = |s: &ValleyState| {
        let from = PointCm::new(Cm(150_000), Cm(150_000));
        let tos = (0..60).map(|i| beside(from, 12_000 - i * 100, i * 190));
        tos.map(|to| s.deer.land.noticed_cm(Species::Red, from, to))
            .sum::<i64>()
            / 60
    };
    let (open, among_trees) = (mean(&bare), mean(&wooded));
    assert!(
        among_trees * 10 < open * 9 && among_trees * 4 > open,
        "noticed at {open} cm in the open, {among_trees} cm among trees"
    );
}

#[test]
fn a_hidden_newborn_stays_down_when_its_mother_runs() {
    let mut s = emptied(meadow());
    let mut workspace = ValleyWorkspace::new();
    for _ in 0..90 {
        go_on(&mut s, &mut workspace, 1);
        let start = s.minute.0 * 60;
        let hidden = s.deer.list.iter().find(|d| {
            d.hides.is_some() && {
                let herd = s.deer.herd_of(d.id).expect("its group");
                let mother = s.deer.get(d.mother.unwrap()).expect("its mother");
                distance(s.deer.centre(herd, start), s.deer.pose(mother, start).point).0
                    <= GROUND_RADIUS_CM
                    && distance(s.deer.pose(d, start).point, s.deer.centre(herd, start)).0
                        <= 2 * GROUND_RADIUS_CM
            }
        });
        let Some(calf) = hidden.map(|d| d.id) else {
            continue;
        };
        let lies = s.deer.pose(s.deer.get(calf).unwrap(), start).point;
        let mother = s.deer.get(calf).unwrap().mother.unwrap();
        let minute = s.minute;
        walk_past(&mut s, minute, &way(beside(lies, 40_000, 0), lies));
        let calf = s.deer.get(calf).unwrap();
        for t in 0..400 {
            let pose = s.deer.pose(calf, start + t);
            assert_eq!((pose.point, pose.doing), (lies, Doing::Lying));
        }
        let mother = s.deer.get(mother).unwrap();
        assert!(distance(s.deer.pose(mother, start + 400).point, lies).0 >= 15_000);
        return;
    }
    panic!("no fawn or calf was born in a year");
}

#[test]
fn stags_and_bucks_carry_antlers_by_season() {
    let s = valley(3);
    let day = |per_mille: i64| {
        let now = day_of_year(&s.config, Minute::ZERO);
        let days = i64::from(s.config.days_per_year);
        Minute((per_mille * days / 1_000 - now).rem_euclid(days) * MINUTES_PER_DAY)
    };
    let grown = |species: Species, female: bool| {
        s.deer
            .list
            .iter()
            .find(|d| {
                d.species == species
                    && d.female == female
                    && d.age_per_mille(&s.config, s.minute) > 4_000
            })
            .expect("a grown deer")
    };
    let stag = grown(Species::Red, false);
    let buck = grown(Species::Roe, false);
    // October, late April, June.
    assert_eq!(stag.antlers(&s.config, day(550)), Antlers::Hard);
    assert!(matches!(
        stag.antlers(&s.config, day(110)),
        Antlers::Velvet { .. }
    ));
    assert_eq!(buck.antlers(&s.config, day(300)), Antlers::Hard);
    // Roe cast before midwinter and grow new ones in the cold.
    assert!(matches!(
        buck.antlers(&s.config, day(850)),
        Antlers::Velvet { .. }
    ));
    for species in [Species::Red, Species::Roe] {
        let hind = grown(species, true);
        assert_eq!(hind.antlers(&s.config, day(550)), Antlers::None);
    }
}

#[test]
fn the_same_seed_gives_the_same_deer() {
    let run = || {
        let mut s = valley(20260813);
        let mut workspace = ValleyWorkspace::new();
        go_on(&mut s, &mut workspace, 4);
        s
    };
    let (a, b) = (run(), run());
    assert_eq!(valley_digest(&a), valley_digest(&b));
    assert_eq!(a.deer.list, b.deer.list);
    assert_eq!(a.deer.herds, b.deer.herds);
    let mut other = valley(20260814);
    go_on(&mut other, &mut ValleyWorkspace::new(), 4);
    assert_ne!(a.deer.list, other.deer.list);
}

#[test]
fn deer_change_nothing_for_people_who_do_not_hunt() {
    let without_hunting: Vec<Skill> = BROUGHT.iter().filter(|&s| s != Skill::Hunting).collect();
    let run = |per_km2: i32| {
        let mut s = create_valley(ValleyConfig {
            red_deer_per_km2: per_km2,
            roe_deer_per_km2: per_km2,
            outside: OutsideRules {
                red_deer_per_10_km2: 10 * per_km2,
                roe_deer_per_10_km2: 10 * per_km2,
                ..OutsideRules::default()
            },
            founder_skills: SkillSet::of(&without_hunting),
            ..ValleyConfig::default()
        })
        .expect("create valley");
        // Nobody thinks of hunting in those days.
        s.config.skill_rules[Skill::Hunting as usize].idea_per_million = 0;
        go_on(&mut s, &mut ValleyWorkspace::new(), 6);
        assert_eq!(s.deer.list.is_empty(), per_km2 == 0);
        let digest = valley_digest(&s);
        (digest.days, digest.totals)
    };
    assert_eq!(run(0), run(3));
}

#[test]
fn a_lost_deer_is_noticed() {
    let mut s = meadow();
    s.deer.list.pop();
    assert!(!broken(&s).is_empty());
    let mut s = meadow();
    s.deer.died[0] += 1;
    assert!(!broken(&s).is_empty());
}

/// Ten years of an empty valley: numbers, groups, births and ages at death. Young deer leave it
/// and come into it over the edges, as they do in any valley.
fn ten_years(seed: u32) {
    let mut s = emptied(valley(seed));
    let mut workspace = ValleyWorkspace::new();
    let km2 = land_km2(&s);
    let mut born: BTreeMap<u32, (Species, bool, Minute)> = BTreeMap::new();
    let mut alive: BTreeMap<u32, (Species, bool, Minute)> = BTreeMap::new();
    let mut died: BTreeMap<u32, i64> = BTreeMap::new();
    let mut left: BTreeMap<u32, i64> = BTreeMap::new();
    let mut leaving: BTreeSet<u32> = BTreeSet::new();
    let (mut came, mut went) = ([0; 2], [0; 2]);
    let mut ages: BTreeMap<(Species, bool), Vec<i64>> = BTreeMap::new();
    let mut summer: BTreeMap<Species, Vec<usize>> = BTreeMap::new();
    let mut winter: BTreeMap<Species, Vec<usize>> = BTreeMap::new();
    let year = i64::from(s.config.days_per_year);
    let (mut with_stag, mut hind_groups) = (0, 0);
    for day in 1..=10 * year {
        go_on(&mut s, &mut workspace, 1);
        let now: BTreeMap<u32, _> = s
            .deer
            .list
            .iter()
            .map(|d| (d.id, (d.species, d.female, d.birth)))
            .collect();
        for (id, d) in &now {
            if d.2 == s.minute {
                let part = day_of_year(&s.config, s.minute) * 1_000 / year;
                assert!((150..=270).contains(&part), "born at {part} per mille");
                born.insert(*id, *d);
            } else if day > 1 && !alive.contains_key(id) {
                came[d.0 as usize] += 1;
            }
        }
        if day == 1 {
            came = s.deer.came;
        }
        let mut out = [0, 1].map(|i| s.deer.left[i] - went[i]);
        went = s.deer.left;
        for (id, d) in &alive {
            if !now.contains_key(id) {
                let age = (s.minute.0 - d.2.0) / MINUTES_PER_DAY * 100 / year;
                if leaving.contains(id) && out[d.0 as usize] > 0 {
                    out[d.0 as usize] -= 1;
                    left.insert(*id, age);
                    continue;
                }
                died.insert(*id, age);
                ages.entry((d.0, d.1)).or_default().push(age);
            }
        }
        assert_eq!(out, [0, 0], "deer left that were not on their way out");
        let groups = s.deer.herds.iter().filter(|h| h.leaves.is_some());
        leaving = groups.flat_map(|h| h.members.iter().copied()).collect();
        alive = now;
        let part = day_of_year(&s.config, s.minute) * 1_000 / year;
        for herd in &s.deer.herds {
            let into = match part {
                230..=400 => &mut summer,
                780..=950 => &mut winter,
                _ => continue,
            };
            into.entry(herd.species)
                .or_default()
                .push(herd.members.len());
        }
        if (530..=580).contains(&part) {
            for herd in s.deer.herds.iter().filter(|h| h.species == Species::Red) {
                let old = |d: &Deer| d.age_per_mille(&s.config, s.minute) >= 3_000;
                if members(&s, herd).any(|d| d.female && old(d)) {
                    hind_groups += 1;
                    with_stag += i32::from(members(&s, herd).any(|d| !d.female && old(d)));
                }
            }
        }
        if day % 10 == 0 {
            assert_eq!(broken(&s), Vec::<String>::new());
        }
        if day % year == 0 {
            let n = |species| of(&s, species).len() as f64 / km2;
            let (red, roe) = (n(Species::Red), n(Species::Roe));
            println!("seed {seed} year {} red {red:.2} roe {roe:.2}", day / year);
            assert!((1.5..=4.5).contains(&red), "{red} red deer per km²");
            assert!((1.0..=4.8).contains(&roe), "{roe} roe deer per km²");
        }
    }
    let mean = |v: &[usize]| v.iter().sum::<usize>() as f64 / v.len() as f64;
    for species in [Species::Red, Species::Roe] {
        let (warm, cold) = (mean(&summer[&species]), mean(&winter[&species]));
        println!("{species:?} groups of {warm:.1} in summer, {cold:.1} in winter");
        assert!(cold > warm * 1.3, "{species:?} {warm} {cold}");
        for female in [true, false] {
            let all = &ages[&(species, female)];
            let grown: Vec<i64> = all.iter().copied().filter(|a| *a >= 200).collect();
            let two_years = 2 * year * MINUTES_PER_DAY;
            let young: Vec<u32> = born
                .iter()
                .filter(|(_, b)| (b.0, b.1) == (species, female) && s.minute.0 - b.2.0 >= two_years)
                .map(|(id, _)| *id)
                .collect();
            // One that left was alive until then, and nobody knows how long it lives. So each death
            // is a share of those that were still here at that age.
            let end = |id: &u32| died.get(id).or(left.get(id)).map_or(i64::MAX, |age| *age);
            let mut deaths: Vec<i64> = young
                .iter()
                .filter_map(|id| died.get(id))
                .copied()
                .collect();
            deaths.sort_unstable();
            deaths.dedup();
            let mut reached = 1.0;
            for age in deaths.into_iter().filter(|age| *age < 200) {
                let here = young.iter().filter(|id| end(id) >= age).count();
                let dead = young.iter().filter(|id| died.get(id) == Some(&age)).count();
                reached *= 1.0 - dead as f64 / here as f64;
            }
            let part = (reached * 100.0) as i64;
            let mean_age = grown.iter().sum::<i64>() as f64 / grown.len() as f64 / 100.0;
            println!(
                "{species:?} female {female}: {} born, {part}% reached two years, \
                 {} grown deaths at {mean_age:.1} years",
                young.len(),
                grown.len()
            );
            assert!((30..=75).contains(&part), "{part}% reached two years");
            assert!((5.0..=12.5).contains(&mean_age), "{mean_age}");
        }
    }
    println!("red and roe deer: {came:?} came in, {went:?} left");
    assert_eq!(came, s.deer.came, "those seen to come in");
    println!("{with_stag} of {hind_groups} hind groups held by a stag");
    assert!(with_stag * 10 > hind_groups * 4);
}

#[test]
fn numbers_hold_for_ten_years() {
    ten_years(20260813);
}

#[test]
fn numbers_hold_for_ten_years_on_another_valley() {
    ten_years(3);
}
