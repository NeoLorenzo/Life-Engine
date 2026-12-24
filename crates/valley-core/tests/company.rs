//! People who live alone and see each other come together.

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::{SeasonWindow, ValleyConfig};
use valley_core::engine::{ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache};
use valley_core::food::{FoodKind, FoodLot};
use valley_core::invariants::check_valley_invariants;
use valley_core::tasks::ActionReason;
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, Ml, PerMille, PointCm};

/// Two strangers at hearths 45 m apart one morning, with full stores and nothing else to do.
fn neighbours() -> ValleyState {
    let start = Minute(MINUTES_PER_DAY + 9 * 60);
    let mut cfg = ValleyConfig::flat_land().skilled().sized(Cm(200_000));
    cfg.founders = 2;
    // Whatever they have fits, on the ground as well.
    (cfg.heap_litres, cfg.floor_litres, cfg.crib_litres) = (1_000, 1_000, 1_000);
    // No leaves, bark or nettles, so no beds to make and nothing to tie a floor with.
    let window = |start, end| SeasonWindow {
        start_per_mille: PerMille(start),
        end_per_mille: PerMille(end),
    };
    cfg.leaf_season = window(0, 1);
    cfg.bark_season = window(998, 999);
    cfg.nettle_season = window(999, 1_000);
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = start;
    s.queue = WakeQueue::new();
    let first = s.foragers[0].hearth;
    for id in 0..2 {
        let p = &mut s.foragers[id];
        p.memory.own_knowledge().fill_all();
        p.last_wake_minute = start;
        p.hearth = PointCm::new(Cm(first.x.0 + 4_500 * id as i32), first.y);
        p.position = p.hearth;
        p.store_at = p.hearth;
        s.totals.initial_kcal += i64::from(p.nature.reserve_max_kcal.0 - p.energy_kcal.0);
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.water_deficit_ml = Ml(0);
        p.gear.flakes = 1;
        p.gear.core = s.config.flakes_per_stone - 1;
        s.totals.initial_stones += 1;
        s.totals.cord.stones_flaked += 1;
        p.wood = Kg(40);
        p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(400_000), start)];
        s.totals.initial_kcal += 400_000;
        s.totals.initial_wood += 40;
        s.queue.schedule(WakeEntry::new(
            start,
            WakePhase::Person,
            id as u32,
            WakeKind::End,
        ));
    }
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s.record_events = true;
    s
}

/// How often they walk to each other in eight hours.
fn walks_to_company(s: &mut ValleyState) -> usize {
    let mut walks = 0;
    let mut workspace = ValleyWorkspace::new();
    for _ in 0..8 {
        let next = Minute(s.minute.0 + 60);
        advance_valley_with_cache(s, next, &mut workspace);
        assert_eq!(check_valley_invariants(s), Ok(()));
        walks += s
            .last_interval
            .iter()
            .filter(|e| {
                matches!(e, ValleyEvent::TaskEnd(e) if e.task.reason == ActionReason::SeekingCompany)
            })
            .count();
    }
    walks
}

#[test]
fn whoever_chose_to_live_alone_does_not_go_looking_for_company() {
    let mut s = neighbours();
    for p in &mut s.foragers {
        p.settled = true;
    }
    assert_eq!(walks_to_company(&mut s), 0);
}

#[test]
fn two_who_see_each_other_meet_and_do_not_swap_places() {
    let mut s = neighbours();
    let walks = walks_to_company(&mut s);
    assert!((1..=8).contains(&walks), "{walks} walks to each other");
    assert!(s.foragers[0].memory.met_minute[1] >= 0);
    let camp = s.foragers[0].group_id;
    assert!(camp.is_some() && camp == s.foragers[1].group_id);
}
