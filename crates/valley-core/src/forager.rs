//! Complete pure `&ForagerView` agent priority rules, food/wood/water goal search, practice,
//! and leisure walks ported from `archive/ts-browser-life19:src/valley/forager.ts`.
//!
//! Enforces Principle #2 by accepting only a read-only [`ForagerView`] holding the single
//! agent's body, memory, family, and same-minute local observations — never `&ValleyState`.

mod bathing;
mod fetching;
pub(crate) mod hunt;
mod shore;
mod stones;

use std::collections::BTreeMap;

use self::stones::fetch_stones;
pub(crate) use self::stones::stones_on_the_way;
use crate::acorns::{acorn_rate, leaching, once_sweet};
use crate::asking::{HelpNear, Host, in_time};
use crate::axes::{best_technique, farthest_on_the_way, make_seconds, nearest_known};
use crate::bank_search::{
    body_box, body_distance_bound, is_puddle, knows_bank_within, nearest_banks_scratch,
};
use crate::body::water_thresholds;
use crate::bracken::{bracken_of_a_clump, fronds_since, roof_to_be_had};
use crate::burial::Duty;
use crate::calendar::{day_of_year, days_to_window, dusk_minute, is_warm_half, window_days};
pub use crate::calendar::{is_daylight, minute_of_day};
use crate::camp_care::Care;
use crate::clothes::Making;
use crate::config::ValleyConfig;
use crate::cooking::{
    HomeFire, SPITS_ROUND_A_FIRE, Structure, by_hand_per_hour, cooks_later, on_spit_per_hour,
    spit_pays, with_cooking,
};
use crate::cord::{
    Job, bark_peels, cord_per_hour, fibre_grown_since, fibre_of, fits_a_fish, food_room_kcal,
    gear_minutes, hands_full, nettles_stand, stick_load, strap_pays, tray_pays,
};
use crate::drying::{hang_per_hour, rack_pays, store_pays};
use crate::ducks::nest_task;
use crate::engine::{Forager, TripGoal};
use crate::evenings::Evening;
use crate::fire::{campfire_burn, night_hours_left};
use crate::food::{
    FoodKind, FoodLot, carried_by_food, carried_kcal, raw_kcal, ready_kcal, shelf_life_of,
};
use crate::geometry::{distance, distance_sq};
use crate::hides::SkinWork;
use crate::hunting::{HuntSeen, Way};
use crate::huts::{Roof, wood_for_tonight};
use crate::leaves::{Bedding, LeafPlace, leaf_load, leaves_of_a_tree, leaves_pay};
use crate::lore::Skill;
use crate::mushrooms::{is_ill, mushroom_rate, picks_here, risk_per_hour};
use crate::nature::{PersonNature, trait_factor, wood_armful};
use crate::perception::{Checked, CropSeen};
use crate::places::{PlaceTable, crop_of, laden_bush, pick_rate, thicket_capacity};
use crate::routes::{
    KnowledgeCache, NavMap, SharedNavScratch, cached_height, estimate_minutes, frontier_toward,
    known_components_ref, nearest_frontier_scratch, route_triangle_scratch,
    standing_triangle_scratch,
};
use crate::shots::Mark;
use crate::skills::{DerivedSkills, practice_budget};
use crate::sleep::sleepy;
use crate::staying_dry::Refuge;
use crate::stones::LeftStones;
use crate::stones::within_reach;
use crate::store_tiers::{StoreTier, is_full, next_known};
use crate::stores::{cracked_per_hour, day_kcal, store_kcal, unshelled_per_hour};
use crate::taking_apart::{OldShelter, carrying, sheets_save};
use crate::tales::Hearsay;
use crate::tasks::{ActionReason, Load, TaskKind, food_kg, load_kg, loaded_speed};
use crate::tidy::{Mess, mess_bearable};
use crate::trade::{buying_pays, known_terms, selling_pays, spare_wood, wanted_wood};
use crate::traps::{OwnTrap, TRAP_WOOD_CM, TrapNeed, build_minutes};
use crate::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, Ml, PerMille, PointCm};
use crate::vessels::{HomeWater, bucket_pays, drink_at_home};
use crate::view::PlaceKind;
use crate::wading::wades;
use crate::warming::{Feel, away_from_the_weather, back_to_bed};
use crate::water::CellHeap;
use crate::ways::{WalkFound, find_walk_scratch};
use crate::wild_foods::{crop_rule, dig_rate, dig_rate_with};
use crate::year::{MILLION, REAL_DAYS, loss_over};
pub(crate) use fetching::water_from_home;

/// Precomputes every place's terrain height once for a layout.
pub fn build_place_heights(nav: &NavMap, places: &PlaceTable) -> Vec<i32> {
    let mut cache = BTreeMap::new();
    (0..places.count)
        .map(|id| {
            cached_height(
                &nav.mesh,
                PointCm::new(Cm(places.x[id]), Cm(places.y[id])),
                &mut cache,
            )
        })
        .collect()
}

/// Exact integer rational score (`num / den`, `den > 0`) representing expected kcal/hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Score {
    num: i64,
    den: i64,
}

impl Score {
    const NEG_ONE: Self = Self { num: -1, den: 1 };

    #[inline]
    const fn whole(val: i64) -> Self {
        Self { num: val, den: 1 }
    }

    #[inline]
    const fn of_rate(rate: i32, travel_minutes: i64) -> Self {
        Self {
            num: 3_600i64 * rate as i64,
            den: travel_minutes * 60 + 3_600,
        }
    }

    /// Food gathered in an hour's work, or less where `stock` runs out sooner, over the time spent
    /// walking there and working.
    #[inline]
    fn of_work(rate: i32, stock: i32, travel_minutes: i64) -> Self {
        if stock >= rate {
            return Self::of_rate(rate, travel_minutes);
        }
        let (rate, stock) = (i64::from(rate), i64::from(stock));
        Self {
            num: 3_600 * stock,
            den: travel_minutes * 60 + (3_600 * stock + rate - 1).div_euclid(rate),
        }
    }

    #[inline]
    fn gt(self, other: Self) -> bool {
        if self.num.unsigned_abs() < 2_000_000_000
            && other.num.unsigned_abs() < 2_000_000_000
            && (self.den as u64) < 2_000_000_000
            && (other.den as u64) < 2_000_000_000
        {
            self.num * other.den > other.num * self.den
        } else {
            i128::from(self.num) * i128::from(other.den)
                > i128::from(other.num) * i128::from(self.den)
        }
    }

    #[inline]
    fn lt(self, other: Self) -> bool {
        if self.num.unsigned_abs() < 2_000_000_000
            && other.num.unsigned_abs() < 2_000_000_000
            && (self.den as u64) < 2_000_000_000
            && (other.den as u64) < 2_000_000_000
        {
            self.num * other.den < other.num * self.den
        } else {
            i128::from(self.num) * i128::from(other.den)
                < i128::from(other.num) * i128::from(self.den)
        }
    }

    #[inline]
    fn eq_val(self, other: Self) -> bool {
        if self.num.unsigned_abs() < 2_000_000_000
            && other.num.unsigned_abs() < 2_000_000_000
            && (self.den as u64) < 2_000_000_000
            && (other.den as u64) < 2_000_000_000
        {
            self.num * other.den == other.num * self.den
        } else {
            i128::from(self.num) * i128::from(other.den)
                == i128::from(other.num) * i128::from(self.den)
        }
    }

    #[inline]
    fn max(self, other: Self) -> Self {
        if other.gt(self) { other } else { self }
    }
}

/// What somebody has seen of the work of the partner they share a stock with: what the partner
/// brings home in an hour of looking for food and of gathering wood, and how fast they build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Partner {
    pub food: i32,
    pub wood: i32,
    pub building: i32,
}

/// Read-only local projection for a single agent deciding its next task.
/// Fields are private so decision logic can never read unshared world state.
pub struct ForagerView<'a> {
    pub(crate) config: &'a ValleyConfig,
    pub(crate) minute: Minute,
    pub(crate) person: &'a Forager,
    pub(crate) nav: &'a NavMap,
    pub(crate) places: &'a PlaceTable,
    place_heights: &'a [i32],
    place_triangles: &'a [i32],
    store_target_kcal: i64,
    family_day_kcal: i64,
    can_walk: bool,
    milk_only: bool,
    seen_company: Vec<(usize, PointCm)>,
    known_flags: Vec<(usize, PointCm)>,
    company_comes: bool,
    shared_store_kcal: i64,
    children_first: bool,
    child_errand: Option<(PointCm, bool)>,
    firelight: bool,
    fire: HomeFire,
    bedding: Bedding,
    mess: Mess,
    care: Option<Care>,
    traps: Vec<OwnTrap>,
    sets: Vec<crate::nets::OwnSet>,
    skin_work: Option<SkinWork>,
    clothes_work: Option<Making>,
    household_day_kcal: i64,
    wood_target: Kg,
    partner: Option<Partner>,
    /// Whether somebody they live with is building at the store, and at a rack.
    others_build: [bool; 2],
    roof: Roof,
    mend: Roof,
    old_shelter: Option<OldShelter>,
    left_stones: Option<LeftStones>,
    duty: Option<Duty>,
    mourns: bool,
    hunt: Option<HuntSeen>,
    feel: Feel,
    evening: Evening,
    tempting: Vec<crate::swimming::Tempting>,
    /// Where they would go out of the rain in the dark.
    refuge: Option<Refuge>,
    /// What they would carry under their roof.
    bring_in: Option<Kg>,
    hearsay: Hearsay,
    help_near: Vec<HelpNear>,
    water: HomeWater,
}

impl<'a> ForagerView<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: &'a ValleyConfig,
        minute: Minute,
        person: &'a Forager,
        nav: &'a NavMap,
        places: &'a PlaceTable,
        place_heights: &'a [i32],
        store_target_kcal: i64,
        family_day_kcal: i64,
        can_walk: bool,
        milk_only: bool,
        seen_company: Vec<(usize, PointCm)>,
        known_flags: Vec<(usize, PointCm)>,
    ) -> Self {
        Self {
            config,
            minute,
            person,
            nav,
            places,
            place_heights,
            place_triangles: &[],
            store_target_kcal,
            family_day_kcal,
            can_walk,
            milk_only,
            seen_company,
            known_flags,
            company_comes: false,
            shared_store_kcal: 0,
            children_first: false,
            child_errand: None,
            firelight: false,
            bedding: Bedding::default(),
            mess: Mess::default(),
            care: None,
            traps: Vec::new(),
            sets: Vec::new(),
            skin_work: None,
            clothes_work: None,
            household_day_kcal: day_kcal(config, person.nature.weight_kg) + family_day_kcal,
            partner: None,
            wood_target: person.nature.wood_stock_target,
            others_build: [false; 2],
            roof: Roof::default(),
            mend: Roof::default(),
            old_shelter: None,
            left_stones: None,
            duty: None,
            mourns: false,
            hunt: None,
            feel: Feel::default(),
            evening: Evening::default(),
            tempting: Vec::new(),
            refuge: None,
            bring_in: None,
            hearsay: Hearsay::default(),
            help_near: Vec::new(),
            water: HomeWater::default(),
            fire: HomeFire {
                ready: true,
                ..HomeFire::default()
            },
        }
    }

    /// Where they could go for help, for someone whom hunger drives to others.
    #[inline]
    pub fn with_help_near(mut self, help: Vec<HelpNear>) -> Self {
        self.help_near = help;
        self
    }

    /// What they know of the water in the bucket at home.
    #[inline]
    pub(crate) fn with_water(mut self, water: HomeWater) -> Self {
        self.water = water;
        self
    }

    /// What they know of the fire at home to cook at.
    #[inline]
    pub fn with_home_fire(mut self, fire: HomeFire) -> Self {
        self.fire = fire;
        self
    }

    /// What their household eats in a day and the firewood it means to have, and whether somebody
    /// else of it is at a floor and at a rack.
    #[inline]
    pub fn with_household(
        mut self,
        day_kcal: i64,
        wood_target: Kg,
        others_build: [bool; 2],
    ) -> Self {
        self.household_day_kcal = day_kcal;
        self.wood_target = wood_target;
        self.others_build = others_build;
        self
    }

    /// How well their partner works, if the two share a stock and the partner is up to it.
    #[inline]
    pub fn with_partner(mut self, partner: Option<Partner>) -> Self {
        self.partner = partner;
        self
    }

    /// Food in the other stores this person eats from.
    #[inline]
    pub fn with_shared_store(mut self, kcal: i64) -> Self {
        self.shared_store_kcal = kcal;
        self
    }

    /// What their beds and hut lack in leaves.
    #[inline]
    pub fn with_bedding(mut self, bedding: Bedding) -> Self {
        self.bedding = bedding;
        self
    }

    /// The sticks lying about in the camp they stand in.
    #[inline]
    pub(crate) fn with_care(mut self, care: Option<Care>) -> Self {
        self.care = care;
        self
    }

    pub fn with_mess(mut self, mess: Mess) -> Self {
        self.mess = mess;
        self
    }

    /// Whether somebody they see is on the way to them for company.
    #[inline]
    pub fn with_company_coming(mut self, comes: bool) -> Self {
        self.company_comes = comes;
        self
    }

    /// The traps they have set.
    pub fn with_traps(mut self, traps: Vec<OwnTrap>) -> Self {
        self.traps = traps;
        self
    }

    /// The baskets, nets and nooses they have in the water.
    pub fn with_sets(mut self, sets: Vec<crate::nets::OwnSet>) -> Self {
        self.sets = sets;
        self
    }

    /// What they could do with a skin at home now.
    pub fn with_clothes_work(mut self, work: Option<Making>) -> Self {
        self.clothes_work = work;
        self
    }

    pub fn with_skin_work(mut self, work: Option<SkinWork>) -> Self {
        self.skin_work = work;
        self
    }

    /// What they know of the roof over their household, and of work they promised on another's.
    #[inline]
    pub fn with_roof(mut self, roof: Roof) -> Self {
        self.roof = roof;
        self
    }

    /// What they feel of the weather.
    #[inline]
    pub fn with_feel(mut self, feel: Feel) -> Self {
        self.feel = feel;
        self
    }

    /// What the shelter over them needs mended, and the nearest one in sight that nobody uses, with
    /// the good poles in it.
    #[inline]
    pub fn with_wear(mut self, mend: Roof, old_shelter: Option<OldShelter>) -> Self {
        (self.mend, self.old_shelter) = (mend, old_shelter);
        self
    }

    /// The nearest stones in sight that somebody left behind.
    #[inline]
    pub const fn with_left_stones(mut self, left: Option<LeftStones>) -> Self {
        self.left_stones = left;
        self
    }

    /// What they mean to do for one of the dead, and whether they mourn someone.
    #[inline]
    pub fn with_the_dead(mut self, duty: Option<Duty>, mourns: bool) -> Self {
        (self.duty, self.mourns) = (duty, mourns);
        self
    }

    /// Whether a fire burns at their home to work by.
    #[inline]
    pub fn with_firelight(mut self, lit: bool) -> Self {
        self.firelight = lit;
        self
    }

    /// Whether a child they feed is hungrier than they are, so that food goes to the child first.
    #[inline]
    pub fn with_children_first(mut self, first: bool) -> Self {
        self.children_first = first;
        self
    }

    /// Where a motherless child they carry is, and whether that child is within reach and needs
    /// water; a child out of reach has to be fetched.
    #[inline]
    pub fn with_child_errand(mut self, errand: Option<(PointCm, bool)>) -> Self {
        self.child_errand = errand;
        self
    }

    /// Food this person may eat at home: their own store and their family's.
    #[inline]
    fn home_store_kcal(&self) -> i64 {
        store_kcal(&self.person.store) + self.shared_store_kcal
    }

    pub(crate) fn with_evening(mut self, evening: Evening) -> Self {
        self.evening = evening;
        self
    }

    pub(crate) fn with_tempting(mut self, waters: Vec<crate::swimming::Tempting>) -> Self {
        self.tempting = waters;
        self
    }

    pub(crate) fn with_rain(mut self, refuge: Option<Refuge>, bring_in: Option<Kg>) -> Self {
        (self.refuge, self.bring_in) = (refuge, bring_in);
        self
    }

    /// Hands them what they were told of food.
    pub(crate) fn with_hearsay(mut self, hearsay: Hearsay) -> Self {
        self.hearsay = hearsay;
        self
    }

    #[inline]
    pub(crate) fn with_hunt(mut self, hunt: Option<HuntSeen>) -> Self {
        self.hunt = hunt;
        self
    }

    #[inline]
    pub fn with_place_triangles(mut self, place_triangles: &'a [i32]) -> Self {
        self.place_triangles = place_triangles;
        self
    }

    #[inline]
    pub const fn person(&self) -> &'a Forager {
        self.person
    }

    #[inline]
    pub const fn minute(&self) -> Minute {
        self.minute
    }
}

/// Whether `person` stands exactly at their hearth.
#[inline]
pub const fn at_hearth(person: &Forager) -> bool {
    person.position.x.0 == person.hearth.x.0 && person.position.y.0 == person.hearth.y.0
}

/// Load currently carried by `forager` (wood capped to trip wood, food, log, carried children).
pub fn load_of_forager(forager: &Forager) -> Load {
    Load {
        wood: Kg(forager.trip_wood.0.min(forager.wood.0)),
        food: carried_by_food(&forager.carried),
        log: forager.log,
        stones: forager.stone,
        bark: forager.bark,
        leaves: forager.leaves,
        water: forager.in_hand.map_or(Ml::ZERO, |b| b.water),
        child_kg: forager.child_kg,
    }
}

/// Total whole-kilogram load reusing `tasks::{food_kg, load_kg}`.
#[inline]
pub fn forager_load_kg(config: &ValleyConfig, forager: &Forager) -> Kg {
    let _ = food_kg;
    load_kg(config, &load_of_forager(forager))
}

/// Walking speed in cm/s under `forager`'s current load, reusing `tasks::speed_for_load`.
#[inline]
pub fn walk_speed(config: &ValleyConfig, forager: &Forager) -> i32 {
    let nature = &forager.nature;
    loaded_speed(
        config,
        nature.weight_kg,
        nature.walks(),
        forager_load_kg(config, forager),
    )
    .0
}

/// Hunger flag update with hysteresis, for someone with this `nature`.
#[inline]
pub const fn next_hungry(nature: &PersonNature, energy_kcal: Kcal, hungry: bool) -> bool {
    if energy_kcal.0 < nature.hungry_below_kcal.0 {
        true
    } else if energy_kcal.0 >= nature.satiation_kcal.0 {
        false
    } else {
        hungry
    }
}

/// Plans a walk for `person` to `target`, reusing `cache` and `shared` scratch buffers.
#[allow(clippy::too_many_arguments)]
pub fn route_for_scratch(
    config: &ValleyConfig,
    nav: &NavMap,
    person: &Forager,
    minute: Minute,
    target: PointCm,
    habitual: bool,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> Option<WalkFound> {
    find_walk_scratch(
        nav,
        config,
        &person.nature,
        minute,
        person.position,
        &person.memory.knowledge,
        &person.ways.ways,
        target,
        habitual,
        forager_load_kg(config, person),
        kcache,
        shared,
    )
}

/// Plans a walk for `person` to `target`, reusing a remembered way when `habitual`.
pub fn route_for(
    config: &ValleyConfig,
    nav: &NavMap,
    person: &Forager,
    minute: Minute,
    target: PointCm,
    habitual: bool,
    cache: Option<&mut KnowledgeCache>,
) -> Option<WalkFound> {
    let mut owned;
    let kcache = match cache {
        Some(c) => c,
        None => {
            owned = KnowledgeCache::default();
            &mut owned
        }
    };
    let mut shared = SharedNavScratch::default();
    route_for_scratch(
        config,
        nav,
        person,
        minute,
        target,
        habitual,
        kcache,
        &mut shared,
    )
}

/// Precomputed seasonal crop expectation state for one food kind at one minute (zero per-place calendar math).
/// Roots stand in the ground all year, so they are in season from as long ago as anybody remembers.
struct StockExpecter {
    in_window: bool,
    dpy: i64,
    arrival: i64,
    start: i64,
    end: i64,
    days: i64,
    normal: i64,
    capacity: i64,
    grown_today: i64,
    delta_today: i64,
    wd_day: i64,
    start_minute: i64,
    /// From when on what they found counts towards what they expect elsewhere.
    counted_from: i64,
    today: i64,
    today_start_minute: i64,
    /// Millionths lost in a day of the valley with the fewest natural days, and in one with one more.
    losses: [i64; 2],
    /// Shares per mille of what is there, and of a full place, that grow in a year where the food
    /// is no crop but the plant itself.
    regrows: Option<(i64, i64)>,
}

/// What is left on `today` of what hung there on `day`, where `losses` are as in `StockExpecter`.
fn dwindled(stock: i64, day: i64, today: i64, dpy: i64, losses: [i64; 2]) -> i64 {
    let mut left = stock;
    // How far each day of the valley begins into a natural day, in parts of `dpy`: a day in which
    // that comes to a whole one has one natural day more.
    let mut part = ((day + 1) * REAL_DAYS).rem_euclid(dpy);
    let step = REAL_DAYS % dpy;
    for _ in day + 1..=today {
        if left == 0 {
            break;
        }
        part += step;
        let more = part >= dpy;
        if more {
            part -= dpy;
        }
        left = left * (MILLION - losses[usize::from(more)]) / MILLION;
    }
    left
}

impl StockExpecter {
    fn new(config: &ValleyConfig, kind: PlaceKind, minute: Minute) -> Self {
        let Some(rule) = crop_rule(config, kind) else {
            return Self::standing(config, kind, minute);
        };
        let window = rule.season;
        let dpy = i64::from(config.days_per_year);
        let arrival = crate::calendar::arrival_day(config);
        let (start, end) = crate::calendar::window_days(config.days_per_year, window);
        let days = end - start;
        let wd_day = (minute.day() + arrival).rem_euclid(dpy);
        let index = (wd_day >= start && wd_day < end).then_some(wd_day - start);
        let normal = i64::from(crop_of(config, kind, rule.factors.normal).0);
        let capacity = i64::from(thicket_capacity(config, kind).0);
        let start_minute = crate::calendar::last_window_start_minute(config, window, minute).0;
        let losses = [0, 1].map(|more| {
            loss_over(
                REAL_DAYS / dpy + more,
                i64::from(rule.loss_per_day.0) * 1_000,
            )
        });
        let grown_today = match index {
            Some(day_idx) => {
                (i128::from(normal) * i128::from(day_idx + 1)).div_euclid(i128::from(days)) as i64
            }
            // What is left of it since the season ended.
            None => {
                let last_day = start_minute.div_euclid(MINUTES_PER_DAY) + days - 1;
                dwindled(1_000 * normal, last_day, minute.day(), dpy, losses) / 1_000
            }
        };
        Self {
            in_window: index.is_some(),
            dpy,
            arrival,
            start,
            end,
            days,
            normal,
            capacity,
            grown_today,
            delta_today: 0,
            wd_day,
            start_minute,
            counted_from: start_minute,
            today: minute.day(),
            today_start_minute: minute.day() * MINUTES_PER_DAY,
            losses,
            regrows: None,
        }
    }

    /// Food that stands there all year, full grown wherever nobody has taken any.
    fn standing(config: &ValleyConfig, kind: PlaceKind, minute: Minute) -> Self {
        let capacity = i64::from(thicket_capacity(config, kind).0);
        Self {
            in_window: true,
            dpy: i64::from(config.days_per_year),
            arrival: 0,
            start: 0,
            end: 0,
            days: 1,
            normal: capacity,
            capacity,
            grown_today: capacity,
            delta_today: 0,
            wd_day: 0,
            start_minute: i64::MIN,
            counted_from: crate::calendar::year_start_minute(config, minute).0,
            today: minute.day(),
            today_start_minute: minute.day() * MINUTES_PER_DAY,
            losses: [0; 2],
            regrows: Some((
                i64::from(config.wild.root_growth_per_mille.0),
                i64::from(config.wild.root_seeding_per_mille.0),
            )),
        }
    }

    /// What `person` expects, given the harvest they have found so far this season.
    fn for_person(
        config: &ValleyConfig,
        person: &Forager,
        kind: PlaceKind,
        minute: Minute,
    ) -> Self {
        Self::new(config, kind, minute).learned(person.memory.crops[kind as usize])
    }

    /// Scales a normal harvest, or what stands all year, by what they found so far, where a normal year counts as one more
    /// thicket seen.
    fn learned(mut self, crop: CropSeen) -> Self {
        if crop.season.0 != self.counted_from || crop.places == 0 {
            return self;
        }
        let prior = i128::from((crop.expected / crop.places).max(1));
        let found = prior + i128::from(crop.seen);
        let usual = prior + i128::from(crop.expected);
        let scale = |v: i64| (i128::from(v) * found).div_euclid(usual) as i64;
        self.normal = scale(self.normal);
        self.grown_today = scale(self.grown_today);
        if self.in_window {
            let since_today = (self.normal * (self.wd_day - self.start + 1)).div_euclid(self.days);
            self.delta_today = self.grown_today - since_today;
        }
        self
    }

    /// What `plants` bushes nobody has checked this season hold, if others left `share_per_mille`.
    #[inline]
    fn unchecked_stock(&self, plants: i32, share_per_mille: PerMille) -> i32 {
        (self.capacity.min(self.grown_today) * i64::from(plants) * i64::from(share_per_mille.0))
            .div_euclid(1_000) as i32
    }

    /// What a place of `plants` bushes holds, given a `seen` entry already known to be from this season.
    #[inline]
    fn expected_checked(&self, plants: i32, seen: &Checked) -> i32 {
        if let Some((growth, seeding)) = self.regrows {
            let (held, full) = (i64::from(seen.stock), self.capacity * i64::from(plants));
            let a_year = held * growth + full * seeding;
            let days = self.today - seen.minute.div_euclid(MINUTES_PER_DAY);
            return (held + a_year * days / (1_000 * self.dpy)).min(full) as i32;
        }
        if !self.in_window {
            let left = i64::from(seen.stock);
            if left <= 0 || seen.minute >= self.today_start_minute {
                return left as i32;
            }
            let seen_day = if seen.minute >= 0 {
                seen.minute / MINUTES_PER_DAY
            } else {
                seen.minute.div_euclid(MINUTES_PER_DAY)
            };
            return dwindled(left, seen_day, self.today, self.dpy, self.losses) as i32;
        }
        let plants = i64::from(plants);
        if seen.minute >= self.today_start_minute {
            return (i64::from(seen.stock) + self.delta_today * plants).min(self.capacity * plants)
                as i32;
        }
        let day = if seen.minute >= 0 {
            seen.minute / MINUTES_PER_DAY
        } else {
            seen.minute.div_euclid(MINUTES_PER_DAY)
        };
        let seen_day = (day + self.arrival).rem_euclid(self.dpy);
        let since_grown = if seen_day >= self.start && seen_day < self.end {
            (self.normal * (seen_day - self.start + 1)).div_euclid(self.days)
        } else {
            0
        };
        (i64::from(seen.stock) + (self.grown_today - since_grown) * plants)
            .min(self.capacity * plants) as i32
    }

    /// How much must have hung there each number of days ago for at least `least` to be left today,
    /// out of season: the other way round from [`dwindled`].
    fn enough_then(&self, least: i64) -> Vec<i64> {
        let first_day = self.start_minute.div_euclid(MINUTES_PER_DAY);
        let mut enough = Vec::with_capacity((self.today - first_day + 1).max(1) as usize);
        let mut then = least;
        enough.push(then);
        for day in (first_day + 1..=self.today).rev() {
            let part = (day * REAL_DAYS).rem_euclid(self.dpy);
            let more = part + REAL_DAYS % self.dpy >= self.dpy;
            let kept = (MILLION - self.losses[usize::from(more)]).max(1);
            // No place holds as much as that.
            then = ((then * MILLION + kept - 1) / kept).min(1 << 40);
            enough.push(then);
        }
        enough
    }

    fn days_since(&self, minute: i64) -> usize {
        (self.today - minute.div_euclid(MINUTES_PER_DAY)) as usize
    }

    /// What a place of `plants` bushes holds, given what was found there this season.
    #[inline]
    fn expected(&self, plants: i32, seen: Option<&Checked>, share_per_mille: PerMille) -> i32 {
        let Some(seen) = seen.filter(|c| c.minute >= self.start_minute) else {
            return self.unchecked_stock(plants, share_per_mille);
        };
        self.expected_checked(plants, seen)
    }
}

/// Expected stock by the calendar of a place with `plants` berry clumps or hazels.
pub fn expected_food_stock(
    config: &ValleyConfig,
    kind: PlaceKind,
    plants: i32,
    seen: Option<&Checked>,
    share_per_mille: PerMille,
    minute: Minute,
) -> i32 {
    StockExpecter::new(config, kind, minute).expected(plants, seen, share_per_mille)
}

/// Whether `person` expects nuts at some remembered hazel place, or acorns they know how to use.
pub fn expects_nuts(view: &ForagerView<'_>) -> bool {
    expects_at(view, PlaceKind::HazelThicket, 1) || {
        let full = i64::from(acorn_rate(view.config, view.person));
        let cost = i64::from(view.person.nature.rates.effort_kcal_per_hour());
        let each = laden_bush(view.config, PlaceKind::Oak) / 1_000;
        // Under so few acorns it is not worth bending down.
        full > cost && expects_at(view, PlaceKind::Oak, (each * cost / full) as i32 + 1)
    }
}

/// Whether `person` expects at least `least` kcal for each plant of some place of `kind`.
fn expects_at(view: &ForagerView<'_>, kind: PlaceKind, least: i32) -> bool {
    let expect = StockExpecter::for_person(view.config, view.person, kind, view.minute);
    let memory = &view.person.memory;
    let share = view.person.expected_share(view.config);
    let this_season = memory.checked[kind as usize]
        .iter()
        .filter(|(_, c)| c.minute >= expect.start_minute);
    let enough = (!expect.in_window).then(|| expect.enough_then(i64::from(least)));
    let mut checked = 0;
    for (&id, seen) in this_season {
        let is_enough = match &enough {
            Some(enough) => i64::from(seen.stock) >= enough[expect.days_since(seen.minute)],
            None => {
                let plants = view.places.plant_count(id as usize);
                expect.expected_checked(plants, seen) >= least
            }
        };
        if is_enough {
            return true;
        }
        checked += 1;
    }
    memory.known_places[kind as usize] > checked && expect.unchecked_stock(1, share) >= least
}

/// Whether the store is below target, and nuts are expected at a remembered hazel place.
#[inline]
pub fn has_store_need(view: &ForagerView<'_>) -> bool {
    store_kcal(&view.person.store) < view.store_target_kcal && expects_nuts(view)
}

fn store_full(view: &ForagerView<'_>) -> bool {
    let person = view.person;
    is_full(
        view.config,
        person.larder.tier_at(person.hearth),
        &person.store,
    )
}

/// Fish they would dry for the store, beyond what is in it and on the racks. It keeps for only part
/// of a year, so nobody wants more than they would eat in that time.
pub fn fish_to_dry(view: &ForagerView<'_>) -> i64 {
    let (config, person) = (view.config, view.person);
    let reserve = i64::from(trait_factor(
        config.bad_year_rule,
        person.nature.traits.neuroticism,
    )) * i64::from(config.days_per_year)
        / 1_000;
    let days = (days_to_window(config, config.berry_season, view.minute) + reserve).max(1);
    let keeps = i64::from(shelf_life_of(config, FoodKind::DriedFish)) / 24;
    view.store_target_kcal * days.min(keeps) / days
        - store_kcal(&person.store)
        - person.larder.hanging_kcal()
}

/// Nuts for the store that someone can still carry, in kcal.
pub fn nut_room_kcal(config: &ValleyConfig, person: &Forager) -> i64 {
    food_room_kcal(config, person, FoodKind::Nuts)
}

/// Pure decision output returned by [`decide_task`]. Side effects from TS `chooseTask`
/// (`spareAxe` promotion, `trip`, `storeTrip`) are returned explicitly for `wake.rs` to apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskChoice {
    pub walk: Option<WalkFound>,
    pub production_per_hour: i32,
    pub expected_stock: i32,
    pub desired_carried_kcal: Option<i64>,
    pub kind: TaskKind,
    pub place_id: Option<usize>,
    pub target: Option<PointCm>,
    pub reason: ActionReason,
    pub practice: bool,
    pub promote_spare_axe: bool,
    pub set_trip: Option<Option<TripGoal>>,
    pub set_store_trip: bool,
    /// The camp a visitor sets out for.
    pub visit_group: Option<usize>,
    /// Whom they set out to ask for help, and where.
    pub plea: Option<(Host, PointCm)>,
    /// The job this gets a flake or something to tie with for.
    pub job: Option<Job>,
}

impl TaskChoice {
    pub fn rest(reason: ActionReason) -> Self {
        Self {
            walk: None,
            production_per_hour: 0,
            expected_stock: 0,
            desired_carried_kcal: None,
            kind: TaskKind::Rest,
            place_id: None,
            target: None,
            reason,
            practice: false,
            promote_spare_axe: false,
            set_trip: None,
            set_store_trip: false,
            visit_group: None,
            plea: None,
            job: None,
        }
    }

    pub(crate) fn walk_to(target: PointCm, reason: ActionReason) -> Self {
        Self {
            walk: None,
            production_per_hour: 0,
            expected_stock: 0,
            desired_carried_kcal: None,
            kind: TaskKind::Walk,
            place_id: None,
            target: Some(target),
            reason,
            practice: false,
            promote_spare_axe: false,
            set_trip: None,
            set_store_trip: false,
            visit_group: None,
            plea: None,
            job: None,
        }
    }

    fn sleep() -> Self {
        Self {
            walk: None,
            production_per_hour: 0,
            expected_stock: 0,
            desired_carried_kcal: None,
            kind: TaskKind::Sleep,
            place_id: None,
            target: None,
            reason: ActionReason::Sleepy,
            practice: false,
            promote_spare_axe: false,
            set_trip: None,
            set_store_trip: false,
            visit_group: None,
            plea: None,
            job: None,
        }
    }
}

/// Whether `point` lies within `person`'s hearth range (`None` is no limit).
#[inline]
pub fn in_range(person: &Forager, point: PointCm) -> bool {
    match person.nature.range_cm {
        None => true,
        Some(range) => {
            let r = i64::from(range.0);
            distance_sq(point, person.hearth) <= (r * r) as u64
        }
    }
}

/// Whether `person` may work at `target`: those already `here` work where they stand, so that spot
/// must be in range too.
fn may_work_at(person: &Forager, target: PointCm, here: bool) -> bool {
    in_range(person, target) && (!here || in_range(person, person.position))
}

fn estimate_from(
    view: &ForagerView<'_>,
    from: PointCm,
    to: PointCm,
    speed_cm_per_min: i32,
    height_cache: &mut BTreeMap<(i32, i32), i32>,
) -> i64 {
    let climb = cached_height(&view.nav.mesh, to, height_cache)
        - cached_height(&view.nav.mesh, from, height_cache);
    estimate_minutes(view.config, from, to, speed_cm_per_min, climb).0
}

fn must_go_home(
    view: &ForagerView<'_>,
    speed_cm_per_min: i32,
    height_cache: &mut BTreeMap<(i32, i32), i32>,
) -> bool {
    if at_hearth(view.person) {
        return false;
    }
    if !is_daylight(view.config, view.minute) {
        return true;
    }
    let home = estimate_from(
        view,
        view.person.position,
        view.person.hearth,
        speed_cm_per_min,
        height_cache,
    );
    home >= dusk_minute(view.config, view.minute)
        - view.person.dusk_margin(view.config).0
        - minute_of_day(view.minute)
}

fn can_visit(
    view: &ForagerView<'_>,
    point: PointCm,
    speed_cm_per_min: i32,
    height_cache: &mut BTreeMap<(i32, i32), i32>,
) -> bool {
    if !in_range(view.person, point) {
        return false;
    }
    let go = estimate_from(
        view,
        view.person.position,
        point,
        speed_cm_per_min,
        height_cache,
    );
    let back = estimate_minutes(view.config, point, view.person.hearth, speed_cm_per_min, 0).0;
    let left = dusk_minute(view.config, view.minute)
        - view.person.dusk_margin(view.config).0
        - minute_of_day(view.minute);
    go + back + 1 < left
}

fn work_at(
    view: &ForagerView<'_>,
    id: usize,
    kind: TaskKind,
    reason: ActionReason,
    rate: i32,
    stock: i32,
) -> TaskChoice {
    let by_the_water = matches!(
        kind,
        TaskKind::Drink | TaskKind::Fill | TaskKind::Fish | TaskKind::Swim
    );
    let target = if by_the_water {
        view.person
            .memory
            .known_banks
            .get_in(view.nav, id)
            .expect("known bank must exist")
            .point
    } else {
        PointCm::new(Cm(view.places.x[id]), Cm(view.places.y[id]))
    };
    let position = view.person.position;
    let here = if by_the_water {
        let reach = i64::from(view.config.reach_cm.0);
        distance_sq(position, target) <= (reach * reach) as u64
    } else {
        view.places.is_at(position, id)
    };
    TaskChoice {
        walk: None,
        production_per_hour: rate,
        expected_stock: stock,
        desired_carried_kcal: None,
        kind: if here { kind } else { TaskKind::Walk },
        place_id: Some(id),
        target: if here { None } else { Some(target) },
        reason,
        practice: false,
        promote_spare_axe: false,
        set_trip: None,
        set_store_trip: false,
        visit_group: None,
        plea: None,
        job: None,
    }
}

/// Whether what grows at `place` is of any use to `person`: not acorns that they cannot sweeten, nor
/// mushrooms that they know for bad ones.
fn has_use_for(config: &ValleyConfig, places: &PlaceTable, person: &Forager, place: usize) -> bool {
    match places.kind[place] {
        PlaceKind::Oak => acorn_rate(config, person) > 0,
        _ => picks_here(places, person, place),
    }
}

/// The edge of the land they know that is nearest to the nearest food they were told of beyond it.
fn way_to_told_food(
    view: &ForagerView<'_>,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> Option<PointCm> {
    let person = view.person;
    let unseen = |place: &usize| {
        let patch = view.places.patch[*place] as usize;
        !person.memory.known_patches[patch]
    };
    let at = |place: usize| PointCm::new(Cm(view.places.x[place]), Cm(view.places.y[place]));
    let bodies = person.memory.known_banks.known_body_set();
    let waters = (view.hearsay.waters())
        .filter(|(body_id, _)| !bodies.contains(body_id))
        .map(|(_, at)| at);
    let of_use = |place: &usize| has_use_for(view.config, view.places, person, *place);
    let told = (view.hearsay.places().filter(unseen).filter(of_use).map(at))
        .chain(waters)
        .filter(|&p| in_range(person, p))
        .min_by_key(|&p| (distance_sq(p, person.position), p.x.0, p.y.0))?;
    frontier_toward(
        view.nav,
        &person.memory.knowledge,
        wades(&person.nature),
        person.position,
        told,
        kcache,
        shared,
    )?
}

fn explore(
    view: &ForagerView<'_>,
    reason: ActionReason,
    ignore_margin: bool,
    speed_cm_per_min: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> TaskChoice {
    if reason == ActionReason::SeekingFood
        && let Some(point) = way_to_told_food(view, kcache, shared)
        && can_visit(view, point, speed_cm_per_min, &mut shared.height_cache)
    {
        return TaskChoice::walk_to(point, reason);
    }
    if let Some(point) = nearest_frontier_scratch(
        view.nav,
        &view.person.memory.knowledge,
        wades(&view.person.nature),
        view.person.position,
        kcache,
        shared,
    ) && (ignore_margin || can_visit(view, point, speed_cm_per_min, &mut shared.height_cache))
    {
        return TaskChoice::walk_to(point, reason);
    }
    if !ignore_margin && !at_hearth(view.person) {
        TaskChoice::walk_to(view.person.hearth, ActionReason::GoingHome)
    } else {
        TaskChoice::rest(ActionReason::NoKnownRoute)
    }
}

fn water_goal(
    view: &ForagerView<'_>,
    severe: bool,
    speed_cm_per_min: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> TaskChoice {
    let goal = water_goal_inner(view, severe, speed_cm_per_min, kcache, shared);
    fetching::with_the_bucket(view, goal)
}

fn water_goal_inner(
    view: &ForagerView<'_>,
    severe: bool,
    speed_cm_per_min: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> TaskChoice {
    let banks = nearest_banks_scratch(
        view.nav,
        view.config,
        view.person.position,
        &view.person.memory.knowledge,
        wades(&view.person.nature),
        &view.person.memory.known_banks,
        speed_cm_per_min,
        3,
        None,
        kcache,
        shared,
    );
    let reach_sq = (i64::from(view.config.reach_cm.0) * i64::from(view.config.reach_cm.0)) as u64;
    let daylight = dusk_minute(view.config, view.minute)
        - view.person.dusk_margin(view.config).0
        - minute_of_day(view.minute);
    let mut best: Option<TaskChoice> = None;
    let mut best_minutes = i64::MAX;
    for candidate in banks {
        // The way round may be long, so a bank further off may be the sooner reached.
        if candidate.minutes.0 >= best_minutes {
            break;
        }
        let bank = candidate.bank;
        let here = distance_sq(view.person.position, bank.point) <= reach_sq;
        if here {
            return work_at(view, bank.id, TaskKind::Drink, ActionReason::Drinking, 0, 0);
        }
        if !severe && (!in_range(view.person, bank.point) || view.milk_only) {
            continue;
        }
        let back = estimate_minutes(
            view.config,
            bank.point,
            view.person.hearth,
            speed_cm_per_min,
            0,
        )
        .0;
        if !severe && candidate.minutes.0 + back + 1 > daylight {
            continue;
        }
        if let Some(walk) = route_for_scratch(
            view.config,
            view.nav,
            view.person,
            view.minute,
            bank.point,
            true,
            kcache,
            shared,
        ) && walk.route.minutes.0 < best_minutes
        {
            best_minutes = walk.route.minutes.0;
            let mut choice = work_at(
                view,
                bank.id,
                TaskKind::Drink,
                ActionReason::SeekingWater,
                0,
                0,
            );
            choice.walk = Some(walk);
            best = Some(choice);
        }
    }
    if let Some(choice) = best {
        return choice;
    }
    explore(
        view,
        ActionReason::SeekingWater,
        severe,
        speed_cm_per_min,
        kcache,
        shared,
    )
}

#[inline]
fn reachability_place(
    view: &ForagerView<'_>,
    place_id: Option<usize>,
    point: PointCm,
    first: &mut Option<Option<usize>>,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> bool {
    let f = *first.get_or_insert_with(|| {
        standing_triangle_scratch(
            view.nav,
            &view.person.memory.knowledge,
            wades(&view.person.nature),
            view.person.position,
            shared,
        )
    });
    let Some(first_t) = f else {
        return false;
    };
    let last_t = if let Some(pid) = place_id
        && let Some(&tri) = view.place_triangles.get(pid)
        && tri >= 0
        && crate::routes::knows(&view.person.memory.knowledge, tri as usize)
    {
        tri as usize
    } else {
        let Some(t) =
            route_triangle_scratch(view.nav, &view.person.memory.knowledge, point, None, shared)
        else {
            return false;
        };
        t
    };
    let comps = known_components_ref(
        view.nav,
        &view.person.memory.knowledge,
        wades(&view.person.nature),
        kcache,
    );
    let c_first = comps.component_of(first_t);
    let c_last = comps.component_of(last_t);
    c_first >= 0 && c_first == c_last
}

#[inline]
fn reachability(
    view: &ForagerView<'_>,
    point: PointCm,
    first: &mut Option<Option<usize>>,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> bool {
    reachability_place(view, None, point, first, kcache, shared)
}

/// Exact integer ceil division for non-negative numerators and positive denominators.
#[inline]
pub(crate) const fn ceil_div(num: i128, den: i128) -> i64 {
    if num <= 0 {
        0
    } else if den > 0 && num + den <= i64::MAX as i128 {
        (num as i64 + den as i64 - 1) / den as i64
    } else {
        ((num + den - 1).div_euclid(den)) as i64
    }
}

/// The hourly catch a person expects from water they have never fished. Doubt lowers it, so a
/// cautious person tries known food first, but never below what makes the attempt worthwhile:
/// doubt ranks untried water last, it does not rule it out.
fn untried_fish_rate(config: &ValleyConfig, person: &Forager) -> i32 {
    let full = person.skills.fish_rate;
    let doubted =
        (i128::from(full) * i128::from(person.expected_share(config).0)).div_euclid(1_000) as i32;
    doubted.max(full.min(person.nature.rates.effort_kcal_per_hour() + 1))
}

/// Food someone remembers or expects in one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoodSource {
    pub at: PointCm,
    /// Their catch or pickings in kcal an hour.
    pub rate: i64,
    /// How much they reckon is there.
    pub stock_kcal: i64,
    /// The water it is fished from.
    pub body_id: Option<i32>,
}

/// Side in patches of the squares in which [`food_sources`] sums up bushes: 500 m.
const SOURCE_PATCHES: usize = 10;

/// All the food `person` knows of: shores to fish from, bushes in season and roots.
pub fn food_sources(
    config: &ValleyConfig,
    nav: &NavMap,
    places: &PlaceTable,
    person: &Forager,
    minute: Minute,
) -> Vec<FoodSource> {
    let memory = &person.memory;
    let share = person.expected_share(config);
    // Where people live who know how, they put up a spit to cook on.
    let cook_rate = if person.knows(Skill::Spit) {
        on_spit_per_hour(config)
    } else {
        by_hand_per_hour(config)
    };
    // One spot to fish from for each water in each chunk of land.
    let mut taken = vec![0u64; nav.access_banks.len().div_ceil(64)];
    let mut out = Vec::new();
    // The water asked about last, as many spots in a row are at the same.
    let mut last: Option<(i32, (i64, i64))> = None;
    memory.known_banks.for_each_slot_in(nav, |slot, bank| {
        let spot = nav.bank_spots[slot];
        if spot == u32::MAX {
            return;
        }
        let (word, bit) = (spot as usize / 64, 1u64 << (spot % 64));
        if taken[word] & bit != 0 {
            return;
        }
        taken[word] |= bit;
        let fish = || match person.fish_memory.get(&bank.body_id) {
            Some(mem) => (
                crate::fish::fish_rate(
                    i64::from(person.skills.fish_rate),
                    i64::from(mem.stock),
                    i64::from(mem.capacity),
                ),
                i64::from(mem.stock),
            ),
            None => {
                // Nobody has told them of it, but they can see how large it is.
                let boxes = &nav.bank_index.body_boxes;
                let area = boxes
                    .binary_search_by_key(&bank.body_id, |b| b.id)
                    .map_or(0, |i| boxes[i].area_m2);
                let full = crate::fish::lake_capacity(config, area).unwrap_or(0);
                let rate = if full > 0 {
                    i64::from(untried_fish_rate(config, person))
                } else {
                    0
                };
                (rate, full * i64::from(share.0) / 1_000)
            }
        };
        let (rate, stock_kcal) = match last {
            Some((body, found)) if body == bank.body_id => found,
            _ => fish(),
        };
        last = Some((bank.body_id, (rate, stock_kcal)));
        if rate > 0 {
            out.push(FoodSource {
                at: bank.point,
                rate: i64::from(with_cooking(rate as i32, cook_rate)),
                stock_kcal,
                body_id: Some(bank.body_id),
            });
        }
    });

    let once_ready = |kind: PlaceKind, picks| match kind {
        PlaceKind::HazelThicket => {
            with_cooking(picks, cracked_per_hour(config, person.skills.nut_rate))
        }
        kind if kind.is_root() => with_cooking(picks, cook_rate),
        _ => picks,
    };
    for (kind, full) in [
        (
            PlaceKind::HazelThicket,
            unshelled_per_hour(config, person.skills.nut_rate),
        ),
        (PlaceKind::BerryThicket, person.skills.forage_rate),
        (
            PlaceKind::Burdock,
            dig_rate(config, person, PlaceKind::Burdock),
        ),
        (
            PlaceKind::Reedmace,
            dig_rate(config, person, PlaceKind::Reedmace),
        ),
    ] {
        let expect = StockExpecter::for_person(config, person, kind, minute);
        if !expect.in_window {
            continue;
        }
        let laden = laden_bush(config, kind);
        let checked = &memory.checked[kind as usize];
        let side = places.patches.div_ceil(SOURCE_PATCHES);
        // Stock, bushes and a place to walk to in each square.
        let mut squares: Vec<(i64, i64, Option<usize>)> = vec![(0, 0, None); side * side];
        let mut visit_patch = |patch: usize| {
            let (col, row) = (patch % places.patches, patch / places.patches);
            let square = &mut squares[row / SOURCE_PATCHES * side + col / SOURCE_PATCHES];
            for id in places.places_of(patch, kind) {
                let plants = places.plant_count(id);
                square.0 += i64::from(expect.expected(plants, checked.get(&(id as u32)), share));
                square.1 += i64::from(plants);
                square.2 = square.2.or(Some(id));
            }
        };
        let kp = memory.known_patches.as_slice();
        let mut base = 0usize;
        let (chunks, rem) = kp.as_chunks::<8>();
        for chunk in chunks {
            let word = u64::from_ne_bytes([
                u8::from(chunk[0]),
                u8::from(chunk[1]),
                u8::from(chunk[2]),
                u8::from(chunk[3]),
                u8::from(chunk[4]),
                u8::from(chunk[5]),
                u8::from(chunk[6]),
                u8::from(chunk[7]),
            ]);
            if word != 0 {
                for (j, &known) in chunk.iter().enumerate() {
                    if known {
                        visit_patch(base + j);
                    }
                }
            }
            base += 8;
        }
        for (j, &known) in rem.iter().enumerate() {
            if known {
                visit_patch(base + j);
            }
        }
        for (stock, plants, place) in squares {
            if let Some(id) = place
                && stock > 0
            {
                let picks = pick_rate(full, stock, plants, laden);
                out.push(FoodSource {
                    at: PointCm::new(Cm(places.x[id]), Cm(places.y[id])),
                    rate: i64::from(once_ready(kind, picks)),
                    stock_kcal: stock,
                    body_id: None,
                });
            }
        }
    }
    out
}

/// Best remembered food source by one hour's expected food after the walk.
pub fn food_goal(view: &ForagerView<'_>, for_store: bool, to_pay: bool) -> Option<TaskChoice> {
    let speed = walk_speed(view.config, view.person) * 60;
    let mut kcache = KnowledgeCache::default();
    let mut shared = SharedNavScratch::default();
    let mut first_tri = None;
    food_goal_inner(
        view,
        for_store,
        to_pay,
        speed,
        &mut kcache,
        &mut shared,
        &mut first_tri,
    )
}

#[allow(clippy::too_many_arguments)]
fn consider_food_candidate(
    view: &ForagerView<'_>,
    id: usize,
    kind: TaskKind,
    target: PointCm,
    rate: i32,
    stock: i32,
    known_target_height: Option<i32>,
    speed: i32,
    person_height: i32,
    daylight: i64,
    pick_cost: i32,
    best: &mut Option<TaskChoice>,
    best_score: &mut Score,
    best_id: &mut usize,
    best_dist_sq: &mut u64,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) {
    let person = view.person;
    let rate_score = Score::whole(i64::from(rate));
    let reach_sq = i64::from(view.config.reach_cm.0).pow(2) as u64;
    if rate <= pick_cost
        || rate_score.lt(*best_score)
        || !may_work_at(
            person,
            target,
            distance_sq(person.position, target) <= reach_sq,
        )
    {
        return;
    }
    let lower_travel = estimate_minutes(view.config, person.position, target, speed, 0).0;
    if Score::of_rate(rate, lower_travel).lt(*best_score) {
        return;
    }
    let th = match known_target_height {
        Some(h) => h,
        None => cached_height(&view.nav.mesh, target, &mut shared.height_cache),
    };
    let travel = estimate_minutes(
        view.config,
        person.position,
        target,
        speed,
        th - person_height,
    )
    .0;
    let home = estimate_minutes(view.config, target, person.hearth, speed, 0).0;
    if travel + home + 1 > daylight {
        return;
    }
    let score = Score::of_rate(rate, travel);
    let place_hint = if matches!(kind, TaskKind::Pick | TaskKind::Nuts | TaskKind::Store) {
        Some(id)
    } else {
        None
    };
    // Travel counts in whole minutes, so of two places worth the same they take the nearer.
    let dist_sq = distance_sq(person.position, target);
    if (score.gt(*best_score)
        || (score == *best_score && (dist_sq, id) < (*best_dist_sq, *best_id)))
        && reachability_place(view, place_hint, target, first_tri, kcache, shared)
    {
        *best_score = score;
        *best_id = id;
        *best_dist_sq = dist_sq;
        *best = Some(if kind == TaskKind::EatStore {
            if at_hearth(person) {
                TaskChoice {
                    walk: None,
                    production_per_hour: rate,
                    expected_stock: stock,
                    desired_carried_kcal: None,
                    kind,
                    place_id: None,
                    target: None,
                    reason: ActionReason::EatingFromTheStore,
                    practice: false,
                    promote_spare_axe: false,
                    set_trip: None,
                    set_store_trip: false,
                    visit_group: None,
                    plea: None,
                    job: None,
                }
            } else {
                TaskChoice::walk_to(person.hearth, ActionReason::GoingHomeToEatFromTheStore)
            }
        } else {
            let reason = match kind {
                TaskKind::Pick => ActionReason::Foraging,
                TaskKind::Nuts => ActionReason::GatheringNuts,
                TaskKind::Store => ActionReason::GatheringNutsForTheStore,
                _ => ActionReason::Fishing,
            };
            work_at(view, id, kind, reason, rate, stock)
        });
    }
}

/// The best bushes found so far: score, squared distance and place.
struct BestBushes {
    score: Score,
    dist_sq: u64,
    id: usize,
    rate: i32,
    stock: i32,
    kind: PlaceKind,
}

/// What one food choice needs to weigh a place of bushes.
struct BushSearch<'v, 'a> {
    view: &'v ForagerView<'a>,
    speed: i32,
    person_height: i32,
    daylight: i64,
    pick_cost: i32,
    floor: Score,
    /// Nuts they crack in an hour, in kcal: here, or at home if these are for the store.
    cracks: i32,
    /// Roots they roast in an hour, in kcal.
    roasts: i32,
}

impl BushSearch<'_, '_> {
    /// What an hour of taking food at `rate` comes to with the work that the food needs after it,
    /// or the harm that may come of it.
    fn worth(&self, kind: PlaceKind, rate: i32) -> i32 {
        match kind {
            PlaceKind::Oak => once_sweet(self.view.config, rate),
            PlaceKind::HazelThicket => with_cooking(rate, self.cracks),
            kind if kind.is_root() => with_cooking(rate, self.roasts),
            PlaceKind::Mushrooms => rate - risk_per_hour(self.view.config, self.view.person),
            _ => rate,
        }
    }

    /// Keeps place `id` in `best` if its expected `stock` is worth more for the time, or as much
    /// but nearer by, and it can be reached and left before dark.
    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn weigh(
        &self,
        id: usize,
        kind: PlaceKind,
        plants: i32,
        laden: i64,
        stock: i32,
        full_rate: i32,
        best: &mut BestBushes,
        kcache: &mut KnowledgeCache,
        shared: &mut SharedNavScratch,
        first_tri: &mut Option<Option<usize>>,
    ) {
        if stock <= 0 {
            return;
        }
        let brings = pick_rate(full_rate, i64::from(stock), i64::from(plants), laden);
        let rate = self.worth(kind, brings);
        if rate <= self.pick_cost || !picks_here(self.view.places, self.view.person, id) {
            return;
        }
        if let Some(water) = self.view.places.reed_water(id)
            && self.view.person.thinks_frozen(water, self.view.minute)
        {
            return;
        }
        let bar = self.floor.max(best.score);
        if Score::whole(i64::from(rate)).lt(bar) {
            return;
        }
        if stock < rate && Score::of_work(rate, stock, 0).lt(bar) {
            return;
        }
        let view = self.view;
        let (person, places) = (view.person, view.places);
        let target = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
        let dist_sq = distance_sq(person.position, target);
        let speed_i64 = i64::from(self.speed.max(1));
        let dist_cm = i64::from(crate::geometry::isqrt_u64(dist_sq) as i32);
        let flat_milli = (dist_cm * 1_000 + speed_i64 - 1) / speed_i64;
        let flat_travel = (flat_milli + 999) / 1_000;
        if Score::of_work(rate, stock, flat_travel).lt(bar)
            || !may_work_at(person, target, places.is_at(person.position, id))
        {
            return;
        }
        let climb_cm = (view.place_heights[id] - self.person_height).max(0);
        let climb_milli = view.config.climb_minutes_per_metre.0 * i64::from(climb_cm) * 10;
        let travel = (flat_milli + climb_milli + 999) / 1_000;
        let home = estimate_minutes(view.config, target, person.hearth, self.speed, 0).0;
        if travel + home + 1 > self.daylight {
            return;
        }
        let score = Score::of_work(rate, stock, travel);
        let better = !score.lt(self.floor)
            && (score.gt(best.score)
                || (score.eq_val(best.score) && (dist_sq, id) < (best.dist_sq, best.id)));
        if better && reachability_place(view, Some(id), target, first_tri, kcache, shared) {
            *best = BestBushes {
                score,
                dist_sq,
                id,
                rate: brings,
                stock,
                kind,
            };
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn food_goal_inner(
    view: &ForagerView<'_>,
    for_store: bool,
    to_pay: bool,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let choice = food_goal_unwalked(view, for_store, to_pay, speed, kcache, shared, first_tri)?;
    Some(match choice.reason {
        ActionReason::Fishing | ActionReason::FishingToDry => {
            fish_the_near_side(view, choice, speed, kcache, shared)
        }
        _ => choice,
    })
}

/// The same, with fishing at the water that looks best before the way there is known, for whoever may
/// yet do something else. Fishing starts with the walk, which [`fish_the_near_side`] adds.
fn food_goal_unwalked(
    view: &ForagerView<'_>,
    for_store: bool,
    to_pay: bool,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let mut choice = food_goal_body(view, for_store, to_pay, speed, kcache, shared, first_tri)?;
    if choice.reason == ActionReason::DiggingRoots {
        return Some(dig_or_get_ready(
            view, choice, speed, kcache, shared, first_tri,
        ));
    }
    if choice.reason != ActionReason::Fishing {
        return Some(choice);
    }
    if for_store {
        choice.reason = ActionReason::FishingToDry;
    } else if !view.fire.ready
        && let Some(wood) = wood_to_cook(view, speed, kcache, shared, first_tri)
    {
        return Some(wood);
    }
    // Fishing is weighed by what it brings once cooked or hung; the catch itself is larger.
    if let Some(bank) = choice
        .place_id
        .and_then(|id| view.person.memory.known_banks.get_in(view.nav, id))
    {
        choice.production_per_hour = catch_rate(view, bank.body_id);
    }
    if !for_store
        && spear_comes_first(view, &choice, speed)
        && let Some(spear) = build_at_home(view, Structure::Spear, speed, kcache, shared, first_tri)
    {
        return Some(spear);
    }
    Some(choice)
}

/// The digging `choice` weighed by what it brings once roasted, or what has to come before it: wood
/// for the fire, or a digging stick.
fn dig_or_get_ready(
    view: &ForagerView<'_>,
    mut choice: TaskChoice,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> TaskChoice {
    let (config, person) = (view.config, view.person);
    if !view.fire.ready
        && let Some(wood) = wood_to_cook(view, speed, kcache, shared, first_tri)
    {
        return wood;
    }
    let Some(place) = choice.place_id else {
        return choice;
    };
    let kind = view.places.kind[place];
    let full = i64::from(view.places.capacity(config, place)).max(1);
    let here = |rate: i32| i64::from(rate) * i64::from(choice.expected_stock) / full;
    let with_stick = here(dig_rate_with(config, person, kind, true));
    choice.production_per_hour = here(dig_rate(config, person, kind)).max(1) as i32;
    if person.digging_stick.is_none()
        && tool_comes_first(view, &choice, Structure::DiggingStick, with_stick, speed)
        && let Some(stick) = build_at_home(
            view,
            Structure::DiggingStick,
            speed,
            kcache,
            shared,
            first_tri,
        )
    {
        return stick;
    }
    choice
}

/// Whether someone about to fish by hand for what they and their family lack today would have it
/// sooner by first making a spear at home.
fn spear_comes_first(view: &ForagerView<'_>, fishing: &TaskChoice, speed: i32) -> bool {
    let config = view.config;
    let speared = i64::from(fishing.production_per_hour) * i64::from(config.fish_kcal_per_hour.0)
        / i64::from(config.hand_fish_kcal_per_hour.0);
    view.person.spear.is_none() && tool_comes_first(view, fishing, Structure::Spear, speared, speed)
}

/// Whether someone about to get food at `work` would have what they and their family lack today
/// sooner by first making the tool `what` at home, with which they get `with_it` kcal an hour.
fn tool_comes_first(
    view: &ForagerView<'_>,
    work: &TaskChoice,
    what: Structure,
    with_it: i64,
    speed: i32,
) -> bool {
    let (config, person) = (view.config, view.person);
    let begun = person.building.filter(|b| b.at == person.hearth);
    if person.nature.work_per_mille.0 < 1_000
        || begun.is_some_and(|b| b.what != what)
        || !person.knows(Skill::of(what))
    {
        return false;
    }
    let target = work.target.unwrap_or(person.position);
    let walk = |a: PointCm, b: PointCm| estimate_minutes(config, a, b, speed, 0).0;
    let there = walk(person.position, target);
    let by_way_of_home = walk(person.position, person.hearth) + walk(person.hearth, target);
    let make = what.minutes(config) - begun.map_or(0, |b| b.worked_minutes);
    let light = dusk_minute(config, view.minute)
        - person.dusk_margin(config).0
        - minute_of_day(view.minute)
        - there;
    let lacks = (i64::from(person.nature.satiation_kcal.0)
        - i64::from(person.energy_kcal.0)
        - carried_kcal(&person.carried))
    .max(0)
        + family_food_need(person, view.family_day_kcal);
    comes_sooner(
        lacks,
        light,
        i64::from(work.production_per_hour),
        with_it,
        by_way_of_home - there + make,
    )
}

/// The same choice of fishing, or water beside them where the way round to the chosen water is so
/// long that they would catch more here.
fn fish_the_near_side(
    view: &ForagerView<'_>,
    mut choice: TaskChoice,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> TaskChoice {
    let person = view.person;
    let Some(target) = choice.target else {
        return choice;
    };
    let route_to = |point: PointCm, kcache: &mut KnowledgeCache, shared: &mut SharedNavScratch| {
        route_for_scratch(
            view.config,
            view.nav,
            person,
            view.minute,
            point,
            true,
            kcache,
            shared,
        )
    };
    let Some(walk) = route_to(target, kcache, shared) else {
        return choice;
    };
    let straight = estimate_minutes(view.config, person.position, target, speed, 0).0;
    let minutes = walk.route.minutes.0;
    choice.walk = Some(walk);
    if minutes <= 2 * straight + 1 {
        return choice;
    }
    let mut best = Score::of_rate(choice.production_per_hour, minutes);
    let farther = choice.place_id;
    for near in nearest_banks_scratch(
        view.nav,
        view.config,
        person.position,
        &person.memory.knowledge,
        wades(&view.person.nature),
        &person.memory.known_banks,
        speed,
        3,
        None,
        kcache,
        shared,
    ) {
        // The walk to that one is weighed already.
        if Some(near.bank.id) == farther {
            continue;
        }
        let rate = catch_rate(view, near.bank.body_id);
        if rate <= person.nature.rates.effort_kcal_per_hour()
            || !in_range(person, near.bank.point)
            || !Score::of_rate(rate, near.minutes.0).gt(best)
        {
            continue;
        }
        let stock = person
            .fish_memory
            .get(&near.bank.body_id)
            .map_or(rate.div_euclid(60), |m| m.stock);
        let mut here = work_at(
            view,
            near.bank.id,
            TaskKind::Fish,
            choice.reason,
            rate,
            stock,
        );
        let mut there = 0;
        if here.target.is_some() {
            let Some(walk) = route_to(near.bank.point, kcache, shared) else {
                continue;
            };
            there = walk.route.minutes.0;
            here.walk = Some(walk);
        }
        let score = Score::of_rate(rate, there);
        if score.gt(best) {
            best = score;
            choice = here;
        }
    }
    choice
}

/// The hourly catch, raw, that a person expects from a water.
fn catch_rate(view: &ForagerView<'_>, body_id: i32) -> i32 {
    let person = view.person;
    if person.thinks_frozen(body_id, view.minute) {
        return 0;
    }
    let own = match person.fish_memory.get(&body_id) {
        Some(mem) if mem.capacity > 0 => {
            (i64::from(person.skills.fish_rate) * i64::from(mem.stock))
                .div_euclid(i64::from(mem.capacity)) as i32
        }
        Some(_) => 0,
        None if is_puddle(view.nav, view.config, body_id) => 0,
        None => untried_fish_rate(view.config, person),
    };
    view.hearsay.catch(body_id, own, person.skills.fish_rate)
}

/// Firewood for the fire at home before there is a catch to cook on it.
fn wood_to_cook(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    wood_goal(view, speed, kcache, shared, first_tri).map(|goal| TaskChoice {
        reason: ActionReason::FetchingWoodToCook,
        ..goal
    })
}

/// Dried fish and hare in someone's store that goes off uneaten unless they start on it now, at the rate
/// their household eats.
fn dried_fish_due(view: &ForagerView<'_>) -> i64 {
    let (config, person) = (view.config, view.person);
    let a_day = view.household_day_kcal;
    let keeps = i64::from(shelf_life_of(config, FoodKind::DriedFish)) * 60;
    let (mut due, mut older) = (0, 0);
    for lot in &person.store {
        if lot.food != FoodKind::Nuts {
            older += i64::from(lot.kcal.0);
            let left = (lot.harvest_tick.0 + keeps - view.minute.0).max(0);
            due = due.max(older - a_day * left / MINUTES_PER_DAY);
        }
    }
    due
}

/// Raw fish someone has at home that nobody will eat today and that they can hang up.
fn fish_to_hang(view: &ForagerView<'_>, raw: i64) -> i64 {
    let person = view.person;
    let ready = ready_kcal(&person.carried);
    let hungry_for = i64::from(person.nature.reserve_max_kcal.0) - i64::from(person.energy_kcal.0);
    let today = (hungry_for + view.family_day_kcal - ready - dried_fish_due(view)).max(0);
    (raw - today)
        .min(person.larder.room_kcal(view.config))
        .min(fish_to_dry(view))
        .max(0)
}

/// Before dusk, when even those waiting for others start to cook.
const EVENING_MINUTES: i64 = 90;

/// Whether someone who has all day for it cooks when the fire is more to their liking.
fn puts_off_cooking(view: &ForagerView<'_>) -> bool {
    let person = view.person;
    let evening =
        dusk_minute(view.config, view.minute) - person.dusk_margin(view.config).0 - EVENING_MINUTES;
    !person.hungry
        && person.group_id.is_some()
        && view.family_day_kcal == 0
        && minute_of_day(view.minute) < evening
        && cooks_later(view.config, &person.nature.traits, view.fire.company)
}

/// Cooking or hanging the raw fish someone has at home, or first putting up a spit where that is
/// quicker.
fn cook_choice(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let person = view.person;
    let config = view.config;
    let raw = raw_kcal(&person.carried);
    if raw == 0 || !at_hearth(person) {
        return None;
    }
    // Fish to dry has to be split, and nobody does that without an edge.
    let gear = &person.gear;
    let edge = gear.flakes > 0 || gear.core > 0 || within_reach(person) > 0;
    let spare = if person.knows(Skill::Rack) && edge {
        fish_to_hang(view, raw)
    } else {
        0
    };
    if spare > 0 && person.hungry && dried_fish_due(view) > 0 {
        return meal_at_home(view);
    }
    let raw = raw - spare;
    // The hungry cook first.
    if raw == 0 || !view.fire.ready || (spare > 0 && !person.hungry) {
        if spare > 0 && gear.flakes == 0 {
            return Some(TaskChoice {
                job: Some(Job::SplitFish),
                ..strike_a_flake()
            });
        }
        return (spare > 0).then(|| TaskChoice {
            kind: TaskKind::Hang,
            production_per_hour: hang_per_hour(config),
            expected_stock: spare as i32,
            ..TaskChoice::rest(ActionReason::HangingFish)
        });
    }
    if puts_off_cooking(view) {
        return None;
    }
    let spit = Structure::Spit;
    let begun = person
        .building
        .is_some_and(|b| b.what == spit && b.at == person.hearth);
    let wood = spit.wood(config).0 + campfire_burn(config).0;
    let knows_spits = person.knows(Skill::Spit);
    let build = begun
        || (person.building.is_none()
            && knows_spits
            && !view.fire.spit_free
            && view.fire.spits < SPITS_ROUND_A_FIRE
            && view.fire.wood.0 >= wood
            && spit_pays(config, raw, person.skills.wood_rate));
    if build {
        return Some(TaskChoice {
            kind: TaskKind::Build,
            ..TaskChoice::rest(ActionReason::Building(spit))
        });
    }
    Some(TaskChoice {
        kind: TaskKind::Cook,
        production_per_hour: if knows_spits && view.fire.spit_free {
            on_spit_per_hour(config)
        } else {
            by_hand_per_hour(config)
        },
        expected_stock: raw.min(i64::from(i32::MAX)) as i32,
        ..TaskChoice::rest(ActionReason::Cooking)
    })
}

/// Whether there is room for an hour's catch on the racks; less is not worth going out for.
fn racks_have_room(view: &ForagerView<'_>) -> bool {
    let person = view.person;
    person.larder.room_kcal(view.config) >= i64::from(person.skills.fish_rate)
}

/// Whether someone would go out for fish to dry, putting up a rack first if need be.
fn dries_fish(view: &ForagerView<'_>) -> bool {
    let skills = &view.person.skills;
    let need = fish_to_dry(view);
    view.person.knows(Skill::Rack)
        && skills.fish_rate > 0
        && need >= i64::from(skills.fish_rate)
        && (racks_have_room(view)
            || rack_pays(
                view.config,
                need,
                skills.fish_rate,
                skills.wood_rate,
                ties_minutes(view, Structure::Rack),
            ))
}

/// Minutes someone still has to spend on what holds `what` together.
fn ties_minutes(view: &ForagerView<'_>, what: Structure) -> i64 {
    gear_minutes(
        view.config,
        &view.person.gear,
        Job::Build(what),
        view.minute,
    )
}

fn strike_a_flake() -> TaskChoice {
    TaskChoice {
        kind: TaskKind::Knap,
        ..TaskChoice::rest(ActionReason::StrikingAFlake)
    }
}

/// What someone does about the flake, strips or cord that a job takes.
enum GearStep {
    /// They have it all.
    Ready,
    Do(Box<TaskChoice>),
    /// They know of nowhere to get it.
    Cannot,
}

/// The next step towards what `job` needs: a stone, a flake, bark or nettles, then cord.
fn gear_step(
    view: &ForagerView<'_>,
    job: Job,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> GearStep {
    let (config, person) = (view.config, view.person);
    let needs = job.needs(config);
    let lacks = person.gear.lacks(needs);
    if lacks.nothing() {
        return GearStep::Ready;
    }
    let step = |choice: Option<TaskChoice>| match choice {
        Some(choice) => GearStep::Do(Box::new(TaskChoice {
            job: Some(job),
            ..choice
        })),
        None => GearStep::Cannot,
    };
    let to_cut = lacks.sheet.0 > 0 || lacks.birch.0 > 0 || lacks.cord > lacks.twistable;
    if lacks.edge || (to_cut && person.gear.flakes == 0) {
        if !person.knows(Skill::Flakes) {
            return GearStep::Cannot;
        }
        if person.gear.core > 0 || within_reach(person) > 0 {
            return step(Some(strike_a_flake()));
        }
        let reason = ActionReason::FetchingAStoneForFlakes;
        return step(fetch_stones(view, reason, 60, speed));
    }
    if !person.knows(if to_cut { Skill::Bark } else { Skill::Cord }) {
        return GearStep::Cannot;
    }
    if !to_cut {
        return step(Some(if at_hearth(person) {
            twist_cord(view, lacks.cord)
        } else {
            TaskChoice::walk_to(person.hearth, ActionReason::GoingHomeToTwistCord)
        }));
    }
    if lacks.birch.0 > 0 {
        let peels = bark_peels(config, view.minute);
        return step(
            peels
                .then(|| fetching::cut_birch(view, lacks.birch.0, speed, kcache, shared, first_tri))
                .flatten(),
        );
    }
    if bark_peels(config, view.minute)
        && let Some(bark) = cut_fibre(
            view,
            PlaceKind::WoodStand,
            lacks.strips.0,
            speed,
            kcache,
            shared,
            first_tri,
        )
    {
        return step(Some(bark));
    }
    if lacks.sheet.0 > 0 || !nettles_stand(config, view.minute) {
        return GearStep::Cannot;
    }
    let stems = ceil_div(
        i128::from(lacks.cord.0 - lacks.twistable.0),
        i128::from(config.nettle_cord_cm.0),
    ) as i32;
    step(cut_fibre(
        view,
        PlaceKind::BerryThicket,
        stems,
        speed,
        kcache,
        shared,
        first_tri,
    ))
}

fn twist_cord(view: &ForagerView<'_>, length: Cm) -> TaskChoice {
    TaskChoice {
        kind: TaskKind::Twist,
        production_per_hour: cord_per_hour(view.config, view.person),
        expected_stock: length.0,
        ..TaskChoice::rest(ActionReason::TwistingCord)
    }
}

/// Peeling `wanted` cm of bark, or cutting that many stems of nettle, at the nearest place that
/// still has some.
fn cut_fibre(
    view: &ForagerView<'_>,
    kind: PlaceKind,
    wanted: i32,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    let grown = fibre_grown_since(config, kind, view.minute);
    let expected = |id: usize| {
        let gone = person
            .memory
            .checked_at(view.places, id)
            .filter(|seen| seen.minute >= grown.0)
            .map_or(0, |seen| seen.fibre_gone);
        fibre_of(config, view.places, id) - gone
    };
    let (task_rate, reason) = if kind == PlaceKind::WoodStand {
        (config.strip_cm_per_minute.0 * 60, ActionReason::PeelingBark)
    } else {
        (
            60 / config.nettle_minutes.0 as i32,
            ActionReason::CuttingNettles,
        )
    };
    nearest_stand(view, kind, speed, expected, kcache, shared, first_tri).map(|(id, _)| {
        work_at(
            view,
            id,
            TaskKind::Strip,
            reason,
            task_rate,
            expected(id).min(wanted),
        )
    })
}

/// Whether someone who has fished has a use for a spear: it would bring in more than any food they
/// know of at this time of year.
fn wants_spear(view: &ForagerView<'_>) -> bool {
    let (config, person) = (view.config, view.person);
    let rate = i64::from(person.skills.fish_rate) * i64::from(config.fish_kcal_per_hour.0)
        / i64::from(config.hand_fish_kcal_per_hour.0);
    person.knows(Skill::FishSpear)
        && person.spear.is_none()
        && !person.fish_memory.is_empty()
        && rate > i64::from(food_per_hour(config, &person.skills, view.minute))
}

/// Whether someone who knows of burdock has a use for a digging stick: it would bring in more than
/// any food they know of at this time of year.
fn wants_stick(view: &ForagerView<'_>) -> bool {
    let (config, person) = (view.config, view.person);
    person.knows(Skill::DiggingStick)
        && person.digging_stick.is_none()
        && !person.ground_frozen
        && person.memory.known_places[PlaceKind::Burdock as usize] > 0
        && dig_rate_with(config, person, PlaceKind::Burdock, true)
            > food_per_hour(config, &person.skills, view.minute)
}

/// Whether as much of `lacks` as `slow` kcal an hour brings in `light` minutes is there sooner at
/// `fast` kcal an hour that take `first` minutes to get ready.
fn comes_sooner(lacks: i64, light: i64, slow: i64, fast: i64, first: i64) -> bool {
    if slow <= 0 || fast <= slow || light <= 0 {
        return false;
    }
    let caught = lacks.min(light * slow / 60);
    first + caught * 60 / fast < caught * 60 / slow
}

/// Making a fishing spear, a digging stick, a tray to carry food in, a strap to carry sticks with or
/// a bucket for water, once that saves more time than it takes.
fn carrying_gear(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person, places) = (view.config, view.person, view.places);
    if person.nature.work_per_mille.0 < 1_000 {
        return None;
    }
    let begun = person
        .building
        .filter(|b| b.at == person.hearth)
        .map(|b| b.what);
    let gear = [
        Structure::Spear,
        Structure::DiggingStick,
        Structure::Tray,
        Structure::Strap,
        Structure::Bucket,
    ];
    if begun.is_some_and(|what| !gear.contains(&what)) {
        return None;
    }
    let mut wanted = |what: Structure, pays: bool| {
        (begun == Some(what) || (begun.is_none() && pays))
            .then(|| build_at_home(view, what, speed, kcache, shared, first_tri))
            .flatten()
    };
    let tray = person.gear.tray.is_none()
        && tray_pays(
            config,
            places,
            view.nav,
            person,
            view.family_day_kcal,
            view.minute,
        );
    let strap = person.gear.strap.is_none() && strap_pays(config, places, person, view.minute);
    let bucket = !view.water.has_one && bucket_pays(config, person, view.minute);
    wanted(Structure::Spear, wants_spear(view))
        .or_else(|| wanted(Structure::DiggingStick, wants_stick(view)))
        .or_else(|| wanted(Structure::Tray, tray))
        .or_else(|| wanted(Structure::Strap, strap))
        .or_else(|| wanted(Structure::Bucket, bucket))
}

/// Putting up `what` at home, first getting what ties it together and then the wood for it, if there
/// is too little to spare.
fn build_at_home(
    view: &ForagerView<'_>,
    what: Structure,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    if !person.knows(Skill::of(what)) {
        return None;
    }
    let begun = person
        .building
        .is_some_and(|b| b.what == what && b.at == person.hearth);
    if !begun {
        match gear_step(view, Job::Build(what), speed, kcache, shared, first_tri) {
            GearStep::Ready => {}
            GearStep::Do(step) => return Some(*step),
            GearStep::Cannot => return None,
        }
    }
    // The fire comes first tonight, but a spear or a digging stick takes so little wood that an
    // hour's fire will do.
    let tonight = if what.is_charred() {
        campfire_burn(config).0
    } else {
        wood_for_tonight(config, person).0
    };
    let wood = what.wood(config).0;
    // A point is hardened in the fire.
    let fire = !what.is_charred() || view.fire.ready;
    if fire && (begun || wood == 0 || view.fire.wood.0 >= wood + tonight) {
        return Some(if at_hearth(person) {
            TaskChoice {
                kind: TaskKind::Build,
                ..TaskChoice::rest(ActionReason::Building(what))
            }
        } else {
            TaskChoice::walk_to(person.hearth, ActionReason::GoingHomeToBuild(what))
        });
    }
    wood_goal(view, speed, kcache, shared, first_tri).map(|goal| TaskChoice {
        reason: ActionReason::FetchingWoodToBuild(what),
        ..goal
    })
}

/// The next thing to build of the store, if someone knows how and it is worth their time.
fn store_to_build(view: &ForagerView<'_>, days: i64) -> Option<Structure> {
    let (config, person) = (view.config, view.person);
    let next = next_known(person)?;
    let step = next.step()?;
    if view.others_build[0] {
        return None;
    }
    let tier = person.larder.tier_at(person.hearth);
    let mut lots = person.store.clone();
    // What they will still put by, for which there is no room left in the store.
    if store_full(view) {
        let (food, wanted) = if expects_nuts(view) {
            (
                FoodKind::Nuts,
                view.store_target_kcal - store_kcal(&person.store),
            )
        } else if person.skills.fish_rate > 0 {
            let hung = person.larder.hanging_kcal();
            (FoodKind::DriedFish, fish_to_dry(view) + hung)
        } else {
            (FoodKind::Nuts, 0)
        };
        let wanted = wanted.clamp(0, i64::from(i32::MAX)) as i32;
        lots.push(FoodLot::new(food, Kcal(wanted), view.minute));
    }
    store_pays(
        config,
        (tier, step),
        &lots,
        days,
        food_per_hour(config, &person.skills, view.minute),
        person.skills.wood_rate,
        ties_minutes(view, step),
    )
    .then_some(step)
}

/// How fast this person and their partner build.
fn building_paces(view: &ForagerView<'_>) -> Option<[i32; 2]> {
    let partner = view.partner.as_ref()?;
    Some([view.person.skills.build_pace, partner.building])
}

/// Whether a couple gets more done when the partner does the work at which the two do `mine` and
/// `theirs` in an hour, and this person sees to the food: the partner gives up less food for it.
fn better_left_to(partner: &Partner, my_food: i32, mine: i32, theirs: i32) -> bool {
    i64::from(theirs) * i64::from(my_food) > i64::from(mine) * i64::from(partner.food)
}

/// Food to get for the household instead of fetching the firewood or building, if that is better
/// left to the partner. Without any such food they do the work themselves.
fn food_instead(
    view: &ForagerView<'_>,
    [mine, theirs]: [i32; 2],
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let partner = view.partner.as_ref()?;
    let food = food_per_hour(view.config, &view.person.skills, view.minute);
    if !better_left_to(partner, food, mine, theirs) || !racks_have_room(view) && dries_fish(view) {
        return None;
    }
    food_for_store(view, speed, kcache, shared, first_tri)
}

/// Work for the store: building it better, nuts to gather, or fish to catch and a rack to dry it on.
fn store_work(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    let ours = |what| what == Structure::Rack || StoreTier::of(what).is_some();
    let begun = person
        .building
        .filter(|b| ours(b.what) && b.at == person.hearth);
    let days = days_to_window(config, config.berry_season, view.minute);
    let first = begun.map(|b| b.what).or_else(|| store_to_build(view, days));
    if let Some(what) = first
        && let Some(build) = build_at_home(view, what, speed, kcache, shared, first_tri)
    {
        return Some(build);
    }
    food_for_store(view, speed, kcache, shared, first_tri)
}

/// Nuts to gather for the store, or fish to catch and a rack to dry it on.
fn food_for_store(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    if !has_store_need(view) && !dries_fish(view) {
        return None;
    }
    let mut choice = food_goal_unwalked(view, true, false, speed, kcache, shared, first_tri)?;
    if choice.kind == TaskKind::Store {
        choice.set_store_trip = true;
    }
    if choice.reason == ActionReason::FishingToDry {
        if !racks_have_room(view) {
            if view.others_build[1] {
                return None;
            }
            return build_at_home(view, Structure::Rack, speed, kcache, shared, first_tri);
        }
        let bundle = bundle_kcal(view);
        if raw_kcal(&person.carried) >= bundle {
            return None;
        }
        // Something to split the catch with, before they have it in their hands.
        match gear_step(view, Job::SplitFish, speed, kcache, shared, first_tri) {
            GearStep::Ready => {}
            GearStep::Do(step) => return Some(*step),
            GearStep::Cannot => return None,
        }
        choice = fish_the_near_side(view, choice, speed, kcache, shared);
        choice.desired_carried_kcal = Some(bundle);
    }
    Some(choice)
}

/// Raw fish to bring home at a time for drying.
fn bundle_kcal(view: &ForagerView<'_>) -> i64 {
    let (config, person) = (view.config, view.person);
    let raw = raw_kcal(&person.carried);
    let on_racks = person.larder.room_kcal(config) - raw;
    if !fits_a_fish(config, person) || on_racks < i64::from(config.mean_fish_kcal()) {
        return raw;
    }
    let more =
        (fish_to_dry(view) - raw)
            .min(on_racks)
            .min(food_room_kcal(config, person, FoodKind::Fish));
    raw + more.max(0)
}

/// Fishing on from the bank where a fed person stands until there is a bundle to hang.
fn fill_the_bundle(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let bundle = bundle_kcal(view);
    if view.person.hungry || raw_kcal(&view.person.carried) >= bundle {
        return None;
    }
    if view.person.store_trip
        || !dries_fish(view)
        || !knows_bank_within(
            view.nav,
            &view.person.memory.known_banks,
            view.person.position,
            view.config.reach_cm,
        )
    {
        return None;
    }
    food_goal_inner(view, true, false, speed, kcache, shared, first_tri)
        .filter(|c| c.kind == TaskKind::Fish && c.reason == ActionReason::FishingToDry)
        .map(|c| TaskChoice {
            desired_carried_kcal: Some(bundle),
            ..c
        })
}

#[allow(clippy::too_many_arguments)]
fn food_goal_body(
    view: &ForagerView<'_>,
    for_store: bool,
    to_pay: bool,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    let mut best: Option<TaskChoice> = None;
    let mut best_score = Score::NEG_ONE;
    let mut best_id = usize::MAX;
    let mut best_dist_sq = u64::MAX;
    let person_height = cached_height(&view.nav.mesh, person.position, &mut shared.height_cache);
    let daylight = dusk_minute(view.config, view.minute)
        - person.dusk_margin(view.config).0
        - minute_of_day(view.minute);
    let pick_cost = person.nature.rates.effort_kcal_per_hour();

    let to_dry = for_store && !person.store_trip && dries_fish(view);
    let nuts_to_store = person.store_trip || has_store_need(view);

    // What fishing brings once the time to cook or hang the catch is counted.
    let cook_rate = if for_store {
        hang_per_hour(view.config)
    } else if view.fire.spits > 0 && person.knows(Skill::Spit) {
        on_spit_per_hour(view.config)
    } else {
        by_hand_per_hour(view.config)
    };
    let cooked = |catch: i32| with_cooking(catch, cook_rate);
    // It has to be carried home to the fire, and so have roots.
    let can_carry = fits_a_fish(view.config, person);
    let full_fish = if can_carry {
        cooked(person.skills.fish_rate)
    } else {
        0
    };
    let dug = |kind: PlaceKind| {
        let shut = kind == PlaceKind::Burdock && person.ground_frozen;
        if can_carry && !for_store && !to_pay && !shut {
            dig_rate(view.config, person, kind)
        } else {
            0
        }
    };
    // Doubt ranks untried water last, it does not rule it out.
    let untried = cooked(untried_fish_rate(view.config, person)).max(full_fish.min(pick_cost + 1));
    // The same for every water they never fished and that is large enough for fish.
    let unknown_rate = if untried_fish_rate(view.config, person) > 0 {
        untried
    } else {
        0
    };
    let heard_or_fished = |body_id: i32| {
        person.fish_memory.contains_key(&body_id) || view.hearsay.tells_of_water(body_id)
    };
    let fish_rate_at = |body_id: i32| -> i32 {
        if heard_or_fished(body_id) || person.thinks_frozen(body_id, view.minute) {
            cooked(catch_rate(view, body_id))
        } else if is_puddle(view.nav, view.config, body_id) {
            0
        } else {
            unknown_rate
        }
    };

    // The fed who gather for their family bring in more; what is at home is there already.
    let stored = if for_store || to_pay || view.children_first || !person.hungry {
        0
    } else {
        view.home_store_kcal()
    };

    let mut floor = Score::NEG_ONE;
    let mut store_floor = Score::NEG_ONE;
    if !for_store {
        let score_of = |target: PointCm,
                        rate: i32,
                        first_tri: &mut Option<Option<usize>>,
                        kcache: &mut KnowledgeCache,
                        shared: &mut SharedNavScratch|
         -> Score {
            if rate <= pick_cost {
                return Score::NEG_ONE;
            }
            let th = cached_height(&view.nav.mesh, target, &mut shared.height_cache);
            let travel = estimate_minutes(
                view.config,
                person.position,
                target,
                speed,
                th - person_height,
            )
            .0;
            let home = estimate_minutes(view.config, target, person.hearth, speed, 0).0;
            if travel + home + 1 > daylight {
                return Score::NEG_ONE;
            }
            if reachability(view, target, first_tri, kcache, shared) {
                Score::of_rate(rate, travel)
            } else {
                Score::NEG_ONE
            }
        };
        if stored > 0 {
            store_floor = score_of(
                person.hearth,
                view.config.store_kcal_per_hour.0,
                first_tri,
                kcache,
                shared,
            );
            floor = store_floor;
        }
        if full_fish > pick_cost {
            let nearest = nearest_banks_scratch(
                view.nav,
                view.config,
                person.position,
                &person.memory.knowledge,
                wades(&view.person.nature),
                &person.memory.known_banks,
                speed,
                1,
                None,
                kcache,
                shared,
            );
            // The globally nearest bank is already the nearest bank for its own body_id.
            if let Some(nb) = nearest.first() {
                floor = floor.max(score_of(
                    nb.bank.point,
                    fish_rate_at(nb.bank.body_id),
                    first_tri,
                    kcache,
                    shared,
                ));
            }
        }
    }

    let full_berries = person.skills.forage_rate;
    let full_nuts = person.finds_fallen(unshelled_per_hour(view.config, person.skills.nut_rate));
    // Nobody takes bitter acorns from a stranger.
    let full_acorns = if for_store || !to_pay {
        acorn_rate(view.config, person)
    } else {
        0
    };
    // They would not keep, and nobody takes them from a stranger.
    let full_mushrooms = if for_store || to_pay {
        0
    } else {
        mushroom_rate(view.config, person)
    };
    let places = view.places;
    let speed_i128 = i128::from(speed.max(1));
    let share = person.expected_share(view.config);
    let memory = &person.memory;
    let bush_floor = store_floor;
    let search = BushSearch {
        view,
        speed,
        person_height,
        daylight,
        pick_cost,
        floor: bush_floor,
        cracks: if for_store {
            view.config.store_kcal_per_hour.0
        } else {
            cracked_per_hour(view.config, person.skills.nut_rate)
        },
        roasts: cook_rate,
    };
    let mut found = BestBushes {
        score: Score::NEG_ONE,
        dist_sq: u64::MAX,
        id: usize::MAX,
        rate: 0,
        stock: 0,
        kind: PlaceKind::BerryThicket,
    };
    let farthest = i64::from(person.nature.exploring_range_cm.0)
        + i64::from(distance(person.position, person.hearth).0);
    for (kind, full) in [
        (PlaceKind::HazelThicket, full_nuts),
        (PlaceKind::BerryThicket, full_berries),
        (PlaceKind::Burdock, dug(PlaceKind::Burdock)),
        (PlaceKind::Reedmace, dug(PlaceKind::Reedmace)),
        (PlaceKind::Oak, full_acorns),
        (PlaceKind::Mushrooms, full_mushrooms),
    ] {
        if full <= pick_cost || (for_store && (kind == PlaceKind::BerryThicket || !nuts_to_store)) {
            continue;
        }
        let expect = StockExpecter::for_person(view.config, person, kind, view.minute);
        let laden = laden_bush(view.config, kind);
        let checked = &memory.checked[kind as usize];
        let as_told = |id: usize, own: i32| {
            view.hearsay.stock(id, own, |minute, left| {
                let seen = Checked {
                    minute: minute.0,
                    stock: left,
                    logs: 0,
                    leaves_gone: 0,
                    fibre_gone: 0,
                    birch_gone: 0,
                };
                expect.expected(places.plant_count(id), Some(&seen), share)
            })
        };
        // Of roots people remember every place they have ever seen, too many to go through.
        let all_year = kind.is_root();
        let in_window = expect.in_window;
        let seen_here = if all_year { &[] } else { checked.as_slice() };
        // What one bush must have held each number of days ago to be worth picking today.
        let one_bush = ceil_div(
            i128::from(pick_cost + 1) * i128::from(laden),
            i128::from(full) * 1_000,
        );
        let enough = (!in_window).then(|| expect.enough_then(one_bush.max(1)));
        for &(id_u32, ref seen) in seen_here {
            if seen.minute >= expect.start_minute {
                if let Some(enough) = &enough {
                    let id = id_u32 as usize;
                    // They may have heard that there is more by now.
                    let told = view.hearsay.tells_of(id);
                    if i64::from(seen.stock) < enough[expect.days_since(seen.minute)] && !told {
                        continue;
                    }
                    let plants = places.plant_count(id);
                    let max_rate = pick_rate(full, i64::from(seen.stock), i64::from(plants), laden);
                    if !told
                        && (max_rate <= pick_cost
                            || Score::whole(i64::from(max_rate)).lt(bush_floor.max(found.score)))
                    {
                        continue;
                    }
                    let stock = as_told(id, expect.expected_checked(plants, seen));
                    search.weigh(
                        id, kind, plants, laden, stock, full, &mut found, kcache, shared, first_tri,
                    );
                } else {
                    let id = id_u32 as usize;
                    let plants = places.plant_count(id);
                    let stock = as_told(id, expect.expected_checked(plants, seen));
                    search.weigh(
                        id, kind, plants, laden, stock, full, &mut found, kcache, shared, first_tri,
                    );
                }
            }
        }
        // Bushes not checked this season are all expected to be equally full, so the search can stop
        // once walking further costs more than any of them could bring.
        let each = if all_year {
            laden
        } else {
            i64::from(expect.unchecked_stock(1_000, share))
        };
        let most = ceil_div(i128::from(full) * i128::from(each), i128::from(laden));
        let most = search.worth(kind, most.min(i64::from(full)) as i32);
        if most <= pick_cost || memory.known_places[kind as usize] == 0 {
            continue;
        }
        let cap = i64::from(thicket_capacity(view.config, kind).0);
        let most_there = (cap * i64::from(places.most_plants[kind as usize])) as i32;
        // Past the last one they know of there is nothing more to weigh.
        let mut unseen = memory.known_places[kind as usize];
        // The ring and the best so far that were last found worth going on for.
        let mut worth_it = None;
        places.patches_outwards(
            person.position.x.0,
            person.position.y.0,
            |least_cm, patch| {
                if worth_it != Some((least_cm, found.id)) {
                    let travel = ceil_div(i128::from(least_cm), speed_i128);
                    if least_cm > farthest
                        || travel + 1 > daylight
                        || Score::of_work(most, most_there, travel).lt(floor.max(found.score))
                    {
                        return false;
                    }
                    worth_it = Some((least_cm, found.id));
                }
                if places.holds(patch, kind) && memory.known_patches[patch] {
                    for id in places.places_of(patch, kind) {
                        unseen -= 1;
                        let seen = checked.get(&(id as u32));
                        if all_year || seen.is_none_or(|c| c.minute < expect.start_minute) {
                            let plants = places.plant_count(id);
                            let stock = as_told(id, expect.expected(plants, seen, share));
                            search.weigh(
                                id, kind, plants, laden, stock, full, &mut found, kcache, shared,
                                first_tri,
                            );
                        }
                    }
                }
                unseen > 0
            },
        );
    }
    if found.id != usize::MAX {
        let (task_kind, reason) = match (found.kind, for_store) {
            (PlaceKind::BerryThicket, _) => (TaskKind::Pick, ActionReason::Foraging),
            (kind, _) if kind.is_root() => {
                found.rate = search.worth(kind, found.rate);
                (TaskKind::Pick, ActionReason::DiggingRoots)
            }
            (PlaceKind::Oak, _) => (TaskKind::Store, ActionReason::GatheringAcorns),
            (PlaceKind::Mushrooms, _) => (TaskKind::Pick, ActionReason::PickingMushrooms),
            (_, true) => (TaskKind::Store, ActionReason::GatheringNutsForTheStore),
            (_, false) => {
                found.rate = search.worth(found.kind, found.rate);
                (TaskKind::Nuts, ActionReason::GatheringNuts)
            }
        };
        best_score = found.score;
        best_id = found.id;
        best_dist_sq = found.dist_sq;
        best = Some(work_at(
            view,
            found.id,
            task_kind,
            reason,
            found.rate,
            found.stock,
        ));
    }

    if for_store && !to_dry {
        return best;
    }

    if stored > 0 {
        consider_food_candidate(
            view,
            places.count,
            TaskKind::EatStore,
            person.hearth,
            view.config.store_kcal_per_hour.0,
            stored.min(i64::from(i32::MAX)) as i32,
            None,
            speed,
            person_height,
            daylight,
            pick_cost,
            &mut best,
            &mut best_score,
            &mut best_id,
            &mut best_dist_sq,
            kcache,
            shared,
            first_tri,
        );
    }

    if full_fish > pick_cost && daylight > 1 && Score::whole(i64::from(full_fish)).gt(best_score) {
        let least = floor.max(best_score);
        // What each water they fished brings, worked out once.
        let fished: Vec<(i32, i32)> = (person.fish_memory.keys())
            .map(|&body_id| (body_id, fish_rate_at(body_id)))
            .collect();
        let fished_rate = |body_id: i32| {
            let at = fished.binary_search_by_key(&body_id, |&(id, _)| id).ok()?;
            Some(fished[at].1)
        };
        let fish_rate_at = |body_id| fished_rate(body_id).unwrap_or_else(|| fish_rate_at(body_id));
        let known_bodies = person.memory.known_banks.known_body_set();
        let unfished = untried;
        let mut top_rate = unfished;
        let told_of: Vec<i32> = (view.hearsay.waters())
            .map(|(body_id, _)| body_id)
            .filter(|body_id| !person.fish_memory.contains_key(body_id))
            .collect();
        for &body_id in person.fish_memory.keys().chain(&told_of) {
            if known_bodies.contains(&body_id) {
                top_rate = top_rate.max(fish_rate_at(body_id));
            }
        }
        let mut ready = CellHeap::with_capacity(8);
        // Whether water that far off cannot beat the best so far.
        let hopeless = |rate: i32, minutes: i64, best_score: Score| {
            !Score::whole(i64::from(rate)).gt(best_score)
                || Score::of_rate(rate, minutes).lt(best_score)
        };
        let offer_box = |body_id: i32,
                         rate: i32,
                         (x0, y0, x1, y1, min_h_cm): (i32, i32, i32, i32, i32),
                         best_score: Score,
                         ready: &mut CellHeap| {
            if Score::whole(i64::from(rate)).lt(least) || rate <= pick_cost {
                return;
            }
            let cp = PointCm::new(
                Cm(person.position.x.0.clamp(x0, x1)),
                Cm(person.position.y.0.clamp(y0, y1)),
            );
            let dist_p = distance(person.position, cp);
            let min_p = ceil_div(i128::from(dist_p.0), speed_i128);
            if Score::of_rate(rate, min_p).lt(least) || hopeless(rate, min_p, best_score) {
                return;
            }
            let ch = PointCm::new(
                Cm(person.hearth.x.0.clamp(x0, x1)),
                Cm(person.hearth.y.0.clamp(y0, y1)),
            );
            let dist_h = distance(person.hearth, ch);
            let min_h = ceil_div(i128::from(dist_h.0), speed_i128);
            if min_p + min_h + 1 > daylight {
                return;
            }
            let bound = estimate_minutes(
                view.config,
                person.position,
                cp,
                speed,
                min_h_cm - person_height,
            );
            ready.push(body_id as u32, bound.0);
        };
        let offer = |body_id: i32, best_score: Score, ready: &mut CellHeap| {
            if let Some(bounds) = body_box(view.nav, body_id) {
                offer_box(body_id, fish_rate_at(body_id), bounds, best_score, ready);
            }
        };

        if Score::whole(i64::from(unfished)).lt(least) {
            let mut pending: Vec<(i32, i64)> = person
                .fish_memory
                .keys()
                .chain(&told_of)
                .copied()
                .filter(|&body_id| {
                    known_bodies.contains(&body_id) && fish_rate_at(body_id) > pick_cost
                })
                .filter_map(|body_id| {
                    let d = body_distance_bound(view.nav, person.position, body_id)?;
                    Some((body_id, ceil_div(i128::from(d.0), speed_i128)))
                })
                .collect();
            pending.sort_by_key(|&(id, mins)| (mins, id));
            let mut next = 0usize;
            loop {
                while next < pending.len()
                    && pending[next].1 <= ready.min_priority().unwrap_or(i64::MAX)
                {
                    offer(pending[next].0, best_score, &mut ready);
                    next += 1;
                }
                let Some((body_idx, bound)) = ready.pop() else {
                    break;
                };
                if Score::whole(i64::from(top_rate)).lt(best_score)
                    || Score::whole(i64::from(top_rate)).eq_val(best_score)
                    || Score::of_rate(top_rate, bound).lt(best_score)
                {
                    break;
                }
                let body_id = body_idx as i32;
                let possible = fish_rate_at(body_id);
                if Score::whole(i64::from(possible)).lt(best_score)
                    || Score::whole(i64::from(possible)).eq_val(best_score)
                    || Score::of_rate(possible, bound).lt(best_score)
                {
                    continue;
                }
                let cand = nearest_banks_scratch(
                    view.nav,
                    view.config,
                    person.position,
                    &person.memory.knowledge,
                    wades(&view.person.nature),
                    &person.memory.known_banks,
                    speed,
                    1,
                    Some(body_id),
                    kcache,
                    shared,
                );
                if let Some(c) = cand.first() {
                    let rate = fish_rate_at(body_id);
                    let stock = person
                        .fish_memory
                        .get(&body_id)
                        .map_or(rate.div_euclid(60), |m| m.stock);
                    consider_food_candidate(
                        view,
                        c.bank.id,
                        TaskKind::Fish,
                        c.bank.point,
                        rate,
                        stock,
                        None,
                        speed,
                        person_height,
                        daylight,
                        pick_cost,
                        &mut best,
                        &mut best_score,
                        &mut best_id,
                        &mut best_dist_sq,
                        kcache,
                        shared,
                        first_tri,
                    );
                }
            }
        } else {
            let waters = &view.nav.body_grid;
            let cols = waters.columns as i32;
            let col = ((person.position.x.0 - waters.x0).div_euclid(waters.size_cm.max(1)))
                .clamp(0, cols - 1);
            let row = ((person.position.y.0 - waters.y0).div_euclid(waters.size_cm.max(1)))
                .clamp(0, cols - 1);
            let last_ring = col.max(cols - 1 - col).max(row).max(cols - 1 - row);
            let mut ring = 0i32;
            let bstamp = shared.next_body_stamp(view.nav.bank_index.body_boxes.len());
            let ring_minutes = |r: i32| -> i64 {
                ceil_div(
                    i128::from((r - 1).max(0)) * i128::from(waters.size_cm),
                    speed_i128,
                )
            };
            let boxes = &view.nav.bank_index.body_boxes;
            let take_slot = |slot: usize,
                             best_score: Score,
                             ready: &mut CellHeap,
                             shared: &mut SharedNavScratch| {
                if shared.body_stamp[slot] == bstamp {
                    return;
                }
                shared.body_stamp[slot] = bstamp;
                if person.memory.known_banks.contains_body_slot(slot) {
                    let b = boxes[slot];
                    let rate = match fished_rate(b.id) {
                        Some(rate) => rate,
                        None if view.hearsay.tells_of_water(b.id) => fish_rate_at(b.id),
                        None => unknown_rate,
                    };
                    let bounds = (b.x0, b.y0, b.x1, b.y1, b.height);
                    offer_box(b.id, rate, bounds, best_score, ready);
                }
            };
            let take_cell = |c: i32,
                             r: i32,
                             best_score: Score,
                             ready: &mut CellHeap,
                             shared: &mut SharedNavScratch| {
                if c < 0 || r < 0 || c >= cols || r >= cols {
                    return;
                }
                let idx = (r as usize) * waters.columns + (c as usize);
                for &slot in waters.fishing_cells.get(idx).into_iter().flatten() {
                    take_slot(slot as usize, best_score, ready, shared);
                }
            };
            loop {
                while ring <= last_ring
                    && ring_minutes(ring) <= ready.min_priority().unwrap_or(i64::MAX)
                {
                    let rm = ring_minutes(ring);
                    if Score::of_rate(top_rate, rm).lt(least)
                        || top_rate <= pick_cost
                        || rm + 1 > daylight
                    {
                        ring = last_ring + 1;
                        break;
                    }
                    // From here on only waters they remember as better than the rest can win.
                    if hopeless(unknown_rate, rm, best_score) {
                        for body_id in person.fish_memory.keys().chain(&told_of) {
                            if let Ok(slot) = boxes.binary_search_by_key(body_id, |b| b.id) {
                                take_slot(slot, best_score, &mut ready, shared);
                            }
                        }
                        ring = last_ring + 1;
                        break;
                    }
                    if ring == 0 {
                        take_cell(col, row, best_score, &mut ready, shared);
                    } else {
                        for c in (col - ring)..=(col + ring) {
                            take_cell(c, row - ring, best_score, &mut ready, shared);
                            take_cell(c, row + ring, best_score, &mut ready, shared);
                        }
                        for r in (row - ring + 1)..=(row + ring - 1) {
                            take_cell(col - ring, r, best_score, &mut ready, shared);
                            take_cell(col + ring, r, best_score, &mut ready, shared);
                        }
                    }
                    ring += 1;
                }
                let Some((body_idx, bound)) = ready.pop() else {
                    break;
                };
                if Score::whole(i64::from(top_rate)).lt(best_score)
                    || Score::whole(i64::from(top_rate)).eq_val(best_score)
                    || Score::of_rate(top_rate, bound).lt(best_score)
                {
                    break;
                }
                let body_id = body_idx as i32;
                let possible = fish_rate_at(body_id);
                if Score::whole(i64::from(possible)).lt(best_score)
                    || Score::whole(i64::from(possible)).eq_val(best_score)
                    || Score::of_rate(possible, bound).lt(best_score)
                {
                    continue;
                }
                let cand = nearest_banks_scratch(
                    view.nav,
                    view.config,
                    person.position,
                    &person.memory.knowledge,
                    wades(&view.person.nature),
                    &person.memory.known_banks,
                    speed,
                    1,
                    Some(body_id),
                    kcache,
                    shared,
                );
                if let Some(c) = cand.first() {
                    let rate = fish_rate_at(body_id);
                    let stock = person
                        .fish_memory
                        .get(&body_id)
                        .map_or(rate.div_euclid(60), |m| m.stock);
                    consider_food_candidate(
                        view,
                        c.bank.id,
                        TaskKind::Fish,
                        c.bank.point,
                        rate,
                        stock,
                        None,
                        speed,
                        person_height,
                        daylight,
                        pick_cost,
                        &mut best,
                        &mut best_score,
                        &mut best_id,
                        &mut best_dist_sq,
                        kcache,
                        shared,
                        first_tri,
                    );
                }
            }
        }
    }

    best
}

/// The nearest place of `kind` they know where they expect something to pick up, and can go to and
/// come home from by dusk, with the minutes there and back.
fn nearest_stand(
    view: &ForagerView<'_>,
    kind: PlaceKind,
    speed: i32,
    expected: impl Fn(usize) -> i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<(usize, i64)> {
    let person = view.person;
    let daylight = dusk_minute(view.config, view.minute)
        - person.dusk_margin(view.config).0
        - minute_of_day(view.minute);
    let person_height = cached_height(&view.nav.mesh, person.position, &mut shared.height_cache);
    let mut minutes = 0;
    let both_cm = (daylight - 1) * i64::from(speed.max(1));
    nearest_known(
        view.places,
        &person.memory,
        person.position,
        kind,
        farthest_on_the_way(person.position, person.hearth, both_cm),
        |id, _| {
            let target = PointCm::new(Cm(view.places.x[id]), Cm(view.places.y[id]));
            if expected(id) <= 0
                || !may_work_at(person, target, view.places.is_at(person.position, id))
            {
                return false;
            }
            let rise = view.place_heights[id] - person_height;
            let travel = estimate_minutes(view.config, person.position, target, speed, rise).0;
            let back = estimate_minutes(view.config, target, person.hearth, speed, 0).0;
            minutes = travel + back;
            minutes < daylight
                && reachability_place(view, Some(id), target, first_tri, kcache, shared)
        },
    )
    .map(|(id, _)| (id, minutes))
}

/// Minutes from home to the nearest trees where they expect fallen wood, and back. It is the same
/// wherever they think of it.
fn way_for_wood(view: &ForagerView<'_>, speed: i32) -> Option<i64> {
    let (places, person) = (view.places, view.person);
    let (id, _) = nearest_known(
        places,
        &person.memory,
        person.hearth,
        PlaceKind::WoodStand,
        i64::from(person.nature.exploring_range_cm.0),
        |id, _| expected_wood(view, id) > 0,
    )?;
    let trees = PointCm::new(Cm(places.x[id]), Cm(places.y[id]));
    Some(2 * estimate_minutes(view.config, person.hearth, trees, speed, 0).0)
}

/// Whether an armful of wood for a fire that would go out in the night saves them more food than they
/// could find in the time it takes.
fn fire_pays(view: &ForagerView<'_>, speed: i32) -> bool {
    let (feel, person) = (&view.feel, view.person);
    let rate = i64::from(person.skills.wood_rate);
    if !feel.fire_dies || feel.fire_saves <= 0 || feel.fire_burns <= 0 || rate <= 0 {
        return false;
    }
    let night = feel.fire_burns * night_hours_left(view.config, view.minute);
    let load = feel
        .fire_lacks
        .min(night)
        .min(i64::from(stick_load(view.config, person).0));
    let food = i64::from(food_per_hour(view.config, &person.skills, view.minute));
    way_for_wood(view, speed).is_some_and(|way| {
        feel.fire_saves * load * 60 / feel.fire_burns > food * (way + load * 60 / rate)
    })
}

/// Food someone could find in an hour at this time of year, if they went for it instead.
pub(crate) fn food_per_hour(config: &ValleyConfig, skills: &DerivedSkills, minute: Minute) -> i32 {
    let day = day_of_year(config, minute);
    let in_season = |season| {
        let (start, end) = window_days(config.days_per_year, season);
        (start..end).contains(&day)
    };
    let mut best = skills.fish_rate;
    if in_season(config.berry_season) {
        best = best.max(skills.forage_rate);
    }
    if in_season(config.nut_season) {
        best = best.max(skills.nut_rate);
    }
    best
}

/// Looking after the camp: the sticks that lie about first, then the ground round the fire.
fn camp_choice(view: &ForagerView<'_>) -> Option<TaskChoice> {
    tidy_choice(view).or_else(|| {
        let care = view.care.filter(|_| !view.person.hungry)?;
        Some(if view.person.position == care.at {
            TaskChoice {
                kind: TaskKind::Tidy,
                production_per_hour: 60,
                expected_stock: care.minutes,
                ..TaskChoice::rest(care.reason)
            }
        } else {
            TaskChoice::walk_to(care.at, ActionReason::GoingToCare)
        })
    })
}

/// Stacking the sticks that lie about in camp, once there are more than this person can stand.
fn tidy_choice(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let person = view.person;
    let (at, loose) = view.mess.next?;
    if person.hungry || view.mess.loose < mess_bearable(view.config, &person.nature.traits) {
        return None;
    }
    Some(if at == person.position {
        TaskChoice {
            kind: TaskKind::Tidy,
            production_per_hour: view.config.stack_kg_per_hour.0,
            expected_stock: loose.0,
            ..TaskChoice::rest(ActionReason::StackingWood)
        }
    } else {
        TaskChoice::walk_to(at, ActionReason::GoingToStackWood)
    })
}

/// Carrying what lies outside under their roof.
fn bring_in(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let kg = view.bring_in.filter(|_| !view.feel.chilled)?;
    Some(TaskChoice {
        kind: TaskKind::Tidy,
        production_per_hour: view.config.stack_kg_per_hour.0,
        expected_stock: kg.0,
        ..TaskChoice::rest(ActionReason::BringingThingsIn)
    })
}

/// Fetching leaves for the beds and the hut, once the food that saves in warmer nights and the
/// comfort of it are worth more than what they would find in the time. They go to the trees or the
/// bracken where a load takes them least.
fn leaf_work(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    let load = leaf_load(config, &person.nature);
    let skills = &person.skills;
    let food_rate = food_per_hour(config, skills, view.minute);
    let rate = person.finds_fallen(config.leaf_kg_per_hour.0) * skills.wood_rate
        / config.wood_per_hour.0.max(1);
    let home = TaskChoice::walk_to(person.hearth, ActionReason::TakingLeavesHome);
    let carrying = person.leaves.0 > 0;
    if person.leaves >= load {
        return Some(home);
    }
    if rate <= 0 || (!carrying && !leaves_pay(&view.bedding, load, 0, food_rate)) {
        return None;
    }
    let per_tree = leaves_of_a_tree(config, view.minute);
    let per_clump = bracken_of_a_clump(config, view.minute);
    let year_start = view.minute.0
        - minute_of_day(view.minute)
        - day_of_year(config, view.minute) * MINUTES_PER_DAY;
    let expected = |id: usize, each: Kg, since: i64| {
        let gone = person
            .memory
            .checked_at(view.places, id)
            .filter(|seen| seen.minute >= since)
            .map_or(0, |seen| seen.leaves_gone);
        view.places.plant_count(id) * each.0 - gone
    };
    let picking = |rate: i32| i64::from(load.0) * 60 / i64::from(rate);
    let mut best: Option<(i64, usize, i32, i32)> = None;
    let pull = person.finds_fallen(config.bracken.pull_kg_per_hour.0) * skills.wood_rate
        / config.wood_per_hour.0.max(1);
    let fronds = fronds_since(config, view.minute);
    for (kind, each, since, rate) in [
        (PlaceKind::WoodStand, per_tree, year_start, rate),
        (PlaceKind::Bracken, per_clump, fronds, pull),
    ] {
        if each <= Kg::ZERO || rate <= 0 {
            continue;
        }
        // Clumps are few and soon bare: nobody sets out for less than a load.
        let least = if carrying || kind == PlaceKind::WoodStand {
            1
        } else {
            load.0
        };
        let enough = |id: usize| expected(id, each, since) + 1 - least;
        let goal = nearest_stand(view, kind, speed, enough, kcache, shared, first_tri)
            .filter(|&(id, _)| !carrying || view.places.is_at(person.position, id));
        if let Some((id, there_and_back)) = goal {
            let minutes = there_and_back + picking(rate);
            if best.is_none_or(|b| minutes < b.0) {
                best = Some((minutes, id, rate, expected(id, each, since)));
            }
        }
    }
    let laying = i64::from(load.0) * 60 / i64::from(config.leaf_lay_kg_per_hour.0);
    let goal = best.filter(|&(minutes, ..)| {
        carrying || leaves_pay(&view.bedding, load, minutes + laying, food_rate)
    });
    let work = goal.map(|(_, id, rate, stock)| {
        work_at(
            view,
            id,
            TaskKind::Leaves,
            ActionReason::GatheringLeaves,
            rate,
            stock,
        )
    });
    // Half a bundle is not worth a second stand.
    if carrying && work.as_ref().is_none_or(|w| w.kind == TaskKind::Walk) {
        return Some(home);
    }
    work
}

/// Nights a new trap has to earn back the work it takes.
const TRAP_NIGHTS: i64 = 10;

/// Food they expect from one trap in a night, in thousandths of a kcal. The careful think of
/// their traps more.
fn trap_night_worth(view: &ForagerView<'_>) -> i64 {
    let nature = &view.person.nature;
    let hares = view.person.trapping.expected_per_mille(
        nature.expected_stock_per_mille,
        crate::calendar::year_start_minute(view.config, view.minute),
    );
    let care = trait_factor(
        view.config.conscientiousness_rule,
        nature.traits.conscientiousness,
    );
    hares * i64::from(view.config.hare_kcal.0) * i64::from(care) / 1_000
}

/// Skinning what a trap holds, or setting it again. Nobody skins a hare without an edge.
fn work_at_trap(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let needs = view.traps.iter().find_map(|t| t.needs)?;
    let gear = &view.person.gear;
    if needs == TrapNeed::Skinning && gear.flakes == 0 {
        return (gear.core > 0 || within_reach(view.person) > 0).then(|| TaskChoice {
            job: Some(Job::SkinHares),
            ..strike_a_flake()
        });
    }
    Some(TaskChoice {
        kind: TaskKind::Trap,
        ..TaskChoice::rest(match needs {
            TrapNeed::Skinning => ActionReason::SkinningAHare,
            TrapNeed::Setting => ActionReason::SettingATrap,
        })
    })
}

/// Going round their traps, once they expect more food in them than the time is worth to them:
/// `hour` kcal an hour. They need something to skin with and room in their hands.
fn trap_round(
    view: &ForagerView<'_>,
    hour: i32,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    if hands_full(config, person) {
        return None;
    }
    let mut due: Vec<&OwnTrap> = view.traps.iter().filter(|t| t.nights > 0).collect();
    if due.is_empty() {
        return None;
    }
    let walk = |a: PointCm, b: PointCm| estimate_minutes(config, a, b, speed, 0).0;
    let keeps = if is_warm_half(config, view.minute) {
        config.hare_keeps_warm_hours
    } else {
        config.hare_keeps_cold_hours
    };
    // What was caught before that has gone bad.
    let fresh_nights = i64::from(keeps / 24).max(1);
    let worth = trap_night_worth(view);
    let home = walk(person.position, person.hearth);
    // Whoever has nothing to skin with goes by a stone first, and that way counts as well.
    let step = match gear_step(view, Job::SkinHares, speed, kcache, shared, first_tri) {
        GearStep::Ready => None,
        GearStep::Do(step) => Some(*step),
        GearStep::Cannot => return None,
    };
    let from = step.as_ref().and_then(|s| s.target);
    let from = from.unwrap_or(person.position);
    let (mut here, mut minutes, mut food) = (from, walk(person.position, from), 0);
    let mut first = None;
    while let Some(i) = (0..due.len()).min_by_key(|&i| (distance_sq(due[i].at, here), i)) {
        let trap = due.swap_remove(i);
        minutes += walk(here, trap.at);
        food += worth * trap.nights.min(fresh_nights);
        here = trap.at;
        let first = *first.get_or_insert(trap.at);
        if food * 60 > (minutes + walk(here, person.hearth) - home) * i64::from(hour) * 1_000 {
            if !can_visit(view, first, speed, &mut shared.height_cache) {
                return None;
            }
            return step.or(Some(TaskChoice::walk_to(
                first,
                ActionReason::CheckingTraps,
            )));
        }
    }
    None
}

/// Building one more trap on a run they know, once they expect more food from it than the time it
/// takes them is worth to them: `hour` kcal an hour.
fn trap_site(
    view: &ForagerView<'_>,
    hour: i32,
    speed: i32,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    if !person.knows(Skill::Traps) || person.nature.work_per_mille.0 < 1_000 {
        return None;
    }
    let walk = |a: PointCm, b: PointCm| estimate_minutes(config, a, b, speed, 0).0;
    let worth = trap_night_worth(view) * TRAP_NIGHTS;
    let work = build_minutes(config, person.skills.wood_rate);
    let home = walk(person.position, person.hearth);
    let site = person
        .trapping
        .signs
        .iter()
        .filter(|sign| sign.minute <= view.minute)
        .filter(|sign| {
            let round = view
                .traps
                .iter()
                .map(|t| t.at)
                .chain([person.hearth])
                .map(|p| 2 * walk(p, sign.at))
                .min()
                .unwrap_or(0);
            let trip = walk(person.position, sign.at) + walk(sign.at, person.hearth) - home;
            worth * 60 > (trip + work + TRAP_NIGHTS * round) * i64::from(hour) * 1_000
        })
        .filter(|sign| wood_by(view, sign.at) >= config.trap_wood.0)
        .min_by_key(|sign| (distance_sq(sign.at, person.position), sign.run))?;
    if site.at == person.position {
        return Some(TaskChoice {
            kind: TaskKind::Trap,
            ..TaskChoice::rest(ActionReason::BuildingATrap)
        });
    }
    can_visit(view, site.at, speed, &mut shared.height_cache)
        .then(|| TaskChoice::walk_to(site.at, ActionReason::GoingToBuildATrap))
}

/// Fallen wood they expect under the trees they know around a place.
fn wood_by(view: &ForagerView<'_>, at: PointCm) -> i32 {
    let (places, memory) = (view.places, &view.person.memory);
    let mut wood = 0;
    places.for_each_patch_within(at.x.0, at.y.0, TRAP_WOOD_CM, |patch| {
        for id in places.places_of(patch, PlaceKind::WoodStand) {
            wood += memory.checked_at(places, id).map_or(0, |seen| seen.stock);
        }
    });
    wood
}

/// Fallen wood they expect at a stand of trees.
fn expected_wood(view: &ForagerView<'_>, id: usize) -> i32 {
    match view.person.memory.checked_at(view.places, id) {
        Some(seen) => seen.stock,
        None => (i64::from(view.places.capacity(view.config, id))
            * i64::from(view.person.expected_share(view.config).0))
        .div_euclid(1_000) as i32,
    }
}

/// Work on a shelter: one they promised to help with, or one for those of their own hearth who sleep
/// without a roof. They begin one once the food it saves over the nights it will stand, and the comfort
/// it gives, are worth more than what they would find in the time it takes: ties, poles, frame and a cover of leaves.
fn shelter_work(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person, roof) = (view.config, view.person, view.roof);
    let hut = Structure::Hut;
    let build_at = |at: PointCm| {
        if person.position == at {
            TaskChoice {
                kind: TaskKind::Build,
                ..TaskChoice::rest(ActionReason::Building(hut))
            }
        } else {
            TaskChoice::walk_to(at, ActionReason::GoingHomeToBuild(hut))
        }
    };
    if let Some(at) = roof.help_at
        && (person.position == at || can_visit(view, at, speed, &mut shared.height_cache))
    {
        return Some(build_at(at));
    }
    let moving = person.move_to.is_some();
    // A frame is no roof until there are leaves to put on it.
    let knows_bracken = person.memory.known_places[PlaceKind::Bracken as usize] > 0;
    if roof.to <= roof.from
        || roof.others_at_it
        || moving
        || !roof_to_be_had(config, view.minute, knows_bracken)
    {
        return None;
    }
    let skills = &person.skills;
    if skills.wood_rate <= 0 {
        return None;
    }
    let job = Job::Shelter {
        from: roof.from,
        to: roof.to,
    };
    let picking = config.leaf_kg_per_hour.0 * skills.wood_rate / config.wood_per_hour.0.max(1);
    let work = roof.minutes
        + i64::from(roof.poles.0) * 60 / i64::from(skills.wood_rate)
        + i64::from(roof.leaves.0) * 60 / i64::from(picking.max(1))
        + i64::from(roof.leaves.0) * 60 / i64::from(config.leaf_lay_kg_per_hour.0)
        + if roof.begun {
            0
        } else {
            gear_minutes(config, &person.gear, job, view.minute)
        };
    let care = trait_factor(
        config.conscientiousness_rule,
        person.nature.traits.conscientiousness,
    );
    let food_rate = i64::from(food_per_hour(config, skills, view.minute));
    let worth = (roof.night_kcal * 60 * i64::from(care) + roof.comfort * food_rate) * roof.nights;
    let pays = |minutes: i64| worth > minutes * food_rate * 1_000;
    if !pays(work) {
        return None;
    }
    nearest_stand(
        view,
        PlaceKind::WoodStand,
        speed,
        |id| expected_wood(view, id),
        kcache,
        shared,
        first_tri,
    )?;
    let trip = way_for_wood(view, speed)?;
    let load = stick_load(config, person).0;
    let loads = |kg: Kg, load: i32| ceil_div(i128::from(kg.0), i128::from(load.max(1)));
    let trips = loads(roof.poles, load) + loads(roof.leaves, leaf_load(config, &person.nature).0);
    if !pays(work + trips * trip) {
        return None;
    }
    if !roof.begun {
        match gear_step(view, job, speed, kcache, shared, first_tri) {
            GearStep::Ready => {}
            GearStep::Do(step) => return Some(*step),
            GearStep::Cannot => return None,
        }
    }
    let spare = view.fire.wood.0 - wood_for_tonight(config, person).0;
    // They go home with all they need or can carry, and put in at home what makes an armful.
    let enough = if at_hearth(person) {
        wood_armful(config, &person.nature).0
    } else {
        load
    };
    if roof.ready > 0 || (roof.poles.0 > 0 && spare >= roof.poles.0.min(enough)) {
        return Some(build_at(person.hearth));
    }
    if roof.poles.0 <= 0 {
        return None;
    }
    wood_goal(view, speed, kcache, shared, first_tri).map(|goal| TaskChoice {
        reason: ActionReason::FetchingWoodToBuild(hut),
        ..goal
    })
}

/// Bark they could still take home for the shelter they are closing: what it lacks, or as much as
/// they can carry.
fn sheets_wanted(view: &ForagerView<'_>, roof: &Roof) -> i32 {
    let (config, person) = (view.config, view.person);
    let load = stick_load(config, person).0 * config.bark_cm_per_kg.0;
    if (roof.better || roof.mends) && bark_peels(config, view.minute) {
        roof.bark.0.min(load) - person.bark.0
    } else {
        0
    }
}

/// Logs they expect to be able to cut at a stand of trees.
fn expected_trunks(view: &ForagerView<'_>, id: usize) -> i32 {
    match view.person.memory.checked_at(view.places, id) {
        Some(seen) => seen.logs,
        None => view.places.plant_count(id) * view.config.logs_per_tree,
    }
}

/// Making the shelter over them the next kind they know, or mending it. They set about it once the
/// food it saves at night, the work on the next shelter that it puts off by lasting longer, and the
/// comfort it gives are worth more than what it takes.
fn better_work(
    view: &ForagerView<'_>,
    roof: Roof,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    let (skills, tier) = (&person.skills, roof.tier);
    if !(roof.better || roof.mends)
        || roof.others_at_it
        || person.move_to.is_some()
        || skills.wood_rate <= 0
    {
        return None;
    }
    let (job, building, going, fetching) = if roof.mends {
        (
            Job::Mend { ties: roof.ties },
            ActionReason::MendingAShelter(tier),
            ActionReason::GoingHomeToMend(tier),
            ActionReason::FetchingPolesToMend(tier),
        )
    } else {
        (
            Job::Better {
                tier,
                sleeps: roof.to,
            },
            ActionReason::ImprovingAShelter(tier),
            ActionReason::GoingHomeToImprove(tier),
            ActionReason::FetchingPolesToImprove(tier),
        )
    };
    let build = || {
        if at_hearth(person) {
            TaskChoice {
                kind: TaskKind::Build,
                ..TaskChoice::rest(building)
            }
        } else {
            TaskChoice::walk_to(person.hearth, going)
        }
    };
    if roof.begun && at_hearth(person) && (person.bark.0 > 0 || person.log > 0) {
        return Some(build());
    }
    let axe = person.axe.or(person.spare_axe);
    let quality = axe.map_or(100, |axe| axe.quality.max(1));
    let mut work = roof.minutes
        + i64::from(roof.poles.0) * 60 / i64::from(skills.wood_rate)
        + i64::from(roof.bark.0 / config.strip_cm_per_minute.0)
        + i64::from(roof.logs) * config.log_chop_minutes.0 * 100 / i64::from(quality);
    if !roof.begun {
        work += gear_minutes(config, &person.gear, job, view.minute);
    }
    if roof.logs > 0 && axe.is_none() {
        let technique = best_technique(config, person.known(), &skills.proficiency, 0);
        work += make_seconds(config, technique, skills.proficiency[technique]) / 60;
    }
    // Nobody opens a roof they could not close again before the bark sticks to the trees.
    let peels = bark_peels(config, view.minute);
    let done = Minute(view.minute.0 + (1 + work / WORK_IN_A_DAY) * MINUTES_PER_DAY);
    if !roof.begun && roof.bark.0 > 0 && !(peels && bark_peels(config, done)) {
        return None;
    }
    let care = i64::from(trait_factor(
        config.conscientiousness_rule,
        person.nature.traits.conscientiousness,
    ));
    let food_rate = i64::from(food_per_hour(config, skills, view.minute));
    let worth = (roof.night_kcal * roof.nights * 60 + roof.spares * food_rate) * care
        + roof.comfort * roof.nights * food_rate;
    let pays = |minutes: i64| worth > minutes * food_rate * 1_000;
    if !pays(work) {
        return None;
    }
    let trees = PlaceKind::WoodStand;
    nearest_stand(
        view,
        trees,
        speed,
        |id| expected_wood(view, id),
        kcache,
        shared,
        first_tri,
    )?;
    let trip = way_for_wood(view, speed)?;
    let load = stick_load(config, person).0;
    let loads = |amount: i32, load: i32| ceil_div(i128::from(amount), i128::from(load.max(1)));
    let trips = loads(roof.poles.0, load)
        + loads(roof.bark.0, load * config.bark_cm_per_kg.0)
        + i64::from(roof.logs);
    if !pays(work + trips * trip) {
        return None;
    }
    // A spare axe is as good as any.
    let with_axe = |choice: TaskChoice| TaskChoice {
        promote_spare_axe: person.axe.is_none(),
        ..choice
    };
    let mut cuts = roof.logs > person.log;
    if cuts && axe.is_none() {
        match axe_step(view, job, speed, kcache, shared, first_tri) {
            Some(step) => return Some(step),
            None if roof.begun => cuts = false,
            None => return None,
        }
    }
    if !roof.begun {
        return match gear_step(view, job, speed, kcache, shared, first_tri) {
            GearStep::Ready => Some(build()),
            GearStep::Do(step) => Some(*step),
            GearStep::Cannot => None,
        };
    }
    if roof.ready > 0 {
        return Some(build());
    }
    let sheets = sheets_wanted(view, &roof);
    if sheets > 0
        && let Some(old) = view.old_shelter.filter(|old| old.bark.0 > 0)
    {
        let expected = |id: usize| expected_wood(view, id);
        let stand = nearest_stand(view, trees, speed, expected, kcache, shared, first_tri);
        let reason = ActionReason::Gathering;
        if let Some(choice) = from_old_shelter(view, &old, stand, reason, speed, shared) {
            return Some(choice);
        }
    }
    if sheets > 0 {
        let peel = match gear_step(view, Job::PeelSheets, speed, kcache, shared, first_tri) {
            GearStep::Ready => cut_fibre(view, trees, sheets, speed, kcache, shared, first_tri)
                .map(|peel| TaskChoice {
                    reason: if peel.kind == TaskKind::Strip {
                        ActionReason::PeelingSheets
                    } else {
                        peel.reason
                    },
                    ..peel
                }),
            GearStep::Do(step) => Some(*step),
            GearStep::Cannot => None,
        };
        if peel.is_some() {
            return peel;
        }
    }
    if person.bark.0 > 0 {
        return Some(TaskChoice::walk_to(
            person.hearth,
            ActionReason::TakingBarkHome,
        ));
    }
    if roof.poles.0 > 0 {
        let spare = view.fire.wood.0 - wood_for_tonight(config, person).0;
        let enough = if at_hearth(person) {
            wood_armful(config, &person.nature).0
        } else {
            load
        };
        if spare >= roof.poles.0.min(enough) {
            return Some(build());
        }
        if let Some(goal) = wood_goal(view, speed, kcache, shared, first_tri) {
            return Some(TaskChoice {
                reason: fetching,
                ..goal
            });
        }
    }
    if !cuts {
        return None;
    }
    let expected = |id: usize| expected_trunks(view, id);
    let (id, _) = nearest_stand(view, trees, speed, expected, kcache, shared, first_tri)?;
    let cut = work_at(view, id, TaskKind::Cut, ActionReason::CuttingALog, 0, 0);
    Some(with_axe(TaskChoice {
        job: Some(job),
        ..cut
    }))
}

/// What they do next for one of the dead, by daylight.
fn for_the_dead(
    view: &ForagerView<'_>,
    speed: i32,
    height_cache: &mut BTreeMap<(i32, i32), i32>,
) -> Option<TaskChoice> {
    let duty = view.duty?;
    if !can_visit(view, duty.at, speed, height_cache) {
        return None;
    }
    Some(if duty.walk {
        TaskChoice::walk_to(duty.at, duty.reason)
    } else {
        TaskChoice {
            kind: if duty.reason == ActionReason::StandingAtAGrave {
                TaskKind::Rest
            } else {
                TaskKind::Build
            },
            ..TaskChoice::rest(duty.reason)
        }
    })
}

/// Work someone gets done in a day on a thing that can wait for food and firewood, in minutes.
const WORK_IN_A_DAY: i64 = 240;

/// The next step towards an axe of their own: what binds it, a stone and a stick, then making it.
fn axe_step(
    view: &ForagerView<'_>,
    job: Job,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    let make = || TaskChoice {
        job: Some(job),
        ..if at_hearth(person) {
            TaskChoice {
                kind: TaskKind::Make,
                ..TaskChoice::rest(ActionReason::MakingAnAxe)
            }
        } else {
            TaskChoice::walk_to(person.hearth, ActionReason::GoingHomeToMakeAnAxe)
        }
    };
    if person.making.is_some() {
        return Some(make());
    }
    if person.known() == 0 {
        return None;
    }
    match gear_step(view, Job::Axe, speed, kcache, shared, first_tri) {
        GearStep::Ready => {}
        GearStep::Do(step) => return Some(*step),
        GearStep::Cannot => return None,
    }
    if person.stone + person.stone_pile.stones <= 0 {
        let rate = person.finds_fallen(60).max(1);
        let fetch = fetch_stones(view, ActionReason::PickingUpAStone, rate, speed);
        return fetch.map(|fetch| TaskChoice {
            job: Some(job),
            ..fetch
        });
    }
    if person.wood.0 < view.config.axe_wood.0 {
        return wood_goal(view, speed, kcache, shared, first_tri);
    }
    Some(make())
}

/// Parts of a shelter nobody uses, when to get and carry them takes less than to go to the `stand` of
/// trees for as much.
fn from_old_shelter(
    view: &ForagerView<'_>,
    old: &OldShelter,
    stand: Option<(usize, i64)>,
    gathers: ActionReason,
    speed: i32,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    if person.skills.wood_rate <= 0 || !can_visit(view, old.at, speed, &mut shared.height_cache) {
        return None;
    }
    let minutes = |from, to| estimate_minutes(config, from, to, speed, 0).0;
    let home = minutes(old.at, person.hearth);
    let there = minutes(person.position, old.at) + home + carrying(person, old.load, home);
    if let Some((id, trip)) = stand {
        let trees = PointCm::new(Cm(view.places.x[id]), Cm(view.places.y[id]));
        let back = carrying(person, old.load, minutes(trees, person.hearth));
        if there > trip + back + sheets_save(config, old) {
            return None;
        }
    }
    Some(match (person.position == old.at, old.stands) {
        (true, true) => TaskChoice {
            kind: TaskKind::Build,
            ..TaskChoice::rest(ActionReason::TakingApartAShelter)
        },
        (true, false) => TaskChoice {
            kind: TaskKind::Gather,
            ..TaskChoice::rest(gathers)
        },
        (false, true) => TaskChoice::walk_to(old.at, ActionReason::GoingToAnOldShelter),
        (false, false) => TaskChoice::walk_to(old.at, gathers),
    })
}

fn wood_goal(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    let expected = |id: usize| expected_wood(view, id);
    let trees = PlaceKind::WoodStand;
    let reason = if person.trip_wood.0 > 0 {
        ActionReason::FillingALoad
    } else {
        ActionReason::Gathering
    };
    let rate = person.skills.wood_rate;
    let on_the_ground = person.finds_sticks(rate);
    let stand = nearest_stand(view, trees, speed, expected, kcache, shared, first_tri);
    if let Some(old) = view.old_shelter.filter(|old| old.wood.0 > 0)
        && let Some(choice) = from_old_shelter(view, &old, stand, reason, speed, shared)
    {
        return Some(choice);
    }
    stand.map(|(id, _)| {
        work_at(
            view,
            id,
            TaskKind::Gather,
            reason,
            on_the_ground,
            expected(id),
        )
    })
}

/// Whether they would drop off now. Nobody who is chilled through does, however tired: they sit up and
/// see to getting warm.
fn drops_off(view: &ForagerView<'_>) -> bool {
    !view.feel.chilled && sleepy(view.config, view.person, view.minute)
}

fn non_walker_task(view: &ForagerView<'_>, severe: bool) -> TaskChoice {
    let reach_sq = (i64::from(view.config.reach_cm.0) * i64::from(view.config.reach_cm.0)) as u64;
    if let Some(drink) = drink_at_home(&view.water) {
        return drink;
    }
    if (severe || view.person.thirsty) && !view.milk_only {
        let mut found_id: Option<usize> = None;
        view.person
            .memory
            .known_banks
            .for_each_in(view.nav, |bank| {
                if found_id.is_none() && distance_sq(view.person.position, bank.point) <= reach_sq {
                    found_id = Some(bank.id);
                }
            });
        if let Some(bank_id) = found_id {
            return work_at(view, bank_id, TaskKind::Drink, ActionReason::Drinking, 0, 0);
        }
    }
    if sleepy(view.config, view.person, view.minute) {
        return TaskChoice::sleep();
    }
    if !view.milk_only
        && let Some(meal) = meal_at_home(view)
    {
        return meal;
    }
    TaskChoice::rest(if is_daylight(view.config, view.minute) {
        ActionReason::WaitingToBeCarried
    } else if view.refuge.is_some() {
        ActionReason::OutOfTheRain
    } else {
        sitting_up(view)
    })
}

/// What someone does who stays awake where they are: sit by the fire if one burns there, or could.
/// That of a camp is some way from the beds. Whoever shivers at home lies down close to the fire and
/// to the others there, on whatever bed they have.
fn sitting_up(view: &ForagerView<'_>) -> ActionReason {
    let person = view.person;
    if view.feel.shivering && at_hearth(person) {
        return ActionReason::WarmingUp;
    }
    let burns = view.firelight || view.fire.ready && at_hearth(person);
    if burns && !(at_hearth(person) && person.group_id.is_some()) {
        ActionReason::ByTheFire
    } else {
        ActionReason::RestingAtHome
    }
}

/// A hungry person at home eats from the store.
fn meal_at_home(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let stored = view.home_store_kcal();
    (view.person.hungry && stored > 0 && at_hearth(view.person)).then(|| TaskChoice {
        kind: TaskKind::EatStore,
        production_per_hour: view.config.store_kcal_per_hour.0,
        expected_stock: stored.min(i64::from(i32::MAX)) as i32,
        ..TaskChoice::rest(ActionReason::EatingFromTheStore)
    })
}

/// What someone does who is down with what they ate: go home, lie by the fire, or in their bed if
/// they shiver, and get up only to drink or eat.
fn ill_task(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> TaskChoice {
    let person = view.person;
    let light = is_daylight(view.config, view.minute);
    if light && !at_hearth(person) {
        return TaskChoice::walk_to(person.hearth, ActionReason::BeingIll);
    }
    if light && person.thirsty {
        return water_goal(view, false, speed, kcache, shared);
    }
    if drops_off(view) {
        return TaskChoice::sleep();
    }
    let warm_up = || back_to_bed(&view.feel).or_else(|| away_from_the_weather(person, &view.feel));
    meal_at_home(view)
        .or_else(|| warm_up().filter(|_| at_hearth(person)))
        .unwrap_or(TaskChoice::rest(ActionReason::BeingIll))
}

/// What someone does at home in the dark: sleep if their body wants it, else eat, work on an axe
/// or twist cord where a fire gives light, or sit up.
fn night_task(view: &ForagerView<'_>) -> TaskChoice {
    let person = view.person;
    let away = view.refuge.filter(|refuge| refuge.at != person.position);
    if drops_off(view) && away.is_none() {
        return TaskChoice::sleep();
    }
    if let Some(meal) = meal_at_home(view) {
        return meal;
    }
    if let Some(refuge) = away {
        return TaskChoice::walk_to(refuge.at, ActionReason::OutOfTheRain);
    }
    if let Some(things) = bring_in(view) {
        return things;
    }
    if let Some(cape) = cape_by_the_fire(view) {
        return cape;
    }
    if let Some(bed) = back_to_bed(&view.feel) {
        return bed;
    }
    if view.firelight
        && at_hearth(person)
        && person.nature.work_per_mille.0 >= 1_000
        && person.group_id.is_some()
    {
        // The evening fire is the one to harden a spear in.
        let spear = Structure::Spear;
        let begun = person
            .building
            .filter(|b| b.at == person.hearth)
            .map(|b| b.what);
        let wood = spear.wood(view.config).0 + campfire_burn(view.config).0;
        if view.fire.ready
            && (begun == Some(spear)
                || (begun.is_none() && view.fire.wood.0 >= wood && wants_spear(view)))
        {
            return TaskChoice {
                kind: TaskKind::Build,
                ..TaskChoice::rest(ActionReason::Building(spear))
            };
        }
        // Whatever cord they are short of, as far as what they brought home goes.
        if let Some(job) = person.job {
            let lacks = person.gear.lacks(job.needs(view.config));
            let length = lacks.cord.min(lacks.twistable);
            if length.0 > 0 && person.knows(Skill::Cord) {
                return TaskChoice {
                    job: Some(job),
                    ..twist_cord(view, length)
                };
            }
        }
    }
    if view.firelight
        && let Some(work) = work_on_skins(view)
            .or_else(|| hunt::shaping_at_home(view))
            .or_else(|| shore::by_the_fire(view, walk_speed(view.config, person) * 60))
    {
        return work;
    }
    // Under a tree without a fire there is nothing warmer to do.
    let warmer = view.feel.shivering && at_hearth(person) && (view.feel.roof || view.fire.ready);
    if view.refuge.is_some() && !warmer {
        return TaskChoice::rest(ActionReason::OutOfTheRain);
    }
    match view.evening.go {
        // Nobody leaves a fire of their own in bitter cold, or when they shiver.
        Some(fire)
            if at_hearth(person)
                && !((view.feel.bitter || view.feel.shivering) && view.fire.ready) =>
        {
            TaskChoice::walk_to(fire, ActionReason::GoingToTheFire)
        }
        _ => TaskChoice::rest(sitting_up(view)),
    }
}

/// The next step towards a cape, for whoever would freeze in the night.
fn cape_choice(view: &ForagerView<'_>) -> Option<TaskChoice> {
    view.feel.cape.map(|step| TaskChoice {
        kind: TaskKind::Skins,
        ..TaskChoice::rest(ActionReason::MakingClothes(step))
    })
}

/// The same instead of lying down, if the fire is warm enough to sit up by.
fn cape_by_the_fire(view: &ForagerView<'_>) -> Option<TaskChoice> {
    cape_choice(view).filter(|_| view.feel.warm_by_the_fire)
}

/// Working on clothes, or on a skin the household has a use for, with nothing better to do.
fn work_on_skins(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let known = view.person.knows(Skill::SoftSkins);
    let skin = view.skin_work.filter(|_| known).map(|work| match work {
        SkinWork::Scraping => ActionReason::ScrapingASkin,
        SkinWork::Softening => ActionReason::SofteningASkin,
    });
    let reason = view
        .clothes_work
        .map(ActionReason::MakingClothes)
        .or(skin)?;
    Some(TaskChoice {
        kind: TaskKind::Skins,
        ..TaskChoice::rest(reason)
    })
}

/// Days of the children's food at home that let a parent turn to other things.
const FAMILY_STORE_DAYS: i64 = 3;

/// Family food need (Life 19): spare food carried beyond self-satiation falls short of the day's
/// food for children at home who eat solid food. A shortfall under a quarter is let go, so that a
/// bite eaten on the way home does not send them back.
#[inline]
pub fn family_food_need(person: &Forager, family_day_kcal: i64) -> i64 {
    if family_day_kcal <= 0 {
        return 0;
    }
    let spare = carried_kcal(&person.carried)
        - (i64::from(person.nature.satiation_kcal.0) - i64::from(person.energy_kcal.0)).max(0);
    if spare * 4 < family_day_kcal * 3 {
        family_day_kcal
    } else {
        0
    }
}

/// Going back for food their household left where it lived before, while a load from there is worth
/// more than what they would find in the time it takes.
fn food_left_behind(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let (config, person) = (view.config, view.person);
    let daylight = dusk_minute(config, view.minute)
        - person.dusk_margin(config).0
        - minute_of_day(view.minute);
    let hour = i64::from(food_per_hour(config, &person.skills, view.minute));
    let mut best: Option<(i64, PointCm)> = None;
    for heap in &person.left_food {
        let load: i64 = (heap.lots.last())
            .map_or(0, |lot| food_room_kcal(config, person, lot.food))
            .min(store_kcal(&heap.lots));
        let there = estimate_from(
            view,
            person.position,
            heap.at,
            speed,
            &mut shared.height_cache,
        );
        let back = estimate_from(
            view,
            heap.at,
            person.hearth,
            speed,
            &mut shared.height_cache,
        );
        let trip = there + back + 1;
        if heap.at != person.position
            && trip <= daylight
            && load * 60 > hour * trip
            && best.is_none_or(|(least, _)| trip < least)
            && reachability(view, heap.at, first_tri, kcache, shared)
        {
            best = Some((trip, heap.at));
        }
    }
    best.map(|(_, at)| TaskChoice::walk_to(at, ActionReason::FetchingFoodLeftBehind))
}

/// Food for a child who is hungrier than the person: find it, then take it home.
fn children_first_goal(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    if !view.children_first {
        return None;
    }
    let carried = carried_kcal(&person.carried);
    let take_home = || TaskChoice::walk_to(person.hearth, ActionReason::TakingFoodHomeToTheFamily);
    if carried * 4 < view.family_day_kcal * 3 && !hands_full(view.config, person) {
        if let Some(mut choice) =
            food_goal_inner(view, false, false, speed, kcache, shared, first_tri)
        {
            choice.desired_carried_kcal = Some(view.family_day_kcal);
            if !matches!(choice.kind, TaskKind::Walk | TaskKind::Gather) {
                choice.reason = ActionReason::GatheringFoodForTheFamily;
            }
            return Some(choice);
        }
        if carried == 0 {
            return Some(explore(
                view,
                ActionReason::SeekingFood,
                false,
                speed,
                kcache,
                shared,
            ));
        }
    }
    (!at_hearth(person)).then(take_home)
}

/// Complete Life 19 priority decision rule accepting `&ForagerView` only (never `&ValleyState`).
pub fn decide_task(view: &ForagerView<'_>) -> TaskChoice {
    let mut kcache = KnowledgeCache::default();
    decide_task_with_cache(view, &mut kcache)
}

/// Same bounded decision rule as [`decide_task`], reusing a caller-owned [`KnowledgeCache`].
pub fn decide_task_with_cache(view: &ForagerView<'_>, kcache: &mut KnowledgeCache) -> TaskChoice {
    let mut shared = SharedNavScratch::default();
    decide_task_with_workspace(view, kcache, &mut shared)
}

/// Same bounded decision rule reusing both per-person `kcache` and valley-shared `shared` buffers.
pub fn decide_task_with_workspace(
    view: &ForagerView<'_>,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> TaskChoice {
    let person = view.person;
    let severe =
        person.water_deficit_ml >= water_thresholds(view.config, person.nature.weight_kg).urgent;
    if !view.can_walk {
        return non_walker_task(view, severe);
    }
    let speed = walk_speed(view.config, person) * 60;
    let mut first_tri = None;

    if let Some(drink) = drink_at_home(&view.water) {
        return drink;
    }
    if severe {
        return water_goal(view, true, speed, kcache, shared);
    }
    if let Some(fill) = fetching::fill_here(view) {
        return fill;
    }
    // In out of the rain at somebody's, they sleep there too.
    if !at_hearth(person)
        && view
            .refuge
            .is_some_and(|refuge| refuge.at == person.position)
        && !(person.hungry && view.home_store_kcal() > 0)
    {
        return if drops_off(view) {
            TaskChoice::sleep()
        } else {
            TaskChoice::rest(ActionReason::OutOfTheRain)
        };
    }
    // Hunger with food at home, sleep, and a bed to shiver in take people from the fire before they tire of the company.
    if view.evening.stay
        && view.refuge.is_none()
        && back_to_bed(&view.feel).is_none()
        && !(view.feel.shivering && at_hearth(person))
        && !drops_off(view)
        && !(person.hungry && view.home_store_kcal() > 0)
    {
        return TaskChoice::rest(ActionReason::ByTheFire);
    }
    if let Some(plea) = plea_goes_on(view) {
        return plea;
    }
    if must_go_home(view, speed, &mut shared.height_cache) {
        return hunt::by_the_camp(view, speed, shared)
            .unwrap_or(TaskChoice::walk_to(person.hearth, ActionReason::GoingHome));
    }
    if is_ill(person, view.minute) {
        return ill_task(view, speed, kcache, shared);
    }
    if let Some(cook) = cook_choice(view) {
        return cook;
    }
    if person.leaves.0 > 0
        && at_hearth(person)
        && let Some(place) = view.bedding.next
    {
        return TaskChoice {
            kind: TaskKind::Lay,
            production_per_hour: view.config.leaf_lay_kg_per_hour.0,
            expected_stock: person.leaves.0.min(view.bedding.missing.0),
            ..TaskChoice::rest(match place {
                LeafPlace::Bed(_) => ActionReason::MakingABed,
                LeafPlace::Hut(_) => ActionReason::CoveringTheHut,
            })
        };
    }
    if !is_daylight(view.config, view.minute) {
        return night_task(view);
    }
    // Hunger and thirst keep a tired person going by day; nothing else does.
    if !person.hungry && !person.thirsty && drops_off(view) {
        return if at_hearth(person) {
            TaskChoice::sleep()
        } else {
            TaskChoice::walk_to(person.hearth, ActionReason::GoingHomeToRest)
        };
    }
    let too_late = minute_of_day(view.minute)
        >= dusk_minute(view.config, view.minute) - person.dusk_margin(view.config).0;
    // A bed warms the chilled less than work and a fire do, so with nothing to burn they go for wood.
    if view.feel.chilled
        && view.feel.wood_first
        && !too_late
        && person.leaves.0 == 0
        && let Some(wood) = wood_goal(view, speed, kcache, shared, &mut first_tri)
    {
        return wood;
    }
    if !person.hungry
        && !person.thirsty
        && let Some(things) = bring_in(view)
    {
        return things;
    }
    if let Some(shelter) = away_from_the_weather(person, &view.feel) {
        if shelter.reason == ActionReason::WarmingUp
            && let Some(cape) = cape_by_the_fire(view)
        {
            return cape;
        }
        return shelter;
    }
    if too_late {
        return camp_choice(view)
            .filter(|tidy| tidy.kind == TaskKind::Tidy)
            .or_else(|| hunt::by_the_camp(view, speed, shared))
            .unwrap_or(TaskChoice::rest(ActionReason::TooLateToSetOut));
    }
    if person.thirsty || view.water.child_thirsts {
        return water_goal(view, false, speed, kcache, shared);
    }
    if let Some(fetch) = fetching::goes_on(view, speed, kcache, shared) {
        return fetch;
    }
    if let Some((at, near)) = view.child_errand {
        return if near {
            water_goal(view, false, speed, kcache, shared)
        } else {
            TaskChoice::walk_to(at, ActionReason::FetchingAChild)
        };
    }
    if person.on_the_move && !at_hearth(person) {
        // They take along what they can use, in one go.
        if person.trip_wood.0 == 0
            && person.bark.0 == 0
            && person.log == 0
            && let Some(old) = view.old_shelter
        {
            let trees = PlaceKind::WoodStand;
            let expected = |id: usize| expected_wood(view, id);
            let stand = nearest_stand(view, trees, speed, expected, kcache, shared, &mut first_tri);
            let reason = ActionReason::Gathering;
            if let Some(choice) = from_old_shelter(view, &old, stand, reason, speed, shared) {
                return choice;
            }
        }
        return TaskChoice::walk_to(person.hearth, ActionReason::MovingCamp);
    }
    if person
        .move_to
        .is_some_and(|plan| plan.day == view.minute.day())
    {
        return if !at_hearth(person) {
            TaskChoice::walk_to(person.hearth, ActionReason::GoingHome)
        } else {
            meal_at_home(view).unwrap_or(TaskChoice::rest(ActionReason::WaitingToSetOff))
        };
    }
    if person.log > 0 && !at_hearth(person) {
        return TaskChoice::walk_to(person.hearth, ActionReason::TakingALogHome);
    }
    let bark_for = if view.mend.begun {
        &view.mend
    } else {
        &view.roof
    };
    if person.bark.0 > 0 && !at_hearth(person) && sheets_wanted(view, bark_for) <= 0 {
        return TaskChoice::walk_to(person.hearth, ActionReason::TakingBarkHome);
    }
    if !person.hungry && carrying_full_load(view.config, person) && !at_hearth(person) {
        return TaskChoice::walk_to(person.hearth, ActionReason::TakingALoadHome);
    }
    if let Some(plea) = plea_choice(view, speed, &mut shared.height_cache) {
        return plea;
    }
    if let Some(eggs) = nest_task(view) {
        return eggs;
    }
    if let Some(work) = work_at_trap(view).or_else(|| shore::at_the_water(view)) {
        return work;
    }
    if let Some(hunt) = hunt::going_on(view, speed, kcache, shared, &mut first_tri) {
        return hunt;
    }
    // Acorns are no food until they have been to the water. On a trip for the store they go there
    // once with all they can carry.
    if (person.hungry
        || view.children_first
        || !person.store_trip
        || hands_full(view.config, person)
        || nut_room_kcal(view.config, person) == 0)
        && let Some(leach) = leaching(view, speed, kcache, shared)
    {
        return leach;
    }
    let raw = raw_kcal(&person.carried) > 0;
    // Whoever would freeze in the night and has no children to feed sees to their fire before their traps,
    // and so does anybody whom a night of shivering would cost more than they could find meanwhile.
    let fire_pays = !raw && fire_pays(view, speed);
    // What they fetched for it warms nobody until it is there.
    let wood_for_home = !raw
        && !at_hearth(person)
        && view.feel.fire_saves > 0
        && (1 - i64::from(person.trip_wood.0)..=0).contains(&view.feel.fire_lacks);
    let fire_first = fire_pays
        || wood_for_home
        || view.feel.freezing_nights && view.feel.fire_dies && view.family_day_kcal == 0 && !raw;
    // The hungry cook what they have before they look for more.
    if !(raw && person.hungry)
        && !fire_first
        && let Some(round) = trap_round(
            view,
            food_per_hour(view.config, &person.skills, view.minute),
            speed,
            kcache,
            shared,
            &mut first_tri,
        )
    {
        return round;
    }
    if !(raw && person.hungry)
        && !fire_first
        && let Some(round) = {
            let hour = food_per_hour(view.config, &person.skills, view.minute);
            shore::round(view, hour, speed, shared)
        }
    {
        return round;
    }
    if raw
        && !view.fire.ready
        && let Some(wood) = wood_to_cook(view, speed, kcache, shared, &mut first_tri)
    {
        return wood;
    }
    let cold = view.feel.freezing_nights;
    let runs_low = view.home_store_kcal() <= FAMILY_STORE_DAYS * view.family_day_kcal;
    // Whoever is only hungry themselves sees to their nights first if those would kill them.
    if !raw
        && ((person.hungry && !cold) || view.children_first || view.family_day_kcal > 0)
        && runs_low
        && let Some(fetch) = food_left_behind(view, speed, kcache, shared, &mut first_tri)
    {
        return fetch;
    }
    if let Some(choice) = children_first_goal(view, speed, kcache, shared, &mut first_tri) {
        return choice;
    }
    let mut family = if view.home_store_kcal() >= FAMILY_STORE_DAYS * view.family_day_kcal {
        0
    } else {
        family_food_need(person, view.family_day_kcal)
    };
    let full = hands_full(view.config, person) || (raw && !fits_a_fish(view.config, person));
    if family > 0 && full {
        if !raw && !at_hearth(person) {
            return TaskChoice::walk_to(person.hearth, ActionReason::TakingFoodHomeToTheFamily);
        }
        // They can fetch no more until some of it is eaten.
        family = 0;
    }
    let take_catch_home = || TaskChoice::walk_to(person.hearth, ActionReason::TakingFishHomeToCook);
    let raw_afield = raw && !at_hearth(person);
    let enough = i64::from(person.energy_kcal.0) + carried_kcal(&person.carried)
        >= i64::from(person.nature.satiation_kcal.0);
    if raw_afield && (enough || full) && family == 0 && !puts_off_cooking(view) {
        return fill_the_bundle(view, speed, kcache, shared, &mut first_tri)
            .unwrap_or_else(take_catch_home);
    }
    if !person.hungry && filling_load(view.config, person) {
        return wood_goal(view, speed, kcache, shared, &mut first_tri).unwrap_or_else(|| {
            explore(
                view,
                ActionReason::SeekingWood,
                false,
                speed,
                kcache,
                shared,
            )
        });
    }
    if !person.hungry && person.store_trip && !at_hearth(person) {
        let home = TaskChoice::walk_to(person.hearth, ActionReason::TakingNutsHomeToStore);
        return if full || nut_room_kcal(view.config, person) == 0 {
            home
        } else {
            food_goal_inner(view, true, false, speed, kcache, shared, &mut first_tri)
                .or_else(|| leaching(view, speed, kcache, shared))
                .unwrap_or(home)
        };
    }

    if family == 0
        && !raw
        && let Some(tidy) = camp_choice(view)
    {
        return tidy;
    }
    // Whoever would freeze in the night sees to their fire and their bed before they eat, or bury anybody.
    if wood_for_home {
        return TaskChoice::walk_to(person.hearth, ActionReason::TakingALoadHome);
    }
    if (fire_pays || cold && view.feel.fire_dies && family == 0 && !raw) && person.leaves.0 == 0 {
        if carrying_full_load(view.config, person) && !at_hearth(person) {
            return TaskChoice::walk_to(person.hearth, ActionReason::GoingHome);
        }
        if let Some(wood) = wood_goal(view, speed, kcache, shared, &mut first_tri) {
            return wood;
        }
    }
    if cold
        && family == 0
        && !raw
        && let Some(leaves) = leaf_work(view, speed, kcache, shared, &mut first_tri)
    {
        return leaves;
    }
    // A cape takes hours where a roof takes days.
    if family == 0
        && !raw
        && let Some(cape) = cape_choice(view)
    {
        return cape;
    }
    if !person.hungry
        && !person.short_of_wood
        && family == 0
        && !raw
        && let Some(duty) = for_the_dead(view, speed, &mut shared.height_cache)
    {
        return duty;
    }
    if !person.hungry
        && !person.short_of_wood
        && family == 0
        && !raw
        && let Some(leaves) = leaf_work(view, speed, kcache, shared, &mut first_tri)
    {
        return leaves;
    }
    if (cold || !person.hungry)
        && !person.short_of_wood
        && family == 0
        && !raw
        && let Some(roof) = shelter_work(view, speed, kcache, shared, &mut first_tri)
    {
        if !cold
            && !person.hungry
            && let Some(paces) = building_paces(view)
            && let Some(food) = food_instead(view, paces, speed, kcache, shared, &mut first_tri)
        {
            return food;
        }
        return roof;
    }
    if ((person.hungry && cold && runs_low) || (!person.hungry && !person.short_of_wood))
        && family == 0
        && !raw
        && let Some(fetch) = food_left_behind(view, speed, kcache, shared, &mut first_tri)
    {
        return fetch;
    }
    if !person.hungry
        && !person.short_of_wood
        && family == 0
        && !raw
        && let Some(better) = [view.roof, view.mend]
            .into_iter()
            .find_map(|roof| better_work(view, roof, speed, kcache, shared, &mut first_tri))
    {
        if let Some(paces) = building_paces(view)
            && let Some(food) = food_instead(view, paces, speed, kcache, shared, &mut first_tri)
        {
            return food;
        }
        return better;
    }
    if !person.hungry
        && !person.short_of_wood
        && family == 0
        && !raw
        && person.promised
        && let Some(axe) = axe_step(view, Job::Axe, speed, kcache, shared, &mut first_tri)
    {
        return axe;
    }
    if !person.hungry
        && !person.short_of_wood
        && family == 0
        && !raw
        && let Some(trap) = trap_site(
            view,
            food_per_hour(view.config, &person.skills, view.minute),
            speed,
            shared,
        )
    {
        return trap;
    }
    if !person.hungry
        && !person.short_of_wood
        && family == 0
        && !raw
        && let Some(set) = {
            let hour = food_per_hour(view.config, &person.skills, view.minute);
            shore::making(view, hour, speed, kcache, shared, &mut first_tri)
        }
    {
        return set;
    }
    if !person.hungry
        && !person.short_of_wood
        && family == 0
        && !raw
        && let Some(hunt) = {
            let hour = food_per_hour(view.config, &person.skills, view.minute);
            hunt::getting_a_bow(view, hour, speed, kcache, shared, &mut first_tri)
                .or_else(|| hunt::setting_out(view, hour, speed, kcache, shared, &mut first_tri))
        }
    {
        return hunt;
    }

    if !person.hungry
        && !person.short_of_wood
        && family == 0
        && !raw
        && let Some(gear) = carrying_gear(view, speed, kcache, shared, &mut first_tri)
    {
        return gear;
    }

    let store_choice = if !person.hungry && !person.short_of_wood {
        store_work(view, speed, kcache, shared, &mut first_tri)
    } else {
        None
    };

    if !person.hungry && !person.short_of_wood && store_choice.is_none() && family == 0 {
        let mut promote_spare_axe = false;
        if person.group_id.is_none() && person.settled {
            // They chose to live alone.
        } else if person.group_id.is_none() {
            // If both set out, they would only change places.
            if view.company_comes {
                return TaskChoice::rest(ActionReason::WaitingForCompany);
            }
            let talk_sq = (i64::from(view.config.talk_radius_cm.0)
                * i64::from(view.config.talk_radius_cm.0)) as u64;
            let comp_sq = (i64::from(person.nature.company_radius_cm.0)
                * i64::from(person.nature.company_radius_cm.0)) as u64;
            let mut seen: Vec<(usize, PointCm)> = view
                .seen_company
                .iter()
                .copied()
                .filter(|&(_, point)| {
                    distance_sq(point, person.position) <= comp_sq
                        && can_visit(view, point, speed, &mut shared.height_cache)
                })
                .collect();
            seen.sort_by_key(|&(id, point)| (distance_sq(point, person.position), id));
            if let Some((_, point)) = seen
                .into_iter()
                .find(|&(_, point)| distance_sq(point, person.position) > talk_sq)
            {
                return TaskChoice::walk_to(point, ActionReason::SeekingCompany);
            }
            let mut flags = Vec::new();
            for &(id, flag) in &view.known_flags {
                if distance_sq(flag, person.position) <= comp_sq
                    && can_visit(view, flag, speed, &mut shared.height_cache)
                {
                    let mins =
                        estimate_from(view, person.position, flag, speed, &mut shared.height_cache);
                    flags.push((mins, id, flag));
                }
            }
            flags.sort_by_key(|&(mins, id, _)| (mins, id));
            if let Some((_, _, flag)) = flags.first().copied() {
                return if person.position == flag {
                    TaskChoice::rest(ActionReason::WaitingForCompany)
                } else {
                    TaskChoice::walk_to(flag, ActionReason::SeekingCompany)
                };
            }
        } else {
            promote_spare_axe = person.nature.work_per_mille.0 >= 1_000
                && person.axe.is_none()
                && person.spare_axe.is_some();
        }

        if !view.mourns
            && let Some(mut visit) = visit_choice(view, speed, &mut shared.height_cache)
        {
            visit.promote_spare_axe = promote_spare_axe;
            return visit;
        }
        if let Some(mut swim) = bathing::swim(view, speed, kcache, shared) {
            swim.promote_spare_axe = promote_spare_axe;
            return swim;
        }
        if let Some(mut skin) = work_on_skins(view) {
            skin.promote_spare_axe = promote_spare_axe;
            return skin;
        }
        // An hour with nothing to do costs them only what they burn by not resting.
        let rates = &person.nature.rates;
        let spare_hour = rates.walk_kcal_per_hour.0 - rates.rest_kcal_per_hour.0;
        if !raw
            && let Some(mut trap) =
                trap_round(view, spare_hour, speed, kcache, shared, &mut first_tri)
                    .or_else(|| trap_site(view, spare_hour, speed, shared))
        {
            trap.promote_spare_axe = promote_spare_axe;
            return trap;
        }
        if !raw
            && let Some(mut set) = shore::round(view, spare_hour, speed, shared)
                .or_else(|| shore::making(view, spare_hour, speed, kcache, shared, &mut first_tri))
        {
            set.promote_spare_axe = promote_spare_axe;
            return set;
        }
        if !raw
            && let Some(mut hunt) =
                hunt::getting_a_bow(view, spare_hour, speed, kcache, shared, &mut first_tri)
                    .or_else(|| {
                        hunt::setting_out(view, spare_hour, speed, kcache, shared, &mut first_tri)
                    })
                    .or_else(|| hunt::practice(view))
        {
            hunt.promote_spare_axe = promote_spare_axe;
            return hunt;
        }
        if let Some(frontier) = nearest_frontier_scratch(
            view.nav,
            &person.memory.knowledge,
            wades(&view.person.nature),
            person.position,
            kcache,
            shared,
        ) {
            let exp_sq = (i64::from(person.nature.exploring_range_cm.0)
                * i64::from(person.nature.exploring_range_cm.0)) as u64;
            if in_range(person, frontier)
                && distance_sq(frontier, person.hearth) <= exp_sq
                && estimate_from(
                    view,
                    person.position,
                    frontier,
                    speed,
                    &mut shared.height_cache,
                ) + estimate_minutes(view.config, frontier, person.hearth, speed, 0).0
                    + 1
                    < dusk_minute(view.config, view.minute)
                        - person.dusk_margin(view.config).0
                        - minute_of_day(view.minute)
            {
                let mut c = TaskChoice::walk_to(frontier, ActionReason::Exploring);
                c.promote_spare_axe = promote_spare_axe;
                return c;
            }
        }
        if !view.mourns
            && let Some(mut practice) = practice_choice(view, speed, kcache, shared, &mut first_tri)
        {
            practice.promote_spare_axe = promote_spare_axe;
            return practice;
        }
        if !at_hearth(person) {
            let mut c = TaskChoice::walk_to(person.hearth, ActionReason::GoingHomeToRest);
            c.promote_spare_axe = promote_spare_axe;
            return c;
        }
        if !view.mourns
            && let Some(mut walk) = leisure_walk(view, speed, kcache, shared)
        {
            walk.promote_spare_axe = promote_spare_axe;
            return walk;
        }
        let mut r = TaskChoice::rest(ActionReason::Satiated);
        r.promote_spare_axe = promote_spare_axe;
        return r;
    }

    if !person.hungry
        && person.short_of_wood
        && family == 0
        && !raw
        && let Some(partner) = &view.partner
        && let rates = [person.skills.wood_rate, partner.wood]
        && let Some(food) = food_instead(view, rates, speed, kcache, shared, &mut first_tri)
    {
        return food;
    }

    if person.hungry || person.short_of_wood {
        let work = choose_work(
            view.config,
            person,
            view.home_store_kcal(),
            view.wood_target,
            view.minute,
        );
        match work {
            Work::Wait if raw_afield => return take_catch_home(),
            Work::Wait => return TaskChoice::rest(ActionReason::WaitingToSwap),
            Work::Do {
                good,
                for_trade,
                trip,
            } => {
                let actual_good =
                    if good == Good::Wood && person.trip_wood >= stick_load(view.config, person) {
                        Good::Food
                    } else {
                        good
                    };
                let mut choice = if actual_good == Good::Food {
                    food_goal_inner(
                        view,
                        false,
                        for_trade && !person.hungry,
                        speed,
                        kcache,
                        shared,
                        &mut first_tri,
                    )
                    .unwrap_or_else(|| {
                        if raw_afield {
                            return take_catch_home();
                        }
                        explore(
                            view,
                            ActionReason::SeekingFood,
                            false,
                            speed,
                            kcache,
                            shared,
                        )
                    })
                } else {
                    wood_goal(view, speed, kcache, shared, &mut first_tri).unwrap_or_else(|| {
                        explore(
                            view,
                            ActionReason::SeekingWood,
                            false,
                            speed,
                            kcache,
                            shared,
                        )
                    })
                };
                if for_trade && actual_good == Good::Food {
                    let terms =
                        known_terms(view.config, person.heard_terms, view.minute).unwrap_or(0);
                    choice.desired_carried_kcal = Some(
                        i64::from(wanted_wood(person.wood, view.wood_target).0) * i64::from(terms),
                    );
                }
                choice.set_trip = Some(trip);
                return choice;
            }
            Work::None => {}
        }
    }

    if family > 0
        && let Some(mut choice) =
            food_goal_inner(view, false, false, speed, kcache, shared, &mut first_tri)
    {
        choice.desired_carried_kcal = Some(family);
        if !matches!(
            choice.kind,
            TaskKind::Walk | TaskKind::EatStore | TaskKind::Gather
        ) {
            choice.reason = ActionReason::GatheringFoodForTheFamily;
        }
        return choice;
    }

    if raw_afield && !puts_off_cooking(view) {
        return fill_the_bundle(view, speed, kcache, shared, &mut first_tri)
            .unwrap_or_else(take_catch_home);
    }
    if let Some(choice) = store_choice {
        return choice;
    }
    if raw_afield {
        return take_catch_home();
    }

    TaskChoice::rest(ActionReason::Satiated)
}

fn practice_choice(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    if person.ideas() == 0
        || person.nature.work_per_mille.0 < 1_000
        || person.practiced_today
            >= practice_budget(view.config, person.nature.conscientiousness_practice)
    {
        return None;
    }
    let home = |reason: ActionReason, practice: bool| -> TaskChoice {
        if at_hearth(person) {
            TaskChoice {
                walk: None,
                production_per_hour: 0,
                expected_stock: 0,
                desired_carried_kcal: None,
                kind: TaskKind::Make,
                place_id: None,
                target: None,
                reason,
                practice,
                promote_spare_axe: false,
                set_trip: None,
                set_store_trip: false,
                visit_group: None,
                plea: None,
                job: None,
            }
        } else {
            TaskChoice::walk_to(person.hearth, ActionReason::GoingHomeToPractise)
        }
    };
    if let Some(making) = person.making {
        return making
            .practice
            .then(|| home(ActionReason::Practising, true));
    }
    if person.wood.0 < view.config.axe_wood.0 {
        return None;
    }
    if person.stone + person.stone_pile.stones >= 1 {
        return match gear_step(view, Job::Axe, speed, kcache, shared, first_tri) {
            GearStep::Ready => Some(home(ActionReason::Practising, true)),
            GearStep::Do(step) => Some(*step),
            GearStep::Cannot => None,
        };
    }
    fetch_stones(view, ActionReason::FetchingAStoneToPractise, 60, speed)
}

/// Whether there may be a stone at the outcrop `id`, as far as they know.
fn has_stones(view: &ForagerView<'_>, id: usize) -> bool {
    let seen = view.person.memory.checked_at(view.places, id);
    seen.is_none_or(|c| c.stock > 0)
}

/// The nearest outcrop someone knows with a stone to pick up that they can bring home by dusk.
fn nearest_stone(view: &ForagerView<'_>, speed: i32) -> Option<usize> {
    let person = view.person;
    let speed_i128 = i128::from(speed.max(1));
    let left = dusk_minute(view.config, view.minute)
        - person.dusk_margin(view.config).0
        - minute_of_day(view.minute);
    nearest_known(
        view.places,
        &person.memory,
        person.position,
        PlaceKind::StoneOutcrop,
        farthest_on_the_way(
            person.position,
            person.hearth,
            (left - 1) * i64::from(speed.max(1)),
        ),
        |id, cm| {
            let target = PointCm::new(Cm(view.places.x[id]), Cm(view.places.y[id]));
            let back = distance(target, person.hearth).0;
            has_stones(view, id)
                && back <= person.nature.exploring_range_cm.0
                && i128::from(cm) + i128::from(back) + speed_i128 <= i128::from(left) * speed_i128
        },
    )
    .map(|(id, _)| id)
}

/// The best known point on the way to `at`: the place itself when they know the ground there, or
/// else as far as they know it, from where they see further.
fn known_way_towards(view: &ForagerView<'_>, at: PointCm) -> Option<PointCm> {
    let from = view.person.position;
    let part = |a: i32, b: i32, k: i64| Cm(a + (i64::from(b - a) * k / 10) as i32);
    (1..=10)
        .rev()
        .map(|k| PointCm::new(part(from.x.0, at.x.0, k), part(from.y.0, at.y.0, k)))
        .find(|&p| {
            crate::routes::route_triangle(view.nav, &view.person.memory.knowledge, p, None)
                .is_some()
        })
}

/// Someone on the way to ask for help goes on, and waits there for the people to come home.
/// Thirst and the cold turn them round.
fn plea_goes_on(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let plea = view.person.plea?;
    if view.person.thirsty || away_from_the_weather(view.person, &view.feel).is_some() {
        return None;
    }
    if view.person.position == plea.at {
        return Some(TaskChoice::rest(ActionReason::AskingForHelp));
    }
    let next = known_way_towards(view, plea.at)?;
    Some(TaskChoice::walk_to(next, ActionReason::GoingToAskForHelp))
}

/// Someone driven by hunger sets out for whoever costs them least to ask: the walk there, against
/// how they stand with the people they know there.
fn plea_choice(
    view: &ForagerView<'_>,
    speed: i32,
    height_cache: &mut BTreeMap<(i32, i32), i32>,
) -> Option<TaskChoice> {
    let left = dusk_minute(view.config, view.minute) - minute_of_day(view.minute);
    let (_, help, next) = view
        .help_near
        .iter()
        .filter_map(|help| {
            let go = estimate_from(view, view.person.position, help.at, speed, height_cache);
            let next = in_time(go, left)
                .then(|| known_way_towards(view, help.at))
                .flatten()?;
            Some(((go - help.liking, help.host), help, next))
        })
        .min_by_key(|&(cost, ..)| cost)?;
    Some(TaskChoice {
        plea: Some((help.host, help.at)),
        ..TaskChoice::walk_to(next, ActionReason::GoingToAskForHelp)
    })
}

/// How long a visitor means to stay at another camp.
pub(crate) const VISIT_MINUTES: i64 = 120;

/// A person of a camp with nothing pressing goes to see the nearest other camp they know, the more
/// often the more outgoing they are, and stays a while once there.
fn visit_choice(
    view: &ForagerView<'_>,
    speed: i32,
    height_cache: &mut BTreeMap<(i32, i32), i32>,
) -> Option<TaskChoice> {
    let person = view.person;
    if person.group_id.is_none() || person.nature.work_per_mille.0 < 1_000 {
        return None;
    }
    if let Some(visit) = person.visiting
        && view.minute < visit.until
        && let Some(&(_, flag)) = view.known_flags.iter().find(|f| f.0 == visit.group_id)
        && person.position == flag
    {
        return Some(TaskChoice::rest(ActionReason::Visiting));
    }
    let outgoing = i64::from(trait_factor(
        view.config.extraversion_rule,
        person.nature.traits.extraversion,
    ));
    let waited = view.minute.0 - person.visit_minute.max(0);
    if waited * outgoing < i64::from(view.config.visit_days) * MINUTES_PER_DAY * 1_000 {
        return None;
    }
    let left = dusk_minute(view.config, view.minute)
        - person.dusk_margin(view.config).0
        - minute_of_day(view.minute);
    view.known_flags
        .iter()
        .filter(|&&(_, flag)| in_range(person, flag))
        .map(|&(gid, flag)| {
            let go = estimate_from(view, person.position, flag, speed, height_cache);
            let back = estimate_minutes(view.config, flag, person.hearth, speed, 0).0;
            (go + back, gid, flag)
        })
        .filter(|&(walk, _, _)| walk + VISIT_MINUTES < left)
        .min_by_key(|&(walk, gid, _)| (walk, gid))
        .map(|(_, gid, flag)| TaskChoice {
            visit_group: Some(gid),
            ..TaskChoice::walk_to(flag, ActionReason::Visiting)
        })
}

fn leisure_walk(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let person = view.person;
    if person.leisure_minute >= 0
        && view.minute.0.div_euclid(MINUTES_PER_DAY)
            - person.leisure_minute.div_euclid(MINUTES_PER_DAY)
            < i64::from(view.config.leisure_walk_days)
    {
        return None;
    }
    let left = dusk_minute(view.config, view.minute)
        - person.dusk_margin(view.config).0
        - minute_of_day(view.minute);
    let home = person.hearth;
    let mut ways: Vec<_> = person
        .ways
        .ways
        .iter()
        .filter(|w| w.a == home || w.b == home)
        .collect();
    ways.sort_by_key(|w| (w.used_minute, w.id));
    for way in ways {
        let far = if way.a == home { way.b } else { way.a };
        if !in_range(person, far) {
            continue;
        }
        if 2 * estimate_minutes(view.config, home, far, speed, 0).0 + 1 >= left {
            continue;
        }
        if let Some(walk) = route_for_scratch(
            view.config,
            view.nav,
            person,
            view.minute,
            far,
            true,
            kcache,
            shared,
        ) {
            let mut choice = TaskChoice::walk_to(far, ActionReason::OutForAWalk);
            choice.walk = Some(walk);
            return Some(choice);
        }
    }
    None
}

/// Whether `person` carries some sticks, and has room for more.
#[inline]
pub fn filling_load(config: &ValleyConfig, person: &Forager) -> bool {
    person.trip_wood.0 > 0 && person.trip_wood < stick_load(config, person)
}

/// Whether `person` has all the sticks they can carry.
#[inline]
pub fn carrying_full_load(config: &ValleyConfig, person: &Forager) -> bool {
    let load = stick_load(config, person);
    load.0 > 0 && person.trip_wood >= load
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Good {
    Food,
    Wood,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    Do {
        good: Good,
        for_trade: bool,
        trip: Option<TripGoal>,
    },
    Wait,
    None,
}

/// Choice of food vs. wood work (including bilateral trade trips).
pub fn choose_work(
    config: &ValleyConfig,
    person: &Forager,
    home_store_kcal: i64,
    wood_target: Kg,
    minute: Minute,
) -> Work {
    if !person.hungry && filling_load(config, person) {
        return Work::Do {
            good: Good::Wood,
            for_trade: false,
            trip: None,
        };
    }
    if !person.hungry && !person.short_of_wood {
        return Work::None;
    }
    let terms = known_terms(config, person.heard_terms, minute);
    let carried = carried_kcal(&person.carried);
    if person.hungry {
        // Nobody hauls wood to buy food while the store at home still holds some.
        if let Some(kcal_per_wood) = terms
            && home_store_kcal == 0
            && selling_pays(
                person.skills.forage_rate,
                person.skills.wood_rate,
                kcal_per_wood,
            )
        {
            let spare = spare_wood(person.wood, wood_target).0;
            if let Some(trip) = person.trip
                && spare < trip.goal_spare_wood
            {
                return Work::Do {
                    good: Good::Wood,
                    for_trade: true,
                    trip: Some(trip),
                };
            }
            if spare == 0 {
                let request = (i64::from(person.nature.satiation_kcal.0)
                    - i64::from(person.energy_kcal.0)
                    - carried)
                    .max(0);
                // One load to sell; they fetch no more before that is gone.
                let goal_spare_wood = (ceil_div(i128::from(request), i128::from(kcal_per_wood))
                    as i32)
                    .min(stick_load(config, person).0);
                if goal_spare_wood > 0 {
                    return Work::Do {
                        good: Good::Wood,
                        for_trade: true,
                        trip: Some(TripGoal { goal_spare_wood }),
                    };
                }
            }
        }
        return Work::Do {
            good: Good::Food,
            for_trade: false,
            trip: None,
        };
    }
    if let Some(kcal_per_wood) = terms
        && buying_pays(
            person.skills.forage_rate,
            person.skills.wood_rate,
            kcal_per_wood,
        )
    {
        if carried < i64::from(wanted_wood(person.wood, wood_target).0) * i64::from(kcal_per_wood)
            && !hands_full(config, person)
        {
            return Work::Do {
                good: Good::Food,
                for_trade: true,
                trip: None,
            };
        }
        return Work::Wait;
    }
    Work::Do {
        good: Good::Wood,
        for_trade: false,
        trip: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lore::{Lore, SkillSet};
    use crate::perception::CropSeen;

    const FULL: PerMille = PerMille(1_000);

    #[test]
    fn enough_is_left_where_enough_hung_there() {
        let config = ValleyConfig::flat_land();
        for day in 0..200 {
            let now = Minute(day * MINUTES_PER_DAY + 600);
            for kind in [
                PlaceKind::HazelThicket,
                PlaceKind::BerryThicket,
                PlaceKind::Oak,
            ] {
                let expect = StockExpecter::new(&config, kind, now);
                if expect.in_window {
                    continue;
                }
                for least in [1, 57, 4_000] {
                    let enough = expect.enough_then(least);
                    for minute in (expect.start_minute..=now.0).step_by(700) {
                        let then = enough[expect.days_since(minute)];
                        let most = i64::from(i32::MAX);
                        for stock in [-1, 0, 1, then - 1, then, then + 1, 48_000, most] {
                            // More than any place can hold.
                            let Ok(held) = i32::try_from(stock) else {
                                continue;
                            };
                            let seen = Checked {
                                minute,
                                stock: held,
                                logs: 0,
                                leaves_gone: 0,
                                fibre_gone: 0,
                                birch_gone: 0,
                            };
                            let left = i64::from(expect.expected_checked(1, &seen));
                            assert_eq!(left >= least, stock >= then, "{kind:?} {day} {minute}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_stock_dwindles_by_each_day_of_natures_clock() {
        for dpy in [7, 90, 365, 366] {
            let losses = [20_000, 35_000];
            for day in [-40, 0, 13, 200] {
                let mut left = 900_000;
                for today in day..day + 100 {
                    if today > day {
                        let nature = crate::year::nature_days(dpy, today);
                        let more = nature.end - nature.start - REAL_DAYS / dpy;
                        left = left * (MILLION - losses[more as usize]) / MILLION;
                    }
                    assert_eq!(dwindled(900_000, day, today, dpy, losses), left);
                }
            }
        }
    }

    #[test]
    fn nobody_sets_out_for_food_they_were_told_of_and_cannot_use() {
        let s = crate::engine::create_valley(ValleyConfig::flat_land()).expect("valley");
        let places = &s.layout.places;
        let find = |kind: PlaceKind, bad: bool| {
            let of_kind = |&id: &usize| places.kind[id] == kind && places.is_harmful(id) == bad;
            (0..places.kind.len()).find(of_kind).expect("it grows here")
        };
        let (acorns, bad) = (
            find(PlaceKind::Oak, false),
            find(PlaceKind::Mushrooms, true),
        );
        let berries = find(PlaceKind::BerryThicket, false);
        let mut person = s.foragers[0].clone();
        let uses = |p: &Forager, place| has_use_for(&s.config, places, p, place);
        person.lore = Lore::arriving_with(SkillSet::of(&[Skill::Fire]), Minute(0));
        assert!(uses(&person, berries) && !uses(&person, acorns) && uses(&person, bad));
        person.lore = Lore::arriving_with(
            SkillSet::of(&[Skill::Leaching, Skill::Mushrooms]),
            Minute(0),
        );
        assert!(uses(&person, berries) && uses(&person, acorns) && !uses(&person, bad));
    }

    #[test]
    fn getting_ready_pays_only_with_enough_of_the_day_or_of_the_need_left() {
        // Twice the catch after 90 minutes: worth it past three hours of slow work.
        assert!(comes_sooner(10_000, 240, 300, 600, 90));
        assert!(!comes_sooner(10_000, 170, 300, 600, 90));
        assert!(!comes_sooner(600, 480, 300, 600, 90));
        assert!(!comes_sooner(10_000, 480, 0, 0, 90));
    }

    #[test]
    fn a_poor_harvest_seen_so_far_lowers_what_is_expected_elsewhere() {
        let config = ValleyConfig::default().skilled();
        let start = crate::calendar::last_window_start_minute(
            &config,
            config.nut_season,
            Minute::from_days(i64::from(config.days_per_year) * 2),
        );
        let minute = Minute(start.0 + 3 * MINUTES_PER_DAY);
        let expect = || StockExpecter::new(&config, PlaceKind::HazelThicket, minute);
        let usual = i64::from(expect().unchecked_stock(1, FULL));
        let seen = |share: i64| CropSeen {
            season: start,
            seen: usual * 3 * share / 1_000,
            expected: usual * 3,
            places: 3,
        };
        let after = |crop| i64::from(expect().learned(crop).unchecked_stock(1, FULL));
        assert!(after(seen(0)) < usual / 2);
        assert!((after(seen(1_000)) - usual).abs() <= 1);
        let last_year = CropSeen {
            season: Minute(start.0 - 1),
            ..seen(0)
        };
        assert_eq!(after(last_year), usual);
    }

    #[test]
    fn remembered_nuts_dwindle_once_the_season_is_over() {
        let config = ValleyConfig::default().skilled();
        let start = crate::calendar::last_window_start_minute(
            &config,
            config.nut_season,
            Minute::from_days(i64::from(config.days_per_year) * 2),
        );
        let (first, end) = crate::calendar::window_days(config.days_per_year, config.nut_season);
        let last_day = start.0 + (end - first - 1) * MINUTES_PER_DAY;
        let left = |days: i64| {
            let now = Minute(last_day + days * MINUTES_PER_DAY);
            expected_food_stock(
                &config,
                PlaceKind::HazelThicket,
                20,
                Some(&Checked {
                    minute: last_day,
                    stock: 10_000,
                    logs: 0,
                    leaves_gone: 0,
                    fibre_gone: 0,
                    birch_gone: 0,
                }),
                FULL,
                now,
            )
        };
        assert!(left(2) < 10_000);
        assert!(left(10) < left(2));
    }

    #[test]
    fn bushes_nobody_has_looked_at_are_not_bare_the_day_after_the_season() {
        let config = ValleyConfig::default().skilled();
        let hazel = PlaceKind::HazelThicket;
        let year = Minute::from_days(i64::from(config.days_per_year) * 2);
        let start = crate::calendar::last_window_start_minute(&config, config.nut_season, year);
        let (first, end) = crate::calendar::window_days(config.days_per_year, config.nut_season);
        let last_day = start.0 + (end - first - 1) * MINUTES_PER_DAY;
        let expected = |days: i64, seen: Option<&Checked>| {
            let now = Minute(last_day + days * MINUTES_PER_DAY);
            i64::from(expected_food_stock(&config, hazel, 1_000, seen, FULL, now))
        };
        // They dwindle as those do that somebody looked at on the last day.
        let full = expected(0, None);
        let looked = Checked {
            minute: last_day,
            stock: full as i32,
            logs: 0,
            leaves_gone: 0,
            fibre_gone: 0,
            birch_gone: 0,
        };
        for days in [1, 4, 12] {
            let (unseen, seen) = (expected(days, None), expected(days, Some(&looked)));
            // As much, to a kcal a bush.
            assert!(
                seen > 0 && (unseen - seen).abs() <= 1_000,
                "{unseen} {seen}"
            );
        }
        assert_eq!(expected(i64::from(config.days_per_year) - 20, None), 0);
    }
}
