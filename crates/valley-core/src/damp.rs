//! What lies about a home gets wet in the rain and dries again, and people carry it under their roof.
//!
//! Water is reckoned in thousandths of a mm of rain. Sources and estimates are in
//! `docs/CALIBRATION.md`.

use crate::comfort::sleepers_in;
use crate::config::ValleyConfig;
use crate::cooking::burns_for;
use crate::engine::{Forager, ValleyState};
use crate::forager::at_hearth;
use crate::heat::leaf_shelter;
use crate::household::{home_wood, members};
use crate::huts::{Hut, Tier, hut_over};
use crate::leaves::cover_of;
use crate::nature::trait_factor;
use crate::staying_dry::dry_roof;
use crate::store_tiers::store_ml;
use crate::stores::store_kcal;
use crate::tidy::settle_stack;
use crate::units::{Kg, Minute};

/// Rain that soaks a bed through: 10 kg of leaves on 1.2 square metres hold 2 litres a kg.
const BED_HOLDS: i64 = 17_000;
/// Rain that soaks the skins in a bed: they hold twice their weight too, but weigh a tenth.
const SKINS_HOLD: i64 = BED_HOLDS / 10;
/// Rain that soaks a pile of sticks, and the outside of a heap of nuts. Estimates.
const WOOD_HOLDS: i64 = 6_000;
const FOOD_HOLDS: i64 = 5_000;
/// Rain, in thousandths of a mm an hour, below which things dry rather than get wet.
pub const WETS: i64 = 100;
/// Hours of drying that an hour of rain costs a skin: that hour, and the one that dries it again.
const SKIN_LOSES_MINUTES: i64 = 120;
/// How high things are stacked beside the beds, in dm.
const STACKED_DM: i64 = 5;
/// Room a kg of sticks and a stretched hare skin take up, in litres. Estimates.
const WOOD_LITRES: i64 = 3;
const SKIN_LITRES: i64 = 5;
/// What a litre of stored food and a stretched skin weigh, in grams.
const FOOD_GRAMS: i64 = 450;
const SKIN_GRAMS: i64 = 100;
/// Part of the sky covered, in per mille, that makes the careful carry things in.
const OVERCAST: i32 = 800;

/// What of the household's stock is wet, and what lies under their roof. The one who has the stock
/// has this too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Kept {
    /// Wet firewood, in grams.
    pub wet_wood: i64,
    /// Wet food, in kcal.
    pub wet_food: i64,
    pub wood_inside: Kg,
    pub food_inside: i64,
}

impl Kept {
    pub(crate) fn add(&mut self, other: Self) {
        self.wet_wood += other.wet_wood;
        self.wet_food += other.wet_food;
        self.wood_inside.0 += other.wood_inside.0;
        self.food_inside += other.food_inside;
    }

    /// Every amount in it, for the fingerprint and the bounds.
    pub fn amounts(&self) -> [i64; 4] {
        [
            self.wet_wood,
            self.wet_food,
            i64::from(self.wood_inside.0),
            self.food_inside,
        ]
    }

    /// The part of it that goes with a part of the stock.
    pub(crate) fn part(&self, part: impl Fn(i64) -> i64) -> Self {
        Self {
            wet_wood: part(self.wet_wood),
            wet_food: part(self.wet_food),
            wood_inside: Kg(part(i64::from(self.wood_inside.0)) as i32),
            food_inside: part(self.food_inside),
        }
    }
}

/// `wet` of `whole` after an hour in which `rain` fell on `outside` of it, or air took up `dries`.
fn soak(wet: i64, whole: i64, outside: i64, rain: i64, dries: i64, holds: i64) -> i64 {
    let wet = wet.min(whole);
    if rain >= WETS {
        // What is wet already lies outside, as far as there is so much there.
        wet.max((wet + outside * rain / holds).min(outside))
    } else {
        (wet - (whole * dries / holds).max(1)).max(0)
    }
}

/// Water that the air takes up in an hour.
fn dries(state: &ValleyState, by_a_fire: bool) -> i64 {
    let air = 40 + i64::from(state.sky.now.air).clamp(0, 3_000) / 20;
    if by_a_fire { air * 2 } else { air }
}

/// Every hour: rain wets what lies outside, and air and fire dry it.
pub(crate) fn wet_and_dry(state: &mut ValleyState, minute: Minute) {
    if !state.config.weather {
        return;
    }
    let falls = i64::from(state.sky.now.rain(state.sky.now.air));
    for id in 0..state.foragers.len() {
        let person = &state.foragers[id];
        if !person.alive {
            continue;
        }
        let roof = hut_over(state, id);
        let rain = if leaf_shelter(state, person.hearth, minute) {
            falls * 2 / 3
        } else {
            falls
        };
        let leaks = roof.map_or(1_000, |hut| {
            1_000 - i64::from(cover_of(&state.config, &state.huts[hut]).0)
        });
        let dries = dries(state, burns_for(state, id, minute));
        let (food, wood) = (
            store_kcal(&person.store),
            i64::from(home_wood(person).0) * 1_000,
        );
        // Whoever is at home pulls the skins to where the roof is whole.
        let skins_out = !(roof.is_some() && at_hearth(person));
        let person = &mut state.foragers[id];
        if roof.is_none() {
            (person.kept.wood_inside, person.kept.food_inside) = (Kg::ZERO, 0);
            person.skins.inside = 0;
        }
        let kept = &mut person.kept;
        kept.food_inside = kept.food_inside.min(food);
        kept.wood_inside = kept.wood_inside.min(Kg((wood / 1_000) as i32));
        // What lies under the holes of a roof gets as wet as what lies outside.
        let wood_inside = i64::from(kept.wood_inside.0) * 1_000;
        let outside = wood - wood_inside + wood_inside * leaks / 1_000;
        kept.wet_wood = soak(kept.wet_wood, wood, outside, rain, dries, WOOD_HOLDS);
        let outside = food - kept.food_inside + kept.food_inside * leaks / 1_000;
        kept.wet_food = soak(kept.wet_food, food, outside, rain, dries, FOOD_HOLDS);
        let falls_in = rain * leaks / 1_000;
        let bed = soak(
            i64::from(person.bed_wet),
            1_000,
            1_000,
            falls_in,
            dries,
            BED_HOLDS,
        );
        person.bed_wet = bed as i32;
        let skins = &mut person.skins;
        let falls_on = if skins_out { falls_in } else { 0 };
        let wet = i64::from(skins.soft_wet);
        skins.soft_wet = soak(wet, 1_000, 1_000, falls_on, dries, SKINS_HOLD) as i32;
        skins.inside = skins.inside.min(skins.drying.len());
        for (i, skin) in skins.drying.iter_mut().enumerate() {
            if (if i < skins.inside { falls_in } else { rain }) >= WETS {
                skin.dry.0 += SKIN_LOSES_MINUTES;
                skin.wet += 60;
            }
        }
    }
}

/// What the wet does to food each night, on top of damp and mice, in kcal.
pub(crate) fn wet_food(person: &Forager) -> i64 {
    person.kept.wet_food.min(store_kcal(&person.store))
}

/// `id` has just put `given` of their wood on a fire. The dry goes first; half of the rest boils off
/// its own water, so that much more is gone. On a camp's fire it comes out of the pile there.
pub(crate) fn burn_wet(state: &mut ValleyState, id: usize, given: Kg, camp: Option<usize>) {
    let person = &mut state.foragers[id];
    let left = i64::from(home_wood(person).0);
    let wet = person
        .kept
        .wet_wood
        .min((left + i64::from(given.0)) * 1_000);
    let wet_given = (wet / 1_000 - left).max(0);
    if wet_given == 0 {
        return;
    }
    let wasted = match camp {
        Some(gid) => {
            let group = &mut state.groups[gid];
            let wasted = (wet_given as i32 / 2).min(group.fire_wood.0);
            group.fire_wood.0 -= wasted;
            group.fire_burned += i64::from(wasted);
            person.kept.wet_wood = wet - wet_given * 1_000;
            wasted
        }
        None => {
            let wasted = wet_given.min(left) as i32;
            person.wood.0 -= wasted;
            person.kept.wet_wood = wet - (wet_given + i64::from(wasted)) * 1_000;
            settle_stack(person);
            wasted
        }
    };
    state.totals.burned_wood += i64::from(wasted);
    state.today.burned_wood += i64::from(wasted);
}

/// Room for belongings under `hut`, in litres: the floor that nobody lies on.
fn room(state: &ValleyState, hut: &Hut) -> i64 {
    let config: &ValleyConfig = &state.config;
    let place = match hut.tier {
        Tier::PostHouse => config.post_house_place_dm2,
        _ => config.hut_place_dm2,
    };
    let free = i64::from(hut.sleeps) - sleepers_in(state, hut).count() as i64;
    (i64::from(config.hut_base_dm2) + free.max(0) * i64::from(place)) * STACKED_DM
}

fn litres_inside(config: &ValleyConfig, person: &Forager) -> i64 {
    person.skins.inside as i64 * SKIN_LITRES
        + food_litres(config, person, person.kept.food_inside)
        + i64::from(person.kept.wood_inside.0) * WOOD_LITRES
}

/// Room that `kcal` of what `person` stores takes up.
fn food_litres(config: &ValleyConfig, person: &Forager, kcal: i64) -> i64 {
    let all = store_kcal(&person.store).max(1);
    let litres = store_ml(config, &person.store) / 1_000;
    (litres * kcal.min(all) + all - 1) / all
}

/// What of the belongings lying outside would go in, the most precious first.
struct Load {
    skins: Vec<(usize, usize)>,
    food: i64,
    wood: Kg,
    grams: i64,
}

fn load(state: &ValleyState, id: usize) -> Option<Load> {
    let (config, person) = (&state.config, &state.foragers[id]);
    if !at_hearth(person) || person.nature.work_per_mille.0 < 1_000 {
        return None;
    }
    let keeper = &state.foragers[person.household];
    let hut = dry_roof(state, id)?;
    let inside: i64 = (state.foragers.iter())
        .filter(|p| p.alive && hut_over(state, p.id) == Some(hut))
        .map(|p| litres_inside(config, p))
        .sum();
    let mut free = room(state, &state.huts[hut]) - inside;
    let mut load = Load {
        skins: Vec::new(),
        food: 0,
        wood: Kg::ZERO,
        grams: 0,
    };
    for p in members(state, id) {
        if p.hearth != person.hearth {
            continue;
        }
        let fits = (free.max(0) / SKIN_LITRES) as usize;
        let some = (p.skins.drying.len().saturating_sub(p.skins.inside)).min(fits);
        if some > 0 {
            load.skins.push((p.id, some));
            free -= some as i64 * SKIN_LITRES;
            load.grams += some as i64 * SKIN_GRAMS;
        }
    }
    if hut_over(state, keeper.id) == Some(hut) {
        let food = store_kcal(&keeper.store) - keeper.kept.food_inside;
        let litres = food_litres(config, keeper, food);
        if food > 0 && free > 0 {
            load.food = if litres <= free {
                food
            } else {
                food * free / litres
            };
            let taken = litres.min(free);
            free -= taken;
            load.grams += taken * FOOD_GRAMS;
        }
        let wood = home_wood(keeper).0 - keeper.kept.wood_inside.0;
        load.wood = Kg(i64::from(wood).min(free / WOOD_LITRES).max(0) as i32);
        load.grams += i64::from(load.wood.0) * 1_000;
    }
    (load.grams > 0).then_some(load)
}

/// How much `id` would carry in now, if they care to: anyone when it rains, and those more careful than
/// most once the sky is covered.
pub(crate) fn bring_in(state: &ValleyState, id: usize) -> Option<Kg> {
    let (config, person, now) = (&state.config, &state.foragers[id], &state.sky.now);
    if !config.weather {
        return None;
    }
    let careful = trait_factor(
        config.conscientiousness_rule,
        person.nature.traits.conscientiousness,
    ) > config.conscientiousness_rule.base;
    let rains = i64::from(now.rain(now.air)) >= WETS;
    if !(rains || careful && now.cloud >= OVERCAST) {
        return None;
    }
    let grams = load(state, id)?.grams;
    Some(Kg((grams / 1_000).max(1) as i32))
}

/// `id` has carried `kg` under their roof, the most precious first.
pub(crate) fn carry_in(state: &mut ValleyState, id: usize, kg: i32) {
    let Some(load) = load(state, id) else {
        return;
    };
    let mut grams = i64::from(kg) * 1_000;
    if grams <= 0 {
        return;
    }
    for (owner, some) in load.skins {
        state.foragers[owner].skins.inside += some;
        grams -= some as i64 * SKIN_GRAMS;
    }
    let home = state.foragers[id].household;
    let litres = food_litres(&state.config, &state.foragers[home], load.food);
    let can = (grams / FOOD_GRAMS).max(0);
    let keeper = &mut state.foragers[home];
    keeper.kept.food_inside += if can + 1 >= litres {
        load.food
    } else {
        load.food * can / litres
    };
    grams -= litres.min(can) * FOOD_GRAMS;
    let wood = load.wood.0.min(((grams + 999) / 1_000).max(0) as i32);
    keeper.kept.wood_inside.0 += wood;
    // What is in there does not lie about.
    keeper.stacked = keeper.stacked.max(keeper.kept.wood_inside);
    settle_stack(keeper);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::create_valley;
    use crate::food::{FoodKind, FoodLot};
    use crate::hides::Drying;
    use crate::units::{Kcal, MINUTES_PER_DAY};

    const RAIN: i32 = 2_000;

    /// Midnight in winter, so no tree is in leaf, with goods at the home of person 0.
    fn home() -> ValleyState {
        let config = ValleyConfig {
            weather: true,
            ..ValleyConfig::flat_land()
        };
        let mut state = create_valley(config).expect("land");
        state.minute = Minute(300 * MINUTES_PER_DAY);
        for person in &mut state.foragers {
            person.hut_id = None;
        }
        let p = &mut state.foragers[0];
        p.household = 0;
        p.position = p.hearth;
        p.wood = Kg(30);
        p.trip_wood = Kg::ZERO;
        p.store = vec![FoodLot::new(FoodKind::Nuts, Kcal(100_000), Minute(0))];
        p.skins.drying = vec![
            Drying {
                dry: Minute(9_000_000),
                wet: 0
            };
            2
        ];
        state
    }

    /// `hours` of weather in which `rain` falls.
    fn hours(state: &mut ValleyState, rain: i32, hours: i64) {
        (state.sky.now.air, state.sky.now.fall) = (1_600, rain);
        for _ in 0..hours {
            wet_and_dry(state, state.minute);
        }
    }

    #[test]
    fn rain_soaks_what_lies_outside_and_dry_air_dries_it_again() {
        let mut state = home();
        hours(&mut state, RAIN, 1);
        let kept = state.foragers[0].kept;
        assert!((1..30_000).contains(&kept.wet_wood), "{kept:?}");
        hours(&mut state, RAIN, 12);
        let p = &state.foragers[0];
        assert_eq!((p.kept.wet_wood, p.kept.wet_food), (30_000, 100_000));
        assert_eq!(p.bed_wet, 1_000);
        assert_eq!(p.skins.drying[0].wet, 13 * 60);
        assert_eq!(p.skins.drying[0].dry, Minute(9_000_000 + 13 * 120));
        // Sticks take two or three days, a bed most of a week.
        hours(&mut state, 0, 36);
        assert!(state.foragers[0].kept.wet_wood > 0);
        hours(&mut state, 0, 36);
        let p = &state.foragers[0];
        assert_eq!((p.kept.wet_wood, p.kept.wet_food), (0, 0));
        assert!(p.bed_wet > 0);
        hours(&mut state, 0, 5 * 24);
        assert_eq!(state.foragers[0].bed_wet, 0);
    }

    #[test]
    fn a_skin_that_hangs_in_the_rain_too_long_rots() {
        let mut state = home();
        let keeps = i64::from(state.config.skin_keeps_cold_hours);
        hours(&mut state, RAIN, keeps);
        let now = state.minute;
        crate::hides::age_skins(&mut state, now);
        assert!(state.foragers[0].skins.drying.is_empty());
        assert_eq!(state.traps.skins_rotted, 2);
    }

    #[test]
    fn a_soaked_bed_keeps_in_half_the_warmth() {
        let mut state = home();
        let whole = state.config.bed_leaves;
        let p = &mut state.foragers[0];
        (p.bed.at, p.bed.leaves) = (p.hearth, whole);
        let dry = crate::leaves::bed_share(&state, 0);
        state.foragers[0].bed_wet = 1_000;
        assert_eq!(crate::leaves::bed_share(&state, 0) * 2, dry);
    }

    #[test]
    fn skins_on_a_bed_are_pulled_out_of_the_rain_and_dry_long_before_the_leaves() {
        let mut state = home();
        let p = &mut state.foragers[0];
        (p.bed.at, p.bed.leaves) = (p.hearth, Kg(5));
        p.skins.soft = 5;
        hours(&mut state, RAIN, 13);
        let p = &state.foragers[0];
        assert_eq!((p.skins.soft_wet, p.bed_wet), (1_000, 1_000), "no roof");
        hours(&mut state, 0, 24);
        let p = &state.foragers[0];
        assert_eq!(p.skins.soft_wet, 0);
        assert!(p.bed_wet > 800);
        roof(&mut state, 1);
        state.huts[0].leaves.0 /= 2;
        hours(&mut state, RAIN, 6);
        assert_eq!(state.foragers[0].skins.soft_wet, 0);
        state.foragers[0].position.x.0 += 10_000;
        hours(&mut state, RAIN, 6);
        assert!(state.foragers[0].skins.soft_wet > 0, "nobody at home");
    }

    #[test]
    fn dry_wood_burns_first_and_wet_wood_twice_as_fast() {
        let mut state = home();
        state.foragers[0].kept.wet_wood = 10_000;
        let burned = state.totals.burned_wood;
        // 25 of 30 kg lie there after 5 went on the fire, 10 of them wet.
        state.foragers[0].wood = Kg(25);
        burn_wet(&mut state, 0, Kg(5), None);
        assert_eq!(state.foragers[0].wood, Kg(25));
        state.foragers[0].wood = Kg(8);
        burn_wet(&mut state, 0, Kg(2), None);
        assert_eq!(state.foragers[0].wood, Kg(6));
        assert_eq!(state.foragers[0].kept.wet_wood, 6_000);
        assert_eq!(state.totals.burned_wood, burned + 2);
    }

    /// Gives person 0 a whole shelter with places for `sleeps`.
    fn roof(state: &mut ValleyState, sleeps: i32) {
        let hearth = state.foragers[0].hearth;
        let leaves = crate::huts::hut_leaves(&state.config, sleeps);
        let id = state.huts.len();
        state.huts.push(Hut {
            id,
            builder_id: 0,
            hearth,
            position: hearth,
            tier: Tier::LeanTo,
            becomes: Tier::LeanTo,
            sleeps,
            planned: sleeps,
            wood: crate::huts::hut_wood(&state.config, sleeps),
            ties: crate::huts::hut_ties(&state.config, sleeps),
            bark: crate::units::Cm(0),
            logs: 0,
            worked_minutes: 0,
            leaves,
            bracken: Kg::ZERO,
            begun_minute: state.minute,
            abandoned_minute: None,
            worn: crate::wear::Stuff::default(),
            mending: None,
            renewed: crate::wear::Stuff::default(),
            fallen: None,
        });
        state.foragers[0].hut_id = Some(id);
    }

    #[test]
    fn people_carry_in_what_fits_and_it_stays_dry() {
        let mut state = home();
        state.foragers[0].nature.work_per_mille.0 = 1_000;
        (state.sky.now.air, state.sky.now.fall) = (1_600, RAIN);
        assert_eq!(bring_in(&state, 0), None, "no roof");
        roof(&mut state, 1);
        let kg = bring_in(&state, 0).expect("something to carry");
        carry_in(&mut state, 0, kg.0 + 15);
        let p = &state.foragers[0];
        assert_eq!((p.skins.inside, p.kept.food_inside), (2, 100_000));
        assert_eq!(p.kept.wood_inside, Kg(30));
        assert_eq!(bring_in(&state, 0), None, "all in");
        hours(&mut state, RAIN, 10);
        let p = &state.foragers[0];
        assert_eq!((p.kept.wet_wood, p.kept.wet_food), (0, 0));
        assert_eq!((p.skins.drying[1].wet, p.bed_wet), (0, 0));
    }

    #[test]
    fn a_bare_frame_keeps_nothing_dry_and_nobody_carries_things_under_it() {
        let mut state = home();
        state.foragers[0].nature.work_per_mille.0 = 1_000;
        roof(&mut state, 1);
        let whole = state.huts[0].leaves;
        (state.sky.now.air, state.sky.now.fall) = (1_600, RAIN);
        carry_in(&mut state, 0, 90);
        assert_eq!(state.foragers[0].kept.wood_inside, Kg(30));
        // Under half a cover half of it gets wet.
        state.huts[0].leaves = Kg(whole.0 / 2);
        hours(&mut state, RAIN, 20);
        let kept = state.foragers[0].kept;
        assert!((13_000..=17_000).contains(&kept.wet_wood), "{kept:?}");
        state.huts[0].leaves = Kg::ZERO;
        hours(&mut state, RAIN, 20);
        let p = &state.foragers[0];
        assert_eq!((p.kept.wet_wood, p.kept.wet_food), (30_000, 100_000));
        assert!(p.skins.drying[0].wet > 0);
        (
            state.foragers[0].kept.wood_inside,
            state.foragers[0].kept.food_inside,
        ) = (Kg::ZERO, 0);
        state.foragers[0].skins.inside = 0;
        assert_eq!(bring_in(&state, 0), None);
    }

    #[test]
    fn a_downpour_puts_out_a_fire_under_a_bare_frame() {
        let mut state = home();
        roof(&mut state, 1);
        (state.sky.now.air, state.sky.now.fall) = (1_600, 4_000);
        assert!(!crate::warming::fire_drowns(&state, 0), "a whole roof");
        state.huts[0].leaves = Kg::ZERO;
        assert!(crate::warming::fire_drowns(&state, 0), "bare poles");
    }

    #[test]
    fn a_full_shelter_takes_skins_and_food_before_wood() {
        let mut state = home();
        state.foragers[0].nature.work_per_mille.0 = 1_000;
        state.foragers[0].wood = Kg(900);
        roof(&mut state, 1);
        let load = load(&state, 0).expect("something to carry");
        assert_eq!((load.skins.len(), load.food), (1, 100_000));
        assert!((1..900).contains(&load.wood.0), "{}", load.wood.0);
    }

    #[test]
    fn the_careful_carry_things_in_before_the_rain() {
        let mut state = home();
        state.foragers[0].nature.work_per_mille.0 = 1_000;
        roof(&mut state, 1);
        (state.sky.now.fall, state.sky.now.cloud) = (0, 900);
        state.foragers[0].nature.traits.conscientiousness = -1_000;
        assert_eq!(bring_in(&state, 0), None);
        state.foragers[0].nature.traits.conscientiousness = 1_000;
        assert!(bring_in(&state, 0).is_some());
        state.sky.now.cloud = 100;
        assert_eq!(bring_in(&state, 0), None);
    }
}
