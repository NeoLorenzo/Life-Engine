//! Animals that cross the edges of the valley, how many live in it, and for how long each kind was
//! missing: a line for each kind and sex every year. And the counts that `OutsideRules` needs.
//!
//! `cargo run --release -p valley-cli --example crossings -- <what> <seed> <years> [days per year]`
//!
//! `<what>` is `people`, `empty` for a valley without people, `emptied` for one that begins without
//! deer, hares and ducks as well, or `count` for a valley without people
//! whose edges no animal crosses, except the ducks that find no stretch in spring.

use std::collections::{BTreeMap, BTreeSet};

use valley_core::calendar::day_of_year;
use valley_core::config::ValleyConfig;
use valley_core::deer::Species;
use valley_core::engine::{ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley};
use valley_core::units::{MINUTES_PER_DAY, Minute, PerMille};

/// The animals the valley starts with are of ages drawn up for them, so nothing is counted until
/// those born in it have taken their places.
const SETTLING_YEARS: i64 = 4;

const DEER: [(Species, bool); 4] = [
    (Species::Red, false),
    (Species::Red, true),
    (Species::Roe, false),
    (Species::Roe, true),
];

/// Of one kind and sex of deer.
#[derive(Default, Clone, Copy)]
struct Tally {
    /// The number alive, added up over the days.
    days: i64,
    came: i64,
    left: i64,
    /// Reached the age of leaving their mothers.
    reached: i64,
    /// Days on which there was none.
    missing: i64,
}

/// Id, birth, and whether it was on its way out.
type Known = BTreeMap<u32, (usize, Minute, bool)>;

fn deer_of(state: &ValleyState) -> Known {
    let leaving: BTreeSet<u32> = state
        .deer
        .herds
        .iter()
        .filter(|h| h.leaves.is_some())
        .flat_map(|h| h.members.iter().copied())
        .collect();
    let kind = |species, female| DEER.iter().position(|k| *k == (species, female)).unwrap();
    let list = state.deer.list.iter();
    list.map(|d| {
        let kind = kind(d.species, d.female);
        (d.id, (kind, d.birth, leaving.contains(&d.id)))
    })
    .collect()
}

/// Came, left, born, died, killed by people.
fn others(state: &ValleyState) -> [[i64; 5]; 2] {
    let (h, d) = (&state.hares, &state.ducks);
    [
        [h.came, h.left, h.born, h.died, state.traps.trapped],
        [d.came, d.left, d.born, d.died, d.caught],
    ]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| {
        args.get(i)
            .map(|a| a.parse::<i64>().expect("a whole number"))
    };
    let what = args[0].as_str();
    assert!(
        ["people", "empty", "emptied", "count"].contains(&what),
        "{what}?"
    );
    let seed = number(1).expect("a seed");
    let years = number(2).expect("a number of years");
    let dpy = number(3).unwrap_or(90);
    let mut config = ValleyConfig {
        seed: seed as u32,
        days_per_year: dpy as i32,
        ..ValleyConfig::default()
    };
    if what == "count" {
        let o = &mut config.outside;
        (o.far_stags, o.far_hinds, o.far_roe) = (PerMille(0), PerMille(0), PerMille(0));
        o.ducks = 0;
    }
    let mut state = create_valley(config).expect("valley");
    state.record_events = false;
    if what != "people" {
        for p in &mut state.foragers {
            p.alive = false;
        }
    }
    if what == "emptied" {
        for d in &state.deer.list {
            state.deer.died[d.species as usize] += 1;
        }
        state.deer.list.clear();
        state.deer.herds.clear();
        state.hares.died += state.hares.list.len() as i64;
        state.hares.list.clear();
        state.ducks.died += state.ducks.list.len() as i64;
        state.ducks.list.clear();
    }
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let leaving_age = |kind: usize| i64::from(DEER[kind].0.leaving_age()) * dpy * MINUTES_PER_DAY;

    let (mut year, mut known) = (0, deer_of(&state));
    let (mut now, mut all) = ([Tally::default(); 4], [Tally::default(); 4]);
    let (mut before, mut killed) = (others(&state), state.deer.killed);
    let mut missing = [0; 2];
    let mut surplus = 0;
    println!("what,seed,dpy,year,kind,mean_or_alive,came,left,reached_or_born,died,killed,missing");
    while year < years {
        let at = Minute(state.minute.0 + MINUTES_PER_DAY);
        advance_valley_with_cache(&mut state, at, &mut workspace);
        let today = deer_of(&state);
        for (id, &(kind, birth, _)) in &today {
            now[kind].days += 1;
            // One that is born here is first seen on the day of its birth.
            if !known.contains_key(id) && at.0 - birth.0 > MINUTES_PER_DAY {
                now[kind].came += 1;
            } else {
                let age = |minute: Minute| (minute.0 - birth.0) * 1_000;
                let was = age(Minute(at.0 - MINUTES_PER_DAY));
                let of_age = was < leaving_age(kind) && age(at) >= leaving_age(kind);
                now[kind].reached += i64::from(of_age);
            }
        }
        for (id, &(kind, _, leaving)) in &known {
            now[kind].left += i64::from(leaving && !today.contains_key(id));
        }
        for (kind, tally) in now.iter_mut().enumerate() {
            tally.missing += i64::from(!today.values().any(|d| d.0 == kind));
        }
        known = today;
        missing[0] += i64::from(state.hares.list.is_empty());
        missing[1] += i64::from(state.ducks.list.is_empty());
        if day_of_year(&state.config, at) != 0 {
            continue;
        }

        year += 1;
        let line = |kind: &str, v: [i64; 7]| {
            let v = v.map(|v| v.to_string()).join(",");
            println!("{what},{seed},{dpy},{year},{kind},{v}");
        };
        for (kind, t) in now.iter().enumerate() {
            let (species, female) = DEER[kind];
            let name = format!("{species:?} {}", if female { "female" } else { "male" });
            // Deaths are not told apart by sex.
            line(
                &name,
                [t.days / dpy, t.came, t.left, t.reached, 0, 0, t.missing],
            );
            if year > SETTLING_YEARS {
                all[kind].days += t.days;
                all[kind].reached += t.reached;
            }
        }
        for species in Species::ALL {
            let s = species as usize;
            let alive = state.deer.list.iter().filter(|d| d.species == species);
            let shot = state.deer.killed[s] - killed[s];
            let name = format!("{species:?} killed");
            line(&name, [alive.count() as i64, 0, 0, 0, 0, shot, 0]);
        }
        let then = others(&state);
        let lives = [state.hares.list.len(), state.ducks.list.len()];
        for (i, name) in ["Hares", "Ducks"].into_iter().enumerate() {
            let [came, left, born, died, caught] =
                std::array::from_fn(|k| then[i][k] - before[i][k]);
            let alive = lives[i] as i64;
            line(name, [alive, came, left, born, died, caught, missing[i]]);
            if i == 1 && year > SETTLING_YEARS {
                surplus += left;
            }
        }
        (before, killed) = (then, state.deer.killed);
        (now, missing) = ([Tally::default(); 4], [0; 2]);
    }
    // Hares on each km² near the edges and further in: hunting does not thin them evenly.
    let size = state.config.valley_size_cm.0;
    let land = &state.hares.land;
    let near = |s: u16| {
        let p = land.spots[usize::from(s)];
        let off = p.x.0.min(p.y.0).min(size - p.x.0).min(size - p.y.0);
        off < 50_000
    };
    let spots = (0..land.spots.len() as u16).filter(|&s| near(s)).count();
    let hares = state.hares.list.iter().filter(|h| near(h.round[0])).count();
    println!(
        "seed {seed}: {hares} hares by {spots} spots within 500 m of the edge, {} by {} further in",
        state.hares.list.len() - hares,
        land.spots.len() - spots
    );
    if what == "count" && years > SETTLING_YEARS {
        // Both sexes together, as the deer outside are given.
        for (kind, t) in all.iter().enumerate() {
            let (species, female) = DEER[kind];
            let days: i64 = (all.iter().zip(DEER))
                .filter(|(_, k)| k.0 == species)
                .map(|(t, _)| t.days)
                .sum();
            let sex = if female { "females" } else { "males" };
            println!(
                "seed {seed}: {} {species:?} {sex} came of age in {} deer-days: {} a year for \
                 1,000 deer",
                t.reached,
                days,
                (t.reached * dpy * 1_000 + days / 2) / days.max(1)
            );
        }
        let stretches = state.ducks.land.stretches.len() as i64;
        let springs = years - SETTLING_YEARS;
        println!(
            "seed {seed}: {surplus} ducks left in {springs} springs: {} each for 1,000 stretches \
             of {stretches}",
            surplus * 1_000 / (springs * stretches).max(1)
        );
    }
}
