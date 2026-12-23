//! Small standing pools dry up when the valley is made and leave clearings.

use crate::shared_land::create_valley;
use valley_core::banks::bank_water_height;
use valley_core::config::ValleyConfig;
use valley_core::geometry::distance;
use valley_core::layout::{ValleyLayout, generate_layout};
use valley_core::mesh::{MeshSettings, mesh_violations, on_walkable_ground, walkable_triangle};
use valley_core::terrain::cell_of;
use valley_core::units::{Cm, PointCm};
use valley_core::water::{WaterBodyKind, WaterGrid, cardinal_cells, water_violations};

fn moraine() -> ValleyConfig {
    ValleyConfig::default().sized(Cm(200_000))
}

fn meets_a_river(water: &WaterGrid, cells: &[usize]) -> bool {
    cells.iter().any(|&cell| {
        cardinal_cells(water.cells, cell)
            .as_slice()
            .iter()
            .any(|&n| {
                water.body[n] >= 0
                    && water.bodies[water.body[n] as usize].kind == WaterBodyKind::River
            })
    })
}

fn violations(config: &ValleyConfig, layout: &ValleyLayout) -> Vec<String> {
    let mut errors = water_violations(&layout.terrain.water);
    errors.extend(mesh_violations(
        &layout.mesh,
        &layout.terrain,
        &MeshSettings::from_config(config),
    ));
    errors
}

fn check_pools(config: &ValleyConfig, layout: &ValleyLayout) {
    let water = &layout.terrain.water;
    for lake in water
        .bodies
        .iter()
        .filter(|b| b.kind == WaterBodyKind::Lake)
    {
        assert!(
            lake.area_m2 >= i64::from(config.pool_min_area_m2) || meets_a_river(water, &lake.cells),
            "lake {} of {} m² is still there",
            lake.id,
            lake.area_m2
        );
    }
    let shore = water.shore.as_ref().expect("banks");
    let (mut pans, mut dry) = (0, 0);
    for cell in (0..water.body.len()).filter(|&c| water.is_dry_pan(c)) {
        let at = |i: usize| Cm(i as i32 * water.cell_cm.0 + water.cell_cm.0 / 2);
        let p = PointCm::new(at(cell % water.cells), at(cell / water.cells));
        pans += 1;
        // A lake that meets the hollow at a corner may reach over its rim.
        if bank_water_height(shore, p, None).is_none() && on_walkable_ground(&layout.mesh, p) {
            dry += 1;
        }
    }
    assert!(pans > 0);
    assert!(dry * 100 >= pans * 99, "{dry} of {pans} cells are ground");
    for (&x, &y) in layout.places.plant_x.iter().zip(&layout.places.plant_y) {
        assert!(!water.is_dry_pan(cell_of(&layout.terrain, x, y)));
    }
}

/// Everyone starts on land that reaches water, with some of it nearby.
fn check_starts(config: ValleyConfig) {
    let state = create_valley(config).expect("valley");
    let mesh = &state.nav.mesh;
    for person in &state.foragers {
        let t = walkable_triangle(mesh, person.position).expect("starts on land");
        let nearest = state
            .nav
            .access_banks
            .iter()
            .filter(|bank| mesh.region[bank.triangle] == mesh.region[t])
            .map(|bank| distance(person.position, bank.point))
            .min()
            .expect("a bank they can walk to");
        assert!(nearest <= Cm(50_000), "{nearest:?} from water");
    }
}

#[test]
fn small_pools_leave_dry_clearings_and_everyone_still_reaches_water() {
    let config = moraine();
    let layout = generate_layout(&config).expect("layout");
    check_pools(&config, &layout);
    assert_eq!(violations(&config, &layout), Vec::<String>::new());
    let again = generate_layout(&config).expect("repeat");
    assert_eq!(again.terrain, layout.terrain);
    assert_eq!(again.mesh, layout.mesh);
    assert_eq!(again.places, layout.places);
    check_starts(config);
}

#[test]
fn drying_pools_changes_neither_the_ground_nor_the_larger_waters() {
    let config = moraine();
    let after = generate_layout(&config).expect("layout").terrain;
    let before = generate_layout(&ValleyConfig {
        pool_min_area_m2: 0,
        ..config
    })
    .expect("wet layout")
    .terrain;
    assert_eq!(after.height, before.height);
    assert_eq!(after.water.bed, before.water.bed);
    assert_eq!(after.water.level, before.water.level);
    assert!(!(0..before.water.body.len()).any(|c| before.water.is_dry_pan(c)));
    let mut kept = after.water.bodies.iter().peekable();
    for old in &before.water.bodies {
        if kept.peek().is_some_and(|new| new.id == old.id) {
            let new = kept.next().expect("peeked");
            assert_eq!(new.cells, old.cells);
            assert!(new.area_m2 >= old.area_m2);
        } else {
            assert_eq!(old.kind, WaterBodyKind::Lake);
            assert!(old.area_m2 < i64::from(config.pool_min_area_m2));
        }
    }
    assert!(kept.next().is_none());
}

fn check_full_size_valley(seed: u32) {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let layout = generate_layout(&config).expect("layout");
    check_pools(&config, &layout);
    let errors = violations(&config, &layout);
    drop(layout); // two full-size lands at once take a lot of memory
    // Seed 1 (a mesh height 124 cm off) and seed 3 (a shore point 1 cm off) had faults before
    // pools dried. Drying must add none; shore points are renumbered, so compare places.
    let place = |error: &String| match error.split_once(" at ") {
        Some((_, rest)) => rest.to_string(),
        None => error.clone(),
    };
    let mut wet = config.clone();
    wet.pool_min_area_m2 = 0;
    let before: Vec<String> = violations(&wet, &generate_layout(&wet).expect("wet layout"))
        .iter()
        .map(place)
        .collect();
    for error in errors {
        assert!(before.contains(&place(&error)), "seed {seed}: {error}");
    }
    check_starts(config);
}

macro_rules! full_size_valleys_have_no_small_pools_and_starts_that_reach_water {
    ($($name:ident: $seed:expr,)*) => {$(
        #[test]
        #[ignore = "a full 7 km valley; run in release with --include-ignored"]
        fn $name() {
            check_full_size_valley($seed);
        }
    )*};
}

full_size_valleys_have_no_small_pools_and_starts_that_reach_water! {
    full_size_valley_20260813: 20_260_813,
    full_size_valley_1: 1,
    full_size_valley_2: 2,
    full_size_valley_3: 3,
    full_size_valley_4: 4,
}
