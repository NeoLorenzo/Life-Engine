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
    // Forty days end in midwinter. With so few people the cold leaves no stores and no camps to look
    // for, so only the valleys of forty have weather.
    cfg.weather = kind == ScenarioKind::Forty;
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
        // the usual skills, some come to an axe in this time and some do not.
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
        0xe1d7e16ef0b9c402,
        0xbfd096e2a2ada9fb,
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
        0xc44cf034906dd5ae,
        0x852a8299077ed8e8,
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
        0xb5e62bb79be60c70,
        0x9056549940c89c28,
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
        0x5af8b2e60246025d,
        0x301c1fcee26e96c1,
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
        0x47462c6fa50298a9,
        0x4e1abe566230112a,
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
        0x4e56d46c856e2d44,
        0x35db7b663c53bdd1,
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
        0x5590155780c3d865,
        0xd26d7b6a3ef07dfa,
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
        0x81f996c7fd120e9a,
        0x85592ef99dd843e1,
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
        0x7cb257b3bd60b853,
        0x1f8d5a1d14c24f56,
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
        0x7feb972864aad6aa,
        0x9f104ef5cd3349c5,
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
        0xc36e6dcc85d19432,
        0xf8a682de290392d8,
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
        0xa2c578c396661f3d,
        0xb18891ae54e671e4,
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
        0x743912c7bb20b7e7,
        0xe39cc2cda0f8e4fe,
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
        0x0b16135a6783ee70,
        0xd223285eb8c90bd8,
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
        0x6422a873b225ea80,
        0x9a9bc6431d52d97c,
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
        0xa34cd05c4a57ee0c,
        0x19e51b4d331e92a2,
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
        0x3f788f6fa48d29c6,
        0x200aaec5336da6cd,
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
        0xb58c247f27713b29,
        0x5279d49553f62e5a,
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
        0x92afcdde57dddee0,
        0xa7caa5bad47733ca,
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
        0xa9884cd0dbed52c5,
        0x456b4d05b8a742f9,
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
        0xd95129b0e7cf95de,
        0x7d12f91906696210,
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
        0x075c7ea18bc3cf55,
        0xffc8b3da6bdecd85,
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
        0x53702ee5badb7d49,
        0xdc260d0b59cce5a5,
        true,
        true,
        false,
        false,
    ),
    true
);

/// Forty people spread over 7 km trade now and then: in one valley within 40 days, in another not
/// within 90. Counted over seeds 1 to 12 on 26 December 2026, wood changed hands in 8 valleys of 12.
/// Three valleys were too few to tell that from chance, so this asks for half of twelve. The same goes
/// for the first axe. They know how to make one: to think of it takes most people longer. In the cold
/// people keep their wood for themselves, so this is without weather.
#[test]
#[ignore = "thirteen valleys of 90 days; run in release with --include-ignored"]
fn people_make_axes_and_trade_wood_within_a_season() {
    let season = |kind: ScenarioKind, seed: u32| {
        let cfg = ValleyConfig {
            weather: false,
            ..config_for(kind, seed, 90).skilled()
        };
        let mut state = create_valley(cfg).expect("create_valley should succeed");
        // Four valleys at a time would fill the memory with events.
        state.record_events = false;
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(90 * MINUTES_PER_DAY), &mut workspace);
        assert_eq!(check_valley_invariants(&state), Ok(()), "seed {seed}");
        (state.totals.axes_made, state.totals.swapped_wood)
    };
    let camp = season(ScenarioKind::Together, 1);
    assert!(camp.0 > 0, "nobody in the camp made an axe");
    let next = std::sync::atomic::AtomicU32::new(1);
    let valleys: Vec<(u32, usize, i64)> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if seed > 12 {
                            return done;
                        }
                        let (axes, wood) = season(ScenarioKind::Forty, seed);
                        done.push((seed, axes, wood));
                    }
                })
            })
            .collect();
        hands
            .into_iter()
            .flat_map(|hand| hand.join().expect("a season"))
            .collect()
    });
    assert!(
        valleys.iter().all(|v| v.1 > 0),
        "seed, axes, wood: {valleys:?}"
    );
    let traded = valleys.iter().filter(|v| v.2 > 0).count();
    assert!(
        traded >= 6,
        "seed, axes, wood that changed hands: {valleys:?}"
    );
}
fingerprint_test!(
    ignored canonical_dpy8,
    s(
        ScenarioKind::Canonical,
        20_260_813,
        8,
        0x4bc10184687d64b5,
        0x4d400daebff2d72e,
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
        0x30abdfee6c7e3a8d,
        0x2ee03bb5c005ec97,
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
        0x9e90281a6b99825e,
        0x4497680585fe1b9b,
        true,
        false,
        false,
        false,
    ),
    true
);
