//! Who froze to death, and what they had and did in their last three days, hour by hour.
//!
//! `cargo run --release -p valley-cli --example cold_deaths -- <days> <seed> <seed> ...`

use std::collections::VecDeque;
use std::fmt::Write;
use valley_core::config::ValleyConfig;
use valley_core::cooking::home_fire;
use valley_core::engine::{DeathCause, ValleyState, ValleyWorkspace};
use valley_core::engine::{advance_valley_with_cache, create_valley};
use valley_core::food::carried_kcal;
use valley_core::forager::at_hearth;
use valley_core::geometry::distance;
use valley_core::growth::{age_milli, age_years};
use valley_core::huts::hut_over;
use valley_core::leaves::bed_parts;
use valley_core::stores::store_kcal;
use valley_core::units::Minute;

/// Hours of each life kept to look back on.
const KEPT: usize = 72;

fn main() {
    let numbers: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a whole number"))
        .collect();
    let (&days, seeds) = numbers.split_first().expect("days, then seeds");
    std::thread::scope(|scope| {
        let runs: Vec<_> = seeds
            .iter()
            .map(|&seed| scope.spawn(move || deaths(seed, days)))
            .collect();
        for run in runs {
            print!("{}", run.join().expect("a whole life of a valley"));
        }
    });
}

/// One hour of somebody's life.
fn hour(state: &ValleyState, id: usize) -> String {
    let (config, p, now) = (&state.config, &state.foragers[id], state.minute);
    let fire = home_fire(state, id, now);
    let (leaves, skins) = bed_parts(state, id);
    let warm = fire.ready;
    let near = |o: &&valley_core::engine::Forager| {
        o.alive && o.id != id && o.hearth != p.hearth && distance(o.hearth, p.position).0 < 30_000
    };
    let fires = state.foragers.iter().filter(near);
    let fires = fires.filter(|o| home_fire(state, o.id, now).ready).count();
    let task = p.task.as_ref();
    format!(
        "d{} {:02}h air {} wind {} rain {} snow {} | core {} need {} made {} wet {} | fat {}% food {} store {} | wood {} pile {} {} fires near {fires} | bed {}+{} roof {} clothes {} | {} m from home | {}",
        now.0 / 1_440,
        now.0 / 60 % 24,
        state.sky.now.air / 100,
        state.sky.now.wind / 100,
        state.sky.now.rain(state.sky.now.air),
        p.snow_mm,
        p.core(config),
        p.heat.need,
        p.heat.made,
        p.wet_ml(),
        i64::from(p.energy_kcal.0) * 100 / i64::from(p.nature.reserve_max_kcal.0.max(1)),
        carried_kcal(&p.carried),
        store_kcal(&p.store),
        p.wood.0,
        fire.wood.0,
        if warm { "fire" } else { "no fire" },
        leaves.0,
        skins.0,
        hut_over(state, id).is_some(),
        p.worn_clo(),
        if at_hearth(p) {
            0
        } else {
            distance(p.position, p.hearth).0 / 100
        },
        task.map_or(String::new(), |t| format!("{:?} {:?}", t.kind, t.reason)),
    )
}

fn deaths(seed: i64, days: i64) -> String {
    let mut out = String::new();
    let mut state = create_valley(ValleyConfig {
        seed: seed as u32,
        ..ValleyConfig::default()
    })
    .expect("valley");
    state.record_events = false;
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut past: Vec<VecDeque<String>> = Vec::new();
    let mut told: Vec<bool> = Vec::new();
    for hours in 1..=days * 24 {
        advance_valley_with_cache(&mut state, Minute(hours * 60), &mut workspace);
        past.resize(state.foragers.len(), VecDeque::new());
        told.resize(state.foragers.len(), false);
        for p in &state.foragers {
            if p.alive {
                if past[p.id].len() == KEPT {
                    past[p.id].pop_front();
                }
                past[p.id].push_back(hour(&state, p.id));
            } else if !std::mem::replace(&mut told[p.id], true)
                && p.death_causes.contains(&DeathCause::Cold)
            {
                let at = p.death_minute.unwrap_or(Minute(0));
                writeln!(
                    out,
                    "== seed {seed} person {} day {} hour {} age {} {:?} camp {:?}, raw skins {} dry {} stiff {} clean hides {} soft hides {}",
                    p.id,
                    at.0 / 1_440,
                    at.0 / 60 % 24,
                    age_years(age_milli(&state.config, p.birth_minute, at)),
                    p.death_causes,
                    p.group_id,
                    p.skins.fresh.len(),
                    p.skins.drying.len(),
                    p.skins.stiff,
                    p.clothes.clean_hides,
                    p.clothes.soft_hides,
                )
                .unwrap();
                for line in &past[p.id] {
                    writeln!(out, "   {line}").unwrap();
                }
            }
        }
    }
    let alive = state.foragers.iter().filter(|p| p.alive).count();
    let mut causes = std::collections::BTreeMap::<String, i32>::new();
    for p in state.foragers.iter().filter(|p| !p.alive) {
        *causes.entry(format!("{:?}", p.death_causes)).or_default() += 1;
    }
    writeln!(
        out,
        "## seed {seed}: alive {alive} of {} after {days} days, dead {causes:?}",
        state.foragers.len()
    )
    .unwrap();
    out
}
