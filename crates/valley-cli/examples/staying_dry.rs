//! Minutes people sit up by a fire in the open while it rains, in the first days of a few valleys:
//! `cargo run --release -p valley-cli --example staying_dry -- [days] [seeds]`.

use valley_core::config::ValleyConfig;
use valley_core::engine::{advance_valley, create_valley};
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::units::Minute;

/// How often to look, in minutes.
const STEP: i64 = 10;

fn main() {
    let mut args = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse::<i64>().ok());
    let days = args.next().unwrap_or(8);
    let seeds = args.next().unwrap_or(4);
    println!("seed  rain h  sat out  over 0.5 mm  went in  wet ml  roofed  alive  rotted");
    for seed in 1..=seeds {
        let config = ValleyConfig {
            seed: seed as u32,
            ..ValleyConfig::default()
        };
        let mut state = create_valley(config).expect("a valley");
        state.record_events = false;
        let (mut rain, mut out, mut hard, mut within, mut wet) = (0, 0, 0, 0, 0);
        for minute in (STEP..=days * 1_440).step_by(STEP as usize) {
            advance_valley(&mut state, Minute(minute));
            let falls = state.sky.now.rain(state.sky.now.air);
            if falls < 100 {
                continue;
            }
            rain += STEP;
            for p in state.foragers.iter().filter(|p| p.alive) {
                let Some(task) = p.task.as_ref() else {
                    continue;
                };
                if task.reason == ActionReason::ByTheFire {
                    out += STEP;
                    hard += if falls >= 500 { STEP } else { 0 };
                    wet += i64::from(p.wet_ml());
                } else if task.reason == ActionReason::OutOfTheRain && task.kind == TaskKind::Rest {
                    within += STEP;
                }
            }
        }
        let alive = state.foragers.iter().filter(|p| p.alive).count();
        let roofed = (state.foragers.iter())
            .filter(|p| p.alive && valley_core::huts::hut_over(&state, p.id).is_some())
            .count();
        println!(
            "{seed:4}  {:6}  {out:7}  {hard:11}  {within:7}  {:6}  {roofed:6}  {alive:5}  {:6}",
            rain / 60,
            wet * STEP / out.max(1),
            state.traps.skins_rotted,
        );
    }
}
