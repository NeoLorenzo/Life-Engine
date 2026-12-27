//! People swimming for fun in the lakes of the valley, as the program shows them.

use super::*;

/// The first swims of a July, from the side and from above, saved as `target/films/lake-*.png`.
///
/// `cargo test --release -p valley-app lake:: -- --ignored --nocapture`
#[test]
#[ignore = "pictures to look at; needs a graphics card, and takes a while"]
fn swimming_pictures() {
    let mut cfg = RunSettings::default().to_valley_config().expect("valid");
    cfg.arrival_per_mille = valley_core::units::PerMille(330);
    let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
    let mut state = create_valley_with_shore(cfg, true).expect("valley");
    let bed = take_bed(&mut state);
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut world = extract_static_world(1, &state, bed);
    let mut seen = PlantsSeen::new(&state);
    let history = &mut HistoryCache::default();
    let mut studio = Studio::new(&mut world);
    let mut shown = std::collections::BTreeSet::new();
    for minute in 1..(8 * 1_440) {
        advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
        let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        for &(index, state) in &snap.plant_changes {
            world.plants.set_state(index as usize, state);
        }
        let new = (state.foragers.iter())
            .find(|p| valley_core::swimming::swims(p) && !shown.contains(&p.id));
        let Some(person) = new else {
            continue;
        };
        shown.insert(person.id);
        let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
        let bank = snap.persons[person.id].world_pos;
        camera.target = Vec3::from_array(bank);
        let mut pictures = Vec::new();
        for (yaw, pitch, far) in [(0.9, 0.22, 6.0), (0.9, 0.9, 9.0)] {
            (camera.yaw, camera.pitch, camera.distance) = (yaw, pitch, far);
            studio.scratch = FrameScratch::default();
            studio.frame(&mut world, &snap, &camera, 0.0);
            for step in 1..=300 {
                studio.frame(&mut world, &snap, &camera, 0.1);
                let f = studio.scratch.animator.get(person.id).expect("drawn");
                camera.target = f.pos + Vec3::Y * 0.6;
                if step % 75 == 0 {
                    println!(
                        "{} at {}: {:?}, {:.1} m out",
                        person.id,
                        step,
                        f.with.bathes,
                        f.pos.distance(Vec3::from_array(bank))
                    );
                    pictures.push(middle(&studio));
                }
            }
        }
        save_sheet(&format!("lake-{}", shown.len()), &pictures, 4);
        if shown.len() == 3 {
            return;
        }
    }
    panic!("only {} swam", shown.len());
}
