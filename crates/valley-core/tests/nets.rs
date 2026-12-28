//! Baskets, nets and nooses at the water's edge catch what is in that water and no more. People
//! make them, set them, come back to them, and learn from what they find.

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cord::Job;
use valley_core::engine::{FishMemory, ValleyEvent, ValleyState, advance_valley};
use valley_core::food::{FoodKind, FoodLot};
use valley_core::forager::decide_task;
use valley_core::geometry::distance;
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::{How, Skill, learn};
use valley_core::nets::{SetKind, SetNews, Spot, WaterSet};
use valley_core::tasks::ActionReason;
use valley_core::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PointCm};

/// Founders with full stomachs and food for weeks, who know the land, from a morning in summer.
fn camp(founders: i32) -> ValleyState {
    let start = Minute(5 * MINUTES_PER_DAY + 8 * 60);
    let mut cfg = ValleyConfig::default().skilled().sized(Cm(300_000));
    cfg.founders = founders;
    // Whatever they have fits.
    (cfg.heap_litres, cfg.floor_litres, cfg.crib_litres) = (1_000, 1_000, 1_000);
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
        p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(200_000), start)];
        fed += 200_000;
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

/// The same land with nobody in it.
fn empty() -> ValleyState {
    let mut s = camp(2);
    for p in &mut s.foragers {
        p.alive = false;
    }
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

/// The water with the most fish, and dry ground at its edge.
fn lake(s: &ValleyState) -> (i32, PointCm) {
    let hearth = s.foragers[0].hearth;
    let body = s.fish.iter().max_by_key(|w| w.capacity).expect("a lake");
    let banks = s.nav.access_banks.iter();
    let bank = banks
        .filter(|b| b.body_id == body.body_id)
        .min_by_key(|b| distance(b.point, hearth))
        .expect("a bank");
    (body.body_id, bank.point)
}

fn put(s: &mut ValleyState, kind: SetKind, m2: i32, at: PointCm, body_id: i32) -> u32 {
    let id = s.sets.next_id;
    s.sets.next_id += 1;
    s.sets.list.push(WaterSet {
        id,
        owner: 0,
        maker: 0,
        kind,
        at,
        body_id,
        checked: s.minute,
        m2,
        worn: 0,
        holds: Vec::new(),
    });
    s.sets.made[kind as usize] += i64::from(m2);
    let tied = m2 * kind.job().needs(&s.config).tied().0;
    of_nettles(s, tied);
    s.totals.cord.cord_tied += i64::from(tied);
    id
}

/// `length` of cord somebody made of nettles that have grown again since.
fn of_nettles(s: &mut ValleyState, length: i32) {
    let stems = i64::from(length / s.config.nettle_cord_cm.0);
    assert_eq!(length % s.config.nettle_cord_cm.0, 0);
    let t = &mut s.totals.cord;
    t.nettles_cut += stems;
    t.nettles_regrown += stems;
    t.fibre_twisted += i64::from(length);
    t.cord_made += i64::from(length);
}

fn days(s: &mut ValleyState, n: i64) {
    let until = Minute(s.minute.0 + n * MINUTES_PER_DAY);
    advance_valley(s, until);
}

fn stock(s: &ValleyState, body: i32) -> i64 {
    s.fish.iter().find(|w| w.body_id == body).unwrap().stock
}

fn know(s: &mut ValleyState, id: usize, skill: Skill) {
    learn(
        s,
        id,
        skill,
        How::Invented,
        None,
        Minute(0),
        &mut Vec::new(),
    );
}

#[test]
fn every_fish_in_a_net_is_one_less_in_the_lake() {
    let mut s = empty();
    let (body, at) = lake(&s);
    s.config.fish_growth_percent_per_year = 0;
    put(&mut s, SetKind::Net, 12, at, body);
    let before = stock(&s, body);
    days(&mut s, 5);
    let caught = s.sets.fish_kcal[SetKind::Net as usize];
    assert!(caught > 0, "nothing in five days");
    assert_eq!(before - stock(&s, body), caught);
    assert_eq!(s.sets.held_kcal() + s.sets.rotted_kcal, caught);
    assert!(s.sets.rotted_kcal > 0, "nobody came for five days");
    // Nobody has it in hand yet.
    assert_eq!(s.totals.gathered_kcal, 0);
}

#[test]
fn a_poor_lake_fills_a_net_slower_and_an_empty_one_never() {
    let catch = |share: i64| {
        let mut s = empty();
        let (body, at) = lake(&s);
        let water = s.fish.iter_mut().find(|w| w.body_id == body).unwrap();
        let gone = water.stock - water.capacity * share / 100;
        water.stock -= gone;
        s.fish_kcal -= gone;
        s.config.fish_growth_percent_per_year = 0;
        s.config.nets.net_lasts_days = 100_000;
        put(&mut s, SetKind::Net, 12, at, body);
        days(&mut s, 40);
        s.sets.fish_kcal[SetKind::Net as usize]
    };
    let (full, poor, none) = (catch(100), catch(30), catch(0));
    assert!(poor * 5 < full * 3 && poor > 0, "{poor} against {full}");
    assert_eq!(none, 0);
}

/// Nothing holds the fish back from nets: enough of them take fish faster than they breed.
#[test]
fn many_nets_fish_a_lake_down() {
    let mut s = empty();
    let (body, at) = lake(&s);
    s.config.nets.net_lasts_days = 100_000;
    let full = stock(&s, body);
    let a_day = i64::from(s.config.nets.net_grams_per_m2_day * 12)
        * i64::from(s.config.fish_kcal_per_kg.0)
        / 1_000;
    // As many as would take twice what the lake holds in a year if it stayed full.
    let nets = 2 * full / (a_day * i64::from(s.config.days_per_year)) + 1;
    for _ in 0..nets {
        put(&mut s, SetKind::Net, 12, at, body);
    }
    days(&mut s, 45);
    let half_year = stock(&s, body) * 100 / full;
    days(&mut s, 45);
    let year = stock(&s, body) * 100 / full;
    assert!(year < half_year && year < 40, "{half_year}%, then {year}%");
    assert_eq!(broken(&s), Vec::<String>::new());
}

#[test]
fn a_basket_keeps_fish_alive_and_holds_only_so_many() {
    let mut s = empty();
    let (body, at) = lake(&s);
    put(&mut s, SetKind::Basket, 1, at, body);
    days(&mut s, 30);
    let held = s.sets.held_kcal();
    let most = i64::from(s.config.nets.basket_holds.0);
    assert!(held > most / 2 && held <= most, "{held} of {most}");
    assert_eq!(s.sets.rotted_kcal, 0);
}

#[test]
fn a_net_tears_away_a_piece_at_a_time_and_its_cord_is_gone() {
    let mut s = empty();
    let (body, at) = lake(&s);
    s.config.nets.net_lasts_days = 12;
    put(&mut s, SetKind::Net, 12, at, body);
    let gone = s.totals.cord.ties_gone;
    days(&mut s, 4);
    let left = s.sets.list[0].m2;
    assert!((8..=9).contains(&left), "{left} square metres left");
    let each = i64::from(Job::NetPiece.needs(&s.config).tied().0);
    assert_eq!(s.totals.cord.ties_gone - gone, i64::from(12 - left) * each);
    days(&mut s, 60);
    assert!(s.sets.list.is_empty());
}

#[test]
fn nooses_catch_ducks_that_live_there_and_nothing_else() {
    let mut s = empty();
    s.config.nets.noose_catch_per_day.0 = 1_000;
    let stretch = s.ducks.land.stretches[0].clone();
    put(&mut s, SetKind::Nooses, 1, stretch.bank, stretch.body_id);
    let (body, _) = lake(&s);
    let fish = stock(&s, body);
    let before = s.ducks.list.len() as i64;
    let mut there = 0;
    for _ in 0..4 {
        days(&mut s, 1);
        assert_eq!(broken(&s), Vec::<String>::new());
        there = there.max(s.sets.ducks);
    }
    assert!((1..=2).contains(&there), "{there} of the pair caught");
    assert!(before - s.ducks.list.len() as i64 >= there);
    assert!(stock(&s, body) >= fish);
}

/// Someone with cord for `m2` of net who knows how, and a spot where they have caught fish.
fn fisher(skill: Skill, cord: i32) -> ValleyState {
    let mut s = camp(2);
    let (body_id, at) = lake(&s);
    know(&mut s, 0, skill);
    let water = s.fish.iter().find(|w| w.body_id == body_id).unwrap();
    let memory = FishMemory {
        stock: water.stock as i32,
        capacity: water.capacity as i32,
        minute: s.minute,
    };
    let minute = s.minute;
    let p = &mut s.foragers[0];
    p.fish_memory.insert(body_id, memory);
    p.setting.spots = vec![Spot {
        at,
        body_id,
        ducks: false,
        minute,
    }];
    p.gear.cord.0 += cord;
    p.gear.flakes += 4;
    p.gear.core = s.config.flakes_per_stone - 4;
    s.totals.initial_stones += 1;
    s.totals.cord.stones_flaked += 1;
    of_nettles(&mut s, cord);
    s.record_events = true;
    s
}

/// What the first person had news of, day by day, for as long as it takes `enough`.
fn news(s: &mut ValleyState, most_days: i64, enough: impl Fn(&[SetNews]) -> bool) -> Vec<SetNews> {
    let mut news = Vec::new();
    for _ in 0..24 * most_days {
        let next = Minute(s.minute.0 + 60);
        advance_valley(s, next);
        assert_eq!(broken(s), Vec::<String>::new());
        news.extend(s.last_interval.iter().filter_map(|e| match e {
            ValleyEvent::Set(e) if e.forager_id == 0 => Some(e.news),
            _ => None,
        }));
        if enough(&news) {
            break;
        }
    }
    news
}

#[test]
fn someone_weaves_a_basket_sets_it_and_comes_back_for_the_fish() {
    let mut s = fisher(Skill::Baskets, 0);
    let basket = SetKind::Basket;
    let fetched = |n: &[SetNews]| {
        n.iter()
            .any(|n| matches!(n, SetNews::Emptied { kcal, .. } if *kcal > 0))
    };
    let news = news(&mut s, 14, fetched);
    let made = news.iter().position(|&n| n == SetNews::Made(basket));
    let set = news.iter().position(|&n| n == SetNews::Set(basket));
    assert!(made.is_some() && made < set, "{news:?}");
    assert!(fetched(&news), "{news:?}");
    assert!(s.totals.gathered_kcal > 0);
}

#[test]
fn someone_with_cord_to_spare_knots_a_net_and_sets_it() {
    let cord = 7 * ValleyConfig::default().nets.net_cord.0;
    let mut s = fisher(Skill::Nets, cord);
    let set = |n: &[SetNews]| n.contains(&SetNews::Set(SetKind::Net));
    let news = news(&mut s, 25, set);
    assert!(set(&news), "{news:?}");
    let pieces = news.iter().filter(|&&n| n == SetNews::Made(SetKind::Net));
    assert!(pieces.count() >= 6);
}

#[test]
fn a_net_and_a_basket_in_one_place_are_each_emptied_once_a_day() {
    let mut s = fisher(Skill::Baskets, 0);
    know(&mut s, 0, Skill::Nets);
    let (body, at) = lake(&s);
    put(&mut s, SetKind::Net, 12, at, body);
    put(&mut s, SetKind::Basket, 1, at, body);
    let both = |n: &[SetNews]| {
        let of = |kind| {
            n.iter()
                .any(|n| matches!(n, SetNews::Emptied { kind: k, .. } if *k == kind))
        };
        of(SetKind::Net) && of(SetKind::Basket)
    };
    let mut seen = news(&mut s, 5, both);
    assert!(both(&seen), "{seen:?}");
    seen.extend(news(&mut s, 2, |_| false));
    let emptied = seen
        .iter()
        .filter(|n| matches!(n, SetNews::Emptied { .. }))
        .count();
    assert!(emptied <= 2 * 7, "{emptied} times in at most seven days");
}

#[test]
fn whoever_passes_a_net_learns_how_it_works() {
    let mut s = camp(2);
    let (body, at) = lake(&s);
    put(&mut s, SetKind::Net, 6, at, body);
    // The rule for learning by looking asks for some repetition.
    let way = [(at, 0), (PointCm::new(Cm(at.x.0 + 500), at.y), 10_000)];
    let mut events = Vec::new();
    let minute = s.minute;
    valley_core::nets::notice_sets(&mut s, 1, minute, &way, &mut events);
    assert!(s.foragers[1].knows(Skill::Nets));
    let how = s.foragers[1].lore.learned(Skill::Nets).expect("knows");
    assert_eq!((how.how, how.from), (How::Seen, Some(0)));
}

/// A net shows how it is knotted whoever has it now: they have it from its maker, not from an heir who
/// cannot make one.
#[test]
fn whoever_passes_an_inherited_net_learns_from_its_maker() {
    let mut s = camp(3);
    let (body, at) = lake(&s);
    know(&mut s, 0, Skill::Nets);
    put(&mut s, SetKind::Net, 6, at, body);
    s.sets.list[0].owner = 2;
    assert!(!s.foragers[2].knows(Skill::Nets));
    let way = [(at, 0), (PointCm::new(Cm(at.x.0 + 500), at.y), 10_000)];
    let minute = s.minute;
    valley_core::nets::notice_sets(&mut s, 1, minute, &way, &mut Vec::new());
    let how = s.foragers[1].lore.learned(Skill::Nets).expect("knows");
    assert_eq!(how.from, Some(0));
}

#[test]
fn what_a_net_brings_tells_its_owner_the_lake_is_poor() {
    let mut s = fisher(Skill::Nets, 0);
    let (body, at) = lake(&s);
    put(&mut s, SetKind::Net, 12, at, body);
    let water = s.fish.iter_mut().find(|w| w.body_id == body).unwrap();
    let gone = water.stock - water.capacity / 5;
    water.stock -= gone;
    s.fish_kcal -= gone;
    s.totals.initial_kcal -= gone;
    let emptied = |n: &[SetNews]| n.iter().any(|n| matches!(n, SetNews::Emptied { .. }));
    let news = news(&mut s, 10, emptied);
    assert!(emptied(&news), "{news:?}");
    let seen = s.foragers[0].fish_memory[&body];
    assert!(i64::from(seen.stock) * 3 < i64::from(seen.capacity));
}

/// Freezes the lake `body` over, and lets the first person see it.
fn freeze(s: &mut ValleyState, body: i32) {
    let mut lakes = s.sky.lakes.iter_mut();
    let lake = lakes.find(|l| l.body_id == body).expect("a lake");
    lake.ice_squared = 100 * 100;
    s.foragers[0].frozen_lakes.insert(body, s.minute);
}

#[test]
fn nothing_gets_into_a_net_under_ice() {
    let mut s = empty();
    let (body, at) = lake(&s);
    put(&mut s, SetKind::Net, 12, at, body);
    freeze(&mut s, body);
    days(&mut s, 20);
    assert_eq!(s.sets.fish_kcal[SetKind::Net as usize], 0);
}

/// Whoever saw the lake frozen leaves what stands in it, and sets nothing there.
#[test]
fn nobody_goes_to_nets_in_a_lake_they_take_to_be_frozen() {
    let at_the_shore = |frozen: bool| {
        let mut s = fisher(Skill::Nets, 0);
        // Broad daylight.
        s.minute = Minute(s.minute.0 + 4 * 60);
        let (body, at) = lake(&s);
        s.foragers[0].position = at;
        s.foragers[0].setting.ready[SetKind::Net as usize] = 12;
        if frozen {
            freeze(&mut s, body);
        }
        let setting = decide_task(&s.local_view_of(0, s.minute)).reason;
        put(&mut s, SetKind::Net, 12, at, body);
        s.sets.list[0].checked = Minute(s.minute.0 - 2 * MINUTES_PER_DAY);
        let emptying = decide_task(&s.local_view_of(0, s.minute)).reason;
        (setting, emptying)
    };
    let net = SetKind::Net;
    let open = (ActionReason::Setting(net), ActionReason::Emptying(net));
    assert_eq!(at_the_shore(false), open);
    let (setting, emptying) = at_the_shore(true);
    assert!(setting != open.0 && emptying != open.1);
}
