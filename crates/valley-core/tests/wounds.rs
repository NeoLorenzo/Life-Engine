//! What becomes of a deer that is hit follows from where it was hit.

use crate::shared_land::create_valley;
use valley_core::config::ValleyConfig;
use valley_core::deer::Doing;
use valley_core::engine::{ValleyState, advance_valley};
use valley_core::geometry::distance;
use valley_core::shots::{Missile, Part};
use valley_core::units::{Cm, Minute, PointCm};
use valley_core::wounds::wound;

fn meadow() -> ValleyState {
    let mut cfg = ValleyConfig::flat_land().sized(Cm(300_000));
    cfg.founders = 2;
    create_valley(cfg).expect("create valley")
}

/// A grown deer in company, or a mother with her calf, hit at the start of the run.
fn hit(s: &mut ValleyState, part: Part, with_calf: bool) -> (u32, i64) {
    let cs = s.minute.0 * 6_000 + 2_000;
    let deer = &s.deer;
    let of = |id: u32| deer.list.iter().filter(move |d| d.mother == Some(id));
    let id = deer
        .list
        .iter()
        .find(|d| {
            let calves = of(d.id)
                .filter(|c| c.is_calf(&s.config, s.minute) && c.hides.is_none())
                .count();
            !d.is_calf(&s.config, s.minute) && (calves > 0) == with_calf
        })
        .expect("such a deer")
        .id;
    let from = deer.pose_cs(deer.get(id).unwrap(), cs).point;
    let from = PointCm::new(from.x + Cm(700), from.y);
    wound(s, id, cs, part, 0, Missile::Spear, from);
    (id, cs)
}

fn sound(s: &ValleyState) {
    let faults = s.deer.faults(&s.config, s.minute);
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_deer_hit_in_the_chest_runs_off_and_falls_where_its_way_brought_it() {
    let mut s = meadow();
    let (id, cs) = hit(&mut s, Part::Chest, false);
    sound(&s);
    let deer = s.deer.get(id).expect("it lives yet");
    assert_eq!(
        s.deer.herd_of(id).unwrap().members,
        [id],
        "it leaves the others"
    );
    let dies = deer.wound.expect("a wound").dies.expect("it dies");
    assert!((300..=2_500).contains(&(dies - cs)), "{}", dies - cs);
    let started = s.deer.pose_cs(deer, cs + 50).point;
    let last = s.deer.pose_cs(deer, dies - 1);
    assert_eq!(last.doing, Doing::Running);
    let lies = s.deer.pose_cs(deer, dies + 100);
    assert_eq!(lies.doing, Doing::Dead);
    assert!(distance(last.point, lies.point).0 < 30);
    let ran = distance(started, lies.point).0;
    assert!((800..25_000).contains(&ran), "ran {ran} cm");

    let species = deer.species;
    let start = s.minute.0;
    advance_valley(&mut s, Minute(start + 2));
    sound(&s);
    assert!(s.deer.get(id).is_none());
    assert_eq!(s.deer.killed[species as usize], 1);
    let carcass = &s.carcasses.list[0];
    assert_eq!((carcass.deer, carcass.at), (id, lies.point));
}

#[test]
fn a_deer_hit_in_the_belly_lies_down_alone_and_dies_hours_later() {
    let mut s = meadow();
    let (id, cs) = hit(&mut s, Part::Belly, false);
    let dies = s.deer.get(id).unwrap().wound.unwrap().dies.unwrap();
    let hours = (dies - cs) / 360_000;
    assert!((6..=14).contains(&hours), "{hours}");
    let start = s.minute.0;
    advance_valley(&mut s, Minute(start + 4 * 60));
    sound(&s);
    let deer = s.deer.get(id).expect("it lives yet");
    let lies = s.deer.pose(deer, s.minute.0 * 60);
    assert!(
        matches!(lies.doing, Doing::Lying | Doing::Chewing | Doing::Watching),
        "{lies:?}"
    );
    advance_valley(&mut s, Minute(dies / 6_000 + 1));
    sound(&s);
    assert!(s.deer.get(id).is_none());
    assert_eq!(s.carcasses.list.len(), 1);
}

#[test]
fn a_deer_hit_in_the_leg_lives_and_finds_others_again() {
    let mut s = meadow();
    let (id, _) = hit(&mut s, Part::Leg, false);
    assert_eq!(s.deer.get(id).unwrap().wound.unwrap().dies, None);
    let start = s.minute.0;
    advance_valley(&mut s, Minute(start + 20 * 1_440));
    sound(&s);
    assert_eq!(s.deer.get(id).expect("it lives").wound, None);
    assert!(s.carcasses.list.is_empty());
}

#[test]
fn the_calf_of_a_deer_that_is_killed_goes_on_without_her() {
    let mut s = meadow();
    let (id, _) = hit(&mut s, Part::Chest, true);
    sound(&s);
    let calf = s
        .deer
        .list
        .iter()
        .find(|d| d.mother == Some(id))
        .unwrap()
        .id;
    assert_eq!(s.deer.herd_of(calf), s.deer.herd_of(id));
    let start = s.minute.0;
    advance_valley(&mut s, Minute(start + 2));
    sound(&s);
    assert!(s.deer.get(calf).is_some() && s.deer.get(id).is_none());
}
