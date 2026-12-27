//! Task records, hourly rates, load accounting, and integer route positioning
//! ported from `archive/ts-browser-life19:src/valley/tasks.ts`.

use crate::body::TIME_UNITS_PER_MINUTE;
use crate::config::ValleyConfig;
use crate::cooking::Structure;
use crate::food::FoodByKind;
use crate::huts::Tier;
use crate::nature::{EnergyRates, PersonNature};
use crate::nets::SetKind;
use crate::units::{Cm, Kcal, Kg, Minute, Ml, PointCm};

/// Task kinds corresponding 1:1 to TypeScript `TaskKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskKind {
    Sleep,
    Rest,
    Walk,
    Pick,
    Nuts,
    Fish,
    Drink,
    /// Filling a bucket at the shore.
    Fill,
    Gather,
    Cut,
    Make,
    /// Cooking raw fish over the fire at home.
    Cook,
    /// Splitting fish and hanging it up to dry.
    Hang,
    /// Picking leaves, or gathering fallen ones.
    Leaves,
    /// Laying leaves on a bed or over a hut.
    Lay,
    /// Stacking firewood that lies about.
    Tidy,
    /// Putting up something out of sticks at home, or tying something together there.
    Build,
    /// Building a trap, setting it again, or skinning what is in it.
    Trap,
    /// Taking the eggs out of a nest.
    Tend,
    /// Scraping or softening the skin of a hare.
    Skins,
    /// Striking a flake off a stone.
    Knap,
    /// Peeling strips of bark, or cutting nettles.
    Strip,
    /// Rolling strips or nettle fibre into cord.
    Twist,
    /// Pounding acorns by the water and rinsing the bitterness out of them.
    Leach,
    /// Cutting a pole for a spear, or working one into a spear.
    Shape,
    /// Keeping still and hidden for animals, or bending over the ground for a lost trail.
    Wait,
    /// Throwing a spear.
    Throw,
    /// Cutting up a deer, or a hare hit with a spear.
    Butcher,
    /// In the water for fun.
    Swim,
    Store,
    EatStore,
    Carried,
}

/// Shelter/fire warmth category matching TypeScript `Warmth`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Warmth {
    FireAndHut,
    Fire,
    Hut,
    /// In a hut that is closed all round.
    ClosedHut,
    Cold,
}

/// Human-readable motivation recorded on a task (matching TypeScript `ActionReason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionReason {
    Drinking,
    /// At home, or at a neighbour's fire.
    DrinkingFromABucket,
    SeekingWater,
    /// Going to the water with the bucket of the household.
    FetchingWater,
    FillingABucket,
    TakingWaterHome,
    NoKnownRoute,
    GoingHome,
    Sleepy,
    /// Awake in the dark at a fire that burns, their own or one where others sit.
    ByTheFire,
    /// Awake in the dark by their bed, away from any fire.
    RestingAtHome,
    /// Awake in their bed at home, or at the fire if they have none, because of the cold.
    WarmingUp,
    GoingHomeToWarmUp,
    OutOfTheRain,
    /// On the way to a fire to sit with whoever is there.
    GoingToTheFire,
    FillingALoad,
    Satiated,
    WaitingToSwap,
    TooLateToSetOut,
    WaitingForRegrowth,
    Foraging,
    GatheringNuts,
    /// Digging up burdock, or pulling reedmace out of the mud, for the roots.
    DiggingRoots,
    PickingMushrooms,
    TakingEggs,
    /// Weaving a basket trap, or knotting a net or nooses.
    Making(SetKind),
    GoingToSet(SetKind),
    Setting(SetKind),
    /// Going to see what is in what they have standing in the water.
    CheckingSets,
    Emptying(SetKind),
    /// Down with something they ate, and fit for nothing but to lie by the fire.
    BeingIll,
    Fishing,
    Gathering,
    SeekingFood,
    SeekingWood,
    SeekingCompany,
    WaitingForCompany,
    Exploring,
    Searching,
    OutForAWalk,
    GoingToSwim,
    Swimming,
    Visiting,
    GoingHomeToRest,
    GoingToAskForHelp,
    AskingForHelp,
    /// Stopped halfway through a ford, and out of it before anything else.
    WadingAshore,
    TakingALoadHome,
    TakingALogHome,
    MakingAnAxe,
    GoingHomeToMakeAnAxe,
    CuttingALog,
    SeekingATree,
    /// Taking the bark off a birch in a sheet, to fold a bucket from.
    PeelingBirch,
    WaitingForAnAxeBeingMade,
    GoingHomeToWaitForAnAxe,
    PickingFoodToBuyAnAxe,
    TakingFoodHomeToBuyAnAxe,
    WaitingToBuyAnAxe,
    FetchingAStone,
    PickingUpAStone,
    Practising,
    GoingHomeToPractise,
    FetchingAStoneToPractise,
    GatheringNutsForTheStore,
    /// Picking up acorns to make them sweet and put them by.
    GatheringAcorns,
    TakingAcornsToTheWater,
    LeachingAcorns,
    TakingNutsHomeToStore,
    FetchingFoodLeftBehind,
    EatingFromTheStore,
    GoingHomeToEatFromTheStore,
    GatheringFoodForTheFamily,
    TakingFoodHomeToTheFamily,
    FetchingAChild,
    WaitingToBeCarried,
    Carried,
    /// Up and packed, waiting for the others who are moving camp.
    WaitingToSetOff,
    MovingCamp,
    Cooking,
    TakingFishHomeToCook,
    FetchingWoodToCook,
    Building(Structure),
    GoingHomeToBuild(Structure),
    FetchingWoodToBuild(Structure),
    FishingToDry,
    HangingFish,
    GatheringLeaves,
    TakingLeavesHome,
    MakingABed,
    CoveringTheHut,
    StackingWood,
    /// Carrying what lies outside under their roof before the rain gets at it.
    BringingThingsIn,
    GoingToStackWood,
    /// Clearing plants and rubbish from the ground round the fire they live by.
    ClearingTheCamp,
    /// Laying a log by it to sit on.
    LayingALog,
    GoingToCare,
    GoingToBuildATrap,
    BuildingATrap,
    CheckingTraps,
    SettingATrap,
    SkinningAHare,
    ScrapingASkin,
    SofteningASkin,
    MakingClothes(crate::clothes::Making),
    StrikingAFlake,
    FetchingAStoneForFlakes,
    PeelingBark,
    PeelingSheets,
    TakingBarkHome,
    /// Making the shelter they have a better one.
    ImprovingAShelter(Tier),
    GoingHomeToImprove(Tier),
    FetchingPolesToImprove(Tier),
    /// Putting new poles, ties or bark in the shelter they have.
    MendingAShelter(Tier),
    GoingHomeToMend(Tier),
    FetchingPolesToMend(Tier),
    /// Getting parts for the next shelter out of one nobody uses.
    TakingApartAShelter,
    GoingToAnOldShelter,
    /// What people do for their dead.
    GoingToBuryTheDead,
    CarryingTheDead,
    DiggingAGrave,
    CoveringTheDead,
    GoingToAGrave,
    StandingAtAGrave,
    CuttingNettles,
    TwistingCord,
    GoingHomeToTwistCord,
    CuttingAPole,
    MakingASpear,
    GoingHomeToMakeASpear,
    CuttingAStave,
    MakingABow,
    CuttingShafts,
    MakingAnArrow,
    GoingHomeToMakeABow,
    LookingForDeer,
    StalkingDeer,
    StalkingAHare,
    GoingToWaitForDeer,
    WaitingForDeer,
    DrivingDeer,
    ThrowingASpear,
    PractisingThrows,
    FetchingASpear,
    ShootingAnArrow,
    PractisingShooting,
    FetchingAnArrow,
    FollowingATrail,
    SearchingForATrail,
    PickingUpAHare,
    GoingToACarcass,
    CuttingUpADeer,
    CarryingMeatHome,
}

impl ActionReason {
    /// Whether somebody is awake in the dark with nothing to do.
    pub const fn sits_up(self) -> bool {
        matches!(self, Self::ByTheFire | Self::RestingAtHome)
    }

    /// Whether somebody does this to get at animals with a weapon.
    pub const fn is_burial(self) -> bool {
        matches!(
            self,
            Self::GoingToBuryTheDead
                | Self::CarryingTheDead
                | Self::DiggingAGrave
                | Self::CoveringTheDead
                | Self::GoingToAGrave
                | Self::StandingAtAGrave
        )
    }

    pub const fn is_hunting(self) -> bool {
        matches!(
            self,
            Self::LookingForDeer
                | Self::StalkingDeer
                | Self::StalkingAHare
                | Self::PickingUpAHare
                | Self::GoingToWaitForDeer
                | Self::WaitingForDeer
                | Self::DrivingDeer
                | Self::ThrowingASpear
                | Self::FetchingASpear
                | Self::ShootingAnArrow
                | Self::FetchingAnArrow
                | Self::FollowingATrail
                | Self::SearchingForATrail
        )
    }
}

/// Mid-sleep rate transition (e.g., when a fire burns out overnight).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateChange {
    pub minute: Minute,
    pub energy_per_hour: Kcal,
    pub warmth: Warmth,
}

/// Carried load components in whole kg and kcal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Load {
    pub wood: Kg,
    pub food: FoodByKind,
    pub log: i32,
    pub stones: i32,
    /// Sheets of bark, as the length of strip they would have made.
    pub bark: Cm,
    pub leaves: Kg,
    /// Water in a bucket.
    pub water: Ml,
    pub child_kg: Kg,
}

/// Hourly energy and water costs assigned to a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskRates {
    pub energy_per_hour: Kcal,
    pub water_per_hour: Ml,
}

/// What the weather asks of a body from `minute` on: heat it makes at least, whatever it is doing,
/// and sweat on top of the task's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Demand {
    pub minute: Minute,
    pub kcal_per_hour: Kcal,
    pub sweat_ml_per_hour: Ml,
}

/// Immutable snapshot captured at task start for lazy integration and settlement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRecord {
    pub carrier_id: Option<usize>,
    pub walk_start_minute: Option<Minute>,
    pub child_kg: Option<Kg>,
    pub carried_ids: Vec<usize>,
    pub start_trip_wood: Option<Kg>,
    pub start_load_kg: Option<Kg>,
    pub kind: TaskKind,
    pub start_minute: Minute,
    pub end_minute: Minute,
    pub place_id: Option<usize>,
    pub route_id: Option<usize>,
    pub energy_per_hour: Kcal,
    pub water_per_hour: Ml,
    pub water_base_ml_per_day: Ml,
    pub water_extra_ml_per_kcal: Ml,
    pub rest_kcal_per_hour: Kcal,
    pub drink_ml_per_minute: Ml,
    pub start_energy_kcal: Kcal,
    pub start_energy_remainder: i64,
    pub start_energy_time_remainder: i64,
    pub start_water_time_remainder: i64,
    pub start_water_ml: Ml,
    pub start_water_remainder: i64,
    pub start_water_activity_remainder: i64,
    pub reason: ActionReason,
    pub production_per_hour: i32,
    pub group_id: Option<usize>,
    /// Whether they are under a roof.
    pub whole_hut: Option<bool>,
    /// The shelter they are building.
    pub hut: Option<usize>,
    pub warmth: Warmth,
    pub rate_changes: Vec<RateChange>,
    pub demands: Vec<Demand>,
    pub technique: Option<usize>,
    pub practice: Option<bool>,
    pub store_target: Option<Kcal>,
    pub family_kcal: Option<Kcal>,
    pub store_kcal: Option<Kcal>,
    pub room_kcal: Option<Kcal>,
    /// What they drink, if it comes out of a bucket.
    pub dipped: Option<crate::vessels::Dipped>,
}

impl TaskRecord {
    /// Whether the task is spent at the mercy of the night's cold: asleep, or sitting up.
    #[inline]
    pub fn feels_the_cold(&self) -> bool {
        self.kind == TaskKind::Sleep || self.reason.sits_up()
    }
}

/// Read-only actor snapshot passed to [`start_task`] so starting a task never mutates its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskActor<'a> {
    pub nature: &'a PersonNature,
    pub position: PointCm,
    pub task: Option<&'a TaskRecord>,
    pub energy_kcal: Kcal,
    pub energy_remainder: i64,
    pub energy_time_remainder: i64,
    pub water_deficit_ml: Ml,
    pub water_base_remainder: i64,
    pub water_activity_remainder: i64,
    pub water_time_remainder: i64,
    pub carried_wood: Kg,
    pub trip_wood: Kg,
    pub food: FoodByKind,
    pub log: i32,
    pub stones: i32,
    pub bark: Cm,
    pub leaves: Kg,
    pub water: Ml,
    pub child_kg: Kg,
}

/// Parameters specifying the task to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartTaskParams {
    pub kind: TaskKind,
    pub minute: Minute,
    pub end_minute: Minute,
    pub place_id: Option<usize>,
    pub route_id: Option<usize>,
    pub reason: ActionReason,
    pub warmth: Warmth,
}

/// Geometric route segment with exact sub-minute duration for integer position interpolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutePathSegment {
    pub start: PointCm,
    pub end: PointCm,
    pub time_units: i64,
}

/// Timed sequence of straight route segments used by [`position_along`] and [`position_at`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutePath {
    pub segments: Vec<RoutePathSegment>,
}

/// Hourly sleep energy cost matching `work.ts:sleepCostOf` (`FireAndHut` and `None` use base sleep cost).
#[inline]
pub const fn sleep_cost_of(config: &ValleyConfig, warmth: Option<Warmth>) -> Kcal {
    match warmth {
        Some(Warmth::Fire) => config.fire_sleep_kcal_per_hour,
        Some(Warmth::Hut) => config.hut_sleep_kcal_per_hour,
        Some(Warmth::ClosedHut) => config.closed_sleep_kcal_per_hour,
        Some(Warmth::Cold) => config.cold_sleep_kcal_per_hour,
        Some(Warmth::FireAndHut) | None => config.sleep_kcal_per_hour,
    }
}

/// Combined mass of berries, nuts, and fish rounded down once in whole kilograms (`food.ts:foodKg`).
#[inline]
pub fn food_kg(config: &ValleyConfig, berries_kcal: Kcal, nuts_kcal: Kcal, fish_kcal: Kcal) -> Kg {
    let b = i128::from(config.berry_kcal_per_kg.0);
    let n = i128::from(config.nut_kcal_per_kg.0);
    let f = i128::from(config.fish_kcal_per_kg.0);
    let num = i128::from(berries_kcal.0) * n * f
        + i128::from(nuts_kcal.0) * b * f
        + i128::from(fish_kcal.0) * b * n;
    Kg(num.div_euclid(b * n * f) as i32)
}

/// Active trip load excluding spare wood left at home (`forager.ts:loadOf`).
#[inline]
pub fn load_of(actor: &TaskActor<'_>) -> Load {
    Load {
        wood: actor.trip_wood.min(actor.carried_wood),
        food: actor.food,
        log: actor.log,
        stones: actor.stones,
        bark: actor.bark,
        leaves: actor.leaves,
        water: actor.water,
        child_kg: actor.child_kg,
    }
}

/// Total carried load in whole kilograms (`forager.ts:loadKg`).
#[inline]
pub fn load_kg(config: &ValleyConfig, load: &Load) -> Kg {
    // Everything but berries and nuts as the fresh fish that weighs the same.
    let food = &load.food;
    let dried = |kcal: i64| kcal * i64::from(config.dried_weight_per_mille.0) / 1_000;
    let as_fish =
        |kcal: i64, per_kg: Kcal| kcal * i64::from(config.fish_kcal_per_kg.0) / i64::from(per_kg.0);
    let hare = food.hare + food.cooked_hare + dried(food.dried_hare);
    let venison = food.venison + food.cooked_venison + dried(food.dried_venison);
    let roots = food.roots + food.cooked_roots + dried(food.dried_roots);
    let duck = food.duck + food.cooked_duck + dried(food.dried_duck);
    let fish = food.fish
        + food.cooked_fish
        + dried(food.dried_fish)
        + as_fish(hare, config.hare_kcal_per_kg)
        + as_fish(venison, config.venison_kcal_per_kg)
        + as_fish(roots, config.wild.root_kcal_per_kg)
        + as_fish(food.acorns, config.wild.acorn_kcal_per_kg)
        + as_fish(food.sweet_acorns, config.wild.meal_kcal_per_kg)
        + as_fish(food.mushrooms, config.wild.mushroom_kcal_per_kg)
        + as_fish(duck, config.ducks.kcal_per_kg())
        + as_fish(food.eggs, config.ducks.egg_kcal_per_kg());
    let (berries, nuts) = (Kcal(food.berries as i32), Kcal(food.nuts as i32));
    Kg(load.wood.0
        + food_kg(config, berries, nuts, Kcal(fish as i32)).0
        + load.log * config.log_kg.0
        + load.stones * config.stone_kg.0
        + (load.bark.0 + config.bark_cm_per_kg.0 - 1) / config.bark_cm_per_kg.0
        + load.leaves.0
        + (load.water.0 + 999) / 1_000
        + load.child_kg.0)
}

/// Walking speed under `load_mass` in cm/s, floored and clamped to at least `1` (`forager.ts:speedForLoad`).
#[inline]
pub fn speed_for_load(config: &ValleyConfig, load_mass: Kg) -> Cm {
    loaded_speed(
        config,
        config.reference_body_kg,
        config.walk_cm_per_second,
        load_mass,
    )
}

/// Walking speed under `load_mass` of someone who weighs `body` and walks at `unladen` without it.
pub(crate) fn loaded_speed(config: &ValleyConfig, body: Kg, unladen: Cm, load_mass: Kg) -> Cm {
    let ref_body = i128::from(body.0);
    let factor =
        1_000 * ref_body - i128::from(config.load_slowdown_per_mille.0) * i128::from(load_mass.0);
    let speed = (i128::from(unladen.0) * factor).div_euclid(1_000 * ref_body);
    Cm(1.max(speed as i32))
}

/// Hourly sleep energy cost for derived [`EnergyRates`] without cloning [`ValleyConfig`].
#[inline]
pub(crate) const fn sleep_cost_of_rates(rates: &EnergyRates, warmth: Option<Warmth>) -> Kcal {
    match warmth {
        Some(Warmth::Fire) => rates.fire_sleep_kcal_per_hour,
        Some(Warmth::Hut) => rates.hut_sleep_kcal_per_hour,
        Some(Warmth::ClosedHut) => rates.closed_sleep_kcal_per_hour,
        Some(Warmth::Cold) => rates.cold_sleep_kcal_per_hour,
        Some(Warmth::FireAndHut) | None => rates.sleep_kcal_per_hour,
    }
}

/// Hourly energy cost of sleeping, or of sitting up in the dark, using derived [`EnergyRates`].
#[inline]
pub(crate) fn night_cost_of_rates(rates: &EnergyRates, kind: TaskKind, warmth: Warmth) -> Kcal {
    let asleep = sleep_cost_of_rates(rates, Some(warmth));
    if kind == TaskKind::Sleep {
        asleep
    } else {
        asleep.max(rates.rest_kcal_per_hour)
    }
}

/// Hourly energy cost of sleeping, or of sitting up in the dark, which is never cheaper than
/// resting by day and costs as much as sleep where the cold would.
#[inline]
pub fn night_cost_of(config: &ValleyConfig, kind: TaskKind, warmth: Warmth) -> Kcal {
    let asleep = sleep_cost_of(config, Some(warmth));
    if kind == TaskKind::Sleep {
        asleep
    } else {
        asleep.max(config.rest_kcal_per_hour)
    }
}

/// Computes a person's hourly energy and water rates for `kind` and `warmth`.
pub fn task_rates(
    config: &ValleyConfig,
    nature: &PersonNature,
    kind: TaskKind,
    warmth: Warmth,
) -> TaskRates {
    let rates = &nature.rates;
    let energy_per_hour = match kind {
        TaskKind::Sleep => sleep_cost_of_rates(rates, Some(warmth)),
        TaskKind::Walk => rates.walk_kcal_per_hour,
        TaskKind::Pick | TaskKind::Nuts | TaskKind::Fish | TaskKind::Store => {
            rates.pick_kcal_per_hour
        }
        // Leisurely swimming takes 6 times what lying still does, and standing about in it less.
        TaskKind::Gather | TaskKind::Leaves | TaskKind::Strip | TaskKind::Swim => {
            rates.gather_kcal_per_hour
        }
        TaskKind::Cut => rates.chop_kcal_per_hour,
        TaskKind::Make
        | TaskKind::Cook
        | TaskKind::Hang
        | TaskKind::Build
        | TaskKind::Lay
        | TaskKind::Tidy
        | TaskKind::Trap
        | TaskKind::Tend
        | TaskKind::Skins
        | TaskKind::Knap
        | TaskKind::Twist
        | TaskKind::Leach
        | TaskKind::Shape
        | TaskKind::Throw
        | TaskKind::Butcher => rates.make_kcal_per_hour,
        TaskKind::Rest
        | TaskKind::Wait
        | TaskKind::Drink
        | TaskKind::Fill
        | TaskKind::EatStore
        | TaskKind::Carried => rates.rest_kcal_per_hour,
    };
    let activity = i64::from(config.water_extra_ml_per_kcal.0)
        * i64::from((energy_per_hour.0 - rates.rest_kcal_per_hour.0).max(0));
    let water_per_hour =
        Ml((i64::from(nature.water_base_ml_per_day.0).div_euclid(24) + activity) as i32);
    TaskRates {
        energy_per_hour,
        water_per_hour,
    }
}

/// Builds a [`TaskRecord`] from the actor's current body snapshot without mutating it.
pub fn start_task(
    config: &ValleyConfig,
    actor: &TaskActor<'_>,
    params: StartTaskParams,
) -> Result<TaskRecord, &'static str> {
    if params.end_minute <= params.minute {
        return Err("A task must end at a later safe integer minute");
    }
    let mut rates = task_rates(config, actor.nature, params.kind, params.warmth);
    if params.reason.sits_up() {
        rates.energy_per_hour =
            night_cost_of_rates(&actor.nature.rates, params.kind, params.warmth);
    }
    let active_load = load_of(actor);
    Ok(TaskRecord {
        carrier_id: None,
        walk_start_minute: None,
        child_kg: None,
        carried_ids: Vec::new(),
        start_trip_wood: Some(actor.trip_wood),
        start_load_kg: Some(load_kg(config, &active_load)),
        kind: params.kind,
        start_minute: params.minute,
        end_minute: params.end_minute,
        place_id: params.place_id,
        route_id: params.route_id,
        energy_per_hour: rates.energy_per_hour,
        water_per_hour: rates.water_per_hour,
        water_base_ml_per_day: actor.nature.water_base_ml_per_day,
        water_extra_ml_per_kcal: config.water_extra_ml_per_kcal,
        rest_kcal_per_hour: actor.nature.rates.rest_kcal_per_hour,
        drink_ml_per_minute: Ml(config.drink_ml_per_second.0 * 60),
        start_energy_kcal: actor.energy_kcal,
        start_energy_remainder: actor.energy_remainder,
        start_energy_time_remainder: actor.energy_time_remainder,
        start_water_time_remainder: actor.water_time_remainder,
        start_water_ml: actor.water_deficit_ml,
        start_water_remainder: actor.water_base_remainder,
        start_water_activity_remainder: actor.water_activity_remainder,
        reason: params.reason,
        production_per_hour: 0,
        group_id: None,
        whole_hut: None,
        hut: None,
        warmth: params.warmth,
        rate_changes: Vec::new(),
        demands: Vec::new(),
        technique: None,
        practice: None,
        store_target: None,
        family_kcal: None,
        store_kcal: None,
        room_kcal: None,
        dipped: None,
    })
}

/// Pure-integer position along `route` after `elapsed_minutes`, rounding half toward `+inf`
/// to match JavaScript `Math.round`.
pub fn position_along(route: &RoutePath, elapsed_minutes: i64) -> PointCm {
    let last = route
        .segments
        .last()
        .expect("An empty route has no position");
    let mut left = i128::from(elapsed_minutes.max(0)) * i128::from(TIME_UNITS_PER_MINUTE);
    for seg in &route.segments {
        let dur = i128::from(seg.time_units);
        if left <= dur {
            if dur <= 0 {
                return seg.start;
            }
            let dx = i128::from(seg.end.x.0) - i128::from(seg.start.x.0);
            let dy = i128::from(seg.end.y.0) - i128::from(seg.start.y.0);
            let x = seg.start.x.0 + ((2 * left * dx + dur).div_euclid(2 * dur)) as i32;
            let y = seg.start.y.0 + ((2 * left * dy + dur).div_euclid(2 * dur)) as i32;
            return PointCm::new(Cm(x), Cm(y));
        }
        left -= dur;
    }
    last.end
}

#[inline]
fn position_at_with<'a>(
    person_pos: PointCm,
    task: Option<&TaskRecord>,
    minute: Minute,
    lookup: impl Fn(usize) -> Option<&'a RoutePath>,
) -> PointCm {
    if let Some(t) = task
        && matches!(t.kind, TaskKind::Walk | TaskKind::Carried)
        && let Some(route_id) = t.route_id
        && let Some(route) = lookup(route_id)
        && !route.segments.is_empty()
    {
        let origin = t.walk_start_minute.unwrap_or(t.start_minute);
        return position_along(route, minute.0 - origin.0);
    }
    person_pos
}

/// Current world position of a person at `minute`, interpolating along active walk/carried routes.
pub fn position_at(
    routes: &[RoutePath],
    person_pos: PointCm,
    task: Option<&TaskRecord>,
    minute: Minute,
) -> PointCm {
    position_at_with(person_pos, task, minute, |id| routes.get(id))
}

/// Current world position of a person at `minute` backed by a sparse active route map.
pub fn position_at_map(
    routes: &std::collections::BTreeMap<usize, RoutePath>,
    person_pos: PointCm,
    task: Option<&TaskRecord>,
    minute: Minute,
) -> PointCm {
    position_at_with(person_pos, task, minute, |id| routes.get(&id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nature::{BodyDraw, Personality, Sex, derive_nature};

    fn ref_nature(cfg: &ValleyConfig) -> PersonNature {
        derive_nature(
            cfg,
            &BodyDraw {
                sex: Sex::Male,
                adult_height_cm: Cm(165),
                adult_weight_kg: cfg.reference_body_kg,
                adult_grip_kg: cfg.reference_grip_kg,
                traits: Personality::default(),
                age_milli: 18_000,
                pregnant: false,
            },
        )
    }

    fn base_actor(nature: &PersonNature) -> TaskActor<'_> {
        TaskActor {
            nature,
            position: PointCm::new(Cm(100), Cm(200)),
            task: None,
            energy_kcal: Kcal(66_000),
            energy_remainder: 0,
            energy_time_remainder: 0,
            water_deficit_ml: Ml(0),
            water_base_remainder: 0,
            water_activity_remainder: 0,
            water_time_remainder: 0,
            carried_wood: Kg(0),
            trip_wood: Kg(0),
            food: FoodByKind::default(),
            log: 0,
            stones: 0,
            bark: Cm(0),
            leaves: Kg::ZERO,
            water: Ml(0),
            child_kg: Kg(0),
        }
    }

    #[test]
    fn assigns_existing_hourly_energy_costs_and_sleep_warmth() {
        let cfg = ValleyConfig::flat_land();
        let nature = ref_nature(&cfg);
        for (kind, expected) in [
            (TaskKind::Rest, 90),
            (TaskKind::Drink, 90),
            (TaskKind::Pick, 200),
            (TaskKind::Nuts, 200),
            (TaskKind::Fish, 200),
            (TaskKind::Gather, 250),
            (TaskKind::Cut, 360),
            (TaskKind::Make, 150),
            (TaskKind::Walk, 250),
        ] {
            assert_eq!(
                task_rates(&cfg, &nature, kind, Warmth::Cold).energy_per_hour,
                Kcal(expected),
                "kind={kind:?}"
            );
        }
        assert_eq!(
            task_rates(&cfg, &nature, TaskKind::Sleep, Warmth::FireAndHut).energy_per_hour,
            Kcal(60)
        );
        assert_eq!(
            task_rates(&cfg, &nature, TaskKind::Sleep, Warmth::Fire).energy_per_hour,
            Kcal(70)
        );
        assert_eq!(
            task_rates(&cfg, &nature, TaskKind::Sleep, Warmth::Hut).energy_per_hour,
            Kcal(75)
        );
        assert_eq!(
            task_rates(&cfg, &nature, TaskKind::Sleep, Warmth::Cold).energy_per_hour,
            Kcal(90)
        );
    }

    #[test]
    fn counts_trip_load_food_and_log_without_home_wood() {
        let cfg = ValleyConfig::flat_land();
        let nature = ref_nature(&cfg);
        let mut actor = base_actor(&nature);
        actor.carried_wood = Kg(4);
        actor.trip_wood = Kg(9);
        actor.log = 1;
        actor.food.berries = 1_200;
        actor.food.nuts = 2_500;
        actor.food.fish = 600;

        let load = load_of(&actor);
        assert_eq!(load.wood, Kg(4));
        assert_eq!(load_kg(&cfg, &load), Kg(43));
        assert_eq!(speed_for_load(&cfg, Kg(30)), Cm(120));
        assert_eq!(speed_for_load(&cfg, Kg(35)), Cm(119));
    }

    #[test]
    fn captures_body_snapshot_without_mutating_actor_and_rejects_bad_end() {
        let cfg = ValleyConfig::flat_land();
        let nature = ref_nature(&cfg);
        let actor = base_actor(&nature);
        let before = actor;
        let task = start_task(
            &cfg,
            &actor,
            StartTaskParams {
                kind: TaskKind::Rest,
                minute: Minute(5),
                end_minute: Minute(65),
                place_id: None,
                route_id: None,
                reason: ActionReason::Satiated,
                warmth: Warmth::Cold,
            },
        )
        .expect("rest task");
        assert_eq!(task.start_minute, Minute(5));
        assert_eq!(task.end_minute, Minute(65));
        assert_eq!(task.start_energy_kcal, Kcal(66_000));
        assert_eq!(actor, before);

        assert!(
            start_task(
                &cfg,
                &actor,
                StartTaskParams {
                    kind: TaskKind::Rest,
                    minute: Minute(5),
                    end_minute: Minute(5),
                    place_id: None,
                    route_id: None,
                    reason: ActionReason::Satiated,
                    warmth: Warmth::Cold,
                },
            )
            .is_err()
        );
    }

    #[test]
    fn position_along_and_position_at_round_half_up_without_floats() {
        let routes = [RoutePath {
            segments: vec![
                RoutePathSegment {
                    start: PointCm::new(Cm(0), Cm(10)),
                    end: PointCm::new(Cm(1), Cm(0)),
                    time_units: 120_000, // 2 minutes
                },
                RoutePathSegment {
                    start: PointCm::new(Cm(1), Cm(0)),
                    end: PointCm::new(Cm(100), Cm(50)),
                    time_units: 60_000, // 1 minute
                },
            ],
        }];
        // At t = 1m (halfway): x = 0.5 -> 1, y = 5.0 -> 5.
        assert_eq!(position_along(&routes[0], 1), PointCm::new(Cm(1), Cm(5)));
        // Past end clamps to final endpoint.
        assert_eq!(
            position_along(&routes[0], 10),
            PointCm::new(Cm(100), Cm(50))
        );
        // Negative elapsed clamps to start.
        assert_eq!(position_along(&routes[0], -5), PointCm::new(Cm(0), Cm(10)));

        // Carried task uses walk_start_minute when present.
        let cfg = ValleyConfig::flat_land();
        let nature = ref_nature(&cfg);
        let actor = base_actor(&nature);
        let mut carried = start_task(
            &cfg,
            &actor,
            StartTaskParams {
                kind: TaskKind::Carried,
                minute: Minute(11),
                end_minute: Minute(13),
                place_id: None,
                route_id: Some(0),
                reason: ActionReason::GoingHome,
                warmth: Warmth::Cold,
            },
        )
        .expect("carried");
        carried.walk_start_minute = Some(Minute(10));
        assert_eq!(
            position_at(&routes, actor.position, Some(&carried), Minute(11)),
            PointCm::new(Cm(1), Cm(5))
        );
        // Non-walking task returns actor's standing position.
        assert_eq!(
            position_at(&routes, actor.position, None, Minute(11)),
            actor.position
        );

        // Negative direction half-tie rounds toward +inf matching JS Math.round(9.5) == 10.
        let neg_tie = RoutePath {
            segments: vec![RoutePathSegment {
                start: PointCm::new(Cm(10), Cm(10)),
                end: PointCm::new(Cm(9), Cm(0)),
                time_units: 120_000,
            }],
        };
        assert_eq!(position_along(&neg_tie, 1), PointCm::new(Cm(10), Cm(5)));
    }
}
