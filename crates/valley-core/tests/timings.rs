//! Whoever adds a timing says which clock it goes by. A year here is short, and people still eat and
//! work by the day, so a number of days or a rate means nothing until that is said. The clocks are
//! in `docs/DELTA_SPEC_SAME_TIME.md`, and what turns them into days of the valley in `src/year.rs`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use valley_core::config::TIMING_SPECS;

/// The clock that a timing without a line in `TIMING_SPECS` goes by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clock {
    /// Body and work: the same in days, hours and minutes whatever the year.
    Day,
    /// Nature's clock: the same share of a year.
    Year,
    /// A yearly amount that people use up by the day.
    Amount,
    /// Learning: an hour counts for more in a short year.
    Learning,
    /// Not a timing: how many there are of something, or what is in it.
    None,
}
use Clock::{Amount, Day, Learning, None as No, Year};

/// Settings without a number of their own in `TIMING_SPECS`.
const SETTINGS: &[(&str, Clock)] = &[
    ("arrival_per_mille", Year),
    ("berry_season", Year),
    ("nut_season", Year),
    ("leaf_season", Year),
    ("bark_season", Year),
    ("nettle_season", Year),
    ("daylight_swing_per_mille", Year),
    ("founder_age_years", Year),
    ("learns_from_age_milli", Year),
    ("pair_from_years", Year),
    ("last_birth_years", Year),
    ("fecund_per_mille_per_cycle", Year),
    ("growth_by_age", Year),
    ("metabolism_by_age", Year),
    ("walk_by_age", Year),
    ("work_by_age", Year),
    ("range_by_age", Year),
    ("death_per_million_by_age", Year),
    ("poor_year_per_mille", Year),
    ("good_year_per_mille", Year),
    ("bad_year_rule", Year),
    ("berry_year_factors", Amount),
    ("hazel_year_factors", Amount),
    ("fish_kg_per_hectare", Amount),
    ("tree_wood_kg", Amount),
    ("founder_forage_hours", Learning),
    ("founder_wood_hours", Learning),
    ("founder_craft_hours", Learning),
    ("founder_build_hours", Learning),
    ("skill_rules", Learning),
    ("trap_idea_per_million", Learning),
    ("shelter_seen_per_mille", Learning),
    ("welcome_minutes", Day),
    // Each of their own settings has a line in a list of its own.
    ("wild", No),
    ("ducks", No),
    ("bracken", No),
    ("nets", No),
    ("outside", No),
    // A switch.
    ("weather", No),
    ("pole_minutes", Day),
    ("spear_minutes", Day),
    ("stave_minutes", Day),
    ("bow_minutes", Day),
    ("shaft_minutes", Day),
    ("arrow_minutes", Day),
    ("bow_lasts_shots", Day),
    ("trap_catch_per_mille", Day),
    ("walk_cm_per_second", Day),
    ("welcome_minutes", Day),
    ("drink_ml_per_second", Day),
    ("hand_fish_kcal_per_hour", Day),
    ("night_fire_rule", Day),
    // The hours in it are work on one axe.
    ("axe_techniques", Day),
];

/// The settings of the ducks. They are met one by one, so there are as many as in life, and they live
/// by the year.
const DUCK_SETTINGS: &[(&str, Clock)] = &[
    ("most_pairs", No),
    ("pair_apart", No),
    ("away_season", Year),
    ("nest_season", Year),
    ("least_clutch", No),
    ("most_clutch", No),
    ("brood_days", Year),
    ("fledge_days", Year),
    ("nest_loss_per_day", Year),
    ("deaths_per_year", Year),
    ("first_year_deaths_per_year", Year),
    ("duckling_deaths_per_year", Year),
    ("grams", No),
    ("kcal", No),
    ("egg_kcal", No),
    ("egg_grams", No),
    ("egg_keeps_hours", Day),
    ("take_eggs_minutes", Day),
];

/// The settings of the land outside. Animals there are met one by one, so there are as many as in
/// life, and a year of any length has one year's young and one spring.
const OUTSIDE_SETTINGS: &[(&str, Clock)] = &[
    ("red_deer_per_10_km2", No),
    ("roe_deer_per_10_km2", No),
    ("hares_per_km2", No),
    ("far_stags", No),
    ("far_hinds", No),
    ("far_roe", No),
    ("stags_go_cm", No),
    ("hinds_go_cm", No),
    ("roe_go_cm", No),
    ("young_stags", Year),
    ("young_hinds", Year),
    ("young_bucks", Year),
    ("young_does", Year),
    ("ducks", Year),
];

/// The settings of bracken. What a clump holds is the same in a year of any length.
const BRACKEN_SETTINGS: &[(&str, Clock)] = &[
    ("clumps_per_hectare", No),
    ("clump_kg", No),
    ("comes_up", Year),
    ("full_grown", Year),
    ("turns_brown", Year),
    ("winter_loss", Year),
    ("pull_kg_per_hour", Day),
];

/// The settings of what people set at the water's edge. All of it is work and wear.
const NET_SETTINGS: &[(&str, Clock)] = &[
    ("basket_minutes", Day),
    ("basket_lasts_days", Day),
    ("basket_grams_per_day", Day),
    ("basket_holds", No),
    ("net_cord", No),
    ("net_knot_minutes", Day),
    ("net_least_m2", No),
    ("net_most_m2", No),
    ("net_grams_per_m2_day", Day),
    ("net_lasts_days", Day),
    ("noose_cord", No),
    ("noose_minutes", Day),
    ("noose_lasts_days", Day),
    ("noose_catch_per_day", Day),
    ("set_minutes", Day),
    ("tend_minutes", Day),
];

/// The same for the settings of the wild foods.
const WILD_SETTINGS: &[(&str, Clock)] = &[
    ("burdock_per_hectare", No),
    ("reedmace_per_mille", No),
    ("burdock_kcal", Amount),
    ("reedmace_kcal", Amount),
    ("root_growth_per_mille", Year),
    ("root_seeding_per_mille", Year),
    ("stick_kcal_per_hour", Day),
    ("hand_dig_kcal_per_hour", Day),
    ("reedmace_kcal_per_hour", Day),
    ("root_kcal_per_kg", No),
    ("root_keeps_hours", Day),
    ("stick_wood", No),
    ("stick_make_minutes", Day),
    ("stick_lasts_minutes", Day),
    ("oak_per_mille", No),
    ("acorn_season", Year),
    ("acorn_year_factors", Amount),
    ("acorn_kcal_per_year", Amount),
    ("acorn_loss_per_mille_per_day", Year),
    ("acorn_kcal_per_hour", Day),
    ("acorn_kcal_per_kg", No),
    ("acorn_keeps_hours", Day),
    ("leach_minutes_per_kg", Day),
    ("meal_kcal_per_kg", No),
    ("mushrooms_per_hectare", No),
    ("harmful_per_mille", No),
    ("mushroom_season", Year),
    ("mushroom_year_factors", Amount),
    ("mushroom_kcal_per_year", Amount),
    ("mushroom_loss_per_mille_per_day", Year),
    ("mushroom_kcal_per_hour", Day),
    ("mushroom_kcal_per_kg", No),
    ("mushroom_keeps_hours", Day),
    ("mushroom_ill_hours", Day),
    ("mushroom_deaths_per_mille", No),
    ("lost_day_kcal", Day),
];

/// Settings that say how much, how big or how many, and that a longer year would not change. A name
/// that ends in one of [`SIZES`] and holds none of [`TIME_WORDS`] need not stand here.
const SIZES_BY_NAME: &[&str] = &[
    "seed",
    "scattered",
    "ice_flow_turn_steps",
    "founder_skills",
    "trap_wood",
    "spear_wood",
    "fell_wood",
    "hut_fall_per_mille",
    "hut_unlash_per_mille",
    "hut_break_per_mille",
    "wood_load",
    "wood_armful",
    "logs_per_tree",
    "bark_cm_per_tree",
    "post_house_logs",
    "post_house_place_logs",
    "axe_wood",
    "spit_wood",
    "rack_wood",
    "floor_wood",
    "crib_wood",
    "axe_trade",
    "bed_leaves",
    "leaf_load",
    "bed_skins",
    "fish_sizes",
    "flakes_per_stone",
    "nettles_per_bush",
    "hares_per_km2",
    "red_deer_per_km2",
    "roe_deer_per_km2",
    "trust_per_mille",
    "hearsay_trust_per_mille",
    "grave_bare_hands_per_mille",
    "grave_cover_wood",
    "drumlin_min_aspect_per_mille",
    "kettle_depth_per_mille",
    "moderate_slowdown_per_mille",
    "steep_down_slowdown_per_mille",
    "trap_kill_per_mille",
    "raw_yield_per_mille",
    "dried_weight_per_mille",
    "height_weight_per_mille",
    "height_grip_per_mille",
    "weight_grip_per_mille",
    "trait_correlations_per_mille",
    "transfer_per_mille",
    "founder_tranchet_per_mille",
    "founder_ground_per_mille",
    "carry_below_per_mille",
    "load_slowdown_per_mille",
    "thirst_body_per_mille",
    "urgent_thirst_body_per_mille",
    "fatal_water_loss_body_per_mille",
    "weak_per_mille",
    "starving_per_mille",
];

const SIZES: &[&str] = &[
    "_cm",
    "_dm2",
    "_m2",
    "_m3",
    "_kg",
    "_grams",
    "_kcal",
    "_ml",
    "_litres",
    "_percent",
    "_count",
    "_remembered",
    "_hectares",
    "_per_hectare",
    "_rule",
    "founders",
];

/// Words that give a timing away.
const TIME_WORDS: &[&str] = &[
    "second", "minute", "hour", "day", "night", "month", "season", "year", "cycle", "age", "idea",
    "seen", "fade", "loss", "lasts", "growth", "delay", "wait",
];

/// Constants in the code that hold a time or a rate, by file.
const CONSTANTS: &[(&str, &str, Clock)] = &[
    ("acorns.rs", "LEAST_MINUTES", Day),
    ("asking.rs", "SETS_OUT_FROM", Day),
    ("damp.rs", "SKIN_LOSES_MINUTES", Day),
    ("ducks.rs", "STAY_SECONDS", Day),
    ("ducks.rs", "SWIM_CM_PER_SECOND", Day),
    ("ducks.rs", "FLY_CM_PER_SECOND", Day),
    ("ducks.rs", "NEST_IN_MIND_MINUTES", Day),
    ("nets.rs", "SPOT_DAYS", Day),
    ("nets.rs", "SPELL_MINUTES", Day),
    ("nets.rs", "DAYS_REMEMBERED", Day),
    ("shore.rs", "LOOK_DAYS", Day),
    ("stones.rs", "DAYS", Day),
    ("asking.rs", "WAITS_AFTER_DUSK", Day),
    ("burial.rs", "SPELL_MINUTES", Day),
    ("burial.rs", "DAY_OF_WORK", Day),
    ("camp_care.rs", "LOG_MINUTES", Day),
    ("camp_care.rs", "SETTLES_DAYS", Day),
    ("camp_care.rs", "LOG_YEARS", Year),
    ("comfort.rs", "NIGHTS", Day),
    ("comfort.rs", "NIGHT_MINUTES", Day),
    ("comfort.rs", "WORTH_MINUTES", Day),
    ("carcass.rs", "KCAL_PER_MINUTE", Day),
    ("cooking.rs", "COOK_MINUTES", Day),
    ("calendar.rs", "HALF_DAY_GAIN", Year),
    ("deer.rs", "TURN_SECONDS", Day),
    ("deer.rs", "GATHER_SECONDS", Day),
    ("deer.rs", "FILE_SECONDS", Day),
    ("deer.rs", "SPREAD_SECONDS", Day),
    ("deer.rs", "DRINK_SECONDS", Day),
    ("deer.rs", "CALM_SECONDS", Day),
    ("deer.rs", "WARY_SECONDS", Day),
    ("evenings.rs", "WAITS_MINUTES", Day),
    ("swimming.rs", "FILL_MINUTES", Day),
    ("tales.rs", "TELLS_AGAIN_DAYS", Day),
    ("forager.rs", "EVENING_MINUTES", Day),
    ("forager.rs", "TRAP_NIGHTS", Day),
    ("forager.rs", "WORK_IN_A_DAY", Day),
    ("forager.rs", "FAMILY_STORE_DAYS", Day),
    ("forager.rs", "VISIT_MINUTES", Day),
    ("hares.rs", "YOUNG_LOOK_ROUND_DAYS", Year),
    ("hares.rs", "HOP_CM_PER_SECOND", Day),
    ("hares.rs", "FLIGHT_CM_PER_SECOND", Day),
    ("hares.rs", "GRAZE_SECONDS", Day),
    ("hares.rs", "SETTLE_SECONDS", Day),
    ("hares.rs", "STOP_SECONDS", Day),
    ("homes.rs", "LEISURE_MINUTES", Day),
    ("homes.rs", "PARTNER_MINUTES", Day),
    ("homes.rs", "PACKING_MINUTES", Day),
    ("hunting.rs", "SIGHT_MINUTES", Day),
    ("hunting.rs", "WAITS_MINUTES", Day),
    ("hunting.rs", "TRAIL_MINUTES", Day),
    ("hunting.rs", "HOPED_KCAL_PER_HOUR", Day),
    ("hunting.rs", "HOPED_HOURS", Day),
    ("hunt.rs", "ENOUGH_DAYS", Day),
    ("hunt.rs", "AGAIN_MINUTES", Day),
    ("huts.rs", "DAYS_TO_BUILD", Day),
    ("lore.rs", "A_DAY_KCAL", Day),
    ("sleep.rs", "DRAIN_MINUTES", Day),
    ("sleep.rs", "BUILD_MINUTES", Day),
    ("sleep.rs", "NIGHT_MIDDLE", Day),
    ("sleep.rs", "NIGHT_FOLLOWS", Day),
    ("trade.rs", "NIGHT_HOURS", Day),
    ("traps.rs", "SIGN_DAYS", Day),
    ("traps.rs", "PINNED_MINUTES", Day),
    ("traps.rs", "NIGHTS_REMEMBERED", Day),
    ("weapons.rs", "LOG_CS", Day),
    ("weapons.rs", "LIES_MINUTES", Day),
    ("wounds.rs", "NURSES_SECONDS", Day),
    ("wounds.rs", "HEALS_MINUTES", Day),
    ("weather.rs", "WARMEST_HOUR", Day),
    ("weather.rs", "MELT_PER_DEGREE_DAY", Day),
    ("weather.rs", "SETTLES_HOURS", Day),
    ("heat.rs", "NIGHTS_HOURS", Day),
    ("underfoot.rs", "ICE_LASTS", Day),
];

/// Names of units, not of timings.
const UNITS: &[&str] = &[
    "MINUTE",
    "HOUR",
    "SECOND",
    "MINUTE_CS",
    "DAY_SECONDS",
    "MINUTES_PER_DAY",
    "SECONDS_PER_MINUTE",
    "SECONDS_PER_HOUR",
    "TIME_UNITS_PER_MINUTE",
    "REAL_DAYS",
    "TIMING_SPECS",
];

fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, into: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).expect("read valley-core/src") {
            let path = entry.expect("a file").path();
            if path.is_dir() {
                walk(&path, into);
            } else if path.extension().is_some_and(|e| e == "rs") {
                into.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut paths,
    );
    paths.sort();
    let name = |p: &PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
    let text = |p: &PathBuf| fs::read_to_string(p).expect("read a source file");
    paths
        .iter()
        .map(|p| (name(p), without_tests(&text(p))))
        .collect()
}

/// The code of a file without its comments and its tests, which stand at its end.
fn without_tests(source: &str) -> String {
    let code = source.replace("\r\n", "\n");
    let code = code.split("\n#[cfg(test)]\nmod ").next().unwrap();
    let bare = |line: &str| line.split("//").next().unwrap().to_string();
    code.lines().map(bare).collect::<Vec<_>>().join("\n")
}

/// Fields of the settings that nobody has given a clock or called a size.
fn settings_without_a_clock(config: &str) -> Vec<String> {
    let body = config.split("pub struct ValleyConfig {").nth(1).unwrap();
    let body = body.split("\n}").next().unwrap();
    let known = |name: &str| {
        let size = SIZES.iter().any(|end| name.ends_with(end))
            && !TIME_WORDS.iter().any(|word| name.contains(word));
        size || SIZES_BY_NAME.contains(&name)
            || TIMING_SPECS.iter().any(|spec| spec.name == name)
            || SETTINGS.iter().any(|(setting, _)| *setting == name)
    };
    body.lines()
        .filter_map(|line| line.trim().strip_prefix("pub ")?.split_once(':'))
        .map(|(name, _)| name.to_string())
        .filter(|name| !known(name))
        .collect()
}

/// Constants of `file` that look like a time by their name or by what they are made of.
fn timed_constants(code: &str) -> Vec<String> {
    let words = [
        "SECOND", "MINUTE", "HOUR", "DAY", "NIGHT", "MONTH", "YEAR", "WAIT",
    ];
    let made_of = ["MINUTES_PER_DAY", "1_440", "86_400", "MINUTE_CS"];
    let mut found = Vec::new();
    for item in code.split("const ").skip(1) {
        let Some((name, rest)) = item.split_once(':') else {
            continue;
        };
        if !name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            continue;
        }
        let value = rest.split(';').next().unwrap();
        let timed = words.iter().any(|w| name.contains(w)) || name.ends_with("_CS");
        if (timed || made_of.iter().any(|m| value.contains(m))) && !UNITS.contains(&name) {
            found.push(name.to_string());
        }
    }
    found
}

/// Lines with a 365 in them. A bound of a setting may be one.
fn literal_years(code: &str) -> Vec<String> {
    code.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("min:") && !line.starts_with("max:"))
        .filter(|line| {
            line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|word| ["365", "365_000", "365i64", "365_i64"].contains(&word))
        })
        .map(str::to_string)
        .collect()
}

#[test]
fn every_setting_says_which_clock_it_goes_by() {
    let config = sources().into_iter().find(|(name, _)| name == "config.rs");
    let missing = settings_without_a_clock(&config.expect("config.rs").1);
    assert!(
        missing.is_empty(),
        "Say how these change with the length of the year: a line in TIMING_SPECS, or one in this \
         file if they are no single number or no timing: {missing:?}"
    );
}

#[test]
fn every_setting_of_the_wild_foods_says_which_clock_it_goes_by() {
    says_its_clocks("wild_foods.rs", "WildFoods", WILD_SETTINGS);
    says_its_clocks("bracken.rs", "BrackenRules", BRACKEN_SETTINGS);
    says_its_clocks("ducks.rs", "DuckRules", DUCK_SETTINGS);
    says_its_clocks("nets.rs", "NetRules", NET_SETTINGS);
    says_its_clocks("outside.rs", "OutsideRules", OUTSIDE_SETTINGS);
}

/// Every field of the settings `rules` in `file` is in `list`, and nothing else.
fn says_its_clocks(file: &str, rules: &str, list: &[(&str, Clock)]) {
    let code = sources()
        .into_iter()
        .find(|(name, _)| name == file)
        .expect("a file of settings")
        .1;
    let body = code
        .split(&format!("pub struct {rules} {{"))
        .nth(1)
        .unwrap();
    let fields: BTreeSet<_> = body
        .split("\n}")
        .next()
        .unwrap()
        .lines()
        .filter_map(|line| Some(line.trim().strip_prefix("pub ")?.split_once(':')?.0))
        .collect();
    let listed: BTreeSet<_> = list.iter().map(|(name, _)| *name).collect();
    assert_eq!(fields, listed, "{rules}");
}

#[test]
fn every_time_in_the_code_says_which_clock_it_goes_by() {
    let mut found = BTreeSet::new();
    for (file, code) in sources() {
        for name in timed_constants(&code) {
            found.insert((file.clone(), name));
        }
    }
    let listed: BTreeSet<_> = CONSTANTS
        .iter()
        .map(|(file, name, _)| (file.to_string(), name.to_string()))
        .collect();
    let new: Vec<_> = found.difference(&listed).collect();
    assert!(
        new.is_empty(),
        "Say in CONSTANTS which clock these go by, and use src/year.rs if it is the year's: {new:?}"
    );
    let gone: Vec<_> = listed.difference(&found).collect();
    assert!(gone.is_empty(), "No longer in the code: {gone:?}");
}

#[test]
fn only_one_module_knows_how_long_a_real_year_is() {
    let found: Vec<_> = sources()
        .into_iter()
        .filter(|(file, _)| file != "year.rs")
        .flat_map(|(file, code)| {
            literal_years(&code)
                .into_iter()
                .map(move |l| (file.clone(), l))
        })
        .collect();
    assert!(found.is_empty(), "Use src/year.rs instead: {found:?}");
}

#[test]
fn the_checks_find_what_they_look_for() {
    let config = "pub struct ValleyConfig {\n    pub oak_rot_days: i32,\n    pub oak_cm: Cm,\n    \
                  pub oak_growth_cm: Cm,\n    pub oak_per_mille: PerMille,\n    pub hut_days: i32,\n}\n";
    assert_eq!(
        settings_without_a_clock(config),
        ["oak_rot_days", "oak_growth_cm", "oak_per_mille"]
    );
    let code = "const MOULTS: i64 = 9 * MINUTES_PER_DAY;\npub const fn day(a: i64) {}\n\
                const NEST_DAYS: i64 = 9;\nconst EARS: i64 = 2;";
    assert_eq!(timed_constants(code), ["MOULTS", "NEST_DAYS"]);
    assert_eq!(literal_years("a * 365 / b\nmax: 365,\nx1365").len(), 1);
    let clocks = SETTINGS
        .iter()
        .map(|s| s.1)
        .chain(CONSTANTS.iter().map(|c| c.2));
    assert!(clocks.into_iter().any(|clock| clock == Learning));
}
