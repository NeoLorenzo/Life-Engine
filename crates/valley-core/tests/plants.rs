//! Every tree, bush and stone is real: densities, scatter, use plant by plant, and regrowth.

use std::sync::Arc;

use crate::shared_land::create_valley;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, ValleyWorkspace, advance_valley_with_cache, plant_at_work};
use valley_core::geometry::distance_sq_xy;
use valley_core::invariants::check_valley_invariants;
use valley_core::layout::generate_layout;
use valley_core::mesh::walkable_triangle;
use valley_core::places::{
    PATCH_CM, PlaceStocks, PlaceTable, TreeKind, TreeState, fallen_wood, regrow_places,
};
use valley_core::tasks::TaskKind;
use valley_core::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};
use valley_core::view::PlaceKind;
use valley_core::year::share_of_year;

fn plants_of(places: &PlaceTable, kind: PlaceKind) -> Vec<usize> {
    (0..places.count)
        .filter(|&id| places.kind[id] == kind)
        .flat_map(|id| places.plants(id))
        .collect()
}

fn moraine() -> ValleyConfig {
    ValleyConfig::default().sized(Cm(200_000))
}

#[test]
fn plants_grow_at_the_configured_number_per_hectare() {
    let cfg = moraine();
    let places = generate_layout(&cfg).expect("layout").places;
    let hectares = i64::from(cfg.valley_size_cm.0 / 10_000).pow(2);
    for (kind, per_hectare) in [
        (PlaceKind::BerryThicket, cfg.berries_per_hectare),
        (PlaceKind::HazelThicket, cfg.hazels_per_hectare),
        (PlaceKind::WoodStand, cfg.trees_per_hectare),
        (PlaceKind::StoneOutcrop, cfg.stones_per_hectare),
    ] {
        let wanted = hectares * i64::from(per_hectare);
        let grown = plants_of(&places, kind).len() as i64;
        assert!(
            (grown - wanted).abs() * 100 <= wanted * 8,
            "{kind:?}: {grown} grown, {wanted} wanted"
        );
    }
}

#[test]
fn food_per_hectare_is_what_the_round_thickets_gave() {
    let cfg = ValleyConfig::default();
    // 800 thickets of 5,400 and 800 of 150,000 kcal a year on 1,600 hectares.
    assert_eq!(cfg.berries_per_hectare * cfg.berry_kcal_per_year.0, 2_700);
    assert_eq!(cfg.hazels_per_hectare * cfg.hazel_kcal_per_year.0, 75_000);
}

#[test]
fn plants_are_scattered_over_the_whole_land_and_never_on_top_of_each_other() {
    let cfg = moraine();
    let places = generate_layout(&cfg).expect("layout").places;
    let mut near: std::collections::BTreeMap<(i32, i32), Vec<usize>> = Default::default();
    let mut patches_with_trees = std::collections::BTreeSet::new();
    for id in 0..places.count {
        for plant in places.plants(id) {
            let (x, y) = (places.plant_x[plant], places.plant_y[plant]);
            assert_eq!(places.patch_at(x, y), places.patch[id] as usize);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for &o in near
                        .get(&(x / 200 + dx, y / 200 + dy))
                        .into_iter()
                        .flatten()
                    {
                        // The ground where acorns fall is the ground under its own oak.
                        if places.oak_over(o) == Some(plant) || places.oak_over(plant) == Some(o) {
                            continue;
                        }
                        let d = distance_sq_xy(x, y, places.plant_x[o], places.plant_y[o]);
                        assert!(d >= 200 * 200, "plants {o} and {plant} overlap");
                    }
                }
            }
            near.entry((x / 200, y / 200)).or_default().push(plant);
        }
        if places.kind[id] == PlaceKind::WoodStand {
            patches_with_trees.insert(places.patch[id]);
        }
    }
    let side = (cfg.valley_size_cm.0 / PATCH_CM) as usize;
    assert!(patches_with_trees.len() * 100 >= side * side * 85);
}

#[test]
fn berry_clumps_gather_in_rich_ground_rather_than_spreading_evenly() {
    let places = generate_layout(&moraine()).expect("layout").places;
    let most = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::BerryThicket)
        .map(|id| places.plants(id).len())
        .max()
        .unwrap();
    // The land averages 1.5 clumps a patch.
    assert!(most >= 6, "richest patch holds {most}");
}

#[test]
fn the_same_seed_grows_the_same_plants() {
    let cfg = moraine();
    let a = generate_layout(&cfg).expect("layout").places;
    assert_eq!(a, generate_layout(&cfg).expect("layout").places);
    let other = ValleyConfig { seed: 1, ..cfg };
    assert_ne!(a, generate_layout(&other).expect("layout").places);
}

/// The fullest place of `kind` in a small flat valley, and the valley's stocks.
fn flat(kind: PlaceKind) -> (ValleyConfig, Arc<PlaceTable>, PlaceStocks, usize) {
    let cfg = ValleyConfig::flat_land();
    let places = generate_layout(&cfg).expect("layout").places;
    let stocks = PlaceStocks::full(&cfg, &places);
    let id = (0..places.count)
        .filter(|&id| places.kind[id] == kind)
        .max_by_key(|&id| places.plants(id).len())
        .unwrap();
    (cfg, places, stocks, id)
}

#[test]
fn gathering_clears_the_ground_under_the_nearest_trees() {
    let (cfg, places, mut stocks, id) = flat(PlaceKind::WoodStand);
    let from = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
    let order = places.plants_from(id, from);
    let per_tree = fallen_wood(&cfg).0;
    let taken = stocks.take_wood(&cfg, &places, id, per_tree + 3, from);
    assert_eq!(taken.amount, per_tree + 3);
    assert_eq!(stocks.tree(&cfg, order[0]).wood, 0);
    assert_eq!(stocks.tree(&cfg, order[1]).wood, per_tree - 3);
    let all = places.plants(id).len() as i32 * per_tree;
    assert_eq!(stocks.wood_stock[id], all - per_tree - 3);
}

#[test]
fn a_felled_tree_leaves_its_crown_is_cut_up_and_grows_back_whole() {
    let (cfg, places, mut stocks, id) = flat(PlaceKind::WoodStand);
    let from = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
    let logs = stocks.log_stock[id];
    let first = stocks
        .cut_log(&cfg, &places, id, from, Minute(600))
        .unwrap();
    assert!(first.felled);
    assert_eq!(first.tree, places.plants_from(id, from)[0]);
    assert_eq!(
        stocks.tree(&cfg, first.tree),
        TreeState {
            logs: cfg.logs_per_tree - 1,
            wood: fallen_wood(&cfg).0 + cfg.fell_wood.0,
            felled: Some(Minute(600)),
            leaves_taken: 0,
            bark_taken: 0,
            peeled: None,
        }
    );
    for _ in 1..cfg.logs_per_tree {
        // The lying tree is used up before another is felled.
        let next = stocks
            .cut_log(&cfg, &places, id, from, Minute(700))
            .unwrap();
        assert!(!next.felled);
        assert_eq!(next.tree, first.tree);
    }
    assert_eq!(stocks.log_stock[id], logs - cfg.logs_per_tree);

    let years = i64::from(cfg.tree_regrowth_years) * i64::from(cfg.days_per_year);
    regrow_places(
        &cfg,
        &places,
        &mut stocks,
        Minute::from_days(years - 1),
        None,
    );
    assert_eq!(stocks.log_stock[id], logs - cfg.logs_per_tree);
    regrow_places(
        &cfg,
        &places,
        &mut stocks,
        Minute::from_days(years + 1),
        None,
    );
    assert_eq!(stocks.log_stock[id], logs);
    assert_eq!(stocks.tree(&cfg, first.tree).felled, None);
}

#[test]
fn bare_ground_gains_a_years_fallen_wood_in_a_year() {
    let (cfg, places, mut stocks, id) = flat(PlaceKind::WoodStand);
    let from = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
    stocks.take_wood(&cfg, &places, id, i32::MAX, from);
    assert_eq!(stocks.wood_stock[id], 0);
    for day in 1..=i64::from(cfg.days_per_year) {
        regrow_places(&cfg, &places, &mut stocks, Minute::from_days(day), None);
    }
    // As much as falls in 90 days of a real year, give or take a kg under some of the trees.
    let trees = places.plants(id).len() as i64;
    let real = trees * i64::from(cfg.tree_deadfall_kg_per_year.0);
    let fall = share_of_year(cfg.days_per_year, real);
    assert!((i64::from(stocks.wood_stock[id]) - fall).abs() <= trees / 4);
}

fn working(state: &ValleyState) -> Vec<usize> {
    (0..state.foragers.len())
        .filter(|&id| {
            // Whoever takes the poles of an old shelter is at no plant.
            state.foragers[id].task.as_ref().is_some_and(|t| {
                t.place_id.is_some()
                    && matches!(
                        t.kind,
                        TaskKind::Pick
                            | TaskKind::Nuts
                            | TaskKind::Store
                            | TaskKind::Gather
                            | TaskKind::Cut
                    )
            })
        })
        .collect()
}

#[test]
fn people_work_at_real_plants_and_patch_totals_stay_the_sum_of_their_plants() {
    let cfg = ValleyConfig {
        founders: 8,
        ..moraine()
    };
    let mut state = create_valley(cfg).expect("valley");
    let mut workspace = ValleyWorkspace::new();
    let mut seen = 0usize;
    for hour in 1..=(20 * 24) {
        advance_valley_with_cache(&mut state, Minute(hour * 60 + 7), &mut workspace);
        for id in working(&state) {
            let place = state.foragers[id].task.as_ref().unwrap().place_id.unwrap();
            let plant = plant_at_work(&state, id, state.minute).expect("a plant to work at");
            assert!(state.layout.places.plants(place).contains(&plant));
            seen += 1;
        }
        if hour % 24 == 0 {
            assert_eq!(check_valley_invariants(&state), Ok(()));
        }
    }
    assert!(seen > 20, "only {seen} sightings of people at work");
    assert!(state.minute.0 > 19 * MINUTES_PER_DAY);
}

#[test]
fn trees_of_three_kinds_grow_mixed_and_are_the_same_every_time() {
    let cfg = moraine();
    let places = generate_layout(&cfg).expect("layout").places;
    assert_eq!(places, generate_layout(&cfg).expect("layout").places);
    let trees = plants_of(&places, PlaceKind::WoodStand);
    let share = |kind: TreeKind| {
        trees
            .iter()
            .filter(|&&t| places.tree_kind(t) == kind)
            .count()
            * 100
            / trees.len()
    };
    assert!((30..=55).contains(&share(TreeKind::Pine)));
    assert!((10..=30).contains(&share(TreeKind::Birch)));
    assert!((25..=50).contains(&share(TreeKind::Broadleaf)));
    let stands = (0..places.count).filter(|&id| places.kind[id] == PlaceKind::WoodStand);
    let mut with_bark = 0;
    let mut all = 0;
    for id in stands {
        let broad = |t: &usize| places.tree_kind(*t) == TreeKind::Broadleaf;
        assert_eq!(
            places.broadleaves(id) as usize,
            places.plants(id).filter(broad).count()
        );
        with_bark += usize::from(places.broadleaves(id) > 0);
        all += 1;
    }
    assert!(with_bark * 100 >= all * 70, "{with_bark} of {all} stands");
    assert!(
        (0..places.count)
            .filter(|&id| places.kind[id] != PlaceKind::WoodStand)
            .all(|id| places.broadleaves(id) == 0)
    );
}

#[test]
fn a_place_never_spans_water() {
    let layout = generate_layout(&moraine()).expect("layout");
    let (mesh, places) = (&layout.mesh, &layout.places);
    let region = |p: PointCm| walkable_triangle(mesh, p).map(|t| mesh.region[t]);
    let mut two_banks = 0;
    for patch in 0..places.patches.pow(2) {
        for id in places.places_in(patch) {
            for plant in places.plants(id) {
                assert_eq!(region(places.plant_point(plant)), Some(mesh.main_region));
            }
        }
        let trees = places.places_of(patch, PlaceKind::WoodStand).count();
        assert!(trees < 2 || places.split[patch]);
        two_banks += usize::from(trees > 1);
    }
    assert!(two_banks > 0, "some stream or lake arm divides a patch");
    let islands = (0..places.count)
        .filter(|&id| region(places.plant_point(places.plants(id).start)) != Some(mesh.main_region))
        .count();
    assert!(islands > 0, "islands keep their plants");
}

#[test]
fn a_peeled_tree_stays_peeled_until_its_wound_has_closed() {
    let (cfg, places, mut stocks, id) = flat(PlaceKind::WoodStand);
    let (day, year) = (MINUTES_PER_DAY, i64::from(cfg.days_per_year));
    let from = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
    let all = cfg.bark_cm_per_tree.0;
    let at = Minute(30 * day);
    let taken = stocks.take_fibre(&cfg, &places, id, all + 300, from, at);
    let first = |p: &usize| places.tree_kind(*p) == TreeKind::Broadleaf;
    let mut trees = places.plants_from(id, from).into_iter().filter(first);
    let (bare, begun) = (trees.next().unwrap(), trees.next().unwrap());
    assert_eq!((taken.amount, taken.last), (all + 300, Some(begun)));

    let left =
        |stocks: &PlaceStocks| [bare, begun].map(|tree| stocks.fibre_left(&cfg, &places, tree));
    let mut healed = 0;
    let closed = at.0 / day + year * i64::from(cfg.bark_regrowth_years);
    for d in 31..closed {
        let now = Minute(d * day);
        healed += regrow_places(&cfg, &places, &mut stocks, now, None).bark;
        assert_eq!(left(&stocks), [0, all - 300], "day {d}");
    }
    assert_eq!(healed, 0);
    let now = Minute(closed * day);
    healed += regrow_places(&cfg, &places, &mut stocks, now, None).bark;
    assert_eq!(left(&stocks), [all, all]);
    assert_eq!(healed, i64::from(all + 300));
}

#[test]
fn a_tree_grown_again_from_its_stump_has_new_bark() {
    let (cfg, places, mut stocks, id) = flat(PlaceKind::WoodStand);
    let from = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
    let peeled = Minute(30 * MINUTES_PER_DAY);
    stocks.take_fibre(&cfg, &places, id, 300, from, peeled);
    let (&tree, _) = stocks.trees.iter().next().expect("a peeled tree");
    let at = places.plant_point(tree as usize);
    for _ in 0..cfg.logs_per_tree {
        let cut = stocks.cut_log(&cfg, &places, id, at, peeled).unwrap();
        assert_eq!(cut.tree, tree as usize);
    }
    assert_eq!(stocks.fibre_left(&cfg, &places, tree as usize), 0);
    let years = i64::from(cfg.tree_regrowth_years * cfg.days_per_year);
    let mut healed = 0;
    for d in 31..=30 + years {
        let now = Minute(d * MINUTES_PER_DAY);
        healed += regrow_places(&cfg, &places, &mut stocks, now, None).bark;
    }
    let left = stocks.fibre_left(&cfg, &places, tree as usize);
    assert_eq!((healed, left), (300, cfg.bark_cm_per_tree.0));
}
