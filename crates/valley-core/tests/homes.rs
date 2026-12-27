//! Choosing where to live: leaving, joining, moving and splitting camps.

use crate::shared_land::create_valley;
use valley_core::clock::{WakeEntry, WakeKind, WakePhase, WakeQueue};
use valley_core::config::{SeasonWindow, ValleyConfig};
use valley_core::cord::{bark_peels, tied_cm};
use valley_core::engine::{FishMemory, ValleyState, step_valley};
use valley_core::geometry::distance;
use valley_core::huts::Tier;
use valley_core::invariants::check_valley_invariants;
use valley_core::lore::Skill;
use valley_core::nature::Sex;
use valley_core::social::{choose_camp_flag, new_group};
use valley_core::ties::{NO_TIE, Tie};
use valley_core::units::{Cm, Kcal, Kg, Minute, PerMille, PointCm};

use crate::common::{give_shelter, make_it, teach};

const EVENING: i64 = 1_440 + 1_200;
const NEXT_NIGHT: i64 = 2 * 1_440 + 1_300;

/// One camp of eight in a valley `size` across, on an evening when all are home by the fire and
/// know all the land and every shore.
fn evening_camp(size: i32) -> ValleyState {
    evening_camp_in(ValleyConfig::default().sized(Cm(size)))
}

fn evening_camp_in(mut cfg: ValleyConfig) -> ValleyState {
    cfg.founders = 8;
    cfg.scattered = false;
    let mut s = create_valley(cfg).expect("create valley");
    s.minute = Minute(EVENING);
    s.queue = WakeQueue::new();
    for id in 0..8 {
        let p = &mut s.foragers[id];
        p.position = p.hearth;
        p.memory.own_knowledge().fill_all();
        for (slot, bank) in s.nav.access_banks.iter().enumerate() {
            p.memory.learn_bank_slot(slot, bank.body_id);
        }
        p.last_wake_minute = Minute(EVENING);
        p.partner_id = None;
        p.memory.met_minute.fill(-1);
        // Tired enough to be up at dawn, not before.
        let rested = p.sleep_pressure;
        p.sleep_pressure = valley_core::sleep::pressure_after(30_000, rested, 15 * 60, false);
        s.queue.schedule(WakeEntry::new(
            Minute(EVENING),
            WakePhase::Person,
            id as u32,
            WakeKind::End,
        ));
    }
    s.queue.schedule(WakeEntry::new(
        Minute(EVENING + 60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));
    s
}

/// Lets all of `ids` have met one another.
fn acquaint(s: &mut ValleyState, ids: &[usize]) {
    for &a in ids {
        for &b in ids {
            s.foragers[a].memory.met_minute[b] = 0;
        }
    }
}

/// Gives `ids` a camp of their own, far across the valley, that everyone knows of.
fn second_camp(s: &mut ValleyState, ids: &[usize]) {
    let old = s.groups[0].flag;
    let far = s
        .nav
        .access_banks
        .iter()
        .map(|b| b.point)
        // With room for huts on every side.
        .filter(|p| [p.x.0, p.y.0].iter().all(|c| (10_000..190_000).contains(c)))
        .max_by_key(|&p| distance(p, old).0.min(90_000))
        .unwrap();
    let places = &s.layout.places;
    let far = choose_camp_flag(&s.config, &s.nav.mesh, places, far, &[old], &|_| true).unwrap();
    let mut camp = new_group(1, far, Minute::ZERO);
    for (slot, &id) in ids.iter().enumerate() {
        camp.members.push(id);
        camp.hearth_slots.push(slot);
        camp.given.push(0);
        let p = &mut s.foragers[id];
        p.group_id = Some(1);
        p.hearth = far;
        p.position = far;
    }
    s.groups.push(camp);
    for p in &mut s.foragers {
        p.memory.known_flags = vec![0, 1];
    }
}

/// Friendship is all there can be between people of one sex here.
fn no_romance(s: &mut ValleyState) {
    for p in &mut s.foragers {
        p.nature.sex = Sex::Female;
    }
}

fn know(s: &mut ValleyState, a: usize, b: usize, tie: Tie) {
    s.foragers[a].ties.insert(b, tie);
}

fn friends(s: &mut ValleyState, ids: &[usize]) {
    acquaint(s, ids);
    for &a in ids {
        for &b in ids {
            if a != b {
                let familiarity = 200_000;
                know(
                    s,
                    a,
                    b,
                    Tie {
                        familiarity,
                        ..NO_TIE
                    },
                );
            }
        }
    }
}

/// Everyone takes the water within `radius` of the camp to be fished out and the rest to be full.
fn fish_out(s: &mut ValleyState, radius: i32) {
    let camp = s.groups[0].flag;
    for p in &mut s.foragers {
        for bank in &s.nav.access_banks {
            let seen = p.fish_memory.entry(bank.body_id).or_insert(FishMemory {
                stock: 10_000_000,
                capacity: 10_000_000,
                minute: Minute(EVENING),
            });
            if distance(bank.point, camp).0 < radius {
                seen.stock = 0;
            }
        }
    }
}

/// All stocks add up. (Heights drawn for men do not fit [`no_romance`].)
fn books_balance(s: &ValleyState) {
    let wrong: Vec<_> = check_valley_invariants(s)
        .err()
        .into_iter()
        .flatten()
        .filter(|v| !v.message.contains("adult_"))
        .collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

fn camp_of(s: &ValleyState, id: usize) -> Option<usize> {
    s.foragers[id].group_id
}

#[test]
fn someone_who_resents_their_camp_goes_to_live_with_friends() {
    let mut s = evening_camp(200_000);
    // No food draws anyone either way.
    fish_out(&mut s, 200_000);
    second_camp(&mut s, &[4, 5, 6, 7]);
    no_romance(&mut s);
    friends(&mut s, &[0, 4, 5, 6, 7]);
    friends(&mut s, &[1, 2, 3]);
    // Nor can the friends stand those three, or they might come to 0 instead.
    acquaint(&mut s, &[0, 1, 2, 3, 4, 5, 6, 7]);
    for one in [0, 4, 5, 6, 7] {
        for other in [1, 2, 3] {
            let grievance = 5_000;
            know(
                &mut s,
                one,
                other,
                Tie {
                    grievance,
                    ..NO_TIE
                },
            );
        }
    }
    let next = step_valley(&s, Minute(NEXT_NIGHT));
    assert_eq!(camp_of(&next, 0), Some(1));
    assert!(
        next.foragers[0].position == next.foragers[0].hearth
            || next.foragers[0].position == next.groups[1].flag
    );
    assert!(distance(next.foragers[0].hearth, next.groups[1].flag).0 < 4_000);
    assert!([1, 2, 3].iter().all(|&id| camp_of(&next, id) == Some(0)));
    books_balance(&next);
}

#[test]
fn content_people_stay_where_they_are() {
    let mut s = evening_camp(200_000);
    // No food draws anyone either way.
    fish_out(&mut s, 200_000);
    second_camp(&mut s, &[4, 5, 6, 7]);
    no_romance(&mut s);
    friends(&mut s, &[0, 1, 2, 3]);
    friends(&mut s, &[4, 5, 6, 7]);
    let next = step_valley(&s, Minute(NEXT_NIGHT));
    for id in 0..8 {
        assert_eq!(camp_of(&next, id), camp_of(&s, id), "person {id}");
        assert_eq!(next.foragers[id].hearth, s.foragers[id].hearth);
    }
}

#[test]
fn a_couple_from_two_camps_comes_to_live_together() {
    let mut s = evening_camp(200_000);
    // No food draws anyone either way.
    fish_out(&mut s, 200_000);
    second_camp(&mut s, &[4, 5, 6, 7]);
    acquaint(&mut s, &[0, 4]);
    s.foragers[0].partner_id = Some(4);
    s.foragers[4].partner_id = Some(0);
    let next = step_valley(&s, Minute(NEXT_NIGHT + 1_440));
    assert!(camp_of(&next, 0).is_some());
    assert_eq!(camp_of(&next, 0), camp_of(&next, 4));
    assert_eq!(next.foragers[0].hearth, next.foragers[4].hearth);
}

#[test]
fn a_camp_moves_as_one_when_its_water_is_fished_out() {
    let mut s = evening_camp(700_000);
    friends(&mut s, &[0, 1, 2, 3, 4, 5, 6, 7]);
    fish_out(&mut s, 280_000);
    s.foragers[2].wood = Kg(6);
    s.totals.initial_wood += 6;
    let old: PointCm = s.groups[0].flag;
    let next = step_valley(&s, Minute(NEXT_NIGHT));
    assert_eq!(next.groups.len(), 1);
    assert!(distance(next.groups[0].flag, old).0 > 200_000);
    for p in &next.foragers {
        assert_eq!(p.group_id, Some(0), "person {}", p.id);
        assert!(distance(p.hearth, next.groups[0].flag).0 < 4_000);
    }
    books_balance(&next);
}

#[test]
fn those_who_move_take_the_stones_they_will_use_and_leave_the_rest() {
    let mut s = evening_camp(700_000);
    friends(&mut s, &[0, 1, 2, 3, 4, 5, 6, 7]);
    fish_out(&mut s, 280_000);
    let old = s.foragers[0].hearth;
    let pile = &mut s.foragers[0].stone_pile;
    (pile.stones, pile.used[1]) = (5, 2);
    s.totals.initial_stones += 5;
    let next = step_valley(&s, Minute(NEXT_NIGHT));
    assert_ne!(next.foragers[0].hearth, old);
    let left: Vec<(PointCm, i32)> = next.left_stones.iter().map(|l| (l.at, l.stones)).collect();
    assert_eq!(left, [(old, 3)]);
    books_balance(&next);
}

/// A shelter is up again in a few hours, so losing one costs that work and not every cold night to come.
#[test]
fn shelters_do_not_hold_a_camp_to_empty_water() {
    // A harsher wind than the valley's, which would hold them if they had to bear it every night.
    let mut cfg = ValleyConfig::default().skilled().sized(Cm(700_000));
    cfg.fire_sleep_kcal_per_hour = Kcal(120);
    cfg.hut_sleep_kcal_per_hour = Kcal(120);
    cfg.cold_sleep_kcal_per_hour = Kcal(140);
    let mut s = evening_camp_in(cfg);
    friends(&mut s, &[0, 1, 2, 3, 4, 5, 6, 7]);
    fish_out(&mut s, 280_000);
    for id in 0..8 {
        give_shelter(&mut s, id, 1);
    }
    let old = s.groups[0].flag;
    let next = step_valley(&s, Minute(NEXT_NIGHT));
    assert!(distance(next.groups[0].flag, old).0 > 200_000);
    books_balance(&next);
}

/// Bark peels for only a third of the year. Whoever leaves a good house in the rest of it can still
/// put up a roof of leaves, so they do not weigh every night to come as a night in the open.
#[test]
fn good_houses_do_not_hold_a_camp_to_empty_water_when_no_bark_peels() {
    let mut cfg = ValleyConfig::default().sized(Cm(700_000));
    cfg.bark_season = SeasonWindow {
        start_per_mille: PerMille(980),
        end_per_mille: PerMille(1_000),
    };
    // A harsher wind than the valley's, as above.
    cfg.fire_sleep_kcal_per_hour = Kcal(120);
    cfg.hut_sleep_kcal_per_hour = Kcal(120);
    cfg.cold_sleep_kcal_per_hour = Kcal(140);
    let mut s = evening_camp_in(cfg);
    assert!(!bark_peels(&s.config, s.minute));
    friends(&mut s, &[0, 1, 2, 3, 4, 5, 6, 7]);
    // Far enough that they still want to go although they will miss their houses a little.
    fish_out(&mut s, 340_000);
    for id in 0..8 {
        let hut = give_shelter(&mut s, id, 1);
        make_it(&mut s, hut, Tier::PostHouse);
        teach(&mut s.foragers[id], Skill::LeanTo);
        teach(&mut s.foragers[id], Skill::BarkHut);
        teach(&mut s.foragers[id], Skill::PostHouse);
    }
    let old = s.groups[0].flag;
    let next = step_valley(&s, Minute(NEXT_NIGHT));
    assert!(distance(next.groups[0].flag, old).0 > 200_000);
    books_balance(&next);
}

/// What people have built to dry fish stays behind, and they weigh the work of building it again.
#[test]
fn a_camp_with_many_racks_stays_by_poorer_water() {
    let mut s = evening_camp(700_000);
    friends(&mut s, &[0, 1, 2, 3, 4, 5, 6, 7]);
    fish_out(&mut s, 280_000);
    for p in &mut s.foragers {
        p.larder.at = p.hearth;
        p.larder.racks = 100;
        s.totals.initial_wood += p.larder.wood(&s.config);
    }
    let tied = tied_cm(&s);
    s.totals.cord.bark_cut = tied;
    s.totals.cord.bark_regrown = tied;
    s.totals.cord.strips_tied = tied;
    let old = s.groups[0].flag;
    let next = step_valley(&s, Minute(NEXT_NIGHT));
    assert_eq!(next.groups[0].flag, old);
    books_balance(&next);
}

#[test]
fn a_camp_splits_when_only_some_want_to_go() {
    let mut s = evening_camp(200_000);
    // Fish in every water.
    fish_out(&mut s, 0);
    no_romance(&mut s);
    friends(&mut s, &[0, 1, 2, 3]);
    friends(&mut s, &[4, 5, 6, 7]);
    // Each half has been refused so often by the other that it would rather live apart.
    for a in 0..8 {
        for b in (0..8).filter(|&b| (a < 4) != (b < 4)) {
            let grievance = 5_000;
            know(
                &mut s,
                a,
                b,
                Tie {
                    grievance,
                    ..NO_TIE
                },
            );
        }
    }
    let next = step_valley(&s, Minute(NEXT_NIGHT));
    assert_eq!(next.groups.len(), 2);
    for half in [[0, 1, 2, 3], [4, 5, 6, 7]] {
        assert!(
            half.iter()
                .all(|&id| camp_of(&next, id) == camp_of(&next, half[0]))
        );
    }
    assert_ne!(camp_of(&next, 0), camp_of(&next, 4));
    books_balance(&next);
}
