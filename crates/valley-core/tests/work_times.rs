//! Handwork takes as long as in life. What a thing takes follows from the sticks and ties the viewer
//! draws for it: a stick is pushed in, laid or pointed in a minute or two, and a tie takes about one.

use valley_core::config::ValleyConfig;
use valley_core::cooking::Structure;
use valley_core::huts::hut_minutes;
use valley_core::units::Minute;
use valley_core::weapons::Craft;

/// What is built of sticks, with the sticks and the ties that are drawn of it.
const BUILT: [(Structure, i64, i64); 4] = [
    (Structure::Spit, 3, 0),
    (Structure::Rack, 9, 12),
    (Structure::Floor, 25, 36),
    (Structure::Crib, 28, 16),
];

#[test]
fn what_is_built_takes_a_minute_or_so_for_each_stick_and_tie() {
    let c = ValleyConfig::default();
    for (what, sticks, ties) in BUILT {
        let seconds = what.minutes(&c) * 60 / (sticks + ties);
        assert!(
            (15..=90).contains(&seconds),
            "{what:?}: {seconds} seconds for each of {sticks} sticks and {ties} ties"
        );
    }
}

#[test]
fn a_lean_to_for_one_is_up_in_half_an_hour_once_its_poles_are_there() {
    let minutes = hut_minutes(&ValleyConfig::default(), 1);
    assert!((15..=30).contains(&minutes), "{minutes} minutes");
}

#[test]
fn a_trap_is_set_again_in_less_time_than_it_is_made() {
    let c = ValleyConfig::default();
    let (make, set) = (c.trap_build_minutes.0, c.trap_reset_minutes.0);
    assert!(set < make && make + set <= 10, "{make} and {set} minutes");
}

/// Charring and scraping a point took 45 minutes in a trial, and hardening one about half an hour.
#[test]
fn a_point_takes_as_long_to_char_and_scrape_as_it_did_in_a_trial() {
    let c = ValleyConfig::default();
    let pole = Craft::Pole.minutes(&c);
    for point in [
        Craft::Spear.minutes(&c),
        Structure::Spear.minutes(&c) - pole,
    ] {
        assert!((45..=75).contains(&point), "{point} minutes");
    }
}

/// A maker of nets ties about 350 knots an hour. A mesh with sides of 6 cm has some 280 in a square
/// metre.
#[test]
fn a_net_is_knotted_as_fast_as_a_maker_of_nets_knots() {
    let an_hour = 280 * 60 / ValleyConfig::default().nets.net_knot_minutes;
    assert!((200..=400).contains(&an_hour), "{an_hour} knots an hour");
}

/// Growers who cut leafy branches brought in 11 to 30 kg an hour with the sorting and the way home.
#[test]
fn nobody_picks_leaves_many_times_faster_than_growers_do() {
    let kg = ValleyConfig::default().leaf_kg_per_hour.0;
    assert!((30..=60).contains(&kg), "{kg} kg an hour");
}

#[test]
fn work_done_a_minute_at_a_time_adds_up_to_the_same() {
    use valley_core::cooking::done_at;
    for pace in [37, 99, 140] {
        let minutes = (500..700).map(|m| done_at(Minute(m), Minute(m + 1), pace));
        assert_eq!(
            minutes.sum::<i64>(),
            done_at(Minute(500), Minute(700), pace)
        );
        assert_eq!(done_at(Minute(500), Minute(700), pace), i64::from(pace) * 2);
    }
}
