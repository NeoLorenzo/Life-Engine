//! What people eat in each season, what they could have had, and where their hours go.
//!
//! `cargo run --release -p valley-cli --example seasons_food -- <seed> <years> [days per year]`

use valley_core::calendar::day_of_year;
use valley_core::config::ValleyConfig;
use valley_core::engine::{ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::growth::{age_milli, day_need};
use valley_core::places::{crop_factor, crop_of};
use valley_core::store_tiers::is_full;
use valley_core::stores::store_kcal;
use valley_core::units::{MINUTES_PER_DAY, Minute};
use valley_core::view::PlaceKind;

/// The seasons of food, and where each ends, in thousandths of a year from midwinter.
const SEASONS: [(&str, i64); 6] = [
    ("deep winter", 160),
    ("spring", 330),
    ("berries", 450),
    ("nuts", 580),
    ("autumn", 790),
    ("early winter", 1_000),
];

/// Nuts lying on the land, in kcal: all, those where somebody alive knows of the place, and those
/// of them within a kilometre of a fire where people live.
fn nuts_left(state: &ValleyState) -> [i64; 3] {
    let places = &state.layout.places;
    let people: Vec<_> = state.foragers.iter().filter(|p| p.alive).collect();
    let mut left = [0; 3];
    for id in 0..places.count {
        if places.kind[id] != PlaceKind::HazelThicket {
            continue;
        }
        let stock = i64::from(state.stocks.food_stock[id]);
        left[0] += stock;
        if !people.iter().any(|p| p.memory.knows_place(places, id)) {
            continue;
        }
        left[1] += stock;
        let near = |p: &&valley_core::engine::Forager| {
            let dx = i64::from(p.hearth.x.0 - places.x[id]);
            let dy = i64::from(p.hearth.y.0 - places.y[id]);
            dx * dx + dy * dy <= 100_000 * 100_000
        };
        if people.iter().any(near) {
            left[2] += stock;
        }
    }
    left
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let dpy = args.get(2).copied().unwrap_or(90);
    let mut state = create_valley(ValleyConfig {
        seed: args[0] as u32,
        days_per_year: dpy as i32,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let hazels: i64 = {
        let places = &state.layout.places;
        let count = |id: usize| i64::from(places.plant_count(id));
        let of = |id: &usize| places.kind[*id] == PlaceKind::HazelThicket;
        (0..places.count).filter(of).map(count).sum()
    };
    println!(
        "{hazels} hazels; fish at most {} Mcal",
        state.fish.iter().map(|f| f.capacity).sum::<i64>() / 1_000
    );
    println!(
        "for each person and day, kcal: need, burnt, berries, nuts, fish, hare, venison, spoiled; hours of each \
         grown person: sleep, rest, walk, food, wood, making, chores"
    );
    // Sums over the season so far: person-days, days of grown people, and the rest as printed.
    let (mut sums, mut grown_days) = ([0i64; 16], 0i64);
    let mut season = SEASONS
        .iter()
        .position(|s| day_of_year(&state.config, Minute(0)) < s.1 * dpy / 1_000)
        .expect("a season");
    for _ in 0..args[1] * dpy {
        let at = Minute(state.minute.0 + MINUTES_PER_DAY);
        advance_valley_with_cache(&mut state, at, &mut workspace);
        let config = &state.config;
        for p in state.foragers.iter().filter(|p| p.alive) {
            let age = age_milli(config, p.birth_minute, at);
            sums[0] += 1;
            sums[1] += i64::from(day_need(config, p.nature.weight_kg, age).0);
            grown_days += i64::from(age >= 15_000);
        }
        let day = state.days.last().expect("a day");
        for (sum, more) in sums[2..].iter_mut().zip([
            day.spent_kcal,
            day.gathered_berries_kcal,
            day.gathered_nuts_kcal,
            day.gathered_fish_kcal,
            day.gathered_hare_kcal,
            day.gathered_venison_kcal,
            day.spoiled_kcal,
            day.seconds.sleep,
            day.seconds.rest,
            day.seconds.walk,
            day.seconds.forage,
            day.seconds.gather + day.seconds.cut,
            day.seconds.make,
            day.seconds.chores,
        ]) {
            *sum += more;
        }
        let end = SEASONS[season].1 * dpy / 1_000 % dpy;
        if day_of_year(config, at) != end {
            continue;
        }
        let alive = state.foragers.iter().filter(|p| p.alive).count() as i64;
        let stored: i64 = state
            .foragers
            .iter()
            .filter(|p| p.alive)
            .map(|p| store_kcal(&p.store))
            .sum();
        let reserves: i64 = state
            .foragers
            .iter()
            .filter(|p| p.alive)
            .map(|p| i64::from(p.energy_kcal.0))
            .sum();
        let starved: i64 = state.days.iter().map(|d| d.starvation_deaths).sum();
        let kcal: Vec<i64> = sums[1..9].iter().map(|s| s / sums[0].max(1)).collect();
        let hours: Vec<String> = sums[9..]
            .iter()
            .map(|s| format!("{:.1}", *s as f64 / 3_600.0 / grown_days.max(1) as f64))
            .collect();
        let left = nuts_left(&state).map(|n| n / 1_000);
        println!(
            "y{} {:12} alive {alive:2} starved {starved:2} | {kcal:?} | {} | store {} Mcal, bodies {} | fish {}%, \
             nuts on the land {left:?} Mcal",
            state.minute.0 / MINUTES_PER_DAY / dpy + 1,
            SEASONS[season].0,
            hours.join(" "),
            stored / 1_000,
            reserves / 1_000,
            100 * state.fish.iter().map(|f| f.stock).sum::<i64>()
                / state.fish.iter().map(|f| f.capacity).sum::<i64>().max(1),
        );
        if SEASONS[season].0 == "nuts" {
            let class = state.harvest.hazel;
            let factor = crop_factor(config, PlaceKind::HazelThicket, class);
            let crop = i64::from(crop_of(config, PlaceKind::HazelThicket, factor).0) * hazels;
            println!("   nuts this year {class:?}: {} Mcal grew", crop / 1_000);
            let (mut stores, mut full) = ([0; 3], [0; 3]);
            for p in state
                .foragers
                .iter()
                .filter(|p| p.alive && p.household == p.id)
            {
                let tier = p.larder.tier_at(p.hearth);
                stores[tier as usize] += 1;
                full[tier as usize] += i32::from(is_full(config, tier, &p.store));
            }
            println!("   heaps, floors and cribs of households: {stores:?}, full {full:?}");
        }
        (sums, grown_days) = ([0; 16], 0);
        season = (season + 1) % SEASONS.len();
        if alive == 0 {
            break;
        }
    }
}
