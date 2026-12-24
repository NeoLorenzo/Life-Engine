//! Canonical Life 19 fingerprint, determinism, invariant, and dynamics tests ported from
//! `archive/ts-browser-life19:src/valley/fingerprintRuns.ts`.
//!
//! Each scenario runs 40 simulated days (`40 * MINUTES_PER_DAY`) and checks:
//! 1. Exact determinism (`valley_digest` matches recorded canonical Rust digests; repeated runs
//!    produce identical digests).
//! 2. Conservation & structural invariants (`check_valley_invariants` / `check_interval_invariants`).
//! 3. Non-trivial Life 19 dynamics (survivors, foraging, metabolism, groups, stores, axes, ties,
//!    ways, births on fast years, and swaps where people start together).
//!
//! Default `cargo test --workspace` executes the fast core set (all 3 `flat` seeds with daily
//! interval invariants plus a determinism replay). Run the entire 24-scenario matrix in release mode:
//! `cargo test --release -p valley-core --test all fingerprints:: -- --include-ignored`

use crate::shared_land::create_valley;
use valley_core::config::{TraitRule, ValleyConfig};
use valley_core::engine::{
    ValleyDigest, ValleyWorkspace, advance_valley_with_cache, clone_valley, valley_digest,
};
use valley_core::invariants::{check_interval_invariants, check_valley_invariants};
use valley_core::stores::store_kcal;
use valley_core::units::{MINUTES_PER_DAY, Minute};

const FINGERPRINT_DAYS: i64 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScenarioKind {
    Canonical,
    Together,
    Spread,
    Talent,
    Twelve,
    Alike,
    Flat,
    Forty,
}

#[derive(Debug, Clone, Copy)]
struct RecordedScenario {
    kind: ScenarioKind,
    seed: u32,
    days_per_year: i32,
    days_digest: u64,
    totals_digest: u64,
    expect_survivors: bool,
    expect_stores: bool,
    expect_swaps: bool,
    expect_births: bool,
}

fn config_for(kind: ScenarioKind, seed: u32, days_per_year: i32) -> ValleyConfig {
    let mut cfg = match kind {
        ScenarioKind::Canonical => ValleyConfig {
            founders: 8,
            ..ValleyConfig::default()
        },
        ScenarioKind::Together => ValleyConfig {
            founders: 8,
            scattered: false,
            ..ValleyConfig::default()
        },
        ScenarioKind::Spread => ValleyConfig {
            founders: 8,
            invent_per_million_per_hour: 50_000,
            ..ValleyConfig::default().skilled()
        },
        ScenarioKind::Talent => ValleyConfig {
            founders: 8,
            talent_rule: TraitRule {
                base: 1_000,
                effect: 500,
                low: 250,
                high: 1_750,
            },
            ..ValleyConfig::default().skilled()
        },
        ScenarioKind::Twelve => ValleyConfig {
            founders: 12,
            ..ValleyConfig::default()
        },
        ScenarioKind::Alike => ValleyConfig {
            founders: 8,
            talent_rule: TraitRule {
                base: 1_000,
                effect: 0,
                low: 1_000,
                high: 1_000,
            },
            ..ValleyConfig::default().skilled()
        },
        ScenarioKind::Flat => ValleyConfig::flat_land(),
        ScenarioKind::Forty => ValleyConfig::default(),
    };
    cfg.seed = seed;
    cfg.days_per_year = days_per_year;
    cfg
}

type Run = (
    ValleyDigest,
    usize,
    i64,
    i64,
    i64,
    i64,
    i64,
    usize,
    usize,
    i64,
    usize,
);

fn run_scenario(
    kind: ScenarioKind,
    seed: u32,
    days_per_year: i32,
    days: i64,
    check_every_day: bool,
) -> Run {
    let cfg = config_for(kind, seed, days_per_year);
    run_valley(cfg, &format!("{kind:?}"), days, check_every_day)
}

fn run_valley(cfg: ValleyConfig, kind: &str, days: i64, check_every_day: bool) -> Run {
    let (seed, days_per_year) = (cfg.seed, cfg.days_per_year);
    assert_eq!(cfg.validate(), Ok(()), "invalid scenario config");
    let mut state = create_valley(cfg).expect("create_valley should succeed");
    assert_eq!(
        check_valley_invariants(&state),
        Ok(()),
        "initial invariants failed for {kind} seed={seed} dpy={days_per_year}"
    );

    let mut workspace = ValleyWorkspace::for_valley(&state);
    for day in 1..=days {
        let target = Minute(day * MINUTES_PER_DAY);
        if check_every_day {
            let before = clone_valley(&state);
            advance_valley_with_cache(&mut state, target, &mut workspace);
            assert_eq!(
                check_interval_invariants(&before, &state),
                Ok(()),
                "interval invariants failed on day {day} for {kind} seed={seed} dpy={days_per_year}"
            );
        } else {
            advance_valley_with_cache(&mut state, target, &mut workspace);
        }
    }
    if !check_every_day {
        assert_eq!(
            check_valley_invariants(&state),
            Ok(()),
            "final invariants failed for {kind} seed={seed} dpy={days_per_year}"
        );
    }

    assert_eq!(state.days.len(), days as usize);
    assert!(
        state.totals.axes_made == 0 || state.foragers.iter().any(|p| p.ideas() | p.known() != 0),
        "{kind} seed={seed}: axes that nobody had thought of"
    );
    let alive = state.foragers.iter().filter(|p| p.alive).count();
    let births: i64 = state.days.iter().map(|d| d.births).sum();
    let deaths: i64 = state.days.iter().map(|d| d.deaths).sum();
    let stored: i64 = state.foragers.iter().map(|p| store_kcal(&p.store)).sum();
    let groups = state
        .groups
        .iter()
        .filter(|g| g.dissolved_minute.is_none())
        .count();
    let ties: usize = state.foragers.iter().map(|p| p.ties.len()).sum();
    let ways: usize = state.foragers.iter().map(|p| p.ways.ways.len()).sum();
    (
        valley_digest(&state),
        alive,
        births,
        deaths,
        state.totals.gathered_kcal,
        state.totals.metabolized_kcal,
        stored,
        groups,
        state.totals.axes_made,
        state.totals.swapped_wood,
        ties + ways,
    )
}

fn verify_recorded(rec: RecordedScenario, check_every_day: bool) {
    let (
        digest,
        alive,
        births,
        deaths,
        gathered,
        metabolized,
        stored,
        groups,
        axes,
        swapped_wood,
        social_ways,
    ) = run_scenario(
        rec.kind,
        rec.seed,
        rec.days_per_year,
        FINGERPRINT_DAYS,
        check_every_day,
    );
    assert!(
        metabolized > 0,
        "expected non-zero metabolism in {:?} seed={}",
        rec.kind,
        rec.seed
    );
    assert!(
        social_ways > 0,
        "expected non-zero ways/ties in {:?} seed={}",
        rec.kind,
        rec.seed
    );
    if rec.expect_survivors {
        assert!(
            alive > 0,
            "expected survivors in {:?} seed={}",
            rec.kind,
            rec.seed
        );
        assert!(
            gathered > 0,
            "expected gathered kcal in {:?} seed={}",
            rec.kind,
            rec.seed
        );
        assert!(
            groups > 0,
            "{groups} standing groups in {:?} seed={} dpy={}",
            rec.kind,
            rec.seed,
            rec.days_per_year
        );
        // Those who arrive with every skill make axes to build huts with. Of those who arrive with
        // fire and their hands, some come to an axe in this time and some do not.
        let skilled = matches!(
            rec.kind,
            ScenarioKind::Spread | ScenarioKind::Talent | ScenarioKind::Alike
        );
        assert!(
            axes > 0 || !skilled,
            "no axe made in {:?} seed={} dpy={}",
            rec.kind,
            rec.seed,
            rec.days_per_year
        );
    } else {
        assert!(
            deaths > 0,
            "expected dehydration deaths on flat land seed={}",
            rec.seed
        );
    }
    if rec.expect_stores {
        assert!(
            stored > 0,
            "expected non-zero stored kcal in {:?} seed={}",
            rec.kind,
            rec.seed
        );
    }
    if rec.expect_births {
        assert!(
            births > 0,
            "expected births on accelerated year in {:?} seed={} dpy={}",
            rec.kind,
            rec.seed,
            rec.days_per_year
        );
    }
    if rec.expect_swaps {
        assert!(
            swapped_wood > 0,
            "expected non-zero swaps in {:?} seed={} dpy={}",
            rec.kind,
            rec.seed,
            rec.days_per_year
        );
    }
    assert_eq!(
        (digest.days, digest.totals),
        (rec.days_digest, rec.totals_digest),
        "fingerprint drift for {:?} seed={} dpy={}: got days=0x{:016x} totals=0x{:016x}",
        rec.kind,
        rec.seed,
        rec.days_per_year,
        digest.days,
        digest.totals
    );
}

#[allow(clippy::too_many_arguments)]
const fn s(
    kind: ScenarioKind,
    seed: u32,
    days_per_year: i32,
    days_digest: u64,
    totals_digest: u64,
    expect_survivors: bool,
    expect_stores: bool,
    expect_swaps: bool,
    expect_births: bool,
) -> RecordedScenario {
    RecordedScenario {
        kind,
        seed,
        days_per_year,
        days_digest,
        totals_digest,
        expect_survivors,
        expect_stores,
        expect_swaps,
        expect_births,
    }
}

macro_rules! fingerprint_test {
    ($name:ident, $rec:expr, $daily:expr) => {
        #[test]
        fn $name() {
            verify_recorded($rec, $daily);
        }
    };
    (ignored $name:ident, $rec:expr, $daily:expr) => {
        #[test]
        #[ignore = "full 24-scenario matrix; run in release with --include-ignored"]
        fn $name() {
            verify_recorded($rec, $daily);
        }
    };
}

// Fast default tests (flat land + determinism + canonical 8-founder run).
fingerprint_test!(
    flat_20260813,
    s(
        ScenarioKind::Flat,
        20_260_813,
        90,
        0x63b73a6170105723,
        0xbcc572ec9eb3737c,
        false,
        false,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    flat_1,
    s(
        ScenarioKind::Flat,
        1,
        90,
        0xf94bdd065fee78c1,
        0x1459f86ee8cc4ea2,
        false,
        false,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    flat_2,
    s(
        ScenarioKind::Flat,
        2,
        90,
        0xad99c3a79fc58d4e,
        0xde8bcc7eb573b4b9,
        false,
        false,
        false,
        false,
    ),
    true
);

#[test]
fn flat_determinism_same_seed_produces_identical_digest() {
    let first = run_scenario(ScenarioKind::Flat, 20_260_813, 90, FINGERPRINT_DAYS, false).0;
    let second = run_scenario(ScenarioKind::Flat, 20_260_813, 90, FINGERPRINT_DAYS, false).0;
    assert_eq!(first, second);
}

fingerprint_test!(
    ignored canonical_20260813,
    s(
        ScenarioKind::Canonical,
        20_260_813,
        90,
        0xc8c164f3fc87009f,
        0x2430b8e1b7a1f2ba,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored canonical_1,
    s(
        ScenarioKind::Canonical,
        1,
        90,
        0x62ccf62c5d7e753c,
        0x429e3814410f91d2,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored canonical_2,
    s(
        ScenarioKind::Canonical,
        2,
        90,
        0x96e7255f5f4f9fa8,
        0x4485ef2864a4a657,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored together_20260813,
    s(
        ScenarioKind::Together,
        20_260_813,
        90,
        0x067213e08a9af41a,
        0xfa285049cdc3b2ca,
        true,
        true,
        true,
        false,
    ),
    true
);
fingerprint_test!(
    ignored together_1,
    s(
        ScenarioKind::Together,
        1,
        90,
        0xf5949df570572762,
        0x2c8b19001e27d4f0,
        true,
        true,
        false, // Wood is picked up in minutes, so nobody here pays food for it
        false,
    ),
    true
);
fingerprint_test!(
    ignored together_2,
    s(
        ScenarioKind::Together,
        2,
        90,
        0x20c9ec3fa7ec2c04,
        0x4a807f5ea172282b,
        true,
        true,
        false, // People with stores no longer sell wood for food; none here needed to.
        false,
    ),
    true
);
fingerprint_test!(
    ignored spread_20260813,
    s(
        ScenarioKind::Spread,
        20_260_813,
        90,
        0x8ae2cde1699107b4,
        0xe7a9a4cdd69752ec,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored spread_1,
    s(
        ScenarioKind::Spread,
        1,
        90,
        0xf8d8f77c650bc61b,
        0xaf7c0b0ccd521948,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored spread_2,
    s(
        ScenarioKind::Spread,
        2,
        90,
        0xb4fd6eba72924a5e,
        0x0348324cd7adb5b2,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored talent_20260813,
    s(
        ScenarioKind::Talent,
        20_260_813,
        90,
        0x1ae517fe5cca78f2,
        0x617b7bbf7a3b8eb9,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored talent_1,
    s(
        ScenarioKind::Talent,
        1,
        90,
        0xb845e9984dbee8ef,
        0x0dcb69bfc2440a34,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored talent_2,
    s(
        ScenarioKind::Talent,
        2,
        90,
        0x0cb5d037018c3ad7,
        0xb2f26478de071698,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored twelve_20260813,
    s(
        ScenarioKind::Twelve,
        20_260_813,
        90,
        0xbf85fc8de992e085,
        0xcd83e7f69ba81dc0,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored twelve_1,
    s(
        ScenarioKind::Twelve,
        1,
        90,
        0x2d758f030fd872b6,
        0x98b30b9142f705fd,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored twelve_2,
    s(
        ScenarioKind::Twelve,
        2,
        90,
        0x9da601691bbebb9f,
        0xa3bb2d81958a3635,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored alike_20260813,
    s(
        ScenarioKind::Alike,
        20_260_813,
        90,
        0xe1876bcf7a52a5b3,
        0x989f95d8dd30a33e,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored alike_1,
    s(
        ScenarioKind::Alike,
        1,
        90,
        0xe0951cc494349151,
        0xca229c10ce310ba3,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored alike_2,
    s(
        ScenarioKind::Alike,
        2,
        90,
        0xc92016898f444c47,
        0xeeda74543adc69bf,
        true,
        true,
        false,
        false,
    ),
    true
);
fingerprint_test!(
    ignored forty_20260813,
    s(
        ScenarioKind::Forty,
        20_260_813,
        90,
        0x9aec5684ab8fa286,
        0x7d2be2181c5b1c1f,
        true,
        true,
        false, // Wood is so easy to pick up that the first trade comes after day 90
        false,
    ),
    true
);
fingerprint_test!(
    ignored forty_3,
    s(
        ScenarioKind::Forty,
        3,
        90,
        0xce7a0694c1457a0b,
        0x9a3fa3b49a438541,
        true,
        true,
        false,
        false,
    ),
    true
);

/// Forty people spread over 7 km trade now and then: in one valley within 40 days, in another not
/// within 90. Over a season and three valleys it does not hang on a chance meeting. The same goes
/// for the first axe. They know how to make one: to think of it takes most people longer.
#[test]
#[ignore = "four valleys of 90 days; run in release with --include-ignored"]
fn people_make_axes_and_trade_wood_within_a_season() {
    let season = |kind: ScenarioKind, seed: u32| {
        let cfg = config_for(kind, seed, 90).skilled();
        let run = run_valley(cfg, &format!("{kind:?}"), 90, false);
        (run.8, run.9)
    };
    // Two at a time.
    let two = |kinds: [(ScenarioKind, u32); 2]| {
        std::thread::scope(|scope| {
            let runs = kinds.map(|(kind, seed)| scope.spawn(move || season(kind, seed)));
            runs.map(|run| run.join().expect("a season"))
        })
    };
    let [camp, first] = two([(ScenarioKind::Together, 1), (ScenarioKind::Forty, 1)]);
    let [second, third] = two([(ScenarioKind::Forty, 2), (ScenarioKind::Forty, 3)]);
    let valleys = [first, second, third];
    assert!(camp.0 > 0, "nobody in the camp made an axe");
    assert!(valleys.iter().all(|v| v.0 > 0), "axes, wood: {valleys:?}");
    let traded: Vec<i64> = valleys.iter().map(|v| v.1).collect();
    let valleys = traded.iter().filter(|&&wood| wood > 0).count();
    assert!(valleys >= 2, "wood that changed hands: {traded:?}");
}
fingerprint_test!(
    ignored canonical_dpy8,
    s(
        ScenarioKind::Canonical,
        20_260_813,
        8,
        0xfecf73ce9d407d5d,
        0x8b369c20fd34c76d,
        true,
        true,
        false, // Eight people spread over 7 km rarely meet to trade
        false, // Nobody is born within the 40 days run here; `canonical_dpy8_births` covers that
    ),
    true
);
fingerprint_test!(
    ignored canonical_dpy8_births,
    s(
        ScenarioKind::Canonical,
        2,
        8,
        0x4f2ac777434c8837,
        0xe21e5fd471d79896,
        true,
        true,
        false, // Eight people spread over 7 km rarely meet to trade
        true,
    ),
    true
);
fingerprint_test!(
    ignored canonical_dpy365,
    s(
        ScenarioKind::Canonical,
        20_260_813,
        365,
        0xf10db2d77ccf625f,
        0xccc89f3731a5e818,
        true,
        false,
        false,
        false,
    ),
    true
);
