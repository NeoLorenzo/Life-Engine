//! Bracken stands in the thin woods, grows and dies back, and people pull it for their beds.

use crate::shared_land::create_valley;
use valley_core::bracken::{bracken_of_a_clump, look_of};
use valley_core::calendar::run_day_of;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, step_valley, valley_digest};
use valley_core::invariants::check_valley_invariants;
use valley_core::places::TreeKind;
use valley_core::units::{Cm, Kg, MINUTES_PER_DAY, Minute, PointCm};
use valley_core::view::PlaceKind;

fn config() -> ValleyConfig {
    let mut config = ValleyConfig::flat_land().skilled();
    config.founders = 1;
    config
}

/// The day of the second year that is so far into it.
fn day(config: &ValleyConfig, per_mille: i64) -> i64 {
    run_day_of(
        config,
        1,
        i64::from(config.days_per_year) * per_mille / 1_000,
    )
}

/// Someone fed, with wood and no bed, at ten in the morning beside a clump that nobody has cut and
/// among trees, who has seen the whole land. Leaves take them longer to pick than bracken to pull.
fn beside_bracken(per_mille: i64) -> ValleyState {
    let mut s = create_valley(config()).expect("create valley");
    let start = Minute(day(&s.config, per_mille) * MINUTES_PER_DAY + 10 * 60);
    s.minute = start;
    s.config.leaf_kg_per_hour = Kg(s.config.bracken.pull_kg_per_hour.0 / 2);
    s.queue = WakeQueue::new();
    let at = clump(&s);
    let places = &s.layout.places;
    let p = &mut s.foragers[0];
    p.memory.own_knowledge().fill_all();
    for patch in 0..places.patches.pow(2) {
        p.memory.learn_patch(places, patch);
    }
    p.last_wake_minute = start;
    (p.hearth, p.position) = (at, at);
    s.totals.initial_kcal += i64::from(p.nature.reserve_max_kcal.0 - p.energy_kcal.0);
    p.energy_kcal = p.nature.reserve_max_kcal;
    p.wood = Kg(40);
    s.totals.initial_wood += 40;
    s.queue
        .schedule(WakeEntry::new(start, WakePhase::Person, 0, WakeKind::End));
    s.queue.schedule(WakeEntry::new(
        Minute(start.0 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s
}

/// The first clump of bracken enough for a bed.
fn clump(s: &ValleyState) -> PointCm {
    let places = &s.layout.places;
    let id = (0..places.count)
        .find(|&id| places.kind[id] == PlaceKind::Bracken && places.plant_count(id) >= 8)
        .expect("bracken");
    places.plant_point(places.plants(id).next().expect("a clump"))
}

fn broken(s: &ValleyState) -> Vec<String> {
    let found = check_valley_invariants(s).err().into_iter().flatten();
    found.map(|v| format!("{v:?}")).collect()
}

fn missing(s: &ValleyState) -> i64 {
    s.stocks.bracken_cut.values().map(|&kg| i64::from(kg)).sum()
}

#[test]
fn it_grows_from_late_april_stands_till_the_frosts_and_lies_dead_through_the_winter() {
    let c = config();
    let kg = |per_mille| {
        let minute = Minute::from_days(day(&c, per_mille));
        bracken_of_a_clump(&c, minute).0
    };
    let full = c.bracken.clump_kg.0;
    assert!(kg(100) <= 1, "just up: {}", kg(100));
    assert!(kg(200) > 1 && kg(200) < full / 2, "in May: {}", kg(200));
    assert_eq!(kg(400), full);
    assert_eq!(kg(630), full);
    assert!(kg(990) < full && kg(990) > full * 3 / 4, "{}", kg(990));
    assert!(
        kg(40) <= kg(990) && kg(40) > full * 3 / 4,
        "till the new ones"
    );
    let brown = |per_mille| look_of(&c, Minute::from_days(day(&c, per_mille))).1.0 >= 0;
    assert!(!brown(400) && brown(700) && brown(40) && !brown(120));
}

#[test]
fn it_stands_on_dry_soil_away_from_trees_and_mostly_among_pines() {
    let s = create_valley(config()).expect("create valley");
    let places = &s.layout.places;
    let clumps: Vec<PointCm> = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::Bracken)
        .flat_map(|id| places.plants(id))
        .map(|plant| places.plant_point(plant))
        .collect();
    let side = i64::from(s.config.valley_size_cm.0) / 1_000;
    let each = clumps.len() as i64 * 100 / (side * side);
    let wanted = i64::from(s.config.bracken.clumps_per_hectare);
    assert!(
        each * 10 >= wanted * 7 && each <= wanted,
        "{each} a hectare"
    );
    let square = |p: PointCm| (p.x.0 / 500, p.y.0 / 500);
    let trees: std::collections::BTreeMap<_, _> = places
        .trees()
        .map(|tree| (square(places.plant_point(tree)), places.tree_kind(tree)))
        .collect();
    assert!(clumps.iter().all(|&p| !trees.contains_key(&square(p))));
    // Pines among the trees round the clumps, against those of the whole land.
    let pines = |kinds: &[TreeKind]| {
        let pines = kinds.iter().filter(|&&k| k == TreeKind::Pine).count();
        pines * 100 / kinds.len().max(1)
    };
    let near: Vec<TreeKind> = clumps
        .iter()
        .map(|&p| square(p))
        .flat_map(|(x, y)| [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)])
        .filter_map(|at| trees.get(&at).copied())
        .collect();
    let all: Vec<TreeKind> = trees.values().copied().collect();
    assert!(
        pines(&near) > pines(&all),
        "{} {}",
        pines(&near),
        pines(&all)
    );
}

#[test]
fn the_rest_of_the_land_is_as_it_was_without_it() {
    let with = create_valley(config()).expect("create valley");
    let mut none = config();
    none.bracken.clumps_per_hectare = 0;
    let none = create_valley(none).expect("create valley");
    let (a, b) = (&with.layout.places, &none.layout.places);
    assert!(a.count > b.count);
    assert_eq!(a.kind[..b.count], b.kind[..]);
    assert_eq!(a.plant_x[..b.plant_x.len()], b.plant_x[..]);
    assert_eq!(a.plant_y[..b.plant_y.len()], b.plant_y[..]);
    assert_eq!(with.layout.camp, none.layout.camp);
    assert_eq!(with.layout.hearths, none.layout.hearths);
}

#[test]
fn whoever_gets_it_sooner_than_leaves_makes_their_bed_of_it_also_when_the_trees_are_bare() {
    for (when, per_mille) in [("spring", 20), ("summer", 400), ("winter", 960)] {
        let s = beside_bracken(per_mille);
        let end = step_valley(&s, Minute(s.minute.0 + 6 * 60));
        let bed = end.foragers[0].bed;
        assert!(bed.bracken.0 >= 5, "{when}: {bed:?}");
        assert!(bed.bracken <= bed.leaves);
        assert!(missing(&end) >= i64::from(bed.bracken.0), "{when}");
        assert_eq!(broken(&end), Vec::<String>::new(), "{when}");
    }
}

#[test]
fn whoever_gets_leaves_sooner_takes_leaves() {
    let mut s = beside_bracken(400);
    s.config.leaf_kg_per_hour = Kg(s.config.bracken.pull_kg_per_hour.0 * 2);
    let end = step_valley(&s, Minute(s.minute.0 + 6 * 60));
    let bed = end.foragers[0].bed;
    assert!(bed.leaves.0 >= 5 && bed.bracken == Kg(0), "{bed:?}");
}

#[test]
fn people_know_only_the_bracken_they_have_seen() {
    let mut s = beside_bracken(400);
    // The flat land is small enough to be seen from one end to the other.
    s.config.sight_radius_cm = Cm(20_000);
    let knows = |s: &ValleyState| s.foragers[0].memory.known_places[PlaceKind::Bracken as usize];
    let all = knows(&s);
    let p = &mut s.foragers[0];
    p.memory.known_patches.fill(false);
    p.memory.known_places = [0; PlaceKind::COUNT];
    assert_eq!(knows(&s), 0);
    let seen = knows(&step_valley(&s, Minute(s.minute.0 + 10)));
    assert!(seen > 0 && seen < all / 2, "{seen} of {all}");
}

#[test]
fn a_cut_clump_grows_again_in_the_next_year_and_the_bed_of_it_is_trodden_to_nothing() {
    let s = beside_bracken(500);
    let days = i64::from(s.config.days_per_year);
    let cut = step_valley(&s, Minute(s.minute.0 + 6 * 60));
    assert!(missing(&cut) > 0);
    let mut end = cut;
    // Nobody is left to pull more.
    end.queue = WakeQueue::new();
    end.queue.schedule(WakeEntry::new(
        Minute(end.minute.0 / 60 * 60 + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    let until = Minute(end.minute.0 + days * 700 / 1_000 * MINUTES_PER_DAY);
    let end = step_valley(&end, until);
    assert_eq!(missing(&end), 0);
    assert_eq!(end.foragers[0].bed.bracken, Kg(0));
    assert!(end.totals.rotted_bracken > 0);
    assert_eq!(end.totals.regrown_bracken, end.totals.gathered_bracken);
    assert_eq!(broken(&end), Vec::<String>::new());
}

#[test]
fn the_same_valley_comes_out_twice_and_what_is_cut_is_in_its_fingerprint() {
    let s = beside_bracken(400);
    let until = Minute(s.minute.0 + 6 * 60);
    let (a, b) = (step_valley(&s, until), step_valley(&s, until));
    assert_eq!(valley_digest(&a), valley_digest(&b));
    let mut other = a.clone();
    other.foragers[0].bed.bracken = Kg(0);
    assert_ne!(valley_digest(&a), valley_digest(&other));
    let mut other = a.clone();
    other.stocks.bracken_cut.clear();
    assert_ne!(valley_digest(&a), valley_digest(&other));
}
