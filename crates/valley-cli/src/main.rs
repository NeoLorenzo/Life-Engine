use clap::{ArgAction, Parser, Subcommand};
use rayon::prelude::*;
use std::time::{Duration, Instant};
use valley_core::calendar::is_warm_half;
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    DeathCause, ValleyDigest, ValleyState, ValleyWorkspace, advance_valley_with_cache,
    clone_valley, create_valley, valley_digest,
};
use valley_core::growth::{age_milli, age_years};
use valley_core::invariants::{check_interval_invariants, check_valley_invariants};
use valley_core::lore::Skill;
use valley_core::rng::{mix_seed, normalize_seed};
use valley_core::shots::Missile;
use valley_core::stores::store_kcal;
use valley_core::units::{Cm, MINUTES_PER_DAY, Minute};
use valley_core::weapons::Tally;

#[derive(Parser)]
#[command(name = "valley-cli", about = "Native CLI for Life-Engine (Life 19)")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run a real Life 19 simulation day-by-day and print a summary.
    Run {
        #[arg(long, default_value_t = 20_260_813)]
        seed: u32,
        #[arg(long, default_value_t = 90)]
        days_per_year: i32,
        /// World edge length in kilometres (ignored when --world-size-m is set).
        #[arg(long, default_value_t = 7)]
        world_km: u32,
        /// World edge length in metres (overrides --world-km).
        #[arg(long)]
        world_size_m: Option<u32>,
        #[arg(long, default_value_t = 40)]
        founders: i32,
        #[arg(
            long,
            default_value_t = true,
            num_args = 0..=1,
            default_missing_value = "true",
            action = ArgAction::Set
        )]
        scattered: bool,
        #[arg(long, default_value_t = 90)]
        days: u32,
        /// Run full conservation and interval invariant checks after each day.
        #[arg(
            long,
            default_value_t = false,
            num_args = 0..=1,
            default_missing_value = "true",
            action = ArgAction::Set
        )]
        check_invariants: bool,
        /// Emit summary as a JSON object.
        #[arg(long)]
        json: bool,
    },
    /// Benchmark canonical Life 19 init and simulation throughput separately.
    Bench {
        #[arg(long, default_value_t = 20_260_813)]
        seed: u32,
        #[arg(long, default_value_t = 90)]
        days_per_year: i32,
        #[arg(long, default_value_t = 7)]
        world_km: u32,
        #[arg(long)]
        world_size_m: Option<u32>,
        #[arg(long, default_value_t = 40)]
        founders: i32,
        #[arg(
            long,
            default_value_t = true,
            num_args = 0..=1,
            default_missing_value = "true",
            action = ArgAction::Set
        )]
        scattered: bool,
        #[arg(long, default_value_t = 90)]
        days: u32,
    },
    /// Run multiple Life 19 simulations in parallel across CPU cores via rayon.
    Sweep {
        #[arg(long, default_value_t = 20_260_813)]
        base_seed: u32,
        #[arg(long, default_value_t = 8)]
        seeds: usize,
        #[arg(long, default_value_t = 30)]
        days: u32,
        #[arg(long, default_value_t = 90)]
        days_per_year: i32,
        #[arg(long, default_value_t = 40)]
        founders: i32,
        #[arg(
            long,
            default_value_t = true,
            num_args = 0..=1,
            default_missing_value = "true",
            action = ArgAction::Set
        )]
        scattered: bool,
        #[arg(long, default_value_t = 7)]
        world_km: u32,
        #[arg(long)]
        world_size_m: Option<u32>,
        #[arg(long)]
        threads: Option<usize>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SimParams {
    seed: u32,
    days_per_year: i32,
    world_size_m: u32,
    founders: i32,
    scattered: bool,
    days: u32,
    check_invariants: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct DeathBreakdown {
    total: usize,
    starvation: usize,
    dehydration: usize,
    both: usize,
    illness: usize,
    cold: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RunSummary {
    seed: u32,
    days_per_year: i32,
    world_size_m: u32,
    founders: i32,
    scattered: bool,
    days: u32,
    init_elapsed: Duration,
    sim_elapsed: Duration,
    total_elapsed: Duration,
    alive: usize,
    under_15: usize,
    births: i64,
    deaths: DeathBreakdown,
    groups: usize,
    huts_whole: usize,
    huts_active: usize,
    stored_kcal: i64,
    axes_made: usize,
    trapping: TrappingFigures,
    hunting: HuntingFigures,
    wake_ups: i64,
    digest: ValleyDigest,
}

/// How people's traps did, beside the hares there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct TrappingFigures {
    hares: usize,
    traps: usize,
    trappers: usize,
    nights: i64,
    trapped: i64,
    skinned: i64,
    rotted: i64,
    /// Skins soft enough to sleep on, among the living.
    soft_skins: i64,
    hare_kcal: i64,
    /// Food eaten in the cold half of the year, and how much of it was hare.
    winter_kcal: i64,
    winter_hare_kcal: i64,
}

/// How hunting went, beside the deer there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct HuntingFigures {
    /// Red deer and roe alive, and killed by people.
    alive: [usize; 2],
    killed: [i64; 2],
    /// The living who know how to hunt deer.
    hunters: usize,
    spears: Tally,
    arrows: Tally,
    bows: Tally,
    /// The living who have ever shot with a bow.
    archers: usize,
    hares_hit: i64,
    /// Food that was on the deer that fell, and what of it was cut off.
    fell_kcal: i64,
    cut_kcal: i64,
    /// Food eaten, and how much of it was venison.
    eaten_kcal: i64,
    venison_kcal: i64,
}

fn hunting_figures(state: &ValleyState) -> HuntingFigures {
    let mut figures = HuntingFigures {
        killed: state.deer.killed,
        hunters: state
            .foragers
            .iter()
            .filter(|p| p.alive && p.knows(Skill::Hunting))
            .count(),
        spears: *state.arms.of(Missile::Spear),
        arrows: *state.arms.of(Missile::Arrow),
        bows: state.arms.bows,
        archers: state
            .foragers
            .iter()
            .filter(|p| p.alive && p.knows(Skill::Shooting))
            .count(),
        hares_hit: state.arms.hares_hit,
        fell_kcal: state.carcasses.fell,
        cut_kcal: state.carcasses.cut,
        ..HuntingFigures::default()
    };
    for deer in &state.deer.list {
        figures.alive[deer.species as usize] += 1;
    }
    for summary in &state.days {
        let e = &summary.eaten;
        figures.venison_kcal += e.eaten_venison_kcal;
        figures.eaten_kcal += e.eaten_berries_kcal
            + e.eaten_nuts_kcal
            + e.eaten_fish_kcal
            + e.eaten_hare_kcal
            + e.eaten_venison_kcal
            + e.eaten_roots_kcal
            + e.eaten_acorns_kcal
            + e.eaten_mushrooms_kcal
            + e.eaten_ducks_kcal
            + e.eaten_eggs_kcal;
    }
    figures
}

fn trapping_figures(state: &ValleyState) -> TrappingFigures {
    let mut figures = TrappingFigures {
        hares: state.hares.list.len(),
        traps: state.traps.list.len(),
        trappers: state
            .foragers
            .iter()
            .filter(|p| p.alive && p.knows(valley_core::lore::Skill::Traps))
            .count(),
        nights: state.traps.nights,
        trapped: state.traps.trapped,
        skinned: state.traps.skinned,
        rotted: state.traps.rotted,
        soft_skins: state
            .foragers
            .iter()
            .filter(|p| p.alive)
            .map(|p| i64::from(p.skins.soft))
            .sum(),
        hare_kcal: state.totals.hare_kcal,
        ..TrappingFigures::default()
    };
    for (day, summary) in state.days.iter().enumerate() {
        if !is_warm_half(&state.config, Minute(day as i64 * MINUTES_PER_DAY)) {
            let e = &summary.eaten;
            let hare = e.eaten_hare_kcal;
            figures.winter_hare_kcal += hare;
            figures.winter_kcal +=
                e.eaten_berries_kcal + e.eaten_nuts_kcal + e.eaten_fish_kcal + hare;
            figures.winter_kcal += e.eaten_venison_kcal + e.eaten_roots_kcal + e.eaten_acorns_kcal;
            figures.winter_kcal += e.eaten_mushrooms_kcal + e.eaten_ducks_kcal + e.eaten_eggs_kcal;
        }
    }
    figures
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SweepSample {
    seed: u32,
    alive: usize,
    births: i64,
    deaths: usize,
    stored_kcal: i64,
    groups: usize,
    digest: ValleyDigest,
    sim_elapsed: Duration,
}

fn resolve_world_size_m(world_km: u32, world_size_m: Option<u32>) -> Result<u32, String> {
    let size_m = match world_size_m {
        Some(m) => m,
        None => world_km
            .checked_mul(1_000)
            .ok_or_else(|| "world_km overflows metres".to_string())?,
    };
    if size_m == 0 {
        return Err("world size must be positive".to_string());
    }
    Ok(size_m)
}

fn build_config(params: SimParams) -> Result<ValleyConfig, String> {
    let valley_cm_i32 = i32::try_from(params.world_size_m.saturating_mul(100)).map_err(|_| {
        format!(
            "world size {} m overflows centimetre coordinate space",
            params.world_size_m
        )
    })?;
    let cfg = ValleyConfig {
        seed: params.seed,
        days_per_year: params.days_per_year,
        founders: params.founders,
        scattered: params.scattered,
        ..ValleyConfig::default()
    }
    .sized(Cm(valley_cm_i32));
    cfg.validate().map_err(|e| e.join("; "))?;
    Ok(cfg)
}

fn summarize_state(
    params: SimParams,
    state: &ValleyState,
    init_elapsed: Duration,
    sim_elapsed: Duration,
    total_elapsed: Duration,
) -> RunSummary {
    let mut alive = 0usize;
    let mut under_15 = 0usize;
    let mut stored_kcal = 0i64;
    let mut deaths = DeathBreakdown::default();

    for p in &state.foragers {
        if p.alive {
            alive += 1;
            let years = age_years(age_milli(&state.config, p.birth_minute, state.minute));
            if years < 15 {
                under_15 += 1;
            }
            stored_kcal += store_kcal(&p.store);
        } else {
            deaths.total += 1;
            if p.death_causes
                .contains(&DeathCause::StarvationAndDehydration)
            {
                deaths.both += 1;
            } else if p.death_causes.contains(&DeathCause::Illness) {
                deaths.illness += 1;
            } else if p.death_causes.contains(&DeathCause::Cold) {
                deaths.cold += 1;
            } else if p.death_causes.contains(&DeathCause::Starvation) {
                deaths.starvation += 1;
            } else if p.death_causes.contains(&DeathCause::Dehydration) {
                deaths.dehydration += 1;
            }
        }
    }

    let births = state.days.iter().map(|d| d.births).sum::<i64>() + state.today.births;
    let groups = state
        .groups
        .iter()
        .filter(|g| g.dissolved_minute.is_none())
        .count();
    let huts_active = state
        .huts
        .iter()
        .filter(|h| h.stands() && h.abandoned_minute.is_none())
        .count();
    let huts_whole = state
        .huts
        .iter()
        .filter(|h| h.abandoned_minute.is_none() && h.sleeps > 0)
        .count();
    let digest = valley_digest(state);

    RunSummary {
        seed: params.seed,
        days_per_year: params.days_per_year,
        world_size_m: params.world_size_m,
        founders: params.founders,
        scattered: params.scattered,
        days: params.days,
        init_elapsed,
        sim_elapsed,
        total_elapsed,
        alive,
        under_15,
        births,
        deaths,
        groups,
        huts_whole,
        huts_active,
        stored_kcal,
        axes_made: state.totals.axes_made,
        trapping: trapping_figures(state),
        hunting: hunting_figures(state),
        wake_ups: state.totals.wake_ups,
        digest,
    }
}

fn execute_simulation(params: SimParams) -> Result<RunSummary, String> {
    let cfg = build_config(params)?;
    execute_simulation_with_config(params, cfg)
}

fn execute_simulation_with_config(
    params: SimParams,
    cfg: ValleyConfig,
) -> Result<RunSummary, String> {
    let total_start = Instant::now();
    cfg.validate().map_err(|e| e.join("; "))?;

    let init_start = Instant::now();
    let mut state = create_valley(cfg).map_err(|e| format!("create_valley failed: {e}"))?;
    state.record_events = params.check_invariants;
    let init_elapsed = init_start.elapsed();

    if params.check_invariants {
        check_valley_invariants(&state)
            .map_err(|errs| format!("initial invariant error: {}", errs[0].message))?;
    }

    let sim_start = Instant::now();
    let mut workspace = ValleyWorkspace::for_valley(&state);
    if params.check_invariants {
        for day in 1..=u64::from(params.days) {
            let target = Minute((day as i64) * MINUTES_PER_DAY);
            let before = clone_valley(&state);
            advance_valley_with_cache(&mut state, target, &mut workspace);
            check_interval_invariants(&before, &state)
                .map_err(|errs| format!("day {day} invariant error: {}", errs[0].message))?;
        }
    } else if params.days > 0 {
        advance_valley_with_cache(
            &mut state,
            Minute(i64::from(params.days) * MINUTES_PER_DAY),
            &mut workspace,
        );
    }
    let sim_elapsed = sim_start.elapsed();
    let total_elapsed = total_start.elapsed();

    Ok(summarize_state(
        params,
        &state,
        init_elapsed,
        sim_elapsed,
        total_elapsed,
    ))
}

fn rate_metrics(summary: &RunSummary) -> (f64, f64, f64, f64) {
    let sim_secs = summary.sim_elapsed.as_secs_f64();
    let days_f = f64::from(summary.days);
    let ms_per_day = if summary.days > 0 {
        (sim_secs * 1_000.0) / days_f
    } else {
        0.0
    };
    let days_per_sec = if sim_secs > 0.0 {
        days_f / sim_secs
    } else {
        0.0
    };
    let years_per_sec = if summary.days_per_year > 0 {
        days_per_sec / f64::from(summary.days_per_year)
    } else {
        0.0
    };
    let wake_ups_per_sec = if sim_secs > 0.0 {
        (summary.wake_ups as f64) / sim_secs
    } else {
        0.0
    };
    (ms_per_day, days_per_sec, years_per_sec, wake_ups_per_sec)
}

fn format_run_json(summary: &RunSummary) -> String {
    let (ms_per_day, days_per_sec, years_per_sec, wake_ups_per_sec) = rate_metrics(summary);
    format!(
        concat!(
            "{{",
            "\"seed\":{},\"days_per_year\":{},\"world_size_m\":{},\"founders\":{},",
            "\"scattered\":{},\"days\":{},",
            "\"init_ms\":{:.3},\"sim_ms\":{:.3},\"wall_ms\":{:.3},",
            "\"ms_per_day\":{:.3},\"days_per_sec\":{:.3},\"years_per_sec\":{:.4},",
            "\"wake_ups\":{},\"wake_ups_per_sec\":{:.1},",
            "\"alive\":{},\"under_15\":{},\"births\":{},",
            "\"deaths\":{{\"total\":{},\"starvation\":{},\"dehydration\":{},\"both\":{},\"illness\":{},\"cold\":{}}},",
            "\"groups\":{},\"huts_whole\":{},\"huts_active\":{},",
            "\"stored_kcal\":{},\"axes_made\":{},",
            "\"hares\":{},\"traps\":{},\"trappers\":{},\"trap_nights\":{},",
            "\"trapped\":{},\"skinned\":{},\"rotted\":{},\"soft_skins\":{},\"hare_kcal\":{},",
            "\"winter_kcal\":{},\"winter_hare_kcal\":{},",
            "\"red_deer\":{},\"roe_deer\":{},\"red_killed\":{},\"roe_killed\":{},",
            "\"hunters\":{},\"spears_made\":{},\"spears_broken\":{},\"spears_lost\":{},",
            "\"throws\":{},\"throws_at_animals\":{},\"throws_hit\":{},\"hares_hit\":{},",
            "\"archers\":{},\"bows_made\":{},\"bows_broken\":{},\"arrows_made\":{},\"arrows_broken\":{},",
            "\"arrows_lost\":{},\"shots\":{},\"shots_at_animals\":{},\"shots_hit\":{},",
            "\"fell_kcal\":{},\"cut_kcal\":{},\"eaten_kcal\":{},\"venison_kcal\":{},",
            "\"digest\":{{\"days\":\"0x{:016x}\",\"totals\":\"0x{:016x}\",\"combined\":\"0x{:016x}\"}}",
            "}}"
        ),
        summary.seed,
        summary.days_per_year,
        summary.world_size_m,
        summary.founders,
        summary.scattered,
        summary.days,
        summary.init_elapsed.as_secs_f64() * 1_000.0,
        summary.sim_elapsed.as_secs_f64() * 1_000.0,
        summary.total_elapsed.as_secs_f64() * 1_000.0,
        ms_per_day,
        days_per_sec,
        years_per_sec,
        summary.wake_ups,
        wake_ups_per_sec,
        summary.alive,
        summary.under_15,
        summary.births,
        summary.deaths.total,
        summary.deaths.starvation,
        summary.deaths.dehydration,
        summary.deaths.both,
        summary.deaths.illness,
        summary.deaths.cold,
        summary.groups,
        summary.huts_whole,
        summary.huts_active,
        summary.stored_kcal,
        summary.axes_made,
        summary.trapping.hares,
        summary.trapping.traps,
        summary.trapping.trappers,
        summary.trapping.nights,
        summary.trapping.trapped,
        summary.trapping.skinned,
        summary.trapping.rotted,
        summary.trapping.soft_skins,
        summary.trapping.hare_kcal,
        summary.trapping.winter_kcal,
        summary.trapping.winter_hare_kcal,
        summary.hunting.alive[0],
        summary.hunting.alive[1],
        summary.hunting.killed[0],
        summary.hunting.killed[1],
        summary.hunting.hunters,
        summary.hunting.spears.made,
        summary.hunting.spears.broken,
        summary.hunting.spears.lost,
        summary.hunting.spears.thrown,
        summary.hunting.spears.at_animals,
        summary.hunting.spears.hits,
        summary.hunting.hares_hit,
        summary.hunting.archers,
        summary.hunting.bows.made,
        summary.hunting.bows.broken,
        summary.hunting.arrows.made,
        summary.hunting.arrows.broken,
        summary.hunting.arrows.lost,
        summary.hunting.arrows.thrown,
        summary.hunting.arrows.at_animals,
        summary.hunting.arrows.hits,
        summary.hunting.fell_kcal,
        summary.hunting.cut_kcal,
        summary.hunting.eaten_kcal,
        summary.hunting.venison_kcal,
        summary.digest.days,
        summary.digest.totals,
        summary.digest.combined,
    )
}

fn print_run_human(summary: &RunSummary) {
    let (ms_per_day, _days_per_sec, years_per_sec, _wake_ups_per_sec) = rate_metrics(summary);
    println!(
        "valley-cli run: seed={} dpy={} world={}m founders={} scattered={} days={}",
        summary.seed,
        summary.days_per_year,
        summary.world_size_m,
        summary.founders,
        summary.scattered,
        summary.days,
    );
    println!(
        "  timing:   wall={:.2?} (init={:.2?}, sim={:.2?}) | {ms_per_day:.2} ms/day | {years_per_sec:.3} years/s",
        summary.total_elapsed, summary.init_elapsed, summary.sim_elapsed,
    );
    println!(
        "  people:   alive={} (under_15={}) | births={} | deaths={} (starvation={}, dehydration={}, both={}, illness={}, cold={})",
        summary.alive,
        summary.under_15,
        summary.births,
        summary.deaths.total,
        summary.deaths.starvation,
        summary.deaths.dehydration,
        summary.deaths.both,
        summary.deaths.illness,
        summary.deaths.cold,
    );
    println!(
        "  society:  groups={} | huts_whole={} (active={}) | stored_kcal={} | axes_made={}",
        summary.groups,
        summary.huts_whole,
        summary.huts_active,
        summary.stored_kcal,
        summary.axes_made,
    );
    let t = summary.trapping;
    println!(
        "  hares:    {} alive | traps={} known to {} people | trapped={} in {} trap nights \
         | skinned={} rotted={} soft_skins={} | {} of {} winter kcal eaten were hare",
        t.hares,
        t.traps,
        t.trappers,
        t.trapped,
        t.nights,
        t.skinned,
        t.rotted,
        t.soft_skins,
        t.winter_hare_kcal,
        t.winter_kcal,
    );
    let h = summary.hunting;
    println!(
        "  deer:     red={} roe={} | killed: red={} roe={} by {} who know how | spears: made={} \
         broken={} lost={} | throws={}, {} of {} at animals hit, {} of them hares \
         | {} of {} kcal eaten were venison",
        h.alive[0],
        h.alive[1],
        h.killed[0],
        h.killed[1],
        h.hunters,
        h.spears.made,
        h.spears.broken,
        h.spears.lost,
        h.spears.thrown,
        h.spears.hits,
        h.spears.at_animals,
        h.hares_hit,
        h.venison_kcal,
        h.eaten_kcal,
    );
    println!(
        "  bows:     {} have shot | bows: made={} broken={} | arrows: made={} broken={} lost={} \
         | shots={}, {} of {} at animals hit",
        h.archers,
        h.bows.made,
        h.bows.broken,
        h.arrows.made,
        h.arrows.broken,
        h.arrows.lost,
        h.arrows.thrown,
        h.arrows.hits,
        h.arrows.at_animals,
    );
    println!(
        "  engine:   wake_ups={} | digest=0x{:016x} (days=0x{:016x}, totals=0x{:016x})",
        summary.wake_ups, summary.digest.combined, summary.digest.days, summary.digest.totals,
    );
}

fn print_bench(summary: &RunSummary) {
    let (ms_per_day, days_per_sec, years_per_sec, wake_ups_per_sec) = rate_metrics(summary);
    println!(
        "valley-cli bench: seed={} dpy={} world={}m founders={} scattered={} days={}",
        summary.seed,
        summary.days_per_year,
        summary.world_size_m,
        summary.founders,
        summary.scattered,
        summary.days,
    );
    println!(
        "  init:     {:.2?} (terrain/hydrology/CDT mesh/places/founders)",
        summary.init_elapsed
    );
    println!(
        "  sim:      {:.2?} ({ms_per_day:.2} ms/day | {days_per_sec:.2} days/s | {years_per_sec:.3} years/s)",
        summary.sim_elapsed
    );
    println!(
        "  wakes:    {} ({wake_ups_per_sec:.0} wake-ups/s)",
        summary.wake_ups
    );
    println!(
        "  outcome:  alive={} | births={} | deaths={} | groups={} | stored_kcal={} | digest=0x{:016x}",
        summary.alive,
        summary.births,
        summary.deaths.total,
        summary.groups,
        summary.stored_kcal,
        summary.digest.combined,
    );
}

fn derive_sweep_seeds(base_seed: u32, count: usize) -> Vec<u32> {
    let mut seeds = Vec::with_capacity(count);
    let mut current = normalize_seed(base_seed);
    for idx in 0..count {
        if idx > 0 {
            current = normalize_seed(mix_seed(current));
        }
        seeds.push(current);
    }
    seeds
}

fn execute_sweep(
    base_seed: u32,
    seed_count: usize,
    base_params: SimParams,
) -> Result<Vec<SweepSample>, String> {
    execute_sweep_with_template(base_seed, seed_count, base_params, |seed| {
        build_config(SimParams {
            seed,
            ..base_params
        })
    })
}

fn execute_sweep_with_template<F>(
    base_seed: u32,
    seed_count: usize,
    base_params: SimParams,
    make_config: F,
) -> Result<Vec<SweepSample>, String>
where
    F: Fn(u32) -> Result<ValleyConfig, String> + Sync,
{
    let seeds = derive_sweep_seeds(base_seed, seed_count);
    let mut samples: Vec<SweepSample> = seeds
        .into_par_iter()
        .map(|seed| {
            let params = SimParams {
                seed,
                ..base_params
            };
            let cfg = make_config(seed)?;
            let summary = execute_simulation_with_config(params, cfg)?;
            Ok(SweepSample {
                seed,
                alive: summary.alive,
                births: summary.births,
                deaths: summary.deaths.total,
                stored_kcal: summary.stored_kcal,
                groups: summary.groups,
                digest: summary.digest,
                sim_elapsed: summary.sim_elapsed,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    samples.sort_by_key(|s| s.seed);
    Ok(samples)
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Run {
            seed,
            days_per_year,
            world_km,
            world_size_m,
            founders,
            scattered,
            days,
            check_invariants,
            json,
        } => resolve_world_size_m(world_km, world_size_m).and_then(|size_m| {
            let summary = execute_simulation(SimParams {
                seed,
                days_per_year,
                world_size_m: size_m,
                founders,
                scattered,
                days,
                check_invariants,
            })?;
            if json {
                println!("{}", format_run_json(&summary));
            } else {
                print_run_human(&summary);
            }
            Ok(())
        }),
        Command::Bench {
            seed,
            days_per_year,
            world_km,
            world_size_m,
            founders,
            scattered,
            days,
        } => resolve_world_size_m(world_km, world_size_m).and_then(|size_m| {
            let summary = execute_simulation(SimParams {
                seed,
                days_per_year,
                world_size_m: size_m,
                founders,
                scattered,
                days,
                check_invariants: false,
            })?;
            print_bench(&summary);
            Ok(())
        }),
        Command::Sweep {
            base_seed,
            seeds,
            days,
            days_per_year,
            founders,
            scattered,
            world_km,
            world_size_m,
            threads,
        } => resolve_world_size_m(world_km, world_size_m).and_then(|size_m| {
            if let Some(n) = threads {
                let _ = rayon::ThreadPoolBuilder::new()
                    .num_threads(n)
                    .build_global();
            }
            let base_params = SimParams {
                seed: base_seed,
                days_per_year,
                world_size_m: size_m,
                founders,
                scattered,
                days,
                check_invariants: false,
            };
            let wall_start = Instant::now();
            let samples = execute_sweep(base_seed, seeds, base_params)?;
            let wall_elapsed = wall_start.elapsed();
            let total_sim_days = (samples.len() as f64) * f64::from(days);
            let wall_secs = wall_elapsed.as_secs_f64();
            let days_per_sec = if wall_secs > 0.0 {
                total_sim_days / wall_secs
            } else {
                0.0
            };
            let years_per_sec = if days_per_year > 0 {
                days_per_sec / f64::from(days_per_year)
            } else {
                0.0
            };
            let sum_sim_ms: f64 = samples
                .iter()
                .map(|s| s.sim_elapsed.as_secs_f64() * 1_000.0)
                .sum();
            println!(
                "valley-cli sweep: seeds={} threads={} dpy={} world={}m founders={} days={} wall={:.2?} | throughput={days_per_sec:.2} sim-days/s ({years_per_sec:.3} sim-years/s) | total_sim={sum_sim_ms:.0}ms",
                samples.len(),
                rayon::current_num_threads(),
                days_per_year,
                size_m,
                founders,
                days,
                wall_elapsed,
            );
            for s in &samples {
                println!(
                    "  seed={:<10} alive={:<3} births={:<3} deaths={:<3} stores={:<7} groups={:<2} digest=0x{:016x}",
                    s.seed,
                    s.alive,
                    s.births,
                    s.deaths,
                    s.stored_kcal,
                    s.groups,
                    s.digest.combined,
                );
            }
            Ok(())
        }),
    };

    if let Err(err) = result {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short_params(seed: u32) -> SimParams {
        SimParams {
            seed,
            days_per_year: 90,
            world_size_m: 800,
            founders: 8,
            scattered: true,
            days: 2,
            check_invariants: true,
        }
    }

    fn flat_config(seed: u32, days_per_year: i32) -> ValleyConfig {
        ValleyConfig {
            seed,
            days_per_year,
            ..ValleyConfig::flat_land()
        }
    }

    #[test]
    fn run_and_json_summary_work_on_short_simulation() {
        let params = short_params(20_260_813);
        let default_cfg = build_config(SimParams {
            world_size_m: 7_000,
            founders: 40,
            ..params
        })
        .expect("default 7km config validates");
        assert_eq!(default_cfg.valley_size_cm, Cm(700_000));

        let summary =
            execute_simulation_with_config(params, flat_config(params.seed, params.days_per_year))
                .expect("short run succeeds");
        assert_eq!(summary.days, 2);
        assert!(summary.alive > 0);
        assert!(summary.wake_ups > 0);

        let json = format_run_json(&summary);
        assert!(json.starts_with('{') && json.ends_with('}'));
        assert!(json.contains("\"seed\":20260813"));
        assert!(json.contains("\"alive\":"));
        assert!(json.contains("\"digest\":{\"days\":\"0x"));
        assert_eq!(resolve_world_size_m(4, None), Ok(4_000));
        assert_eq!(resolve_world_size_m(4, Some(800)), Ok(800));
        assert!(resolve_world_size_m(0, None).is_err());
    }

    #[test]
    fn bench_runs_without_invariant_checks_and_matches_digest() {
        let params = short_params(20_260_813);
        let checked =
            execute_simulation_with_config(params, flat_config(params.seed, params.days_per_year))
                .expect("checked run");
        let unchecked = execute_simulation_with_config(
            SimParams {
                check_invariants: false,
                ..params
            },
            flat_config(params.seed, params.days_per_year),
        )
        .expect("unchecked bench run");
        assert_eq!(checked.digest, unchecked.digest);
        let (ms_per_day, days_per_sec, _years_per_sec, wake_ups_per_sec) = rate_metrics(&unchecked);
        assert!(ms_per_day >= 0.0);
        assert!(days_per_sec >= 0.0);
        assert!(wake_ups_per_sec >= 0.0);
    }

    #[test]
    fn sweep_output_is_ascending_and_identical_across_thread_counts() {
        let pool_one = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .build()
            .expect("single-thread pool");
        let pool_four = rayon::ThreadPoolBuilder::new()
            .num_threads(4)
            .build()
            .expect("four-thread pool");

        let base = SimParams {
            check_invariants: false,
            ..short_params(20_260_813)
        };
        let seq = pool_one
            .install(|| {
                execute_sweep_with_template(20_260_813, 4, base, |seed| {
                    Ok(flat_config(seed, base.days_per_year))
                })
            })
            .expect("sequential sweep");
        let par = pool_four
            .install(|| {
                execute_sweep_with_template(20_260_813, 4, base, |seed| {
                    Ok(flat_config(seed, base.days_per_year))
                })
            })
            .expect("parallel sweep");

        assert_eq!(seq.len(), 4);
        assert!(seq.windows(2).all(|w| w[0].seed <= w[1].seed));
        for (a, b) in seq.iter().zip(par.iter()) {
            assert_eq!(a.seed, b.seed);
            assert_eq!(a.alive, b.alive);
            assert_eq!(a.births, b.births);
            assert_eq!(a.deaths, b.deaths);
            assert_eq!(a.stored_kcal, b.stored_kcal);
            assert_eq!(a.groups, b.groups);
            assert_eq!(a.digest, b.digest);
        }
    }
}
