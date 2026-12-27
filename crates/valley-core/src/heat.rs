//! What the weather does to a body: the heat it must make, the wet on its skin, and the cold it
//! runs into when it cannot make enough.
//!
//! A body at rest in the cold loses `9.6 * (37 - air) / clo` kcal an hour for 60 kg. Work makes heat
//! as well, so only what is missing costs food. Beyond what shivering can make, the body cools:
//! that is the heat it owes. Sources and estimates are in `docs/DELTA_SPEC_WEATHER.md`.

use crate::body::first_threshold_minute_for_nature_map;
use crate::calendar::{is_daylight, window_day_index};
use crate::clock::{WakeEntry, WakeKind, WakePhase};
use crate::config::ValleyConfig;
use crate::cooking::burns_for;
use crate::engine::{Forager, ValleyState};
use crate::evenings::fire_away_burns;
use crate::forager::at_hearth;
use crate::huts::{Tier, hut_over};
use crate::kin::{can_walk, fire_warms};
use crate::leaves::{bed_share, cover_of};
use crate::nature::PersonNature;
use crate::staying_dry::guest_in;
use crate::tasks::{ActionReason, Demand, TaskKind, TaskRecord, position_at_map};
use crate::underfoot::pace_in_snow;
use crate::units::{Kcal, Minute, Ml, PointCm};
use crate::weather::sun_height;

/// Inside of the body, in hundredths of a degree.
const BODY: i64 = 3_700;
/// Heat through one clo for each degree and hour, for a body of 60 kg, in thousandths of a kcal.
const PER_DEGREE: i64 = 9_600;
/// Flesh and skin with the blood drawn in, in thousandths of a clo.
const FLESH_CLO: i64 = 900;
/// A whole bed of dry leaves, and what bare ground takes away.
pub(crate) const BED_CLO: i64 = 800;
const BARE_CLO: i64 = 200;
/// Heat that a body lying close on one side saves, in per mille. What animals in a huddle use falls
/// with their number to the power -0.33 (after Gilbert and others 2010): 30 % less for three.
const BESIDE: i64 = 150;
/// Heat that whoever holds a small child against their skin gives it, in kcal an hour: some 0.06 square
/// metres that touch, two degrees apart. Newborns warm up against a parent's skin about as well as in
/// an incubator (Christensson 1996). An estimate.
const HOLDING: i64 = 10;
/// Heat to dry one ml of water off the body, in thousandths of a kcal.
const DRYING: i64 = 580;
/// Water that stays on naked skin, in ml, for a body of 60 kg.
pub(crate) const SKIN_ML: i64 = 150;
/// Rain caught by an upright body, in thousandths of a square metre.
const CATCHES_M2: i64 = 500;
/// The most a body of 60 kg can make by shivering for hours, and with its reserve nearly gone.
const SHIVER: i64 = 250;
const SHIVER_SPENT: i64 = 150;
/// What keeps the warmth in somebody who moves about in water, in thousandths of a clo: water has no
/// still air to offer, and the blood goes to the muscles. At easy work the body then loses heat in
/// water below about 25 degrees, as was measured.
const IN_WATER_CLO: i64 = 460;
/// How much of the wind 10 m up reaches people at work about the valley, among trees and out of them.
const WIND_AT_WORK: i64 = 400;
/// Trees in a patch of a quarter of a hectare for one to be close by.
const SHELTERING_TREES: usize = 10;
/// Heat a chilled body of 60 kg makes beyond what it loses, in kcal an hour.
const REWARMS: i64 = 100;
/// Shivering, in kcal an hour, at which someone draws in their arms and hunches their back.
const HUDDLES: i64 = 60;
/// Heat owed for each degree the inside of a body of 60 kg has cooled, in kcal.
const PER_CORE_DEGREE: i64 = 50;
/// Degrees below 37 at which someone is chilled through, and at which they die.
const CHILLED: i64 = 2;
const FATAL: i64 = 7;
/// Warmth of a lit fire to those lying or sitting at it, in hundredths of a degree.
const FIRE: i64 = 1_000;
/// Warmth of a clear sky with the sun straight above, in hundredths of a degree.
const SUN: i64 = 1_000;
/// Above this, in hundredths of a degree, work makes people sweat 5 % more for each degree.
const SWEATS_ABOVE: i64 = 2_000;

/// How warm someone is, and what the weather asks of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Heat {
    /// When the rest was last reckoned.
    pub since: Minute,
    /// Heat the body owes, in kcal-minutes.
    pub owed: i64,
    /// Water on the skin and in what they wear, in ml-minutes an hour (60 to the ml).
    pub wet: i64,
    /// Heat they need to stay as warm as they are, and what they make, in kcal an hour.
    pub need: i64,
    pub made: i64,
    /// Water that falls on them, less what dries, in ml an hour.
    pub wetting: i64,
    /// Food that the cold alone costs them now, in kcal an hour.
    pub extra: i64,
    /// What they would need here without a fire, and at work out in the open, in kcal an hour.
    pub unwarmed: i64,
    pub open: i64,
}

/// What lies between somebody and the weather.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Place {
    /// Air around them, in hundredths of a degree.
    pub air: i64,
    /// Warmth that a fire or the sun throws on them, in hundredths of a degree.
    pub glow: i64,
    /// The part of `glow` that comes from a fire.
    pub fire: i64,
    /// Wind at the body, in cm a second.
    pub wind: i64,
    /// Rain that reaches them, in thousandths of a mm an hour.
    pub rain: i64,
    /// What they lie in and wear, in thousandths of a clo.
    pub cover: i64,
    /// Whether water is on them.
    pub wet: bool,
    /// Whether someone holds them against their body.
    pub held: bool,
    /// How many lie close against them.
    pub beside: i64,
    /// Snow on the ground, in mm.
    pub snow_mm: i32,
    /// Whether `air` is the water they are in.
    pub in_water: bool,
}

/// The layer of still air on the skin, thinned by wind of `wind` cm a second, in thousandths of a
/// clo: `1 / (0.61 + 0.19 * sqrt(wind))` (Burton and Edholm 1955). People make 0.2 m/s themselves.
fn air_clo(wind: i64) -> i64 {
    1_000_000 / (610 + 190 * (wind.max(20) * 100).isqrt() / 10)
}

/// Water that dries off a wet body of 60 kg, in ml an hour.
fn dries(place: &Place) -> i64 {
    // Warm air takes up more water than cold.
    let warm = 500 + (place.air + place.glow).clamp(0, 3_000) / 3;
    (80 + place.wind / 4).min(250) * warm / 1_000
}

/// Heat a resting body of 60 kg must make in `place`, in kcal an hour.
pub fn heat_need(place: &Place) -> i64 {
    let on_the_skin = air_clo(place.wind) + place.cover;
    let clo = if place.in_water {
        IN_WATER_CLO
    } else {
        FLESH_CLO + on_the_skin
    };
    let gap = (BODY - place.air - place.glow).max(0);
    let dry = PER_DEGREE * gap / clo / 100;
    // A fire dries people with its own heat. Otherwise it is taken from the skin, which gets cooler and so
    // loses less to the air: only a part comes out of the body, through the flesh.
    let drying = if place.wet && !place.in_water && place.glow < FIRE / 2 {
        dries(place) * DRYING / 1_000 * on_the_skin.max(0) / clo
    } else {
        0
    };
    let all = dry + drying;
    if place.held {
        all / 2
    } else {
        all * (1_000 - BESIDE * place.beside.min(2)) / 1_000
    }
}

/// Skin of a body against one of 60 kg, in per mille: it grows with the weight to the power 2/3.
fn skin(config: &ValleyConfig, nature: &PersonNature) -> i64 {
    let share = i64::from(nature.weight_kg.0) * 1_000_000 / i64::from(config.reference_body_kg.0);
    let mut root = 1;
    while (root + 1) * (root + 1) * (root + 1) <= share {
        root += 1;
    }
    root * root / 10
}

/// `of` a body of 60 kg, for this one.
fn by_weight(config: &ValleyConfig, nature: &PersonNature, of: i64) -> i64 {
    of * i64::from(nature.weight_kg.0) / i64::from(config.reference_body_kg.0)
}

/// How much of the wind up in the open reaches a person at `patch`, in per mille, by its trees.
fn wind_among_trees(state: &ValleyState, patch: usize) -> i64 {
    let trees = state.layout.places.trees_in(patch).len() as i64;
    let side = i64::from(crate::places::PATCH_CM) / 100;
    let per_hectare = trees * 10_000 / (side * side).max(1);
    600 - 350 * per_hectare.min(150) / 150
}

/// Whether trees in leaf stand about `at` to shelter under.
pub(crate) fn leaf_shelter(state: &ValleyState, at: PointCm, minute: Minute) -> bool {
    let places = &state.layout.places;
    let trees = places.trees_in(places.patch_at(at.x.0, at.y.0)).len();
    let config = &state.config;
    trees >= SHELTERING_TREES
        && window_day_index(config, config.leaf_season, minute)
            .index
            .is_some()
}

/// Whether someone at `task` lies in bed.
fn lies_down(task: &TaskRecord) -> bool {
    task.kind == TaskKind::Sleep || task.reason == ActionReason::WarmingUp
}

/// Warmth that the sun throws on people in the open, in hundredths of a degree.
pub(crate) fn sun_glow(state: &ValleyState, minute: Minute) -> i64 {
    let sun = i64::from(sun_height(&state.config, minute).max(0));
    SUN * sun / 1_000 * i64::from(1_000 - state.sky.now.cloud) / 1_000
}

/// The weather that reaches `id` where they are at `minute`.
pub(crate) fn place_of(state: &ValleyState, id: usize, minute: Minute) -> Place {
    let (config, sky, person) = (&state.config, &state.sky, &state.foragers[id]);
    let task = person.task.as_ref();
    if let Some(water) = crate::swimming::water_round(state, person) {
        return Place {
            air: water,
            in_water: true,
            ..Place::default()
        };
    }
    let at = position_at_map(&state.route_paths, person.position, task, minute);
    let places = &state.layout.places;
    let patch = places.patch_at(at.x.0, at.y.0);
    let height = places
        .places_in(patch)
        .next()
        .map_or(sky.heights[0], |place| state.place_heights[place]);
    let air = sky.air(height);
    let among = wind_among_trees(state, patch);
    let mut place = Place {
        air: i64::from(air),
        wind: i64::from(sky.now.wind) * among / 1_000,
        rain: i64::from(sky.now.rain(air)),
        cover: i64::from(person.worn_clo()),
        wet: person.heat.wet > 0,
        held: !can_walk(config, person),
        snow_mm: sky.snow_mm(height),
        ..Place::default()
    };
    let still = task.is_none_or(|task| !matches!(task.kind, TaskKind::Walk | TaskKind::Carried));
    let home = still && at_hearth(person);
    let roof = home.then_some(id).and_then(|id| hut_over(state, id));
    let roof = roof.or_else(|| guest_in(state, id).filter(|_| still));
    // The fire is outside.
    let out = task.is_some_and(|task| task.reason == ActionReason::ByTheFire);
    let guest = || fire_away_burns(&state.foragers, &state.groups, person).is_some();
    let sits_up = task.is_some_and(|task| task.reason.sits_up()) && !place.held;
    // The fire of a camp does not reach whoever sits by their bed.
    let apart = sits_up && home && person.group_id.is_some();
    let burns = || fire_warms(&state.foragers, &state.groups, person);
    let mut fire = if still && !apart && (home || guest()) && burns() {
        FIRE
    } else {
        0
    };
    if let Some(hut) = roof {
        let hut = &state.huts[hut];
        let cover = i64::from(cover_of(config, hut).0);
        let (lets_in, warmer, holds) = match hut.tier {
            Tier::LeanTo => (400, 200, 0),
            Tier::BarkHut => (100, 400, 500),
            Tier::PostHouse => (0, 500, 500),
        };
        place.wind = place.wind * (1_000 - (1_000 - lets_in) * cover / 1_000) / 1_000;
        if !out {
            place.rain = place.rain * (1_000 - cover) / 1_000;
        }
        place.air += warmer * cover / 1_000;
        if fire > 0 {
            fire += holds;
        }
    } else {
        if leaf_shelter(state, at, minute) {
            // Close to a trunk little comes through; between the trees, most of it.
            let close = still && task.is_some_and(|task| task.reason == ActionReason::OutOfTheRain);
            place.rain = place.rain * if close { 1 } else { 2 } / 3;
        }
        place.glow = sun_glow(state, minute);
    }
    place.fire = fire * 600 / (600 + place.wind);
    place.glow += place.fire;
    let bed = || if home { bed_share(state, id) } else { 0 };
    let lying = |bed| (BED_CLO + BARE_CLO) * bed / 1_000 - BARE_CLO;
    if task.is_some_and(|task| task.kind == TaskKind::Sleep) {
        place.cover += lying(bed());
    } else if sits_up {
        // Half as much of them touches the ground as when they lie. At home they sit on their bed.
        let off = match task.is_some_and(|task| task.reason == ActionReason::RestingAtHome) {
            true => bed().min(1_000),
            false => 1_000 * i64::from(crate::camp_care::on_a_log(state, id)),
        };
        place.cover -= BARE_CLO * (1_000 - off) / 2_000;
    } else if task.is_some_and(|task| task.reason == ActionReason::WarmingUp) {
        // Awake, nobody lies down where sitting up is warmer.
        place.cover += lying(bed()).max(0);
    }
    if home && task.is_some_and(lies_down) {
        let close = |other: &Forager| {
            other.id != id
                && other.alive
                && other.hearth == person.hearth
                && other.position == person.position
                && can_walk(config, other)
                && other.task.as_ref().is_some_and(lies_down)
        };
        place.beside = state.foragers.iter().filter(|other| close(other)).count() as i64;
    }
    place
}

/// Water that would stay on `id` in an hour of sitting by the fire at `at`, where they are or live, in
/// ml for a body of 60 kg: what falls on them there, less what dries.
pub(crate) fn wetting_by_the_fire(
    state: &ValleyState,
    id: usize,
    at: PointCm,
    minute: Minute,
) -> i64 {
    let (person, sky) = (&state.foragers[id], &state.sky);
    let places = &state.layout.places;
    let falls = i64::from(sky.now.rain(sky.now.air));
    let rain = if leaf_shelter(state, at, minute) {
        falls * 2 / 3
    } else {
        falls
    };
    let among = wind_among_trees(state, places.patch_at(at.x.0, at.y.0));
    let wind = i64::from(sky.now.wind) * among / 1_000;
    let lit = if at == person.position {
        fire_warms(&state.foragers, &state.groups, person)
    } else {
        burns_for(state, id, minute)
    };
    let glow = if lit { FIRE * 600 / (600 + wind) } else { 0 };
    let place = Place {
        air: i64::from(sky.now.air),
        glow,
        wind,
        ..Place::default()
    };
    rain * CATCHES_M2 / 1_000 - dries(&place)
}

impl Forager {
    /// What they wear, in thousandths of a clo.
    pub fn worn_clo(&self) -> i32 {
        self.clothes.clo()
    }

    /// Water on them, in ml.
    pub fn wet_ml(&self) -> i32 {
        (self.heat.wet / 60) as i32
    }

    /// Heat their body owes, in kcal.
    pub fn owes_heat(&self) -> i64 {
        self.heat.owed / 60
    }

    /// The inside of their body, in hundredths of a degree.
    pub fn core(&self, config: &ValleyConfig) -> i32 {
        let degree = by_weight(config, &self.nature, PER_CORE_DEGREE).max(1);
        (BODY - self.owes_heat() * 100 / degree) as i32
    }

    /// Whether they are too cold to do anything but get warm.
    pub fn chilled(&self, config: &ValleyConfig) -> bool {
        i64::from(self.core(config)) <= BODY - CHILLED * 100
    }

    /// Whether they pull in their arms: they shiver hard, or rain falls on them.
    pub fn huddles(&self) -> bool {
        self.heat.owed > 0 || self.heat.wetting > 0 || self.heat.extra >= HUDDLES
    }

    /// Whether they have cooled so far that the heart stops.
    pub(crate) fn frozen(&self, config: &ValleyConfig) -> bool {
        config.weather && i64::from(self.core(config)) <= BODY - FATAL * 100
    }
}

/// Settles what the time since the last reckoning did to `id`: how wet they are, and how cold.
pub(crate) fn settle_heat(state: &mut ValleyState, id: usize, minute: Minute) {
    let config = &state.config;
    let person = &mut state.foragers[id];
    let held = by_weight(config, &person.nature, SKIN_ML) * 60;
    let heat = &mut person.heat;
    let passed = (minute.0 - heat.since.0).max(0);
    heat.since = minute;
    heat.owed = (heat.owed + (heat.need - heat.made) * passed).max(0);
    heat.wet = (heat.wet + heat.wetting * passed).clamp(0, held);
}

/// Reckons what the weather asks of `id` from `minute` on, and lets it cost them food.
pub(crate) fn feel_the_air(state: &mut ValleyState, id: usize, minute: Minute) {
    if !state.config.weather || !state.foragers[id].alive {
        return;
    }
    settle_heat(state, id, minute);
    let place = place_of(state, id, minute);
    let (config, person) = (&state.config, &state.foragers[id]);
    let size = skin(config, &person.nature);
    let need = heat_need(&place) * size / 1_000;
    let spent = i64::from(person.energy_kcal.0) * 5 < i64::from(person.nature.reserve_max_kcal.0);
    let most = by_weight(
        config,
        &person.nature,
        if spent { SHIVER_SPENT } else { SHIVER },
    );
    let Some(task) = person.task.as_ref() else {
        return;
    };
    let work = i64::from(task.energy_per_hour.0);
    // Whoever has cooled shivers until they are warm again.
    let owes = person.heat.owed > 0;
    let warmed = need
        + if owes {
            by_weight(config, &person.nature, REWARMS)
        } else {
            0
        };
    let shivering = warmed.min(most);
    let given = if place.held {
        (warmed - work.max(shivering)).clamp(0, HOLDING)
    } else {
        0
    };
    let made = work.max(shivering) + given;
    // Rain in thousandths of a mm on half a square metre gives thousandths of a litre.
    let caught = place.rain * CATCHES_M2 / 1_000 * size / 1_000;
    let hot = (place.air + place.glow - SWEATS_ABOVE).max(0);
    let sweat = if task.feels_the_cold() || task.kind == TaskKind::Rest {
        0
    } else {
        i64::from(config.water_extra_ml_per_kcal.0) * work * hot / 2_000
    };
    // Changes of a few kcal are not worth a new reckoning of when they will be hungry.
    let demand = Demand {
        minute,
        kcal_per_hour: Kcal(((shivering + 2) / 5 * 5) as i32),
        sweat_ml_per_hour: Ml(((sweat + 10) / 20 * 20) as i32),
    };
    let wetting = if place.in_water {
        // Wet all over within the minute.
        by_weight(config, &person.nature, SKIN_ML) * 60
    } else {
        caught - dries(&place) * size / 1_000
    };
    let unwarmed = heat_need(&Place {
        glow: place.glow - place.fire,
        ..place
    }) * size
        / 1_000;
    let open = heat_need(&Place {
        air: i64::from(state.sky.now.air),
        wind: i64::from(state.sky.now.wind) * WIND_AT_WORK / 1_000,
        cover: i64::from(person.worn_clo()),
        ..Place::default()
    }) * size
        / 1_000;
    let ground_frozen = state.sky.ground_frozen();
    let person = &mut state.foragers[id];
    person.ground_frozen = ground_frozen;
    person.snow_mm = place.snow_mm;
    person.nature.pace = pace_in_snow(place.snow_mm);
    person.heat = Heat {
        need,
        made,
        wetting,
        extra: made - given - work,
        unwarmed,
        open,
        ..person.heat
    };
    let task = person.task.as_mut().expect("read above");
    let same = task.demands.last().is_some_and(|last| {
        last.kcal_per_hour == demand.kcal_per_hour
            && last.sweat_ml_per_hour == demand.sweat_ml_per_hour
    });
    let idle = i64::from(demand.kcal_per_hour.0) <= work && demand.sweat_ml_per_hour.0 == 0;
    if same || (idle && task.demands.is_empty() && task.kind != TaskKind::Walk) {
        return;
    }
    task.demands.push(demand);
    if minute == task.start_minute {
        // Whoever starts the task looks ahead themself.
        return;
    }
    look_ahead(state, id, minute);
}

/// Works out when `id` will be hungry, thirsty or dead, and has them wake then.
pub(crate) fn look_ahead(state: &mut ValleyState, id: usize, minute: Minute) {
    let person = &state.foragers[id];
    let task = person.task.as_ref().expect("only those at something feel");
    let threshold = first_threshold_minute_for_nature_map(
        &state.config,
        &person.nature,
        task,
        Some(&state.body_routes),
    );
    let end = task.end_minute;
    state
        .queue
        .cancel_person(id as u32, Some(WakeKind::Threshold));
    if let Some(threshold) = threshold
        && threshold.minute < end
    {
        state.queue.schedule(WakeEntry::new(
            minute.max(threshold.minute),
            WakePhase::Person,
            id as u32,
            WakeKind::Threshold,
        ));
    }
}

/// How cold the nights were, as everyone who slept through the last ones felt them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nights {
    /// Air and wind of the last nights, the newest counting most.
    pub air: i32,
    pub wind: i32,
}

/// Dark hours that the feeling for the nights looks back on: about three nights.
const NIGHTS_HOURS: i32 = 30;

impl Nights {
    /// The nights on the way to the valley, as cold as the first hour there is a little before dawn.
    pub(crate) fn new(config: &ValleyConfig, sky: &crate::weather::Sky) -> Self {
        let mut nights = Self {
            air: sky.now.air,
            wind: sky.now.wind,
        };
        for hour in 1..=i64::from(NIGHTS_HOURS) {
            let past = crate::weather::weather_of_hour(config, config.seed, Minute(-60 * hour));
            if is_night(config, Minute(-60 * hour)) {
                nights.hour(past.air, past.wind);
            }
        }
        nights
    }

    /// One hour of the night.
    pub(crate) fn hour(&mut self, air: i32, wind: i32) {
        let toward = |from: i32, to: i32| {
            let step = (to - from) / NIGHTS_HOURS;
            from + if step == 0 {
                (to - from).signum()
            } else {
                step
            }
        };
        self.air = toward(self.air, air);
        self.wind = toward(self.wind, wind);
    }

    /// `config` with the prices of a night as cold as the last ones: what lying in the open, by a
    /// fire, under a roof or on bare ground costs a sleeper of 60 kg.
    pub fn prices(&self, config: &ValleyConfig) -> ValleyConfig {
        if !config.weather {
            return config.clone();
        }
        let asleep = i64::from(config.sleep_kcal_per_hour.0);
        let wind = i64::from(self.wind) * 300 / 1_000;
        let open = Place {
            air: i64::from(self.air),
            wind,
            cover: BED_CLO,
            ..Place::default()
        };
        let lean_to = Place {
            air: open.air + 200,
            wind: wind * 400 / 1_000,
            ..open
        };
        let closed = Place {
            air: open.air + 400,
            wind: wind * 100 / 1_000,
            ..open
        };
        let bare = Place {
            cover: -BARE_CLO,
            ..open
        };
        let by_fire = |place: &Place| Place {
            glow: FIRE * 600 / (600 + place.wind),
            ..*place
        };
        // Heat that a sleeper cannot make they owe, and make later.
        let costs = |place: &Place| heat_need(place).max(asleep);
        let price = |kcal: i64| Kcal(kcal as i32);
        let under_closed = costs(&closed);
        let under_open = costs(&lean_to).max(under_closed);
        let outside = costs(&open).max(under_open + 1);
        // What a roof saves whoever has a fire already.
        let fire = asleep + costs(&by_fire(&open)) - costs(&by_fire(&lean_to));
        ValleyConfig {
            cold_sleep_kcal_per_hour: price(outside),
            hut_sleep_kcal_per_hour: price(under_open),
            closed_sleep_kcal_per_hour: price(under_closed),
            fire_sleep_kcal_per_hour: price(fire),
            bare_ground_kcal_per_hour: price(costs(&by_fire(&bare)) - costs(&by_fire(&open))),
            ..config.clone()
        }
    }
}

/// Whether nights like the last ones, or one like this very hour, are colder than `id`, as wet as they
/// are now, can shiver against where they sleep, once the fire is out. No night is warmer than its day.
pub(crate) fn nights_freeze(state: &ValleyState, id: usize) -> bool {
    let (config, person) = (&state.config, &state.foragers[id]);
    nights_to_come(state, id).iter().any(|place| {
        heat_need(place) * skin(config, &person.nature) / 1_000
            > by_weight(config, &person.nature, SHIVER)
    })
}

/// Where `id` would sleep, as wet as they are now, with the fire out: in a night like the last ones, and
/// in one like this very hour.
fn nights_to_come(state: &ValleyState, id: usize) -> [Place; 2] {
    let person = &state.foragers[id];
    let roof = hut_over(state, id).is_some();
    let cover = i64::from(person.worn_clo()) + (BED_CLO + BARE_CLO) * bed_share(state, id) / 1_000
        - BARE_CLO;
    let sky = &state.sky.now;
    [(state.nights.air, state.nights.wind), (sky.air, sky.wind)].map(|(air, wind)| Place {
        air: i64::from(air) + if roof { 200 } else { 0 },
        wind: i64::from(wind) * if roof { 120 } else { 300 } / 1_000,
        cover,
        wet: person.heat.wet > 0,
        ..Place::default()
    })
}

/// Food that an hour by a fire would save `id` in the colder of the nights they reckon with. What they
/// cannot shiver up at once they owe, and make later.
pub(crate) fn a_fire_saves(state: &ValleyState, id: usize) -> i64 {
    let (config, nature) = (&state.config, &state.foragers[id].nature);
    let asleep = i64::from(nature.rates.sleep_kcal_per_hour.0);
    let costs = |place: &Place| (heat_need(place) * skin(config, nature) / 1_000).max(asleep);
    let saves = nights_to_come(state, id).map(|out| {
        let lit = Place {
            glow: FIRE * 600 / (600 + out.wind),
            ..out
        };
        costs(&out) - costs(&lit)
    });
    saves[0].max(saves[1])
}

/// Whether `id` can work sitting up by the fire that burns where they are without cooling, by shivering
/// if they must.
pub(crate) fn fire_is_warm_enough(state: &ValleyState, id: usize, minute: Minute) -> bool {
    let (config, person) = (&state.config, &state.foragers[id]);
    // Awake at work, nobody lies in a bed or close against others.
    let place = Place {
        cover: i64::from(person.worn_clo()),
        beside: 0,
        ..place_of(state, id, minute)
    };
    place.fire > 0
        && !person.chilled(config)
        && heat_need(&place) * skin(config, &person.nature) / 1_000
            <= by_weight(config, &person.nature, SHIVER)
}

/// Whether the dark hours of the night are running.
pub(crate) fn is_night(config: &ValleyConfig, minute: Minute) -> bool {
    !is_daylight(config, minute)
}
