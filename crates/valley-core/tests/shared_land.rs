//! Building a 7 km land takes far longer than living on it for a day, and most tests start on the
//! same few. Each land is built once and every test settles its own valley on it.

use std::sync::{Arc, Mutex, OnceLock};
use valley_core::config::ValleyConfig;
use valley_core::engine::{self, Land, ValleyState, create_valley_on};
use valley_core::layout::LayoutError;

type Built = Arc<OnceLock<Result<Land, LayoutError>>>;

/// How many lands to keep for the next test. A 7 km one takes about half a gigabyte.
const KEPT: usize = 4;

/// The lands used last, the latest at the end.
static LANDS: Mutex<Vec<(ValleyConfig, Built)>> = Mutex::new(Vec::new());

/// The same valley as [`engine::create_valley`] makes.
pub fn create_valley(config: ValleyConfig) -> Result<ValleyState, LayoutError> {
    let key = Land::config_of(&config);
    let built = {
        let mut lands = LANDS.lock().expect("no test panics while holding the list");
        let built = match lands.iter().position(|(known, _)| *known == key) {
            Some(at) => lands.remove(at).1,
            None => Built::default(),
        };
        lands.push((key, Arc::clone(&built)));
        if lands.len() > KEPT {
            lands.remove(0);
        }
        built
    };
    match built.get_or_init(|| Land::new(&config)) {
        Ok(land) => create_valley_on(config, land),
        Err(error) => Err(error.clone()),
    }
}

#[test]
fn a_shared_land_gives_the_same_valley_as_one_built_for_it() {
    let usual = ValleyConfig::flat_land();
    for config in [
        usual.clone(),
        ValleyConfig {
            founders: 5,
            scattered: false,
            days_per_year: 8,
            invent_per_million_per_hour: 50_000,
            ..usual.clone()
        },
    ] {
        let shared = create_valley(config.clone()).expect("shared land");
        let own = engine::create_valley(config).expect("own land");
        assert_eq!(shared.layout.places, own.layout.places);
        assert_eq!(shared.layout.camp, own.layout.camp);
        assert_eq!(shared.layout.hearths, own.layout.hearths);
        assert_eq!(engine::valley_digest(&shared), engine::valley_digest(&own));
    }
}

#[test]
fn a_land_is_refused_to_a_valley_with_other_land_settings() {
    let usual = ValleyConfig::flat_land();
    let land = Land::new(&usual).expect("land");
    let other = ValleyConfig { seed: 1, ..usual };
    assert!(create_valley_on(other, &land).is_err());
}
