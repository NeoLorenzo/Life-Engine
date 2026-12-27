//! People scrape and dry the skins of the hares they trap, soften them by the fire, and sleep on
//! them.

use crate::common::give_shelter;
use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    ValleyState, ValleyWorkspace, advance_valley, advance_valley_with_cache,
};
use valley_core::food::{FoodKind, FoodLot};
use valley_core::invariants::check_valley_invariants;
use valley_core::leaves::Bed;
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute};

/// Founders at home with food for months and plenty of wood, on land with water. `skins` raw ones
/// of hares they have just skinned lie with the first of them.
fn camp(founders: i32, skins: usize) -> ValleyState {
    let start = Minute(12 * MINUTES_PER_DAY + 17 * 60);
    let mut cfg = ValleyConfig::default().skilled().sized(Cm(300_000));
    cfg.founders = founders;
    // Whatever they have fits, on the ground as well.
    (cfg.heap_litres, cfg.floor_litres, cfg.crib_litres) = (1_000, 1_000, 1_000);
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = start;
    s.queue = WakeQueue::new();
    let places = &s.layout.places;
    for p in &mut s.foragers {
        p.memory.own_knowledge().fill_all();
        for patch in 0..places.patches.pow(2) {
            p.memory.learn_patch(places, patch);
        }
        p.last_wake_minute = start;
        p.position = p.hearth;
        s.totals.initial_kcal += i64::from(p.nature.reserve_max_kcal.0 - p.energy_kcal.0);
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(400_000), start)];
        s.totals.initial_kcal += 400_000;
        p.wood = Kg(400);
        s.totals.initial_wood += 400;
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
    // As if from hares caught in traps.
    s.foragers[0].skins.fresh = vec![start; skins];
    s.hares.born += skins as i64;
    s.traps.trapped += skins as i64;
    s.traps.skinned += skins as i64;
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

fn days_on(s: &mut ValleyState, days: i64) {
    let mut workspace = ValleyWorkspace::new();
    for _ in 0..days {
        let next = s.minute.0 + MINUTES_PER_DAY;
        advance_valley_with_cache(s, Minute(next), &mut workspace);
        assert_eq!(broken(s), Vec::<String>::new());
    }
}

#[test]
fn a_raw_skin_becomes_soft_bedding() {
    let mut s = camp(1, 3);
    days_on(&mut s, 1);
    let skins = &s.foragers[0].skins;
    assert!(skins.fresh.is_empty(), "scraped on the first evening");
    assert_eq!(skins.drying.len(), 3);
    days_on(&mut s, 6);
    let skins = &s.foragers[0].skins;
    assert!(skins.soft >= 3);
    assert_eq!((skins.fresh.len(), skins.stiff), (0, 0));
    // And those of any hare they have caught since, but for the ones that are not dry yet.
    assert!(skins.drying.iter().all(|skin| skin.dry > s.minute));
    let all = i64::from(skins.soft) + skins.drying.len() as i64;
    assert_eq!(all, s.traps.skinned);
    assert_eq!(s.traps.skins_rotted, 0);
}

#[test]
fn skins_nobody_scrapes_rot() {
    let mut s = camp(1, 3);
    s.foragers[0].alive = false;
    days_on(&mut s, 10);
    assert!(s.foragers[0].skins.fresh.is_empty());
    assert_eq!(s.traps.skins_rotted, 3);
}

#[test]
fn a_bed_of_skins_is_enough() {
    let mut s = camp(1, 5);
    s.foragers[0].skins.soft = s.config.bed_skins;
    s.traps.trapped += i64::from(s.config.bed_skins);
    s.traps.skinned += i64::from(s.config.bed_skins);
    s.hares.born += i64::from(s.config.bed_skins);
    days_on(&mut s, 5);
    // Nobody works on skins that nobody needs.
    assert_eq!(s.traps.skins_rotted, 5);
    assert_eq!(s.foragers[0].skins.soft, s.config.bed_skins);
}

#[test]
fn soft_skins_keep_a_sleeper_warm() {
    let mut evening = camp(1, 0);
    // With a roof already, they do the same whatever their bed.
    give_shelter(&mut evening, 0, 1);
    // No leaves or bracken to be had, so that each keeps the bed they are given.
    evening.config.leaf_kg_per_year = Kg(0);
    evening.config.bracken.clump_kg = Kg(0);
    let left = |soft: i32, leaves: i32| {
        let mut s = evening.clone();
        // Nothing to eat, so that all of the night shows.
        s.foragers[0].store.clear();
        s.totals.initial_kcal -= 400_000;

        s.foragers[0].skins.soft = soft;
        s.foragers[0].bed = Bed {
            at: s.foragers[0].hearth,
            leaves: Kg(leaves),
            bracken: Kg(0),
        };

        // They start rested, and sleep the second night. By seven they have eaten what it cost.
        let morning = Minute(s.minute.0 + MINUTES_PER_DAY + 13 * 60);
        advance_valley(&mut s, morning);
        s.foragers[0].energy_kcal.0
    };
    let full = ValleyConfig::default().bed_skins;
    let (bare, half, whole) = (left(0, 0), left(full / 2, 0), left(full, 0));
    assert!(bare < half && half < whole, "{bare} {half} {whole}");
    // As warm as a full bed of leaves, a kg or so of which is crushed by then.
    let leaves = left(0, ValleyConfig::default().bed_leaves.0);
    assert!(leaves <= whole && whole - leaves < 20, "{leaves} {whole}");
}
