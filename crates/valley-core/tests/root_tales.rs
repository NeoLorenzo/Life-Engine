//! What people were told of a place against what they see there themselves.

use crate::common::{people, rebalance, run, spring};
use valley_core::engine::ValleyEvent;
use valley_core::geometry::distance;
use valley_core::places::PlaceTable;
use valley_core::tales::{Happening, Held, Tale};
use valley_core::tasks::TaskKind;
use valley_core::units::{Cm, Kcal, Minute, PointCm};
use valley_core::view::PlaceKind;

fn at(places: &PlaceTable, id: usize) -> PointCm {
    PointCm::new(Cm(places.x[id]), Cm(places.y[id]))
}

/// Somebody told them that roots were left there yesterday. Once they are there and find none, they go
/// by that.
#[test]
fn whoever_was_told_of_roots_and_finds_none_digs_elsewhere() {
    let mut s = people(2, spring(), false);
    let places = std::sync::Arc::clone(&s.layout.places);
    let hearth = s.foragers[0].hearth;
    let bare = (0..places.count)
        .filter(|&id| places.kind[id] == PlaceKind::Burdock && places.plant_count(id) >= 4)
        .min_by_key(|&id| distance(at(&places, id), hearth))
        .expect("burdock grows here");
    s.stocks.set_food(&places, bare, 0);
    s.foragers.iter_mut().for_each(|p| p.store.clear());
    let yesterday = Minute(s.minute.0 - 12 * 60);
    let p = &mut s.foragers[0];
    p.position = at(&places, bare);
    p.hungry = true;
    p.energy_kcal = Kcal(p.nature.hungry_below_kcal.0 - 2_000);
    p.tales.0.push(Held {
        tale: Tale {
            minute: yesterday,
            who: 1,
            what: Happening::Picked {
                place: bare,
                kcal: 700,
                left: places.capacity(&s.config, bare),
            },
        },
        from: Some(1),
        minute: yesterday,
        mouths: 1,
        told: None,
    });
    rebalance(&mut s);
    let events = run(&mut s, 4 * 60);
    let digs = |here: bool| {
        let dug = |e: &&ValleyEvent| {
            matches!(e, ValleyEvent::TaskEnd(e) if e.forager_id == 0
            && e.task.kind == TaskKind::Pick && (e.task.place_id == Some(bare)) == here)
        };
        events.iter().filter(dug).count()
    };
    assert!(digs(true) <= 1, "dug {} times in empty ground", digs(true));
    assert!(digs(false) > 0);
}
