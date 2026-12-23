//! A store has a size, and people who want to keep more build it bigger.

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::cooking::{Building, Structure};
use valley_core::cord::tied_cm;
use valley_core::engine::{Forager, ValleyState, step_valley};
use valley_core::food::{FoodKind, FoodLot, carried_kcal};
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::{Lore, Skill, SkillSet};
use valley_core::store_tiers::{StoreTier, room_kcal, store_ml};
use valley_core::stores::store_kcal;
use valley_core::units::{Cm, Kcal, Kg, Minute, PerMille, PointCm};

const MORNING: i64 = 200 * 1_440 + 600;

/// Well-fed grown-ups at home in the morning, each at a hearth of their own.
fn camp(people: i32, idea: i32) -> ValleyState {
    settled(people, idea, people < 2)
}

fn settled(people: i32, idea: i32, scattered: bool) -> ValleyState {
    let mut cfg = ValleyConfig::flat_land();
    cfg.founders = people;
    cfg.scattered = scattered;
    cfg.death_per_million_by_age = [0; 111];
    // They have what a floor is made with, and the floor still to think of.
    cfg.founder_skills = SkillSet::of(&[Skill::Fire, Skill::Flakes, Skill::Bark, Skill::Cord]);
    for rule in &mut cfg.skill_rules {
        rule.idea_per_million = 0;
    }
    for skill in [Skill::Floor, Skill::Crib] {
        cfg.skill_rules[skill as usize].idea_per_million = idea * 1_000;
    }
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(MORNING);
    s.queue = WakeQueue::new();
    for id in 0..s.foragers.len() {
        let p = &mut s.foragers[id];
        p.memory.own_knowledge().fill_all();
        p.last_wake_minute = Minute(MORNING);
        p.position = p.hearth;
        p.energy_kcal = p.nature.reserve_max_kcal;
        p.gear.flakes = 8;
        p.gear.cord = Cm(2_000);
        s.queue.schedule(WakeEntry::new(
            Minute(MORNING),
            WakePhase::Person,
            id as u32,
            WakeKind::End,
        ));
    }
    s.queue.schedule(WakeEntry::new(
        Minute(MORNING + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s
}

fn knows(p: &Forager) -> (bool, bool) {
    (p.knows(Skill::Floor), p.knows(Skill::Crib))
}

fn teach(p: &mut Forager, skills: &[Skill]) {
    let known = p.lore.known_set();
    let known = skills.iter().fold(known, |set, &skill| set.with(skill));
    p.lore = Lore::arriving_with(known, Minute(MORNING));
}

fn nuts(kcal: i32) -> Vec<FoodLot> {
    vec![FoodLot::new(FoodKind::Nuts, Kcal(kcal), Minute(MORNING))]
}

fn stands(s: &mut ValleyState, id: usize, tier: StoreTier) {
    let p = &mut s.foragers[id];
    p.larder.at = p.hearth;
    p.larder.tier = tier;
}

/// Writes what the test has handed out into the books.
fn open_the_books(s: &mut ValleyState) {
    let people = &s.foragers;
    let held = |p: &Forager| {
        i64::from(p.energy_kcal.0)
            + carried_kcal(&p.carried)
            + store_kcal(&p.store)
            + p.larder.hanging_kcal()
    };
    let bushes: i64 = s.stocks.food_stock.iter().map(|&v| i64::from(v)).sum();
    s.totals.initial_kcal = bushes + s.fish_kcal + people.iter().map(held).sum::<i64>();
    let place: i64 = s.stocks.wood_stock.iter().map(|&v| i64::from(v)).sum();
    let wood: i64 = people.iter().map(|p| i64::from(p.wood.0)).sum();
    s.totals.initial_wood = place + wood + valley_core::cooking::built_wood(s);
    let n = people.len() as i64;
    if s.totals.cord.stones_flaked == 0 {
        s.totals.initial_stones += n;
        s.totals.cord.stones_flaked = n;
    }
    let tied = tied_cm(s);
    s.totals.cord.bark_cut = tied;
    s.totals.cord.bark_regrown = tied;
    s.totals.cord.strips_tied = tied;
}

fn faults(s: &ValleyState) -> Vec<String> {
    let all = check_valley_invariants(s).err().into_iter().flatten();
    all.map(|v| v.message)
        // The fixture hands out cord nobody twisted and makes someone sure to think of things.
        .filter(|m| !m.contains("cord"))
        .filter(|m| !m.contains("openness_invent") && !m.contains("grown body"))
        .collect()
}

fn after(s: &ValleyState, minutes: i64) -> ValleyState {
    let next = step_valley(s, Minute(MORNING + minutes));
    assert_eq!(faults(&next), [""; 0]);
    next
}

fn size(s: &ValleyState, id: usize) -> i64 {
    s.foragers[id].larder.tier.litres(&s.config) * 1_000
}

#[test]
fn each_tier_holds_more_and_dried_fish_takes_more_room() {
    let c = ValleyConfig::default();
    let tiers = [StoreTier::Heap, StoreTier::Floor, StoreTier::Crib];
    let room = |t: StoreTier, food| room_kcal(&c, t, &[], food);
    for pair in tiers.windows(2) {
        assert_eq!(pair[0].next(), Some(pair[1]));
        assert!(room(pair[0], FoodKind::Nuts) < room(pair[1], FoodKind::Nuts));
        assert!(pair[1].loss(&c) <= pair[0].loss(&c));
    }
    assert_eq!(StoreTier::Crib.next(), None);
    for t in tiers {
        assert!(room(t, FoodKind::DriedFish) < room(t, FoodKind::Nuts));
        // What fits, fits exactly.
        let full = nuts(room(t, FoodKind::Nuts) as i32);
        assert!(store_ml(&c, &full) <= t.litres(&c) * 1_000);
        assert!(room_kcal(&c, t, &full, FoodKind::Nuts) <= 2);
    }
}

#[test]
fn what_does_not_fit_stays_in_their_hands() {
    let mut s = camp(1, 0);
    let c = s.config.clone();
    let fits = room_kcal(&c, StoreTier::Heap, &[], FoodKind::Nuts) as i32;
    s.foragers[0].store = nuts(fits - 1_000);
    s.foragers[0].carried = nuts(4_000);
    open_the_books(&mut s);
    let next = after(&s, 1);
    let p = &next.foragers[0];
    assert!(store_ml(&c, &p.store) <= size(&next, 0));
    assert!((store_kcal(&p.store) - i64::from(fits)).abs() <= 2);
    assert!(carried_kcal(&p.carried) >= 2_990);
}

#[test]
fn dry_fish_stays_on_the_rack_until_there_is_room() {
    let mut s = camp(1, 0);
    let c = s.config.clone();
    let fits = room_kcal(&c, StoreTier::Heap, &[], FoodKind::Nuts) as i32;
    s.foragers[0].store = nuts(fits);
    let p = &mut s.foragers[0];
    p.larder.at = p.hearth;
    p.larder.racks = 1;
    p.larder.hanging = vec![valley_core::drying::Hanging {
        food: FoodKind::Fish,
        kcal: Kcal(3_000),
        dried: i64::MAX / 2,
    }];
    open_the_books(&mut s);
    let next = after(&s, 1);
    assert!(next.foragers[0].larder.hanging_kcal() >= 2_990);
    // With a floor under the same food there is room for it.
    stands(&mut s, 0, StoreTier::Floor);
    open_the_books(&mut s);
    let next = after(&s, 1);
    assert_eq!(next.foragers[0].larder.hanging_kcal(), 0);
    assert_eq!(store_kcal(&next.foragers[0].store), i64::from(fits) + 3_000);
}

#[test]
fn a_store_over_its_size_is_a_fault() {
    let mut s = camp(1, 0);
    let fits = room_kcal(&s.config, StoreTier::Heap, &[], FoodKind::Nuts) as i32;
    s.foragers[0].store = nuts(fits + 5_000);
    open_the_books(&mut s);
    assert_eq!(faults(&s).len(), 1);
    stands(&mut s, 0, StoreTier::Floor);
    open_the_books(&mut s);
    assert_eq!(faults(&s), [""; 0]);
}

/// Someone at home whose store of `tier` is full, with plenty of sticks, two days later.
fn two_days_with_a_full(tier: StoreTier, floor: bool, crib: bool) -> ValleyState {
    let mut s = camp(1, 0);
    stands(&mut s, 0, tier);
    let fits = room_kcal(&s.config, tier, &[], FoodKind::Nuts) as i32;
    let p = &mut s.foragers[0];
    p.store = nuts(fits);
    p.wood = Kg(80);
    p.stacked = Kg(80);
    for (skill, known) in [(Skill::Floor, floor), (Skill::Crib, crib)] {
        if known {
            teach(p, &[skill]);
        }
    }
    open_the_books(&mut s);
    after(&s, 2 * 1_440)
}

#[test]
fn whoever_knows_how_builds_a_full_store_bigger() {
    let tier = |s: &ValleyState| s.foragers[0].larder.tier;
    use StoreTier::{Crib, Floor, Heap};
    assert_eq!(tier(&two_days_with_a_full(Heap, false, false)), Heap);
    assert_eq!(tier(&two_days_with_a_full(Floor, true, false)), Floor);
    // A crib stands on a floor.
    assert_eq!(tier(&two_days_with_a_full(Heap, false, true)), Heap);
    assert_eq!(tier(&two_days_with_a_full(Heap, true, false)), Floor);
    let end = two_days_with_a_full(Floor, true, true);
    assert_eq!(tier(&end), Crib);
    let c = &end.config;
    let sticks = i64::from(c.floor_wood.0 + c.crib_wood.0);
    assert_eq!(end.foragers[0].larder.wood(c), sticks);
}

#[test]
fn nobody_builds_walls_round_a_floor_with_room_on_it() {
    let mut s = camp(1, 0);
    stands(&mut s, 0, StoreTier::Floor);
    let p = &mut s.foragers[0];
    p.store = nuts(20_000);
    p.wood = Kg(80);
    p.stacked = Kg(80);
    teach(p, &[Skill::Floor, Skill::Crib]);
    open_the_books(&mut s);
    let next = after(&s, 600);
    assert_eq!(next.foragers[0].larder.tier, StoreTier::Floor);
    assert!(next.foragers[0].building.is_none());
}

#[test]
fn nobody_knows_at_first_and_need_gives_the_idea() {
    let s = create_valley(ValleyConfig::default()).expect("valley");
    assert!(s.foragers.iter().all(|p| knows(p) == (false, false)));

    // Sure to think of it, once there is a reason to.
    let night = |tier: Option<StoreTier>| {
        let mut s = camp(1, 1_000);
        s.foragers[0].nature.openness_invent = PerMille(1_000);
        if let Some(tier) = tier {
            stands(&mut s, 0, tier);
            let fits = room_kcal(&s.config, tier, &[], FoodKind::Nuts) as i32;
            s.foragers[0].store = nuts(fits);
            if tier == StoreTier::Floor {
                teach(&mut s.foragers[0], &[Skill::Floor]);
            }
        }
        open_the_books(&mut s);
        let next = after(&s, 1_440 - 600 + 1);
        knows(&next.foragers[0])
    };
    assert_eq!(night(None), (false, false));
    assert_eq!(night(Some(StoreTier::Heap)), (true, false));
    assert_eq!(night(Some(StoreTier::Floor)), (true, true));
}

#[test]
fn whoever_comes_to_a_hearth_with_a_floor_knows_floors() {
    let mut s = camp(3, 0);
    stands(&mut s, 0, StoreTier::Crib);
    teach(&mut s.foragers[0], &[Skill::Floor, Skill::Crib]);
    let hearth = s.foragers[0].hearth;
    s.foragers[1].hearth = hearth;
    s.foragers[1].position = hearth;
    let away = PointCm::new(Cm(hearth.x.0 + 20_000), hearth.y);
    s.foragers[2].hearth = away;
    s.foragers[2].position = away;
    open_the_books(&mut s);
    let next = after(&s, 1);
    assert_eq!(knows(&next.foragers[1]), (true, true));
    assert_eq!(knows(&next.foragers[2]), (false, false));
    let from = next.foragers[1].lore.learned(Skill::Crib).unwrap().from;
    assert_eq!(from, Some(0));
}

#[test]
fn the_bigger_of_two_stores_stands_when_a_couple_joins() {
    let mut s = camp(2, 0);
    s.foragers[0].partner_id = Some(1);
    s.foragers[1].partner_id = Some(0);
    let hearth = s.foragers[0].hearth;
    s.foragers[1].hearth = hearth;
    s.foragers[1].position = hearth;
    stands(&mut s, 0, StoreTier::Floor);
    stands(&mut s, 1, StoreTier::Crib);
    for id in [0, 1] {
        s.foragers[id].store = nuts(50_000);
    }
    open_the_books(&mut s);
    let next = after(&s, 1);
    let tiers: Vec<StoreTier> = next.foragers.iter().map(|p| p.larder.tier).collect();
    assert!(tiers.contains(&StoreTier::Crib) && tiers.contains(&StoreTier::Heap));
    let left = next.totals.left_wood - s.totals.left_wood;
    assert_eq!(left, i64::from(s.config.floor_wood.0));
}

#[test]
fn what_two_joined_heaps_cannot_hold_is_carried_or_lost() {
    let mut s = camp(2, 0);
    let c = s.config.clone();
    s.foragers[0].partner_id = Some(1);
    s.foragers[1].partner_id = Some(0);
    let hearth = s.foragers[0].hearth;
    s.foragers[1].hearth = hearth;
    s.foragers[1].position = hearth;
    let fits = room_kcal(&c, StoreTier::Heap, &[], FoodKind::Nuts);
    for id in [0, 1] {
        s.foragers[id].store = nuts(fits as i32);
    }
    open_the_books(&mut s);
    let next = after(&s, 1);
    let of = |what: &dyn Fn(&Forager) -> i64| next.foragers.iter().map(what).sum::<i64>();
    assert!((of(&|p| store_kcal(&p.store)) - fits).abs() <= 4);
    let held = of(&|p| carried_kcal(&p.carried));
    let hands = 2 * i64::from(c.hands_food_kg.0 * c.nut_kcal_per_kg.0);
    assert!(held > 0 && held <= hands, "{held} in hands");
    let lost = next.totals.spoiled_kcal - s.totals.spoiled_kcal;
    assert!(lost > 0);
}

#[test]
fn whoever_joins_a_camp_far_from_their_floor_has_only_a_heap_there() {
    let mut s = settled(2, 0, true);
    let c = s.config.clone();
    let fits = room_kcal(&c, StoreTier::Heap, &[], FoodKind::Nuts);
    for id in [0, 1] {
        stands(&mut s, id, StoreTier::Floor);
        s.foragers[id].store = nuts(fits as i32 * 3);
    }
    // They meet out on the land.
    let there = s.foragers[1].position;
    s.foragers[0].position = PointCm::new(Cm(there.x.0 + 200), there.y);
    open_the_books(&mut s);
    let next = after(&s, 1);
    assert!(next.foragers.iter().all(|p| p.group_id.is_some()));
    for (p, old) in next.foragers.iter().zip(&s.foragers) {
        assert_ne!(p.hearth, old.hearth);
        assert_eq!(p.larder.tier_at(p.hearth), StoreTier::Heap);
        assert!((store_kcal(&p.store) - fits).abs() <= 2);
    }
    let lost = next.totals.spoiled_kcal - s.totals.spoiled_kcal;
    assert!(lost > 0);
}

#[test]
fn walls_begun_where_a_crib_already_stands_are_given_up() {
    let mut s = camp(2, 0);
    s.foragers[0].partner_id = Some(1);
    s.foragers[1].partner_id = Some(0);
    let hearth = s.foragers[0].hearth;
    s.foragers[1].hearth = hearth;
    s.foragers[1].position = hearth;
    stands(&mut s, 0, StoreTier::Crib);
    s.foragers[1].building = Some(Building {
        what: Structure::Crib,
        at: hearth,
        worked_minutes: 5,
    });
    open_the_books(&mut s);
    let next = after(&s, 1);
    assert!(next.foragers[1].building.is_none());
    let left = next.totals.left_wood - s.totals.left_wood;
    assert_eq!(left, i64::from(s.config.crib_wood.0));
}
