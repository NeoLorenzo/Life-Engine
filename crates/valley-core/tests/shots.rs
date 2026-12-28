//! Spears and arrows fly for as long as their speed says, and hit what is there when they come.

use crate::shared_land::create_valley;
use valley_core::config::ValleyConfig;
use valley_core::deer::{Doing, Species};
use valley_core::engine::ValleyState;
use valley_core::geometry::distance;
use valley_core::hares::Doing as HareDoing;
use valley_core::rng::{RngStream, StreamKind};
use valley_core::shots::{Mark, Missile, Release, Shot, Struck, settle};
use valley_core::units::{Cm, Minute, PointCm};

/// Dry flat land 3 km across, with one couple of founders.
fn meadow() -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().sized(Cm(300_000));
    cfg.founders = 2;
    create_valley(cfg).expect("create valley")
}

/// A second at which a grown deer of `species` stands on its ground, and its number in the list.
fn standing(s: &ValleyState, species: Species) -> (i64, usize) {
    let from = s.minute.0 * 60 + 3_600;
    (from..from + 40_000)
        .step_by(30)
        .find_map(|second| {
            let still = |d: &valley_core::deer::Deer| {
                let now = |t| s.deer.pose(d, second + t);
                d.species == species
                    && d.age_per_mille(&s.config, s.minute) > 2_500
                    && matches!(now(0).doing, Doing::Standing | Doing::Feeding)
                    && (0..4).all(|t| now(t).point == now(0).point)
            };
            let i = s.deer.list.iter().position(still)?;
            Some((second, i))
        })
        .expect("a deer that stands")
}

/// A place `cm` to the side of a deer at a second, so that its flank is towards it.
fn beside(s: &ValleyState, deer: usize, second: i64, cm: i64) -> PointCm {
    let pose = s.deer.pose(&s.deer.list[deer], second);
    let (fx, fy) = (i64::from(pose.facing.0), i64::from(pose.facing.1));
    let long = (fx * fx + fy * fy).isqrt().max(1);
    PointCm::new(
        Cm(pose.point.x.0 - (fy * cm / long) as i32),
        Cm(pose.point.y.0 + (fx * cm / long) as i32),
    )
}

fn throw(s: &ValleyState, missile: Missile, from: PointCm, cs: i64, mark: Mark, n: u32) -> Shot {
    let mut s = s.clone();
    s.config.seed = n + 1;
    let release = Release {
        who: 0,
        cs,
        missile,
        from,
        mark,
        off: missile.off(100_000),
    };
    settle(&mut s, &release)
}

#[test]
fn a_spear_takes_its_distance_over_its_speed_to_land() {
    let s = meadow();
    let (second, deer) = standing(&s, Species::Red);
    let from = beside(&s, deer, second, 800);
    let mark = Mark::Deer(s.deer.list[deer].id);
    for (missile, speed) in [(Missile::Spear, 1_600), (Missile::Arrow, 3_500)] {
        let shot = throw(&s, missile, from, second * 100 + 37, mark, 1);
        assert_eq!(shot.cs, second * 100 + 37);
        let far = i64::from(distance(shot.from, shot.to).0);
        let takes = far * 100 / speed;
        assert!((shot.lands - shot.cs - takes).abs() <= 1, "{shot:?}");
        // The arc ends where the shot does.
        assert!(
            (shot.up_at(shot.lands) - shot.end_up).abs() <= 8,
            "{shot:?}"
        );
        assert_eq!(shot.up_at(shot.cs), shot.up);
    }
}

#[test]
fn a_hit_is_where_the_animal_is_when_the_spear_comes() {
    let s = meadow();
    let (second, deer) = standing(&s, Species::Red);
    let from = beside(&s, deer, second, 700);
    let id = s.deer.list[deer].id;
    let mut hits = 0;
    for n in 0..60 {
        let mut after = s.clone();
        after.config.seed = n + 1;
        let release = Release {
            who: 0,
            cs: second * 100 + 50,
            missile: Missile::Spear,
            from,
            mark: Mark::Deer(id),
            off: Missile::Spear.off(100_000),
        };
        let shot = settle(&mut after, &release);
        if let Struck::Animal { mark, .. } = shot.hit
            && mark == Mark::Deer(id)
        {
            hits += 1;
            let there = after.deer.pose_cs(after.deer.get(id).unwrap(), shot.lands);
            assert!(distance(there.point, shot.to).0 < 110, "{shot:?} {there:?}");
        }
    }
    assert!((25..60).contains(&hits), "{hits} of 60 throws hit from 7 m");
}

#[test]
fn a_deer_that_sees_the_throw_is_already_running_when_the_spear_lands() {
    let s = meadow();
    let (second, deer) = standing(&s, Species::Roe);
    let from = beside(&s, deer, second, 1_200);
    let id = s.deer.list[deer].id;
    let was = s.deer.pose(&s.deer.list[deer], second).point;
    let mut moved = 0;
    for n in 0..40 {
        let mut after = s.clone();
        after.config.seed = n + 1;
        let cs = second * 100 + 20;
        let release = Release {
            who: 0,
            cs,
            missile: Missile::Spear,
            from,
            mark: Mark::Deer(id),
            off: Missile::Spear.off(0),
        };
        let shot = settle(&mut after, &release);
        let deer = after.deer.get(id).unwrap();
        // It cannot move before it has had time to take the throw in.
        assert_eq!(after.deer.pose_cs(deer, cs + 5).point, was);
        let gone = distance(after.deer.pose_cs(deer, shot.lands).point, was).0;
        // No further than 8 m/s of speed gained each second takes it after 15 hundredths.
        let runs = i64::from(shot.lands - cs > 15) * (shot.lands - cs - 15);
        assert!(
            i64::from(gone) <= runs * runs / 25 + 3,
            "{gone} cm in {runs} cs"
        );
        moved += i32::from(gone > 15);
        // It gathers speed: no deer is at a gallop at once.
        let mut last = after.deer.pose_cs(deer, cs).point;
        for t in 1..150 {
            let now = after.deer.pose_cs(deer, cs + t).point;
            assert!(
                distance(last, now).0 <= 16,
                "{} cm in a hundredth",
                distance(last, now).0
            );
            last = now;
        }
    }
    assert!((26..40).contains(&moved), "{moved} of 40 moved");
}

/// Hits in 400 throws at a thing of a size that stands still, by somebody of so much practice.
fn at_a_board(missile: Missile, practice: i64, far: i64, wide: i64, high: i64) -> i64 {
    (0..400)
        .filter(|&n| {
            let kind = StreamKind::Shot {
                cs: 0,
                forager_id: 0,
            };
            let mut rng = RngStream::for_substream(n + 1, kind);
            let (side, up) = missile.miss(missile.off(practice), far, &mut rng);
            side.abs() * 2 <= wide && up.abs() * 2 <= high
        })
        .count() as i64
        / 4
}

#[test]
fn trained_throwers_hit_a_bale_about_as_often_as_in_the_trial() {
    // Milks 2019: a bale 105 cm wide and 55 cm high, hit 58, 25, 25, 17 and 0% of the time at 5,
    // 10, 15, 20 and 25 m, in 12 to 36 throws each.
    let hits = |far| at_a_board(Missile::Spear, 150, far, 105, 55);
    assert!((44..=72).contains(&hits(500)), "{}% at 5 m", hits(500));
    assert!((14..=34).contains(&hits(1_000)), "{}% at 10 m", hits(1_000));
    assert!((5..=25).contains(&hits(1_500)), "{}% at 15 m", hits(1_500));
    assert!(hits(2_500) <= 8, "{}% at 25 m", hits(2_500));
}

#[test]
fn arrows_without_feathers_are_good_to_ten_metres_and_poor_beyond() {
    // Trials with unfletched hazel arrows: good to 10 m, poor at 15 m, no use past 20 m. Taken,
    // for a lifelong archer, as 60, 20 and 5% on a circle 24 cm across, which is as large as a
    // square of 21 cm.
    let hits = |practice, far| at_a_board(Missile::Arrow, practice, far, 21, 21);
    for far in [500, 1_000, 1_500, 2_000, 2_500] {
        let bale = |missile, practice| at_a_board(missile, practice, far, 105, 55);
        println!(
            "{} m: arrow at a chest, by a lifelong archer {}% (untried {}%); at the bale of the trial, spear {}% \
             ({}% untried), arrow {}%",
            far / 100,
            hits(10_000, far),
            hits(0, far),
            bale(Missile::Spear, 150),
            bale(Missile::Spear, 0),
            bale(Missile::Arrow, 1_000),
        );
    }
    let skilled = [1_000, 1_500, 2_000].map(|far| hits(10_000, far));
    assert!((45..=75).contains(&skilled[0]), "{skilled:?}");
    assert!((10..=32).contains(&skilled[1]), "{skilled:?}");
    assert!(skilled[2] <= 12, "{skilled:?}");
}

#[test]
fn practice_and_a_bow_make_for_a_better_aim() {
    let spear = |practice| at_a_board(Missile::Spear, practice, 1_000, 60, 50);
    let arrow = |practice| at_a_board(Missile::Arrow, practice, 1_000, 60, 50);
    assert!(
        spear(0) + 10 < spear(2_000),
        "{} {}",
        spear(0),
        spear(2_000)
    );
    assert!(
        arrow(0) + 10 < arrow(2_000),
        "{} {}",
        arrow(0),
        arrow(2_000)
    );
    assert!(spear(2_000) + 15 < arrow(2_000));
}

#[test]
fn a_tree_in_the_way_stops_a_spear() {
    let s = create_valley(ValleyConfig::default()).expect("create valley");
    let places = &s.layout.places;
    let stand = (0..places.kind.len())
        .find(|&i| places.kind[i] == valley_core::view::PlaceKind::WoodStand)
        .unwrap();
    let tree = places.plant_point(places.plants(stand).start);
    let from = PointCm::new(Cm(tree.x.0 - 400), tree.y);
    let mark = Mark::Place(PointCm::new(Cm(tree.x.0 + 600), tree.y));
    let mut stopped = 0;
    for n in 0..60 {
        let shot = throw(&s, Missile::Spear, from, 60_000, mark, n);
        if let Struck::Tree { at } = shot.hit {
            assert!(distance(shot.to, at).0 <= 45, "{shot:?}");
            stopped += 1;
        } else {
            assert_eq!(shot.hit, Struck::Ground);
        }
    }
    assert!(stopped > 5, "{stopped} of 60 stopped");
}

#[test]
fn a_hare_leaves_its_form_at_the_moment_it_hears_the_throw() {
    let s = meadow();
    let noon = Minute(s.minute.0 + 1_440 + 720 - s.minute.0.rem_euclid(1_440)).0 * 60;
    let i = (0..s.hares.list.len())
        .find(|&i| s.hares.pose(&s.config, &s.hares.list[i], noon).doing == HareDoing::Resting)
        .unwrap();
    let id = s.hares.list[i].id;
    let lies = s.hares.pose(&s.config, &s.hares.list[i], noon).point;
    let from = PointCm::new(Cm(lies.x.0 + 700), lies.y);
    let (mut hits, mut ran) = (0, 0);
    for n in 0..80 {
        let mut after = s.clone();
        after.config.seed = n + 1;
        let release = Release {
            who: 0,
            cs: noon * 100 + 73,
            missile: Missile::Spear,
            from,
            mark: Mark::Hare(id),
            off: Missile::Spear.off(500),
        };
        let shot = settle(&mut after, &release);
        hits +=
            i32::from(matches!(shot.hit, Struck::Animal { mark: Mark::Hare(h), .. } if h == id));
        let hare = after.hares.list.iter().find(|h| h.id == id).unwrap();
        let at = |cs| after.hares.pose_cs(&after.config, hare, cs).point;
        assert_eq!(at(release.cs + 5), lies);
        ran += i32::from(distance(at(release.cs + 300), lies).0 > 1_000);
    }
    assert!((60..80).contains(&ran), "{ran} of 80 ran");
    assert!((1..=16).contains(&hits), "{hits} of 80 hares hit from 7 m");
}
