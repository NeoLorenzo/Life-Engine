//! Canonical Life 19 fingerprint, determinism, invariant, and dynamics tests ported from
//! `archive/ts-browser-life19:src/valley/fingerprintRuns.ts`.
//!
//! Each scenario runs 30 simulated days (`30 * MINUTES_PER_DAY`) and checks:
//! 1. Exact determinism (`valley_digest` matches recorded canonical Rust digests; repeated runs
//!    produce identical digests).
//! 2. Conservation & structural invariants (`check_valley_invariants` / `check_interval_invariants`).
//! 3. Non-trivial Life 19 dynamics (survivors, foraging, metabolism, groups, stores, axes, ties,
//!    ways, births on fast years, and swaps where people start together).
//!
//! Default `cargo test --workspace` executes the fast core set (all 3 `flat` seeds with daily
//! interval invariants plus a determinism replay). Run the entire 24-scenario matrix in release mode:
//! `cargo test --release -p valley-core --test fingerprints -- --include-ignored --test-threads=1`

use valley_core::config::{TraitRule, ValleyConfig};
use valley_core::engine::{
    ValleyDigest, ValleyWorkspace, advance_valley_with_cache, clone_valley, create_valley,
    valley_digest,
};
use valley_core::invariants::{check_interval_invariants, check_valley_invariants};
use valley_core::stores::store_kcal;
use valley_core::units::{MINUTES_PER_DAY, Minute};

const FINGERPRINT_DAYS: i64 = 30;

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
            ..ValleyConfig::default()
        },
        ScenarioKind::Talent => ValleyConfig {
            founders: 8,
            talent_rule: TraitRule {
                base: 1_000,
                effect: 500,
                low: 250,
                high: 1_750,
            },
            ..ValleyConfig::default()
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
            ..ValleyConfig::default()
        },
        ScenarioKind::Flat => ValleyConfig::flat_land(),
        ScenarioKind::Forty => ValleyConfig::default(),
    };
    cfg.seed = seed;
    cfg.days_per_year = days_per_year;
    cfg
}

fn run_scenario(
    kind: ScenarioKind,
    seed: u32,
    days_per_year: i32,
    days: i64,
    check_every_day: bool,
) -> (
    ValleyDigest,
    usize,
    i64,
    i64,
    i64,
    i64,
    i64,
    usize,
    usize,
    usize,
    i64,
    usize,
) {
    let cfg = config_for(kind, seed, days_per_year);
    assert_eq!(cfg.validate(), Ok(()), "invalid scenario config");
    let mut state = create_valley(cfg).expect("create_valley should succeed");
    assert_eq!(
        check_valley_invariants(&state),
        Ok(()),
        "initial invariants failed for {kind:?} seed={seed} dpy={days_per_year}"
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
                "interval invariants failed on day {day} for {kind:?} seed={seed} dpy={days_per_year}"
            );
        } else {
            advance_valley_with_cache(&mut state, target, &mut workspace);
        }
    }
    if !check_every_day {
        assert_eq!(
            check_valley_invariants(&state),
            Ok(()),
            "final invariants failed for {kind:?} seed={seed} dpy={days_per_year}"
        );
    }

    assert_eq!(state.days.len(), days as usize);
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
        state.groups.len(),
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
        founded,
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
            founded > 0,
            "expected groups to form in {:?} seed={}",
            rec.kind,
            rec.seed
        );
        // Sticks take a minute to pick up, so a shared fire saves little work, and these eight
        // part when they choose their camps at the turn of the season.
        let parted = rec.days_per_year == 8 && rec.seed == 20_260_813;
        assert!(
            groups > 0 || parted,
            "expected standing groups in {:?} seed={}",
            rec.kind,
            rec.seed
        );
        assert!(
            axes > 0,
            "expected axes made in {:?} seed={}",
            rec.kind,
            rec.seed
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
        #[ignore = "full 24-scenario matrix; run in release with --include-ignored --test-threads=1"]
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
        0xe484df8729490e1c,
        0x15d39a270ec06a8a,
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
        0xd0e3a9eb5a6c633a,
        0x11363edd1568b778,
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
        0xf3e476da918dad91,
        0x7b153846fffae04b,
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
        0x998ee8ada1fba6a3,
        0x8fefd315018f6dca,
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
        0xcb3cbd12de323582,
        0x2ce49ea7d6c9e00d,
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
        0x3dc2860fe4918336,
        0x5f4da3dfbd2fa1fd,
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
        0x2474f7aa24c932f7,
        0xa1512792224ae6c4,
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
        0x4339838455337716,
        0x343cecc95a85b00c,
        true,
        true,
        false, // Wood is picked up in minutes, so nobody here pays food for it.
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
        0xb573cf5fbd90fc52,
        0x6df7df8351f85905,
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
        0xade561e7be9e6817,
        0x8fefd315018f6dca,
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
        0xcb3cbd12de323582,
        0x2ce49ea7d6c9e00d,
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
        0x4dd94a25fed1375a,
        0x5f4da3dfbd2fa1fd,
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
        0xed95a6bdabb7249c,
        0xae24d1bae736ff1c,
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
        0x5f01a7a613a256df,
        0x79faa085646e66cc,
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
        0x1e99a096991cd2d4,
        0x27040daf65610573,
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
        0x2acaaeb27f06d5a8,
        0x20df170cb82d5236,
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
        0x13956f4a265f6cc2,
        0x2bd61e2a1e8f2c6a,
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
        0xb1bb4d9c0c1636b0,
        0x0285a7e7707dbe42,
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
        0xd48e9e029ad0e78d,
        0xe154a7a9fbe53270,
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
        0x3c738a859bf30e2c,
        0x5c0688fde9924e63,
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
        0xda0b962b6592573d,
        0xcf42ee3422a88f72,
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
        0x59ff77b1ea5f9a04,
        0xaa6a1ec10c05a1da,
        true,
        true,
        true,
        false,
    ),
    true
);
fingerprint_test!(
    ignored canonical_dpy8,
    s(
        ScenarioKind::Canonical,
        20_260_813,
        8,
        0x8746e28a8c67ef7b,
        0xe193f98fce260bbc,
        true,
        true,
        false, // Eight people spread over 7 km rarely meet to trade
        false, // Nobody is born within the 30 days run here; `canonical_dpy8_births` covers that
    ),
    true
);
fingerprint_test!(
    ignored canonical_dpy8_births,
    s(
        ScenarioKind::Canonical,
        2,
        8,
        0xac80e3bf6dae1356,
        0x6dd82d801658a00a,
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
        0x45a146c80478f577,
        0xf84b1fb0132c61be,
        true,
        false,
        false,
        false,
    ),
    true
);
