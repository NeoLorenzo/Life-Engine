//! Complete Life 19 simulation state, event types, daily summaries, and discrete-event engine
//! loop ported from `archive/ts-browser-life19:src/valley/engine.ts` and `summary.ts`.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::axes::{
    Axe, AxeActor, AxeBook, AxeDayTotals, AxeMaking, AxeTotals, AxeWorldTotals, BrokeEvent,
    CutEvent, DismantledEvent, HeardAsk, LearntEvent, MadeEvent, PromiseEvent, SaleEvent,
    WornEvent,
};
use crate::body::{BodyRoute, energy_at_map, water_at_map};
use crate::bracken::bracken_of_a_clump;
use crate::burial::{duty_of, mourns};
use crate::calendar::{day_of, minute_of_day, year_of};
use crate::carcass::Carcasses;
use crate::clock::{WakeKind, WakePhase, WakeQueue};
use crate::config::ValleyConfig;
use crate::cooking::{Building, BuiltEvent, CookedEvent, home_fire};
use crate::cord::Job;
use crate::deer::Deers;
use crate::digging::{DiggingStick, StickTotals};
use crate::drying::{HungEvent, Larder};
use crate::ducks::{DuckLand, Ducks};
use crate::fire::{FeedEvent, FireEvent};
use crate::fish::{FishStock, lake_capacity};
use crate::food::{EatenTotals, FoodLot, carried_by_food, carried_kcal};
use crate::forager::{ForagerView, at_hearth, build_place_heights};
use crate::gathering::{bush_at_work, picked};
use crate::geometry::{distance, distance_sq};
use crate::growth::{age_milli, age_years, day_need};
use crate::hares::{HareLand, Hares};
use crate::hides::{SkinEvent, Skins, skin_work};
use crate::huts::{
    AbandonEvent, BetterEvent, FallEvent, Help, HelpEvent, HelpPaidEvent, Hut, Tier, hut_over,
    roof_of,
};
use crate::kin::{Family, can_walk, carrier_of, is_carried};
use crate::layout::{
    LayoutError, Talents, ValleyLayout, draw_birth_minutes, draw_natures, draw_talents,
    generate_land, settle_land,
};
use crate::leaves::{Bed, bedding_of, leaf_load, leaves_of_a_tree};
use crate::left_food::{LeftFood, left_kcal};
use crate::lifecycle::{BornEvent, ConceivedEvent, NewPersonParams, new_person, person_skills};
use crate::lore::{AXES, Lore};
use crate::nature::{PersonNature, SexMetrics, founder_metrics, trait_factor};
use crate::nursing::{FedEvent, milk_only};
use crate::perception::{ObservationEvent, PeopleIndex, PersonMemory, PersonPresence};
use crate::places::{Harvest, PlaceStocks, PlaceTable, harvest_of, regrow_places};
use crate::routes::{
    KnowledgeCache, NavMap, Route, SharedNavScratch, chunk_of, nav_from_layout_take,
};
use crate::skills::{
    DerivedSkills, IdeaEvent, SkillState, SkillsEvent, TaskSeconds, founder_experience, learn_of,
};
use crate::social::{DissolveEvent, FoundEvent, Group, JoinEvent, SocialMember, starting_groups};
use crate::spear::Spear;
use crate::stores::{StoredEvent, store_kcal};
use crate::taking_apart::old_shelter;
use crate::tasks::{ActionReason, RoutePath, TaskActor, TaskKind, TaskRecord, Warmth};
use crate::terrain::Terrain;
use crate::tidy::mess_seen;
use crate::ties::{
    GiftEvent, PairedEvent, RefusalEvent, TieDayTotals, TieMap, TiePerson, TogetherEvent,
    companions_on,
};
use crate::trade::{HeardTerms, QuoteEvent, SwapEvent, SwapTotals, TraderState};
use crate::traps::{TrapEvent, Trapping, Traps, own_traps};
use crate::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, Ml, PerMille, PointCm};
use crate::view::PlaceKind;
use crate::wake::{arrival, person_wake_with_workspace};
use crate::water::WaterBodyKind;
use crate::ways::{WalkPlan, WayMemory};
use crate::wear::mend_of;
use crate::world::world_wake_with_workspace;

/// Active pregnancy state recorded on a woman at conception.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pregnancy {
    pub day: i64,
    pub father_id: usize,
}

/// Last observed fish stock for a water body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FishMemory {
    pub stock: i32,
    pub capacity: i32,
    pub minute: Minute,
}

/// Active firewood-for-trade trip target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TripGoal {
    pub goal_spare_wood: i32,
}

/// Cause recorded on a person's death event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeathCause {
    Starvation,
    Dehydration,
    StarvationAndDehydration,
    Illness,
    /// Of the wrong mushrooms.
    Poisoning,
    Cold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Produced {
    pub kcal: i64,
    pub wood: i32,
    pub logs: i32,
    pub stones: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Paid {
    pub kcal: i64,
    pub water_loss_ml: i64,
    pub drank_ml: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskStartEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub task: TaskRecord,
    pub position: PointCm,
    /// How much of their reserve they had left.
    pub reserve_per_mille: i32,
    pub ate_kcal: Option<i64>,
    pub spoiled_kcal: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEndEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub task: TaskRecord,
    pub position: PointCm,
    pub produced: Produced,
    pub paid: Paid,
    pub ate_kcal: Option<i64>,
    pub spoiled_kcal: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub route_id: usize,
    pub plan: WalkPlan,
    pub rechecked: bool,
    pub way_id: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrinkEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub bank_id: usize,
    pub body_id: i32,
    pub seconds: i64,
    pub volume_ml: Ml,
    pub deficit_before_ml: Ml,
    pub deficit_after_ml: Ml,
    pub loss_ml: Ml,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeathEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub second: i64,
    pub cause: DeathCause,
    pub draw: Option<u32>,
    pub age_milli: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateChangeEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub energy_per_hour: Kcal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AxeRequestEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub other_id: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarriedEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub carrier_id: usize,
    pub end_minute: Minute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeetEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub other_id: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireTendEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub burned: Kg,
    pub lit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegrowthEvent {
    pub minute: Minute,
    pub place_id: usize,
    pub kcal: i32,
    pub lost: i32,
    pub wood: i32,
    pub logs: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FishRegrowthEvent {
    pub minute: Minute,
    pub body_id: i32,
    pub kcal: i64,
    pub remainder: i128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HarvestEvent {
    pub minute: Minute,
    pub harvest: Harvest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreSpoiledEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub kcal: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExchangeEvent(pub SwapEvent);

/// Complete discrete-event union emitted by `step_valley` / `advance_valley`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValleyEvent {
    World {
        minute: Minute,
    },
    TaskStart(TaskStartEvent),
    TaskEnd(TaskEndEvent),
    Walk(WalkEvent),
    Drink(DrinkEvent),
    Observation(ObservationEvent),
    Meet(MeetEvent),
    Death(DeathEvent),
    RateChange(RateChangeEvent),
    GroupFounded(FoundEvent),
    GroupJoined(JoinEvent),
    GroupDissolved(DissolveEvent),
    Proposed(crate::influence::ProposedEvent),
    Moved(crate::homes::MovedEvent),
    Plea(crate::asking::PleaEvent),
    TookIn(crate::orphans::TookInEvent),
    Fire(FireEvent),
    FireTend(FireTendEvent),
    FeedFire(FeedEvent),
    Cooked(CookedEvent),
    Built(BuiltEvent),
    Hung(HungEvent),
    Trap(TrapEvent),
    FellIll(crate::mushrooms::FellIllEvent),
    Eggs(crate::ducks::EggsEvent),
    Set(crate::nets::SetEvent),
    Better(BetterEvent),
    Skin(SkinEvent),
    Clothes(crate::clothes::ClothesEvent),
    Hunt(crate::hunting::HuntEvent),
    Gear(crate::cord::GearEvent),
    Together(TogetherEvent),
    Gift(GiftEvent),
    Refusal(RefusalEvent),
    Paired(PairedEvent),
    Quote(QuoteEvent),
    Exchange(ExchangeEvent),
    Cut(CutEvent),
    Made(MadeEvent),
    Worn(WornEvent),
    Broke(BrokeEvent),
    Dismantled(DismantledEvent),
    Learnt(LearntEvent),
    Idea(IdeaEvent),
    Skill(crate::lore::SkillEvent),
    Skills(SkillsEvent),
    Promise(PromiseEvent),
    AxeRequest(AxeRequestEvent),
    Sale(SaleEvent),
    Help(HelpEvent),
    HelpPaid(HelpPaidEvent),
    Abandon(AbandonEvent),
    Fall(FallEvent),
    Mended(crate::wear::MendedEvent),
    TookApart(crate::taking_apart::TookApartEvent),
    Buried(crate::burial::BuriedEvent),
    Stored(StoredEvent),
    FromStore {
        minute: Minute,
        forager_id: usize,
        kcal: i64,
    },
    StoreSpoiled(StoreSpoiledEvent),
    Regrowth(RegrowthEvent),
    FishRegrowth(FishRegrowthEvent),
    Harvest(HarvestEvent),
    Sky(crate::weather::SkyEvent),
    Conceived(ConceivedEvent),
    Born(BornEvent),
    Fed(FedEvent),
    Carried(CarriedEvent),
    Told(crate::evenings::ToldEvent),
    Swam(crate::swimming::SwamEvent),
    Vessel(crate::vessels::VesselEvent),
    Care(crate::camp_care::CareEvent),
}

impl ValleyEvent {
    /// Actor ID primarily associated with this event, if any.
    pub fn forager_id(&self) -> Option<usize> {
        match self {
            Self::TaskStart(e) => Some(e.forager_id),
            Self::TaskEnd(e) => Some(e.forager_id),
            Self::Walk(e) => Some(e.forager_id),
            Self::Drink(e) => Some(e.forager_id),
            Self::Observation(e) => Some(e.forager_id),
            Self::Meet(e) => Some(e.forager_id),
            Self::Death(e) => Some(e.forager_id),
            Self::RateChange(e) => Some(e.forager_id),
            Self::GroupJoined(e) => Some(e.forager_id),
            Self::Proposed(e) => Some(e.proposer),
            Self::Moved(e) => Some(e.proposer),
            Self::Plea(e) => Some(e.forager_id),
            Self::TookIn(e) => Some(e.child),
            Self::FireTend(e) => Some(e.forager_id),
            Self::FeedFire(e) => Some(e.forager_id),
            Self::Cooked(e) => Some(e.forager_id),
            Self::Built(e) => Some(e.forager_id),
            Self::Hung(e) => Some(e.forager_id),
            Self::Trap(e) => Some(e.forager_id),
            Self::FellIll(e) => Some(e.forager_id),
            Self::Eggs(e) => Some(e.forager_id),
            Self::Skin(e) => Some(e.forager_id),
            Self::Clothes(e) => Some(e.forager_id),
            Self::Hunt(e) => Some(e.forager_id),
            Self::Gear(e) => Some(e.giver_id),
            Self::Together(e) => Some(e.forager_id),
            Self::Gift(e) => Some(e.giver_id),
            Self::Refusal(e) => Some(e.forager_id),
            Self::Paired(e) => Some(e.forager_id),
            Self::Cut(e) => Some(e.forager_id),
            Self::Made(e) => Some(e.forager_id),
            Self::Worn(e) => Some(e.forager_id),
            Self::Broke(e) => Some(e.forager_id),
            Self::Dismantled(e) => Some(e.forager_id),
            Self::Learnt(e) => Some(e.forager_id),
            Self::Idea(e) => Some(e.forager_id),
            Self::Skill(e) => Some(e.forager_id),
            Self::Skills(e) => Some(e.forager_id),
            Self::AxeRequest(e) => Some(e.forager_id),
            Self::Help(e) => Some(e.helper_id),
            Self::HelpPaid(e) => Some(e.helper_id),
            Self::Abandon(e) => Some(e.forager_id),
            Self::Fall(e) => Some(e.builder_id),
            Self::Mended(e) => Some(e.forager_id),
            Self::TookApart(e) => Some(e.forager_id),
            Self::Buried(e) => e.by.first().copied(),
            Self::Stored(e) => Some(e.forager_id),
            Self::FromStore { forager_id, .. } => Some(*forager_id),
            Self::StoreSpoiled(e) => Some(e.forager_id),
            Self::Conceived(e) => Some(e.forager_id),
            Self::Born(e) => Some(e.forager_id),
            Self::Fed(e) => Some(e.forager_id),
            Self::Carried(e) => Some(e.forager_id),
            Self::Told(e) => Some(e.forager_id),
            Self::Swam(e) => Some(e.forager_id),
            Self::Vessel(e) => Some(e.forager_id),
            _ => None,
        }
    }
}

/// Per-day aggregate seconds spent in each task category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DaySeconds {
    pub sleep: i64,
    pub rest: i64,
    pub walk: i64,
    pub forage: i64,
    pub gather: i64,
    pub cut: i64,
    pub make: i64,
    /// Cooking and building at home.
    pub chores: i64,
}

/// Cumulative world totals across the whole simulation run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ValleyTotals {
    pub wake_ups: i64,
    pub initial_kcal: i64,
    pub regrown_kcal: i64,
    pub fish_grown_kcal: i64,
    /// Meat of the hares that people skinned.
    pub hare_kcal: i64,
    /// Food in the ducks and eggs that people took.
    pub duck_kcal: i64,
    pub venison_kcal: i64,
    pub lost_kcal: i64,
    pub metabolized_kcal: i64,
    pub gathered_kcal: i64,
    pub spoiled_kcal: i64,
    /// Energy in fish and meat eaten raw that did nobody any good.
    pub undigested_kcal: i64,
    pub initial_wood: i64,
    pub regrown_wood: i64,
    pub gathered_wood: i64,
    pub burned_wood: i64,
    pub swapped_wood: i64,
    pub swapped_kcal: i64,
    pub first_swap_minute: Option<Minute>,
    pub fellen_wood: i64,
    /// Firewood left behind at abandoned hearths.
    pub left_wood: i64,
    pub initial_logs: i64,
    pub regrown_logs: i64,
    pub logs_cut: i64,
    pub rotted_logs: i64,
    pub initial_stones: i64,
    pub stones_worked: i64,
    pub axe_wood: i64,
    pub axes_made: usize,
    pub axes_worn_out: i64,
    pub axe_sales: i64,
    pub axe_sales_kcal: i64,
    pub cooked_kcal: i64,
    pub dried_kcal: i64,
    /// Leaves picked from trees and from under them.
    pub gathered_leaves: i64,
    pub regrown_leaves: i64,
    /// Leaves crushed in beds, rotted on huts, or dropped.
    pub rotted_leaves: i64,
    /// How much of those was bracken, and what came up again where it was pulled.
    pub gathered_bracken: i64,
    pub regrown_bracken: i64,
    pub rotted_bracken: i64,
    /// Flakes, bark, strips, nettles and cord.
    pub cord: crate::cord::CordTotals,
    pub water: crate::vessels::WaterTotals,
    pub spears: crate::spear::SpearTotals,
    pub digging_sticks: StickTotals,
}

/// Per-day summary counters matching TypeScript `DaySummary`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaySummary {
    pub day: i64,
    pub births: i64,
    pub pairings: i64,
    pub conceptions: i64,
    pub illness_deaths: i64,
    pub nursed_kcal: i64,
    pub pregnancy_kcal: i64,
    pub carried_minutes: i64,
    pub living_by_age: [i64; 4],
    pub pregnant: i64,
    pub paired: i64,
    pub wake_ups_by_id: Vec<i64>,
    pub drinking_ml_by_id: Vec<i64>,
    pub water_loss_ml_by_id: Vec<i64>,
    pub max_deficit_ml_by_id: Vec<i64>,
    pub end_deficit_ml_by_id: Vec<i64>,
    pub thirsty_seconds_by_id: Vec<i64>,
    pub seeking_water_seconds_by_id: Vec<i64>,
    pub drinking_seconds_by_id: Vec<i64>,
    pub dehydration_deaths: i64,
    pub starvation_deaths: i64,
    pub cold_deaths: i64,
    pub weather: crate::weather::DayWeather,
    pub fish_catch_by_body: BTreeMap<i32, i64>,
    pub seconds: DaySeconds,
    pub gathered_kcal: i64,
    pub spent_kcal: i64,
    pub alive: i64,
    pub deaths: i64,
    pub bush_stock_kcal: i64,
    pub hazel_stock_kcal: i64,
    pub fish_kcal: i64,
    pub gathered_berries_kcal: i64,
    pub gathered_nuts_kcal: i64,
    pub gathered_fish_kcal: i64,
    pub gathered_hare_kcal: i64,
    pub gathered_venison_kcal: i64,
    pub gathered_roots_kcal: i64,
    pub gathered_acorns_kcal: i64,
    pub gathered_mushrooms_kcal: i64,
    pub gathered_ducks_kcal: i64,
    pub gathered_eggs_kcal: i64,
    pub cooked_kcal: i64,
    pub dried_kcal: i64,
    pub wood_stock: i64,
    pub end_energy_kcal: Vec<i64>,
    pub spoiled_kcal: i64,
    pub carried_kcal: i64,
    pub gathered_wood: i64,
    pub burned_wood: i64,
    pub sleep_minutes: i64,
    pub cold_sleep_minutes: i64,
    pub swaps: i64,
    pub quotes: i64,
    pub swapped_wood: i64,
    pub swapped_kcal: i64,
    pub forage_rates: Vec<i32>,
    pub wood_rates: Vec<i32>,
    pub forage_seconds_by_id: Vec<i64>,
    pub gather_seconds_by_id: Vec<i64>,
    pub walk_seconds_by_id: Vec<i64>,
    pub gathered_wood_by_id: Vec<i64>,
    pub climbed_cm_by_id: Vec<i64>,
    pub walk_kcal_by_id: Vec<i64>,
    pub groups_standing: i64,
    pub loners: i64,
    pub foundings: i64,
    pub joinings: i64,
    pub dissolutions: i64,
    pub places_seen_by_id: Vec<i64>,
    pub loaded_walk_seconds_by_id: Vec<i64>,
    pub sites_known_by_id: Vec<i64>,
    pub sites_checked_by_id: Vec<i64>,
    pub fire_given_by_id: Vec<i64>,
    pub ties_by_id: Vec<i64>,
    pub companions_by_id: Vec<i64>,
    pub gift_kcal_given_by_id: Vec<i64>,
    pub gift_kcal_received_by_id: Vec<i64>,
    pub gift_wood_given_by_id: Vec<i64>,
    pub gift_wood_received_by_id: Vec<i64>,
    pub refusals_made_by_id: Vec<i64>,
    pub refusals_met_by_id: Vec<i64>,
    pub campfire_burned_wood: i64,
    pub fire_lit_hours: i64,
    pub store_kcal_by_id: Vec<i64>,
    pub store_target_by_id: Vec<i64>,
    pub crop_berries_kcal: i64,
    pub crop_nuts_kcal: i64,
    pub lost_berries_kcal: i64,
    pub lost_nuts_kcal: i64,
    pub overflow_berries_kcal: i64,
    pub overflow_nuts_kcal: i64,
    pub fish_grown_kcal: i64,
    pub stored_kcal: i64,
    pub store_spoiled_kcal: i64,
    pub eaten: EatenTotals,
    pub fire_dark_hours: i64,
    pub logs_cut: i64,
    pub axes_made: i64,
    pub axes_made_for_sale: i64,
    pub axes_sold: i64,
    pub axes_worn_out: i64,
    pub member_minutes: i64,
    pub hut_whole_minutes: i64,
    pub hut_sleep_minutes: i64,
    /// Shelters that stand finished.
    pub huts_whole: i64,
    pub cut_seconds_by_id: Vec<i64>,
    pub make_seconds_by_id: Vec<i64>,
    pub logs_cut_by_id: Vec<i64>,
    pub axes_made_by_id: Vec<i64>,
    pub axes_sold_by_id: Vec<i64>,
    pub axes_bought_by_id: Vec<i64>,
    pub craft_by_id: Vec<i32>,
    pub ideas_by_id: Vec<u32>,
    pub known_by_id: Vec<u32>,
    pub practiced_by_id: Vec<i64>,
    pub attempts_by_technique: Vec<i64>,
    pub breaks_by_technique: Vec<i64>,
    pub axes_made_by_technique: Vec<i64>,
}

impl DaySummary {
    /// Extends every per-person vector when a newborn joins mid-day.
    pub fn grow_for_person(&mut self, forage_rate: i32, wood_rate: i32, energy_kcal: i64) {
        self.wake_ups_by_id.push(0);
        self.drinking_ml_by_id.push(0);
        self.water_loss_ml_by_id.push(0);
        self.max_deficit_ml_by_id.push(0);
        self.end_deficit_ml_by_id.push(0);
        self.thirsty_seconds_by_id.push(0);
        self.seeking_water_seconds_by_id.push(0);
        self.drinking_seconds_by_id.push(0);
        self.end_energy_kcal.push(energy_kcal);
        self.forage_rates.push(forage_rate);
        self.wood_rates.push(wood_rate);
        self.forage_seconds_by_id.push(0);
        self.gather_seconds_by_id.push(0);
        self.walk_seconds_by_id.push(0);
        self.gathered_wood_by_id.push(0);
        self.climbed_cm_by_id.push(0);
        self.walk_kcal_by_id.push(0);
        self.places_seen_by_id.push(0);
        self.loaded_walk_seconds_by_id.push(0);
        self.sites_known_by_id.push(0);
        self.sites_checked_by_id.push(0);
        self.fire_given_by_id.push(0);
        self.ties_by_id.push(0);
        self.companions_by_id.push(0);
        self.gift_kcal_given_by_id.push(0);
        self.gift_kcal_received_by_id.push(0);
        self.gift_wood_given_by_id.push(0);
        self.gift_wood_received_by_id.push(0);
        self.refusals_made_by_id.push(0);
        self.refusals_met_by_id.push(0);
        self.store_kcal_by_id.push(0);
        self.store_target_by_id.push(0);
        self.cut_seconds_by_id.push(0);
        self.make_seconds_by_id.push(0);
        self.logs_cut_by_id.push(0);
        self.axes_made_by_id.push(0);
        self.axes_sold_by_id.push(0);
        self.axes_bought_by_id.push(0);
        self.craft_by_id.push(0);
        self.ideas_by_id.push(0);
        self.known_by_id.push(0);
        self.practiced_by_id.push(0);
    }
}

/// A visit to another camp under way: whose flag, and until when they mean to stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visit {
    pub group_id: usize,
    pub until: Minute,
}

/// Complete per-person simulation state unifying Stages A–F.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forager {
    pub id: usize,
    pub alive: bool,
    pub death_minute: Option<Minute>,
    pub death_second: Option<i64>,
    pub death_causes: Vec<DeathCause>,
    pub position: PointCm,
    pub hearth: PointCm,
    pub nature: PersonNature,
    pub nature_minute: Minute,
    pub birth_minute: Minute,
    pub mother_id: Option<usize>,
    pub father_id: Option<usize>,
    /// Who has the stock of their household: `store`, `larder`, `left_food`, `stacked` and the wood
    /// at home.
    pub household: usize,
    pub partner_id: Option<usize>,
    /// Who took them in after both their parents had died.
    pub raised_by: Option<usize>,
    pub pregnancy: Option<Pregnancy>,
    pub last_fed_minute: i64,
    /// Who last gave them milk.
    pub nursed_by: Option<usize>,
    pub child_kg: Kg,
    pub water_deficit_ml: Ml,
    pub water_base_remainder: i64,
    pub water_activity_remainder: i64,
    pub water_time_remainder: i64,
    pub water_lost_ml: i64,
    pub water_drunk_ml: i64,
    pub energy_kcal: Kcal,
    pub energy_remainder: i64,
    pub energy_time_remainder: i64,
    pub hungry: bool,
    pub thirsty: bool,
    /// Sleep pressure when their present task began, out of [`crate::sleep::FULL`].
    pub sleep_pressure: i64,
    /// Whether they have dropped off and not yet slept their fill.
    pub short_of_sleep: bool,
    pub last_wake_minute: Minute,
    pub task: Option<TaskRecord>,
    /// How wet and how cold they are.
    pub heat: crate::heat::Heat,
    /// Snow where they are, in mm.
    pub snow_mm: i32,
    /// Whether the ground under their feet is frozen too hard to dig.
    pub ground_frozen: bool,
    /// Lakes they saw frozen over, and when.
    pub frozen_lakes: BTreeMap<i32, Minute>,
    pub memory: PersonMemory,
    pub ways: WayMemory,
    pub fish_memory: BTreeMap<i32, FishMemory>,
    pub arrival_from: Vec<i64>,
    pub leisure_minute: i64,
    /// When they last set out to visit another camp, or `-1`.
    pub visit_minute: i64,
    pub visiting: Option<Visit>,
    /// Where they mean to live from the next morning.
    pub move_to: Option<crate::homes::MovePlan>,
    /// The day they last weighed where to live, or `-1`.
    pub weighed_day: i64,
    /// On the way to a new hearth.
    pub on_the_move: bool,
    /// Living alone by choice: they do not join the first camp they meet.
    pub settled: bool,
    /// Going to ask others for help, or waiting there.
    pub plea: Option<crate::asking::Plea>,
    /// Living with others until they have recovered.
    pub guest: Option<crate::asking::Guest>,
    /// The day each host last turned them away.
    pub turned_away: BTreeMap<crate::asking::Host, i64>,
    /// The last day they went to where they had seen somebody, and nobody took them in.
    pub searched_day: i64,
    pub reserves: crate::asking::Reserves,
    pub carried: Vec<FoodLot>,
    pub store: Vec<FoodLot>,
    pub store_trip: bool,
    pub wood: Kg,
    pub short_of_wood: bool,
    /// Wood gathered on this trip, still in their arms.
    pub trip_wood: Kg,
    /// Wood at home that is stacked. The rest lies about.
    pub stacked: Kg,
    pub trip: Option<TripGoal>,
    pub group_id: Option<usize>,
    pub joined_minute: Option<Minute>,
    pub ties: TieMap,
    /// Food in kcal that they remember bringing home themselves. It fades like a tie.
    pub brought: i64,
    pub brought_remainder: i64,
    /// Food in kcal that they gathered and have yet to come home with.
    pub catch: i64,
    pub talents: Talents,
    pub learn: Talents,
    pub experience: Vec<i64>,
    pub fade_remainder: Vec<i64>,
    pub gain_remainder: Vec<i64>,
    /// What they know how to do, and how they came by it.
    pub lore: Lore,
    pub practiced_today: i64,
    pub craft_today: Vec<i64>,
    pub skills: DerivedSkills,
    pub log: i32,
    /// Sheets of bark they carry for a hut, as the length of strip they would have made.
    pub bark: Cm,
    pub stone: i32,
    /// The shelter they have a place in.
    pub hut_id: Option<usize>,
    /// Whose shelter they have gone into out of the rain.
    pub under: Option<usize>,
    /// Whose shelter they said they would work on.
    pub helps: Option<Help>,
    pub axe: Option<Axe>,
    pub spare_axe: Option<Axe>,
    pub making: Option<AxeMaking>,
    pub chop_remainder: i64,
    pub promised: bool,
    pub heard_ask: Option<HeardAsk>,
    pub axe_totals: AxeTotals,
    pub hut_sleep_minutes: i64,
    pub seconds_today: TaskSeconds,
    pub seconds_worked: TaskSeconds,
    pub heard_terms: Option<HeardTerms>,
    /// Sixtieths of a kcal left over from the last time they picked, or below 0 while they pick and
    /// have nuts to crack first.
    pub pick_remainder: i64,
    /// Nuts in kcal that they ate out of their hands while picking for the store. Cracking those
    /// comes off the next picking.
    pub to_crack: i64,
    pub gather_remainder: i64,
    pub fire_hour: Option<i64>,
    pub warm: bool,
    /// Wood in the pile by their camp's fire when they were last at home.
    pub fire_seen: Kg,
    /// Spits a person of no camp has standing at `spits_at`.
    pub spits: i32,
    pub spits_at: PointCm,
    /// What they are putting up at home, if they have begun something.
    pub building: Option<Building>,
    /// What they have for cutting and tying, and to carry things in.
    pub gear: crate::cord::Gear,
    /// The bucket of their household, while its stock is in their hands.
    pub bucket: Option<crate::vessels::Bucket>,
    /// Their stones at home, held in the same way.
    pub stone_pile: crate::stones::StonePile,
    /// The bucket, on the way to the water and back.
    pub in_hand: Option<crate::vessels::Bucket>,
    pub water_walks: crate::vessels::WaterWalks,
    /// The work they were last short of a flake, strips or cord for today.
    pub job: Option<Job>,
    /// Their racks, and the floor under their store.
    pub larder: Larder,
    /// Where `store` lies. When there is anything in it, that is their hearth.
    pub store_at: PointCm,
    /// Food of their household where they lived before.
    pub left_food: Vec<LeftFood>,
    pub trapping: Trapping,
    pub spear: Option<Spear>,
    pub digging_stick: Option<DiggingStick>,
    pub mushrooms: crate::mushrooms::MushroomPast,
    /// A nest they came past and mean to go back to.
    pub nest: Option<crate::ducks::SeenNest>,
    /// Their baskets, nets and nooses, and where they would set them.
    pub setting: crate::nets::Setting,
    /// Until when they are down with something they ate.
    pub ill_until: Option<Minute>,
    /// How comfortable the last nights were, in millionths. `None` until they have slept once.
    pub comfort: Option<i32>,
    pub skins: Skins,
    pub clothes: crate::clothes::Clothes,
    pub weapons: crate::weapons::Weapons,
    pub hunting: crate::hunting::Hunting,
    /// What they lived through and what others told them.
    pub tales: crate::tales::Tales,
    pub evening: crate::evenings::EveningSoFar,
    pub swims: crate::swimming::Swims,
    /// Leaves they are carrying.
    pub leaves: Kg,
    /// How much of them is bracken.
    pub bracken: Kg,
    /// The bed they lie on at home.
    pub bed: Bed,
    /// How wet it is, in per mille.
    pub bed_wet: i32,
    /// What of the stock of their household is wet, and what lies under their roof.
    pub kept: crate::damp::Kept,
    pub fire_given: i64,
    pub warm_by_fire_minutes: i64,
    pub swap_totals: SwapTotals,
}

impl Forager {
    /// How much of their reserve they have left.
    pub(crate) fn reserve_per_mille(&self) -> i32 {
        let full = i64::from(self.nature.reserve_max_kcal.0).max(1);
        (i64::from(self.energy_kcal.0) * 1_000).div_euclid(full) as i32
    }

    /// How far hunger has taken over, from 0 (reserve at `weak_per_mille` or more) to 1,000 (at
    /// `starving_per_mille` or less).
    pub fn hunger_per_mille(&self, config: &ValleyConfig) -> i64 {
        let full = i64::from(self.nature.reserve_max_kcal.0).max(1);
        let held = (i64::from(self.energy_kcal.0) * 1_000).div_euclid(full);
        let weak = i64::from(config.weak_per_mille.0);
        let span = (weak - i64::from(config.starving_per_mille.0)).max(1);
        ((weak - held) * 1_000).div_euclid(span).clamp(0, 1_000)
    }

    /// The share of a normal stock they expect of food they have not checked. The hungrier they
    /// are, the less they discount the unknown.
    pub fn expected_share(&self, config: &ValleyConfig) -> PerMille {
        let own = i64::from(self.nature.expected_stock_per_mille.0);
        let doubt = (1_000 - own).max(0);
        PerMille((own + (doubt * self.hunger_per_mille(config)).div_euclid(1_000)) as i32)
    }

    /// The daylight they keep in hand for getting home. The hungrier they are, the longer they work.
    pub fn dusk_margin(&self, config: &ValleyConfig) -> Minute {
        let kept = 1_000 - self.hunger_per_mille(config);
        let minutes = (self.nature.dusk_margin_minutes.0 * kept).div_euclid(1_000);
        Minute(minutes.max(1))
    }

    /// Whether hunger drives them to ask for food out of someone's store. Everyone asks once
    /// starving; outgoing people ask sooner.
    pub fn asks_for_stored_food(&self, config: &ValleyConfig) -> bool {
        let outgoing = i64::from(trait_factor(
            config.extraversion_rule,
            self.nature.traits.extraversion,
        ));
        let starving = i64::from(config.starving_per_mille.0);
        let span = i64::from(config.weak_per_mille.0) - starving;
        let below = (starving + (span * outgoing).div_euclid(1_000)).min(1_000);
        i64::from(self.energy_kcal.0) * 1_000 <= below * i64::from(self.nature.reserve_max_kcal.0)
    }

    #[inline]
    pub const fn family(&self) -> Family {
        Family::new(self.id, self.mother_id, self.father_id)
    }

    pub fn task_actor(&self) -> TaskActor<'_> {
        TaskActor {
            nature: &self.nature,
            position: self.position,
            task: self.task.as_ref(),
            energy_kcal: self.energy_kcal,
            energy_remainder: self.energy_remainder,
            energy_time_remainder: self.energy_time_remainder,
            water_deficit_ml: self.water_deficit_ml,
            water_base_remainder: self.water_base_remainder,
            water_activity_remainder: self.water_activity_remainder,
            water_time_remainder: self.water_time_remainder,
            carried_wood: self.wood,
            trip_wood: self.trip_wood,
            food: carried_by_food(&self.carried),
            log: self.log,
            stones: self.stone,
            bark: self.bark,
            leaves: self.leaves,
            water: self.in_hand.map_or(Ml::ZERO, |b| b.water),
            child_kg: self.child_kg,
        }
    }

    pub fn skill_state(&self) -> SkillState {
        SkillState {
            id: self.id,
            birth_minute: self.birth_minute,
            talents: self.talents,
            learn: self.learn,
            experience: self.experience.clone(),
            fade_remainder: self.fade_remainder.clone(),
            gain_remainder: self.gain_remainder.clone(),
            ideas: self.ideas(),
            known: self.known(),
            spears_fish: self.spears_fish(),
            practiced_today: self.practiced_today,
            craft_today: self.craft_today.clone(),
            seconds_today: self.seconds_today,
            skills: self.skills.clone(),
            openness_invent: self.nature.openness_invent,
            conscientiousness_practice: self.nature.conscientiousness_practice,
            work_per_mille: self.nature.work_per_mille,
        }
    }

    pub fn apply_skill_state(&mut self, ss: SkillState) {
        self.experience = ss.experience;
        self.fade_remainder = ss.fade_remainder;
        self.gain_remainder = ss.gain_remainder;
        self.practiced_today = ss.practiced_today;
        self.craft_today = ss.craft_today;
        self.seconds_today = ss.seconds_today;
        self.skills = ss.skills;
    }

    /// Counts `minutes` of the kind of work in `slot` of their experience.
    pub(crate) fn has_worked(&mut self, slot: usize, minutes: i64) {
        *self.seconds_today.of_mut(slot) += minutes * 60;
        *self.seconds_worked.of_mut(slot) += minutes * 60;
    }

    /// Whether they are at work on a house, which takes an axe.
    pub(crate) fn wants_an_axe(&self) -> bool {
        matches!(
            self.job,
            Some(Job::Better {
                tier: Tier::PostHouse,
                ..
            })
        )
    }

    pub fn axe_actor(&self) -> AxeActor {
        AxeActor {
            id: self.id,
            alive: self.alive,
            position: self.position,
            hearth: self.hearth,
            group_id: self.group_id,
            needs_axe: self.wants_an_axe(),
            nature: self.nature,
            experience: self.experience.clone(),
            ideas: self.ideas(),
            known: self.known(),
            proficiency: self.skills.proficiency.clone(),
            stone: crate::stones::within_reach(self),
            wood: self.wood,
            log: self.log,
            chop_remainder: self.chop_remainder,
            axe: self.axe,
            spare_axe: self.spare_axe,
            making: self.making,
            promised: self.promised,
            heard_ask: self.heard_ask,
            energy_kcal: self.energy_kcal,
            carried: self.carried.clone(),
            nearest_stone_cm: None,
            seconds_today_make: self.seconds_today.make,
            seconds_worked_make: self.seconds_worked.make,
            craft_today: self.craft_today.clone(),
            axe_totals: self.axe_totals,
        }
    }

    /// Takes back what work on an axe changed. What they learned goes through [`crate::lore`].
    pub fn apply_axe_actor(&mut self, actor: AxeActor) {
        self.experience = actor.experience;
        self.skills.proficiency = actor.proficiency;
        crate::stones::after_axe_work(self, actor.stone);
        self.wood = actor.wood;
        self.log = actor.log;
        self.chop_remainder = actor.chop_remainder;
        self.axe = actor.axe;
        self.spare_axe = actor.spare_axe;
        self.making = actor.making;
        self.promised = actor.promised;
        self.heard_ask = actor.heard_ask;
        self.energy_kcal = actor.energy_kcal;
        self.carried = actor.carried;
        self.seconds_today.make = actor.seconds_today_make;
        self.seconds_worked.make = actor.seconds_worked_make;
        self.craft_today = actor.craft_today;
        self.axe_totals = actor.axe_totals;
    }

    pub fn trader_state(&self) -> TraderState {
        TraderState {
            id: self.id,
            alive: self.alive,
            position: self.position,
            group_id: self.group_id,
            wood: self.wood,
            wood_stock_target: self.nature.wood_stock_target,
            forage_rate: self.skills.forage_rate,
            wood_rate: self.skills.wood_rate,
            reserve_max_kcal: self.nature.reserve_max_kcal,
            energy_kcal: self.energy_kcal,
            carried: self.carried.clone(),
            seller_share_input: self.nature.seller_share_input,
            heard_terms: self.heard_terms,
            swap_totals: self.swap_totals,
        }
    }

    pub fn tie_person(&self) -> TiePerson {
        TiePerson {
            id: self.id,
            alive: self.alive,
            sex: self.nature.sex,
            birth_minute: self.birth_minute,
            partner_id: self.partner_id,
            position: self.position,
            task: self.task.clone(),
            energy_kcal: self.energy_kcal,
            hungry: self.hungry,
            reserve_max_kcal: self.nature.reserve_max_kcal,
            satiation_kcal: self.nature.satiation_kcal,
            carried: self.carried.clone(),
            store: self.store.clone(),
            store_spare_kcal: 0,
            store_ask_kcal: 0,
            asks_strangers: false,
            feeds_asker: false,
            asker_first: false,
            regards_asker: 0,
            regarded_by_asker: 0,
            wood: self.wood,
            wood_stock_target: self.nature.wood_stock_target,
            forage_rate: self.skills.forage_rate,
            wood_rate: self.skills.wood_rate,
            give_goodwill_per_mille: self.nature.give_goodwill_per_mille,
            ties: self.ties.clone(),
        }
    }

    /// Like [`Self::tie_person`], but hands over carried food, store and ties instead of copying
    /// them. They are gone from `self` until [`Self::apply_tie_person`] puts them back.
    pub(crate) fn take_tie_person(&mut self) -> TiePerson {
        let carried = std::mem::take(&mut self.carried);
        let store = std::mem::take(&mut self.store);
        let ties = std::mem::take(&mut self.ties);
        TiePerson {
            carried,
            store,
            ties,
            ..self.tie_person()
        }
    }

    pub fn apply_tie_person(&mut self, tp: TiePerson) {
        self.partner_id = tp.partner_id;
        self.energy_kcal = tp.energy_kcal;
        self.carried = tp.carried;
        self.store = tp.store;
        self.wood = tp.wood;
        self.ties = tp.ties;
    }

    pub fn social_member(&self) -> SocialMember {
        SocialMember {
            id: self.id,
            alive: self.alive,
            position: self.position,
            hearth: self.hearth,
            group_id: self.group_id,
            joined_minute: self.joined_minute,
            wood: self.wood,
            known_flags: self.memory.known_flags.clone(),
            met_minute: self.memory.met_minute.clone(),
            met_position: self.memory.met_position.clone(),
            knowledge: Arc::clone(&self.memory.knowledge),
        }
    }

    pub fn apply_social_member(&mut self, m: SocialMember) {
        self.hearth = m.hearth;
        self.group_id = m.group_id;
        self.joined_minute = m.joined_minute;
        self.wood = m.wood;
        self.memory.known_flags = m.known_flags;
    }
}

/// Complete mutable world state of a running valley simulation.
#[derive(Debug, Clone)]
pub struct ValleyState {
    pub founder_metrics: [SexMetrics; 2],
    pub config: ValleyConfig,
    /// Immutable generated layout shared across `clone_valley` snapshots.
    pub layout: Arc<ValleyLayout>,
    /// Immutable navigation map shared across `clone_valley` snapshots.
    pub nav: Arc<NavMap>,
    /// Precomputed place ground heights (immutable per layout).
    pub place_heights: Arc<Vec<i32>>,
    /// Precomputed lowest walkable triangle holding each place (`-1` if none).
    pub place_triangles: Arc<Vec<i32>>,
    pub minute: Minute,
    pub queue: WakeQueue,
    pub routes: BTreeMap<usize, Route>,
    pub body_routes: BTreeMap<usize, BodyRoute>,
    pub route_paths: BTreeMap<usize, RoutePath>,
    /// Monotonic route ID counter so active maps stay tiny (~40 entries) with zero unbounded growth.
    pub next_route_id: usize,
    pub people_index: PeopleIndex,
    pub last_interval: Vec<ValleyEvent>,
    pub water_withdrawals: BTreeMap<i32, i64>,
    pub fish: Vec<FishStock>,
    pub fish_kcal: i64,
    pub hares: Hares,
    pub deer: Deers,
    pub ducks: Ducks,
    pub traps: Traps,
    /// Baskets, nets and nooses in the water.
    pub sets: crate::nets::WaterSets,
    /// Deer that people killed, where they fell.
    pub carcasses: Carcasses,
    /// People who died, in that order, and their graves.
    pub dead: Vec<crate::burial::Dead>,
    /// Stones that nobody has any more, where people lived or died.
    pub left_stones: Vec<crate::stones::LeftStones>,
    /// Spears and arrows, and what they were thrown or shot at.
    pub arms: crate::weapons::Arms,
    /// Hides, bone, sinew and skins that went into clothes.
    pub clothes_used: crate::clothes::Used,
    /// What is being told at the fires.
    pub talks: Vec<crate::evenings::Talk>,
    /// The ground round each fire that people live by, or lived by.
    pub grounds: Vec<crate::camp_care::CampGround>,
    pub stocks: PlaceStocks,
    pub foragers: Vec<Forager>,
    pub groups: Vec<Group>,
    pub huts: Vec<Hut>,
    pub totals: ValleyTotals,
    pub harvest: Harvest,
    /// When false, skips retaining `last_interval` (daily summaries/totals remain exact).
    pub record_events: bool,
    pub days: Vec<DaySummary>,
    pub today: DaySummary,
    /// The weather, and the snow and ice it has left.
    pub sky: crate::weather::Sky,
    /// How cold the last nights were.
    pub nights: crate::heat::Nights,
    /// `config` with what a night costs a sleeper by how cold the last ones were. People weigh
    /// roofs, beds and firewood by these.
    pub felt: ValleyConfig,
}

impl ValleyState {
    pub(crate) fn presences(&self) -> Vec<PersonPresence<'_>> {
        self.foragers
            .iter()
            .map(|p| PersonPresence {
                id: p.id,
                alive: p.alive,
                position: p.position,
                task: p.task.as_ref(),
                water_deficit_ml: p.water_deficit_ml,
                urgent_thirst_ml: p.nature.thirst_thresholds.urgent,
            })
            .collect()
    }

    /// Who else has a store `id` eats from: that of their household, their partner's and, while
    /// they are too young to provide for themselves, their parents' or that of whoever took them in,
    /// all in the same camp.
    pub(crate) fn store_sharers(&self, id: usize) -> Vec<usize> {
        let p = &self.foragers[id];
        let young = p.nature.work_per_mille.0 < 1_000;
        let parents = [p.mother_id, p.father_id].into_iter().filter(|_| young);
        let mut out: Vec<usize> = Vec::new();
        out.extend(Some(p.household).filter(|&home| home != id));
        for oid in [p.partner_id, p.raised_by]
            .into_iter()
            .chain(parents)
            .flatten()
        {
            let o = &self.foragers[oid];
            let same_camp =
                o.hearth == p.hearth || (p.group_id.is_some() && o.group_id == p.group_id);
            if o.alive && same_camp && o.household != p.household && !out.contains(&o.household) {
                out.push(o.household);
            }
        }
        out
    }

    /// The children `id` feeds: those at home with them who eat solid food and cannot yet provide
    /// for themselves, and the orphans they took in.
    pub fn provided_children(&self, id: usize, minute: Minute) -> Vec<usize> {
        let p = &self.foragers[id];
        if !p.alive || p.nature.work_per_mille.0 < 1_000 {
            return Vec::new();
        }
        self.foragers
            .iter()
            .filter(|c| {
                if !c.alive
                    || c.nature.work_per_mille.0 >= 1_000
                    || milk_only(&self.config, c, minute)
                {
                    return false;
                }
                let parents = [c.mother_id, c.father_id].into_iter().flatten();
                if parents.clone().any(|pid| self.foragers[pid].alive) {
                    return parents.clone().any(|pid| pid == id) && p.hearth == c.hearth;
                }
                c.raised_by == Some(id)
            })
            .map(|c| c.id)
            .collect()
    }

    /// Food `id` sets out to bring the children they feed, and whether those come first. A child
    /// who is getting by is expected to find part of their own food; a hungry one is not finding
    /// it, so they need the whole day's and up to as much again to recover. They come first while
    /// one of them is hungrier than `id` and less than that is stored at home, unless `id` is starving
    /// too.
    pub fn family_need(&self, id: usize, minute: Minute) -> (i64, bool) {
        self.family_need_with_shared(id, minute, self.shared_store_kcal(id))
    }

    pub(crate) fn family_need_with_shared(
        &self,
        id: usize,
        minute: Minute,
        shared_store: i64,
    ) -> (i64, bool) {
        let p = &self.foragers[id];
        if !p.alive || p.nature.work_per_mille.0 < 1_000 {
            return (0, false);
        }
        let p_share =
            i64::from(p.energy_kcal.0) * 1_000 / i64::from(p.nature.reserve_max_kcal.0).max(1);
        let (mut food, mut first) = (0i64, false);
        for c in &self.foragers {
            if !c.alive || c.nature.work_per_mille.0 >= 1_000 || milk_only(&self.config, c, minute)
            {
                continue;
            }
            let mother_alive = c.mother_id.is_some_and(|pid| self.foragers[pid].alive);
            let father_alive = c.father_id.is_some_and(|pid| self.foragers[pid].alive);
            let feeds = if mother_alive || father_alive {
                (c.mother_id == Some(id) || c.father_id == Some(id)) && p.hearth == c.hearth
            } else {
                c.raised_by == Some(id)
            };
            if !feeds {
                continue;
            }
            let age = age_milli(&self.config, c.birth_minute, minute);
            let need = i64::from(day_need(&self.config, c.nature.weight_kg, age).0);
            if c.hungry {
                let lack = i64::from(c.nature.satiation_kcal.0)
                    - i64::from(c.energy_kcal.0)
                    - carried_kcal(&c.carried);
                food += need + lack.clamp(0, need);
                let c_share = i64::from(c.energy_kcal.0) * 1_000
                    / i64::from(c.nature.reserve_max_kcal.0).max(1);
                first |= c_share < p_share;
            } else {
                food += need * i64::from(1_000 - c.nature.work_per_mille.0) / 1_000;
            }
        }
        // Food waiting at home is there for the child to eat.
        let home = store_kcal(&p.store) + shared_store;
        let first = first && home < food && p.hunger_per_mille(&self.config) < 1_000;
        (food, first)
    }

    /// Whether `child`, able to walk, stays beside whoever carries them while their home moves. Great
    /// thirst sends them to look for water themselves.
    fn waits_for_carrier(&self, child: &Forager) -> bool {
        let talk = i64::from(self.config.talk_radius_cm.0);
        child.on_the_move
            && is_carried(&self.config, child)
            && child.water_deficit_ml < child.nature.thirst_thresholds.urgent
            && carrier_of(&self.config, &self.foragers, child).is_some_and(|o| {
                let carrier = &self.foragers[o];
                carrier.on_the_move
                    && distance_sq(carrier.position, child.position) <= (talk * talk) as u64
            })
    }

    /// A motherless child whom `id` carries, or would take in, and must see to: one left somewhere
    /// out of reach to fetch (`false`), or one within reach who needs water (`true`). A living mother
    /// keeps her children by her and gives them milk. Whoever has their arms too full to lift the one
    /// they fetch brings the others home first.
    fn child_errand(&self, id: usize, minute: Minute) -> Option<(PointCm, bool)> {
        let person = &self.foragers[id];
        let talk = i64::from(self.config.talk_radius_cm.0);
        self.foragers
            .iter()
            .filter(|c| {
                c.alive
                    && !can_walk(&self.config, c)
                    && c.mother_id.is_none_or(|m| !self.foragers[m].alive)
                    && c.nature.weight_kg.0 <= person.nature.load_capacity_kg.0
                    && (carrier_of(&self.config, &self.foragers, c) == Some(id)
                        || crate::orphans::fetches(self, id, c, minute))
            })
            .find_map(|c| {
                let near = distance_sq(c.position, person.position) <= (talk * talk) as u64;
                // Water is no use to a baby that lives on milk.
                let drinks = c.task.as_ref().is_some_and(|t| t.dipped.is_some());
                let thirsty = c.thirsty && !drinks && !milk_only(&self.config, c, minute);
                let wanted = thirsty || (!near && c.position != person.hearth);
                let kg = person.child_kg.0 + c.nature.weight_kg.0;
                let full = !near && kg > person.nature.load_capacity_kg.0;
                let at = if full && person.position != person.hearth {
                    person.hearth
                } else {
                    c.position
                };
                wanted.then_some((at, near))
            })
    }

    /// Food in the stores of [`Self::store_sharers`] without heap allocation.
    pub(crate) fn shared_store_kcal(&self, id: usize) -> i64 {
        let p = &self.foragers[id];
        let young = p.nature.work_per_mille.0 < 1_000;
        let mother = if young { p.mother_id } else { None };
        let father = if young { p.father_id } else { None };
        let mut seen = [usize::MAX; 5];
        let mut len = 0usize;
        let mut total = 0i64;
        if p.household != id {
            seen[len] = p.household;
            len += 1;
            total += store_kcal(&self.foragers[p.household].store);
        }
        for oid in [p.partner_id, p.raised_by, mother, father]
            .into_iter()
            .flatten()
        {
            let o = &self.foragers[oid];
            let same_camp =
                o.hearth == p.hearth || (p.group_id.is_some() && o.group_id == p.group_id);
            if o.alive
                && same_camp
                && o.household != p.household
                && !seen[..len].contains(&o.household)
            {
                seen[len] = o.household;
                len += 1;
                total += store_kcal(&self.foragers[o.household].store);
            }
        }
        total
    }

    /// What `id` could hand `asker` from their store: what it holds beyond `store_keep_days` of
    /// their household's food, and only while they are at their hearth. For a child they keep back
    /// less, the hungrier it is than the worst off of the household.
    pub(crate) fn spare_store_kcal(&self, id: usize, asker: usize) -> i64 {
        let p = &self.foragers[id];
        if !p.alive || p.position != p.hearth || p.store.is_empty() {
            return 0;
        }
        let child = &self.foragers[asker];
        let hungrier = if child.nature.work_per_mille.0 < 1_000 {
            let own = crate::household::members(self, id).map(|m| m.id);
            let own = crate::asking::hunger_of(self, own);
            (child.hunger_per_mille(&self.config) - own).clamp(0, 1_000)
        } else {
            0
        };
        let day = crate::household::day_need_kcal(self, id);
        let kept = day * i64::from(self.config.store_keep_days) * (1_000 - hungrier) / 1_000;
        (store_kcal(&p.store) - kept).max(0)
    }

    /// Whether `id` is at home under a roof.
    pub(crate) fn sheltered_at(&self, id: usize) -> bool {
        at_hearth(&self.foragers[id]) && hut_over(self, id).is_some()
    }

    pub(crate) fn axe_world_totals(&self) -> AxeWorldTotals {
        AxeWorldTotals {
            stones_worked: self.totals.stones_worked,
            axe_wood: self.totals.axe_wood,
            axes_made: self.totals.axes_made,
            axes_worn_out: self.totals.axes_worn_out,
            logs_cut: self.totals.logs_cut,
            fellen_wood: self.totals.fellen_wood,
            axe_sales: self.totals.axe_sales,
            axe_sales_kcal: self.totals.axe_sales_kcal,
        }
    }

    pub(crate) fn apply_axe_world_totals(&mut self, wt: AxeWorldTotals) {
        self.totals.stones_worked = wt.stones_worked;
        self.totals.axe_wood = wt.axe_wood;
        self.totals.axes_made = wt.axes_made;
        self.totals.axes_worn_out = wt.axes_worn_out;
        self.totals.logs_cut = wt.logs_cut;
        self.totals.fellen_wood = wt.fellen_wood;
        self.totals.axe_sales = wt.axe_sales;
        self.totals.axe_sales_kcal = wt.axe_sales_kcal;
    }

    pub(crate) fn axe_book(&self) -> AxeBook {
        let mut attempts = [0i64; 3];
        let mut breaks = [0i64; 3];
        for (i, a) in attempts.iter_mut().enumerate() {
            *a = self
                .today
                .attempts_by_technique
                .get(i)
                .copied()
                .unwrap_or(0);
        }
        for (i, b) in breaks.iter_mut().enumerate() {
            *b = self.today.breaks_by_technique.get(i).copied().unwrap_or(0);
        }
        AxeBook {
            world: self.axe_world_totals(),
            day: AxeDayTotals {
                attempts_by_technique: attempts,
                breaks_by_technique: breaks,
            },
        }
    }

    pub(crate) fn apply_axe_book(&mut self, book: AxeBook) {
        self.apply_axe_world_totals(book.world);
        for (i, slot) in self.today.attempts_by_technique.iter_mut().enumerate() {
            if i < 3 {
                *slot = book.day.attempts_by_technique[i];
            }
        }
        for (i, slot) in self.today.breaks_by_technique.iter_mut().enumerate() {
            if i < 3 {
                *slot = book.day.breaks_by_technique[i];
            }
        }
    }

    pub(crate) fn tie_people(&self) -> Vec<TiePerson> {
        self.foragers.iter().map(Forager::tie_person).collect()
    }

    pub(crate) fn apply_tie_people(&mut self, people: Vec<TiePerson>) {
        for (p, tp) in self.foragers.iter_mut().zip(people) {
            p.apply_tie_person(tp);
        }
    }

    pub(crate) fn tie_day_totals(&self) -> TieDayTotals {
        TieDayTotals {
            refusals_made_by_id: self.today.refusals_made_by_id.clone(),
            refusals_met_by_id: self.today.refusals_met_by_id.clone(),
            gift_kcal_given_by_id: self.today.gift_kcal_given_by_id.clone(),
            gift_kcal_received_by_id: self.today.gift_kcal_received_by_id.clone(),
            gift_wood_given_by_id: self.today.gift_wood_given_by_id.clone(),
            gift_wood_received_by_id: self.today.gift_wood_received_by_id.clone(),
            pairings: self.today.pairings,
            eaten: self.today.eaten,
        }
    }

    /// Like [`Self::tie_day_totals`], but hands the counts over until
    /// [`Self::apply_tie_day_totals`] puts them back.
    pub(crate) fn take_tie_day_totals(&mut self) -> TieDayTotals {
        let today = &mut self.today;
        TieDayTotals {
            refusals_made_by_id: std::mem::take(&mut today.refusals_made_by_id),
            refusals_met_by_id: std::mem::take(&mut today.refusals_met_by_id),
            gift_kcal_given_by_id: std::mem::take(&mut today.gift_kcal_given_by_id),
            gift_kcal_received_by_id: std::mem::take(&mut today.gift_kcal_received_by_id),
            gift_wood_given_by_id: std::mem::take(&mut today.gift_wood_given_by_id),
            gift_wood_received_by_id: std::mem::take(&mut today.gift_wood_received_by_id),
            pairings: today.pairings,
            eaten: today.eaten,
        }
    }

    pub(crate) fn apply_tie_day_totals(&mut self, td: TieDayTotals) {
        self.today.refusals_made_by_id = td.refusals_made_by_id;
        self.today.refusals_met_by_id = td.refusals_met_by_id;
        self.today.gift_kcal_given_by_id = td.gift_kcal_given_by_id;
        self.today.gift_kcal_received_by_id = td.gift_kcal_received_by_id;
        self.today.gift_wood_given_by_id = td.gift_wood_given_by_id;
        self.today.gift_wood_received_by_id = td.gift_wood_received_by_id;
        self.today.pairings = td.pairings;
        self.today.eaten = td.eaten;
    }

    pub(crate) fn social_members(&self) -> Vec<SocialMember> {
        self.foragers.iter().map(Forager::social_member).collect()
    }

    pub(crate) fn apply_social_members(&mut self, members: Vec<SocialMember>) {
        for (p, m) in self.foragers.iter_mut().zip(members) {
            p.apply_social_member(m);
        }
    }

    /// Builds a read-only [`ForagerView`] strictly scoped to what person `id` knows, feels, and
    /// observes at `minute`. Enforces Principle #2 so `decide_task` never touches `&ValleyState`.
    pub fn local_view_of(&self, id: usize, minute: Minute) -> ForagerView<'_> {
        let person = &self.foragers[id];
        let household = crate::household::view_summary(self, id, minute);
        let shared_store = self.shared_store_kcal(id);
        let (family_kcal, children_first) = self.family_need_with_shared(id, minute, shared_store);
        let firelight = crate::kin::fire_warms(&self.foragers, &self.groups, person);
        let mess = mess_seen(self, id);
        let known_flags: Vec<(usize, PointCm)> = person
            .memory
            .known_flags
            .iter()
            .filter_map(|&gid| {
                let g = self.groups.get(gid)?;
                (g.dissolved_minute.is_none() && person.group_id != Some(gid))
                    .then_some((g.id, g.flag))
            })
            .collect();
        let seen_company: Vec<(usize, PointCm)> = if person.group_id.is_none() {
            person
                .memory
                .met_position
                .iter()
                .enumerate()
                .filter_map(|(oid, opt_pt)| {
                    let pt = (*opt_pt)?;
                    if person.memory.seen_minute.get(oid).copied() == Some(minute.0)
                        && self.foragers.get(oid).is_some_and(|o| o.alive)
                    {
                        Some((oid, pt))
                    } else {
                        None
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

        let company_comes = seen_company.iter().any(|&(oid, _)| {
            let task = self.foragers[oid].task.as_ref();
            task.filter(|t| t.reason == ActionReason::SeekingCompany)
                .and_then(|t| self.routes.get(&t.route_id?)?.segments.last())
                .is_some_and(|end| {
                    let end = PointCm::new(Cm(end.x1), Cm(end.y1));
                    distance(end, person.position).0 <= self.config.talk_radius_cm.0
                })
        });

        ForagerView::new(
            &self.config,
            minute,
            person,
            &self.nav,
            &self.layout.places,
            &self.place_heights,
            household.winter_target,
            family_kcal,
            can_walk(&self.config, person) && !self.waits_for_carrier(person),
            milk_only(&self.config, person, minute),
            seen_company,
            known_flags,
        )
        .with_place_triangles(&self.place_triangles)
        .with_shared_store(shared_store)
        .with_household(
            household.day_need_kcal,
            household.wood_target,
            household.others_build,
        )
        .with_partner(crate::couples::partner_seen(self, id, minute))
        .with_children_first(children_first)
        .with_firelight(firelight)
        .with_child_errand(self.child_errand(id, minute))
        .with_home_fire(home_fire(self, id, minute))
        .with_bedding(bedding_of(self, id))
        .with_mess(mess)
        .with_care(crate::camp_care::care_seen(self, id, &mess, minute))
        .with_company_coming(company_comes)
        .with_water(crate::vessels::water_at_home(self, id, minute))
        .with_traps(own_traps(self, id, minute))
        .with_sets(crate::nets::own_sets(self, id, minute))
        .with_skin_work(skin_work(self, id, firelight))
        .with_clothes_work(crate::clothes::clothes_work(self, id, firelight))
        .with_roof(roof_of(self, id, minute))
        .with_wear(mend_of(self, id, minute), old_shelter(self, id))
        .with_the_dead(duty_of(self, id, minute), mourns(self, id, minute))
        .with_hunt(crate::hunting::hunt_seen(self, id, minute))
        .with_feel(crate::warming::feel_of(self, id, minute))
        .with_evening(crate::evenings::evening_of(self, id, minute))
        .with_tempting(crate::swimming::tempting(self, id, minute))
        .with_rain(
            crate::staying_dry::refuge_of(self, id, minute),
            crate::damp::bring_in(self, id),
        )
        .with_hearsay(crate::tales::Hearsay::of(&self.config, person))
        .with_help_near(crate::asking::help_near(self, id, minute))
        .with_left_stones(crate::stones::left_in_sight(self, id))
    }

    /// Updates `self.people_index.person_chunk` in place without allocating a `presences` `Vec`.
    pub fn locate_people_in_place(&mut self, minute: Minute) {
        let nav = &self.nav;
        let routes = &self.route_paths;
        let foragers = &self.foragers;
        let index = &mut self.people_index;
        crate::perception::locate_people_iter_map(
            index,
            nav,
            foragers.iter().map(|p| PersonPresence {
                id: p.id,
                alive: p.alive,
                position: p.position,
                task: p.task.as_ref(),
                water_deficit_ml: p.water_deficit_ml,
                urgent_thirst_ml: p.nature.thirst_thresholds.urgent,
            }),
            routes,
            minute,
        );
    }

    /// Releases heavy shoreline clip geometry retained only for initial map rendering.
    pub fn release_shore_geometry(&mut self) {
        Arc::make_mut(&mut self.layout).terrain.water.shore = None;
    }

    /// Releases full terrain and shoreline geometry after renderer backgrounds have been baked.
    pub fn release_render_geometry(&mut self) {
        Arc::make_mut(&mut self.layout).terrain = crate::terrain::Terrain::empty();
    }

    /// Ensures the person's chunk occupancy index matches their current positions at `minute`.
    pub fn reindex_people(&mut self, minute: Minute) {
        self.locate_people_in_place(minute);
    }
}

fn sum_slice(values: &[i32], from: usize, to: usize) -> i64 {
    values[from..to].iter().map(|&v| i64::from(v)).sum()
}

fn food_stocks(stocks: &PlaceStocks, places: &PlaceTable) -> (i64, i64) {
    let of = |kind: PlaceKind| -> i64 {
        let held = places.kind.iter().zip(&stocks.food_stock);
        held.filter(|&(&k, _)| k == kind)
            .map(|(_, &kcal)| i64::from(kcal))
            .sum()
    };
    (of(PlaceKind::BerryThicket), of(PlaceKind::HazelThicket))
}

fn places_known(person: &Forager) -> i64 {
    person.memory.known_places.iter().sum()
}

fn group_counts(foragers: &[Forager], groups: &[Group]) -> (i64, i64) {
    let standing = groups
        .iter()
        .filter(|g| g.dissolved_minute.is_none())
        .count() as i64;
    let loners = foragers
        .iter()
        .filter(|f| f.alive && f.group_id.is_none())
        .count() as i64;
    (standing, loners)
}

fn huts_whole_now(huts: &[Hut]) -> i64 {
    huts.iter().filter(|hut| hut.sleeps > 0).count() as i64
}

#[allow(clippy::too_many_arguments)]
fn empty_day(
    day: i64,
    config: &ValleyConfig,
    layout: &ValleyLayout,
    foragers: &[Forager],
    stocks: &PlaceStocks,
    fish_kcal: i64,
    groups: &[Group],
    huts: &[Hut],
) -> DaySummary {
    let n = foragers.len();
    let (bush_stock_kcal, hazel_stock_kcal) = food_stocks(stocks, &layout.places);
    let (groups_standing, loners) = group_counts(foragers, groups);
    let seen: Vec<i64> = foragers.iter().map(places_known).collect();
    DaySummary {
        day,
        births: 0,
        pairings: 0,
        conceptions: 0,
        illness_deaths: 0,
        nursed_kcal: 0,
        pregnancy_kcal: 0,
        carried_minutes: 0,
        living_by_age: [0; 4],
        pregnant: 0,
        paired: 0,
        wake_ups_by_id: vec![0; n],
        drinking_ml_by_id: vec![0; n],
        water_loss_ml_by_id: vec![0; n],
        max_deficit_ml_by_id: foragers
            .iter()
            .map(|p| i64::from(p.water_deficit_ml.0))
            .collect(),
        end_deficit_ml_by_id: foragers
            .iter()
            .map(|p| i64::from(p.water_deficit_ml.0))
            .collect(),
        thirsty_seconds_by_id: vec![0; n],
        seeking_water_seconds_by_id: vec![0; n],
        drinking_seconds_by_id: vec![0; n],
        dehydration_deaths: 0,
        starvation_deaths: 0,
        cold_deaths: 0,
        weather: crate::weather::DayWeather::default(),
        fish_catch_by_body: BTreeMap::new(),
        seconds: DaySeconds::default(),
        gathered_kcal: 0,
        spent_kcal: 0,
        alive: foragers.iter().filter(|f| f.alive).count() as i64,
        deaths: 0,
        bush_stock_kcal,
        hazel_stock_kcal,
        fish_kcal,
        gathered_berries_kcal: 0,
        gathered_nuts_kcal: 0,
        gathered_fish_kcal: 0,
        gathered_hare_kcal: 0,
        gathered_venison_kcal: 0,
        gathered_roots_kcal: 0,
        gathered_acorns_kcal: 0,
        gathered_mushrooms_kcal: 0,
        gathered_ducks_kcal: 0,
        gathered_eggs_kcal: 0,
        cooked_kcal: 0,
        dried_kcal: 0,
        wood_stock: sum_slice(&stocks.wood_stock, 0, stocks.wood_stock.len()),
        end_energy_kcal: foragers
            .iter()
            .map(|p| i64::from(p.energy_kcal.0))
            .collect(),
        spoiled_kcal: 0,
        carried_kcal: foragers.iter().map(|p| carried_kcal(&p.carried)).sum(),
        gathered_wood: 0,
        burned_wood: 0,
        sleep_minutes: 0,
        cold_sleep_minutes: 0,
        swaps: 0,
        quotes: 0,
        swapped_wood: 0,
        swapped_kcal: 0,
        forage_rates: foragers.iter().map(|p| p.skills.forage_rate).collect(),
        wood_rates: foragers.iter().map(|p| p.skills.wood_rate).collect(),
        forage_seconds_by_id: vec![0; n],
        gather_seconds_by_id: vec![0; n],
        walk_seconds_by_id: vec![0; n],
        gathered_wood_by_id: vec![0; n],
        climbed_cm_by_id: vec![0; n],
        walk_kcal_by_id: vec![0; n],
        groups_standing,
        loners,
        foundings: 0,
        joinings: 0,
        dissolutions: 0,
        places_seen_by_id: seen.clone(),
        loaded_walk_seconds_by_id: vec![0; n],
        sites_known_by_id: seen,
        sites_checked_by_id: vec![0; n],
        fire_given_by_id: vec![0; n],
        ties_by_id: vec![0; n],
        companions_by_id: vec![0; n],
        gift_kcal_given_by_id: vec![0; n],
        gift_kcal_received_by_id: vec![0; n],
        gift_wood_given_by_id: vec![0; n],
        gift_wood_received_by_id: vec![0; n],
        refusals_made_by_id: vec![0; n],
        refusals_met_by_id: vec![0; n],
        campfire_burned_wood: 0,
        fire_lit_hours: 0,
        store_kcal_by_id: foragers.iter().map(|p| store_kcal(&p.store)).collect(),
        store_target_by_id: vec![0; n],
        crop_berries_kcal: 0,
        crop_nuts_kcal: 0,
        lost_berries_kcal: 0,
        lost_nuts_kcal: 0,
        overflow_berries_kcal: 0,
        overflow_nuts_kcal: 0,
        fish_grown_kcal: 0,
        stored_kcal: foragers.iter().map(|p| store_kcal(&p.store)).sum(),
        store_spoiled_kcal: 0,
        eaten: EatenTotals::default(),
        fire_dark_hours: 0,
        logs_cut: 0,
        axes_made: 0,
        axes_made_for_sale: 0,
        axes_sold: 0,
        axes_worn_out: 0,
        member_minutes: 0,
        hut_whole_minutes: 0,
        hut_sleep_minutes: 0,
        huts_whole: huts_whole_now(huts),
        cut_seconds_by_id: vec![0; n],
        make_seconds_by_id: vec![0; n],
        logs_cut_by_id: vec![0; n],
        axes_made_by_id: vec![0; n],
        axes_sold_by_id: vec![0; n],
        axes_bought_by_id: vec![0; n],
        craft_by_id: foragers.iter().map(|p| p.skills.craft_skill).collect(),
        ideas_by_id: foragers.iter().map(|p| p.ideas()).collect(),
        known_by_id: foragers.iter().map(|p| p.known()).collect(),
        practiced_by_id: vec![0; n],
        attempts_by_technique: vec![0; config.axe_techniques.len()],
        breaks_by_technique: vec![0; config.axe_techniques.len()],
        axes_made_by_technique: vec![0; config.axe_techniques.len()],
    }
}

/// Measures the portion of person `id`'s active task falling within `state.today`.
pub fn measure_task(state: &mut ValleyState, id: usize, minute: Minute) {
    let Some(task) = state.foragers[id].task.as_ref() else {
        return;
    };
    let from = task
        .start_minute
        .max(Minute(state.today.day * MINUTES_PER_DAY));
    let to = minute.min(task.end_minute);
    if to <= from {
        return;
    }
    let before = energy_at_map(task, from, Some(&state.body_routes));
    let after = energy_at_map(task, to, Some(&state.body_routes));
    let wet_before = water_at_map(task, from, Some(&state.body_routes));
    let wet_after = water_at_map(task, to, Some(&state.body_routes));
    let spent = i64::from(before.kcal.0.max(0)) - i64::from(after.kcal.0.max(0));
    let minutes = to.0 - from.0;
    let seconds = minutes * 60;
    state.today.spent_kcal += spent;
    state.today.water_loss_ml_by_id[id] += i64::from(wet_after.loss.0 - wet_before.loss.0);
    state.today.drinking_ml_by_id[id] += i64::from(wet_after.drink.0 - wet_before.drink.0);
    state.today.max_deficit_ml_by_id[id] = state.today.max_deficit_ml_by_id[id]
        .max(i64::from(wet_before.ml.0))
        .max(i64::from(wet_after.ml.0));

    match task.kind {
        TaskKind::Pick | TaskKind::Nuts | TaskKind::Fish | TaskKind::Store => {
            state.today.seconds.forage += seconds;
            state.today.forage_seconds_by_id[id] += seconds;
        }
        TaskKind::Drink
        | TaskKind::EatStore
        | TaskKind::Carried
        | TaskKind::Rest
        | TaskKind::Swim => {
            state.today.seconds.rest += seconds;
        }
        TaskKind::Walk => {
            state.today.seconds.walk += seconds;
            state.today.walk_seconds_by_id[id] += seconds;
            state.today.walk_kcal_by_id[id] += spent;
        }
        TaskKind::Gather => {
            state.today.seconds.gather += seconds;
            state.today.gather_seconds_by_id[id] += seconds;
        }
        TaskKind::Cut => {
            state.today.seconds.cut += seconds;
            state.today.cut_seconds_by_id[id] += seconds;
        }
        TaskKind::Make => {
            state.today.seconds.make += seconds;
            state.today.make_seconds_by_id[id] += seconds;
        }
        TaskKind::Cook
        | TaskKind::Hang
        | TaskKind::Build
        | TaskKind::Leaves
        | TaskKind::Lay
        | TaskKind::Tidy
        | TaskKind::Trap
        | TaskKind::Tend
        | TaskKind::Fill
        | TaskKind::Skins
        | TaskKind::Knap
        | TaskKind::Strip
        | TaskKind::Twist
        | TaskKind::Leach
        | TaskKind::Shape
        | TaskKind::Wait
        | TaskKind::Throw
        | TaskKind::Butcher => {
            state.today.seconds.chores += seconds;
        }
        TaskKind::Sleep => {
            state.today.seconds.sleep += seconds;
        }
    }
    if task.group_id.is_some() {
        state.today.member_minutes += minutes;
    }
    if task.whole_hut == Some(true) {
        state.today.hut_whole_minutes += minutes;
    }
    if matches!(
        task.reason,
        ActionReason::SeekingWater | ActionReason::FetchingWater
    ) {
        state.today.seeking_water_seconds_by_id[id] += seconds;
    }
    if task.kind == TaskKind::Drink {
        state.today.drinking_seconds_by_id[id] += seconds;
    }
    if task.kind == TaskKind::Sleep {
        state.today.sleep_minutes += minutes;
        let mut cursor = from.0;
        let mut warmth = task.warmth;
        let mut add = |until: i64, current: Warmth| {
            if current == Warmth::Cold {
                state.today.cold_sleep_minutes += until - cursor;
            }
            if matches!(current, Warmth::Hut | Warmth::FireAndHut) {
                state.today.hut_sleep_minutes += until - cursor;
            }
            cursor = until;
        };
        for change in &task.rate_changes {
            if change.minute <= from {
                warmth = change.warmth;
                continue;
            }
            if change.minute >= to {
                break;
            }
            add(change.minute.0, warmth);
            warmth = change.warmth;
        }
        add(to.0, warmth);
    }
}

/// Creates a validated valley at minute 0, discarding heavy shoreline clip geometry used only for rendering.
pub fn create_valley(config: ValleyConfig) -> Result<ValleyState, LayoutError> {
    create_valley_with_shore(config, false)
}

/// Creates a validated valley at minute 0, optionally retaining `layout.terrain.water.shore` for renderers.
pub fn create_valley_with_shore(
    config: ValleyConfig,
    retain_shore: bool,
) -> Result<ValleyState, LayoutError> {
    let land = Land::new(&config)?;
    settle_valley(config, land, retain_shore)
}

/// A generated land with nobody on it, for starting several valleys without building it again.
#[derive(Clone)]
pub struct Land {
    config: ValleyConfig,
    /// Without its terrain, which is kept beside it so that a copy of the land stays small.
    layout: ValleyLayout,
    terrain: Arc<Terrain>,
    nav: Arc<NavMap>,
    place_heights: Arc<Vec<i32>>,
    place_triangles: Arc<Vec<i32>>,
}

impl Land {
    pub fn new(config: &ValleyConfig) -> Result<Self, LayoutError> {
        config
            .validate()
            .map_err(|errs| LayoutError(errs.join("; ")))?;
        let mut layout = generate_land(config)?;
        let nav = nav_from_layout_take(config, &mut layout);
        let place_heights = build_place_heights(&nav, &layout.places);
        let place_triangles: Vec<i32> = (0..layout.places.count)
            .map(|id| {
                crate::routes::walkable_triangle(
                    &nav.mesh,
                    None,
                    crate::units::PointCm::new(
                        crate::units::Cm(layout.places.x[id]),
                        crate::units::Cm(layout.places.y[id]),
                    ),
                )
                .map_or(-1, |t| t as i32)
            })
            .collect();
        Ok(Self {
            config: Self::config_of(config),
            terrain: Arc::new(std::mem::replace(&mut layout.terrain, Terrain::empty())),
            layout,
            nav: Arc::new(nav),
            place_heights: Arc::new(place_heights),
            place_triangles: Arc::new(place_triangles),
        })
    }

    /// `config` with everything that says only who settles, and how they live, put to one value.
    /// Two configs that agree on the rest have the same land.
    pub fn config_of(config: &ValleyConfig) -> ValleyConfig {
        let usual = ValleyConfig::default();
        ValleyConfig {
            weather: usual.weather,
            founders: usual.founders,
            scattered: usual.scattered,
            days_per_year: usual.days_per_year,
            talent_rule: usual.talent_rule,
            invent_per_million_per_hour: usual.invent_per_million_per_hour,
            founder_skills: usual.founder_skills,
            skill_rules: usual.skill_rules,
            outside: usual.outside,
            ..config.clone()
        }
    }
}

/// Creates a validated valley at minute 0 on land already built for the same land settings.
pub fn create_valley_on(config: ValleyConfig, land: &Land) -> Result<ValleyState, LayoutError> {
    if Land::config_of(&config) != land.config {
        return Err(LayoutError(
            "That land was built for other settings".to_string(),
        ));
    }
    config
        .validate()
        .map_err(|errs| LayoutError(errs.join("; ")))?;
    settle_valley(config, land.clone(), false)
}

fn settle_valley(
    config: ValleyConfig,
    land: Land,
    retain_shore: bool,
) -> Result<ValleyState, LayoutError> {
    let Land {
        mut layout,
        terrain,
        nav,
        place_heights,
        place_triangles,
        ..
    } = land;
    (layout.camp, layout.hearths) = settle_land(&config, &layout, &terrain, &nav.mesh)?;

    let mut fish = Vec::with_capacity(terrain.water.bodies.len());
    let mut fish_kcal = 0i64;
    for body in &terrain.water.bodies {
        let cap = lake_capacity(&config, body.area_m2).map_err(LayoutError)?;
        fish_kcal += cap;
        fish.push(FishStock {
            body_id: body.id,
            capacity: cap,
            stock: cap,
            remainder: 0,
            grown: 0,
            caught: 0,
        });
    }
    // Running water stays open.
    let lakes: Vec<(i32, i64)> = terrain
        .water
        .bodies
        .iter()
        .filter(|body| body.kind == WaterBodyKind::Lake)
        .map(|body| (body.id, body.area_m2))
        .collect();
    if retain_shore {
        layout.terrain = Arc::unwrap_or_clone(terrain);
    }

    let births = draw_birth_minutes(&config);
    let ages: Vec<i32> = births
        .iter()
        .map(|&birth| age_milli(&config, birth, Minute::ZERO))
        .collect();
    let natures = draw_natures(&config, &ages)?;
    let talents = draw_talents(&config);
    let founder_count = config.founders.max(0) as usize;
    let mut foragers = Vec::with_capacity(founder_count);
    for id in 0..founder_count {
        let hearth = layout.hearths[id];
        let learn = learn_of(&config, talents[id].talents);
        let start = founder_experience(&config, learn, u32::from(talents[id].known));
        let axes = AXES
            .into_iter()
            .enumerate()
            .filter(|(t, _)| talents[id].known >> t & 1 == 1);
        let known = axes.fold(config.founder_skills, |set, (_, axe)| set.with(axe));
        let skills = person_skills(
            &config,
            talents[id].talents,
            start,
            known,
            Minute::ZERO,
            natures[id].work_per_mille,
        );
        let initial_energy = natures[id].initial_reserve_kcal;
        foragers.push(new_person(
            &config,
            &layout,
            &nav,
            NewPersonParams {
                id,
                count: founder_count,
                nature: natures[id],
                skills,
                hearth,
                at: hearth,
                energy_kcal: initial_energy,
                water_deficit_ml: config.initial_water_deficit_ml,
                birth_minute: births[id],
                mother_id: None,
                father_id: None,
                minute: Minute::ZERO,
            },
        ));
    }

    let mut members: Vec<SocialMember> = foragers.iter().map(Forager::social_member).collect();
    let groups = starting_groups(&config, layout.camp, &mut members);
    for (f, m) in foragers.iter_mut().zip(members) {
        f.apply_social_member(m);
        f.store_at = f.hearth;
    }

    let mut queue = WakeQueue::new();
    for p in &foragers {
        queue.schedule(crate::clock::WakeEntry::new(
            Minute::ZERO,
            WakePhase::Person,
            p.id as u32,
            WakeKind::End,
        ));
    }
    queue.schedule(crate::clock::WakeEntry::new(
        Minute(60),
        WakePhase::World,
        0,
        WakeKind::World,
    ));

    // Bushes start bare and receive the arrival day's crop, as at midnight; wood is already full.
    let harvest = harvest_of(&config, year_of(&config, Minute::ZERO));
    let mut stocks = PlaceStocks::untouched(&config, &layout.places);
    let crop = regrow_places(&config, &layout.places, &mut stocks, Minute::ZERO, None);

    let mut people_index = PeopleIndex::new(nav.chunk_cells, founder_count);
    for p in &foragers {
        let c = chunk_of(&nav, p.position);
        people_index.person_chunk[p.id] = c as i32;
        people_index.people_by_chunk[c].push(p.id);
    }

    let mut today = empty_day(
        0,
        &config,
        &layout,
        &foragers,
        &stocks,
        fish_kcal,
        &groups,
        &[],
    );
    today.crop_berries_kcal = crop.crop[0];
    today.crop_nuts_kcal = crop.crop[1];
    today.overflow_berries_kcal = crop.overflow[0];
    today.overflow_nuts_kcal = crop.overflow[1];

    let initial_kcal = sum_slice(&stocks.food_stock, 0, stocks.food_stock.len())
        + fish_kcal
        + foragers
            .iter()
            .map(|p| i64::from(p.energy_kcal.0))
            .sum::<i64>();
    let spears = crate::spear::held(&foragers);
    let sticks = crate::digging::held(&foragers);
    let initial_wood = sum_slice(&stocks.wood_stock, 0, stocks.wood_stock.len())
        + crate::spear::spear_wood(&config, &foragers)
        + crate::digging::stick_wood(&config, &foragers);
    let initial_logs = sum_slice(&stocks.log_stock, 0, stocks.log_stock.len());
    let initial_stones = sum_slice(&stocks.stone_stock, 0, stocks.stone_stock.len());

    let fm = founder_metrics(&natures);
    let hares = Hares::new(&config, HareLand::new(&config, &nav.mesh, &layout.places));
    let layout = Arc::new(layout);
    let deer = Deers::new(&config, &nav, &layout);
    let ducks = Ducks::new(&config, DuckLand::new(&config, &nav));
    let heights = [
        place_heights.iter().min().map_or(0, |&h| h),
        place_heights.iter().max().map_or(0, |&h| h),
    ];
    let sky = crate::weather::Sky::new(&config, config.seed, heights, lakes.into_iter());
    let nights = crate::heat::Nights::new(&config, &sky);
    let felt = nights.prices(&config);
    Ok(ValleyState {
        sky,
        nights,
        felt,
        founder_metrics: fm,
        config,
        layout,
        nav,
        place_heights,
        place_triangles,
        minute: Minute::ZERO,
        queue,
        routes: BTreeMap::new(),
        body_routes: BTreeMap::new(),
        route_paths: BTreeMap::new(),
        next_route_id: 0,
        people_index,
        last_interval: Vec::new(),
        water_withdrawals: BTreeMap::new(),
        fish,
        fish_kcal,
        hares,
        deer,
        ducks,
        traps: Traps::default(),
        sets: crate::nets::WaterSets::default(),
        carcasses: Carcasses::default(),
        dead: Vec::new(),
        left_stones: Vec::new(),
        arms: crate::weapons::Arms::default(),
        clothes_used: crate::clothes::Used::default(),
        talks: Vec::new(),
        grounds: Vec::new(),
        stocks,
        foragers,
        groups,
        huts: Vec::new(),
        totals: ValleyTotals {
            initial_kcal,
            initial_wood,
            initial_logs,
            initial_stones,
            spears: crate::spear::SpearTotals {
                made: spears,
                gone: 0,
            },
            digging_sticks: StickTotals {
                made: sticks,
                gone: 0,
            },
            ..ValleyTotals::default()
        },
        harvest,
        record_events: true,
        days: Vec::new(),
        today,
    })
}

/// The plant or stone a person is working at: they empty the nearest one before going to the next.
/// `None` when they are not at work on the land.
pub fn plant_at_work(state: &ValleyState, id: usize, minute: Minute) -> Option<usize> {
    let person = &state.foragers[id];
    let task = person.task.as_ref()?;
    let place = task.place_id?;
    let places = &state.layout.places;
    let kind = match task.kind {
        TaskKind::Pick | TaskKind::Nuts | TaskKind::Store => {
            return bush_at_work(state, id, minute).or_else(|| places.plants(place).next());
        }
        TaskKind::Gather | TaskKind::Cut => places.kind[place],
        _ => return None,
    };
    let stocks = &state.stocks;
    if task.kind == TaskKind::Cut {
        return stocks.tree_to_cut(&state.config, places, place, person.position);
    }
    let order = places.plants_from(place, person.position);
    if kind == PlaceKind::StoneOutcrop {
        let left = |s: &usize| !stocks.taken_stones.contains(&(*s as u32));
        // One after the other, a minute each.
        let done = (minute.0 - task.start_minute.0).max(0) as usize;
        return order.into_iter().filter(left).take(done + 1).last();
    }
    let elapsed = minute.0 - task.start_minute.0;
    let mut done = (i64::from(task.production_per_hour) * elapsed).div_euclid(60);
    let mut last = None;
    for plant in order {
        let holds = i64::from(stocks.tree(&state.config, plant).wood);
        if holds > 0 {
            last = Some(plant);
            if done < holds {
                break;
            }
            done -= holds;
        }
    }
    last.or_else(|| places.plants(place).next())
}

/// What a task takes from one plant, or the one stone it picks up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlantShare {
    pub plant: usize,
    /// What it had when the task began: kilograms of sticks or leaves, food in kcal, bark in cm,
    /// stems of nettle, or 1 stone.
    pub holds: i32,
    pub takes: i32,
}

/// Everything the task under way will have taken by its end, plant after plant in the order it is
/// taken. The engine settles a task when it ends; this lets a viewer show each stick on its way.
pub fn task_takes(state: &ValleyState, id: usize) -> Vec<PlantShare> {
    let person = &state.foragers[id];
    let Some(task) = &person.task else {
        return Vec::new();
    };
    let Some(place) = task.place_id else {
        return Vec::new();
    };
    let (config, places, stocks) = (&state.config, &state.layout.places, &state.stocks);
    let made = |left_over: i64| {
        let minutes = task.end_minute.0 - task.start_minute.0;
        (left_over + i64::from(task.production_per_hour) * minutes).div_euclid(60)
    };
    let kind = places.kind.get(place);
    let stone = kind == Some(&PlaceKind::StoneOutcrop);
    let per_tree = leaves_of_a_tree(config, task.end_minute);
    let per_clump = bracken_of_a_clump(config, task.end_minute);
    let wanted = match task.kind {
        TaskKind::Gather if stone => task.end_minute.0 - task.start_minute.0,
        TaskKind::Gather => made(person.gather_remainder).min(i64::from(
            crate::cord::stick_load(config, person).0 - person.trip_wood.0,
        )),
        TaskKind::Leaves => made(0).min(i64::from(
            leaf_load(config, &person.nature).0 - person.leaves.0,
        )),
        TaskKind::Strip => made(0),
        TaskKind::Pick | TaskKind::Nuts | TaskKind::Store => {
            return picked(state, id, task.end_minute);
        }
        _ => return Vec::new(),
    };
    let mut left = wanted.max(0);
    let mut out = Vec::new();
    for plant in places.plants_from(place, person.position) {
        if left == 0 {
            break;
        }
        let holds = match task.kind {
            TaskKind::Gather if stone => i32::from(!stocks.taken_stones.contains(&(plant as u32))),
            TaskKind::Gather => stocks.tree(config, plant).wood,
            TaskKind::Leaves if kind == Some(&PlaceKind::Bracken) => {
                stocks.bracken_left(plant, per_clump)
            }
            TaskKind::Leaves => stocks.tree(config, plant).leaves_left(per_tree),
            _ if task.reason == ActionReason::PeelingBirch => {
                crate::vessels::birch_left(state, plant)
            }
            _ => stocks.fibre_left(config, places, plant),
        };
        let takes = left.min(i64::from(holds)) as i32;
        if takes > 0 {
            left -= i64::from(takes);
            out.push(PlantShare {
                plant,
                holds,
                takes,
            });
        }
    }
    out
}

/// Deep-clones mutable state while sharing immutable layout and nav.
#[inline]
pub fn clone_valley(state: &ValleyState) -> ValleyState {
    state.clone()
}

fn record(state: &mut ValleyState, events: Vec<ValleyEvent>) {
    if state.record_events {
        state.last_interval.extend(events);
    }
}

fn finish_day(state: &mut ValleyState, minute: Minute) {
    let count = state.foragers.len();
    for id in 0..count {
        if state.foragers[id].alive {
            measure_task(state, id, minute);
        }
    }
    let (bush_stock_kcal, hazel_stock_kcal) = food_stocks(&state.stocks, &state.layout.places);
    let (groups_standing, loners) = group_counts(&state.foragers, &state.groups);
    let seen: Vec<i64> = state.foragers.iter().map(places_known).collect();
    let store_kcal_by_id: Vec<i64> = state
        .foragers
        .iter()
        .map(|p| crate::household::share_kcal(state, p.id))
        .collect();
    let store_target_by_id: Vec<i64> = state
        .foragers
        .iter()
        .map(|p| {
            if !p.alive || p.household != p.id {
                return 0;
            }
            crate::household::winter_target(state, p.id, Minute(minute.0 - 1))
        })
        .collect();

    let mut living_by_age = [0i64; 4];
    let mut pregnant = 0i64;
    let mut paired = 0i64;
    for p in &state.foragers {
        if !p.alive {
            continue;
        }
        let years = age_years(age_milli(
            &state.config,
            p.birth_minute,
            Minute(minute.0 - 1),
        ));
        let bucket = if years < 3 {
            0
        } else if years < 15 {
            1
        } else if years < 50 {
            2
        } else {
            3
        };
        living_by_age[bucket] += 1;
        if p.pregnancy.is_some() {
            pregnant += 1;
        }
        if p.partner_id.is_some() {
            paired += 1;
        }
    }

    let mut day = state.today.clone();
    day.end_energy_kcal = state
        .foragers
        .iter()
        .map(|p| match &p.task {
            Some(t) => i64::from(
                energy_at_map(t, minute, Some(&state.body_routes))
                    .kcal
                    .0
                    .max(0),
            ),
            None => i64::from(p.energy_kcal.0),
        })
        .collect();
    day.end_deficit_ml_by_id = state
        .foragers
        .iter()
        .map(|p| match &p.task {
            Some(t) => i64::from(water_at_map(t, minute, Some(&state.body_routes)).ml.0),
            None => i64::from(p.water_deficit_ml.0),
        })
        .collect();
    day.alive = state.foragers.iter().filter(|p| p.alive).count() as i64;
    day.carried_kcal = state
        .foragers
        .iter()
        .map(|p| carried_kcal(&p.carried))
        .sum();
    day.bush_stock_kcal = bush_stock_kcal;
    day.hazel_stock_kcal = hazel_stock_kcal;
    day.groups_standing = groups_standing;
    day.loners = loners;
    day.fish_kcal = state.fish_kcal;
    day.wood_stock = sum_slice(&state.stocks.wood_stock, 0, state.stocks.wood_stock.len());
    day.huts_whole = huts_whole_now(&state.huts);
    day.forage_rates = state
        .foragers
        .iter()
        .map(|p| p.skills.forage_rate)
        .collect();
    day.wood_rates = state.foragers.iter().map(|p| p.skills.wood_rate).collect();
    day.craft_by_id = state
        .foragers
        .iter()
        .map(|p| p.skills.craft_skill)
        .collect();
    day.ideas_by_id = state.foragers.iter().map(|p| p.ideas()).collect();
    day.known_by_id = state.foragers.iter().map(|p| p.known()).collect();
    day.practiced_by_id = state.foragers.iter().map(|p| p.practiced_today).collect();
    day.sites_known_by_id = seen.clone();
    day.places_seen_by_id = seen;
    day.ties_by_id = state.foragers.iter().map(|p| p.ties.len() as i64).collect();
    day.companions_by_id = state
        .foragers
        .iter()
        .map(|p| companions_on(&p.ties, minute) as i64)
        .collect();
    day.stored_kcal = store_kcal_by_id.iter().sum();
    day.store_kcal_by_id = store_kcal_by_id;
    day.store_target_by_id = store_target_by_id;
    day.living_by_age = living_by_age;
    day.pregnant = pregnant;
    day.paired = paired;
    day.pregnancy_kcal =
        pregnant * 24 * i64::from(state.config.pregnancy_kcal_per_day.0.div_euclid(24));

    state.days.push(day);
    state.today = empty_day(
        day_of(minute),
        &state.config,
        &state.layout,
        &state.foragers,
        &state.stocks,
        state.fish_kcal,
        &state.groups,
        &state.huts,
    );
}

/// Reusable simulation workspace holding shared A* search buffers, geometry caches, and
/// lightweight per-person navigation caches across frame-by-frame or day-by-day calls.
#[derive(Debug, Clone, Default)]
pub struct ValleyWorkspace {
    pub nav: SharedNavScratch,
    pub persons: Vec<KnowledgeCache>,
    pub(crate) scratch_group_flags: Vec<crate::perception::GroupFlag>,
    pub(crate) scratch_memory: Option<PersonMemory>,
}

impl ValleyWorkspace {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn for_valley(state: &ValleyState) -> Self {
        let mut ws = Self::default();
        ws.ensure_people(state.foragers.len());
        ws
    }

    #[inline]
    pub fn ensure_people(&mut self, count: usize) {
        if self.persons.len() < count {
            self.persons.resize_with(count, KnowledgeCache::default);
        }
    }
}

/// Convenience wrapper bundling a [`ValleyState`] and reusable [`ValleyWorkspace`] for frame loops.
#[derive(Debug, Clone)]
pub struct ValleyRunner {
    pub state: ValleyState,
    pub workspace: ValleyWorkspace,
}

impl ValleyRunner {
    pub fn create(config: ValleyConfig) -> Result<Self, LayoutError> {
        let state = create_valley(config)?;
        let workspace = ValleyWorkspace::for_valley(&state);
        Ok(Self { state, workspace })
    }

    pub fn from_state(state: ValleyState) -> Self {
        let workspace = ValleyWorkspace::for_valley(&state);
        Self { state, workspace }
    }

    #[inline]
    pub fn advance_to(&mut self, to_minute: Minute) {
        advance_valley_with_cache(&mut self.state, to_minute, &mut self.workspace);
    }

    #[inline]
    pub fn advance_days(&mut self, days: i64) {
        let target = Minute(self.state.minute.0 + days * MINUTES_PER_DAY);
        self.advance_to(target);
    }

    #[inline]
    pub fn digest(&self) -> ValleyDigest {
        valley_digest(&self.state)
    }

    #[inline]
    pub fn into_state(self) -> ValleyState {
        self.state
    }
}

/// Removes an active route from the sparse route maps when no living person references it anymore.
#[inline]
pub fn release_route_if_unused(state: &mut ValleyState, route_id: usize) {
    if !state.routes.contains_key(&route_id) {
        return;
    }
    let in_use = state.foragers.iter().any(|person| {
        person.task.as_ref().is_some_and(|task| {
            matches!(task.kind, TaskKind::Walk | TaskKind::Carried)
                && task.route_id == Some(route_id)
        })
    });
    if !in_use {
        state.routes.remove(&route_id);
        state.body_routes.remove(&route_id);
        state.route_paths.remove(&route_id);
    }
}

/// Removes every route no longer referenced by any active walk or ride.
/// Route IDs remain strictly monotonic via `ValleyState::next_route_id`.
pub fn release_routes(state: &mut ValleyState) {
    if state.routes.is_empty() {
        return;
    }
    let mut active = Vec::new();
    for person in &state.foragers {
        if let Some(task) = &person.task
            && matches!(task.kind, TaskKind::Walk | TaskKind::Carried)
            && let Some(rid) = task.route_id
        {
            active.push(rid);
        }
    }
    active.sort_unstable();
    active.dedup();
    state
        .routes
        .retain(|id, _| active.binary_search(id).is_ok());
    state
        .body_routes
        .retain(|id, _| active.binary_search(id).is_ok());
    state
        .route_paths
        .retain(|id, _| active.binary_search(id).is_ok());
}

/// Steps a cloned copy of `previous` forward to `to_minute` without mutating `previous`.
pub fn step_valley(previous: &ValleyState, to_minute: Minute) -> ValleyState {
    assert!(
        to_minute >= previous.minute,
        "target minute must be at or after current minute"
    );
    let mut next = clone_valley(previous);
    advance_valley(&mut next, to_minute);
    next
}

/// Advances `state` in place to `to_minute`, identical to [`step_valley`].
pub fn advance_valley(state: &mut ValleyState, to_minute: Minute) {
    let mut workspace = ValleyWorkspace::for_valley(state);
    advance_valley_with_cache(state, to_minute, &mut workspace);
}

/// Advances `state` in place to `to_minute`, reusing caller-owned search buffers and caches.
pub fn advance_valley_with_cache(
    state: &mut ValleyState,
    to_minute: Minute,
    workspace: &mut ValleyWorkspace,
) {
    assert!(
        to_minute >= state.minute,
        "target minute must be at or after current minute"
    );
    let start = state.minute;
    state.last_interval.clear();
    release_routes(state);
    if to_minute == start {
        return;
    }
    workspace.ensure_people(state.foragers.len());
    while let Some(peek) = state.queue.peek() {
        if peek.minute > to_minute {
            break;
        }
        let entry = state.queue.pop().expect("peeked entry must pop");
        assert!(entry.minute >= start, "a wake-up cannot be in the past");
        state.minute = entry.minute;
        if entry.kind == WakeKind::Dies {
            if let Some(kill) = crate::wounds::fall(state, entry.id, entry.minute) {
                record(state, vec![ValleyEvent::Hunt(kill)]);
            }
        } else if entry.kind == WakeKind::Shots {
            crate::weapons::settle_shots(state, entry.minute);
        } else if entry.phase == WakePhase::World {
            if minute_of_day(entry.minute) == 0 {
                finish_day(state, entry.minute);
            }
            let events = world_wake_with_workspace(state, entry.minute, workspace);
            record(state, events);
            state.queue.schedule(crate::clock::WakeEntry::new(
                Minute(entry.minute.0 + 60),
                WakePhase::World,
                0,
                WakeKind::World,
            ));
        } else {
            let arr_ok = if entry.kind == WakeKind::Arrival {
                arrival(state, entry)
            } else {
                true
            };
            if arr_ok {
                let pid = entry.id as usize;
                workspace.ensure_people(pid + 1);
                let events = person_wake_with_workspace(
                    state,
                    pid,
                    entry.minute,
                    entry.kind,
                    None,
                    workspace,
                );
                record(state, events);
            }
        }
    }
    state.minute = to_minute;
    state.reindex_people(to_minute);
}

/// Runs `state` forward by `minutes` on a cloned copy and returns the resulting state.
pub fn run_valley(state: &ValleyState, minutes: i64) -> ValleyState {
    step_valley(state, Minute(state.minute.0 + minutes))
}

/// Runs `state` forward by `days` on a cloned copy and returns the resulting state.
pub fn run_valley_days(state: &ValleyState, days: i64) -> ValleyState {
    run_valley(state, days * MINUTES_PER_DAY)
}

/// Returns the last event emitted for `id` in `state.last_interval`, if any.
pub fn last_event_of(state: &ValleyState, id: usize) -> Option<&ValleyEvent> {
    state
        .last_interval
        .iter()
        .rev()
        .find(|e| e.forager_id() == Some(id))
}

/// Helper checking whether any living person sits within `talk_radius_cm` of `pos` (re-export convenience).
#[inline]
pub fn within_talk_cm(config: &ValleyConfig, a: PointCm, b: PointCm) -> bool {
    let r = i64::from(config.talk_radius_cm.0);
    distance_sq(a, b) <= (r * r) as u64
}

/// Deterministic 64-bit FNV-1a digests over a run's daily summaries, cumulative totals, and end state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValleyDigest {
    pub days: u64,
    pub totals: u64,
    pub combined: u64,
}

struct Fnv1a64(u64);

impl Fnv1a64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    #[inline]
    const fn new() -> Self {
        Self(Self::OFFSET)
    }

    #[inline]
    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    #[inline]
    fn write_i32(&mut self, v: i32) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    fn write_i64(&mut self, v: i64) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    #[inline]
    fn write_bool(&mut self, v: bool) {
        self.write_bytes(&[u8::from(v)]);
    }

    #[inline]
    fn write_opt_i64(&mut self, v: Option<i64>) {
        match v {
            Some(x) => {
                self.write_bool(true);
                self.write_i64(x);
            }
            None => self.write_bool(false),
        }
    }

    #[inline]
    fn write_slice_i32(&mut self, slice: &[i32]) {
        self.write_u64(slice.len() as u64);
        for &v in slice {
            self.write_i32(v);
        }
    }

    #[inline]
    fn write_slice_u32(&mut self, slice: &[u32]) {
        self.write_u64(slice.len() as u64);
        for &v in slice {
            self.write_u32(v);
        }
    }

    #[inline]
    fn write_slice_i64(&mut self, slice: &[i64]) {
        self.write_u64(slice.len() as u64);
        for &v in slice {
            self.write_i64(v);
        }
    }

    #[inline]
    const fn finish(self) -> u64 {
        self.0
    }
}

fn hash_day_summary(h: &mut Fnv1a64, d: &DaySummary) {
    h.write_i64(d.day);
    h.write_i64(d.births);
    h.write_i64(d.pairings);
    h.write_i64(d.conceptions);
    h.write_i64(d.illness_deaths);
    h.write_i64(d.nursed_kcal);
    h.write_i64(d.pregnancy_kcal);
    h.write_i64(d.carried_minutes);
    h.write_slice_i64(&d.living_by_age);
    h.write_i64(d.pregnant);
    h.write_i64(d.paired);
    h.write_slice_i64(&d.wake_ups_by_id);
    h.write_slice_i64(&d.drinking_ml_by_id);
    h.write_slice_i64(&d.water_loss_ml_by_id);
    h.write_slice_i64(&d.max_deficit_ml_by_id);
    h.write_slice_i64(&d.end_deficit_ml_by_id);
    h.write_slice_i64(&d.thirsty_seconds_by_id);
    h.write_slice_i64(&d.seeking_water_seconds_by_id);
    h.write_slice_i64(&d.drinking_seconds_by_id);
    h.write_i64(d.dehydration_deaths);
    h.write_i64(d.starvation_deaths);
    h.write_i64(d.cold_deaths);
    h.write_i64(d.weather.sum);
    h.write_i64(d.weather.rain);
    h.write_i64(d.weather.snow);
    h.write_u64(d.fish_catch_by_body.len() as u64);
    for (&body, &kcal) in &d.fish_catch_by_body {
        h.write_i32(body);
        h.write_i64(kcal);
    }
    h.write_i64(d.seconds.sleep);
    h.write_i64(d.seconds.rest);
    h.write_i64(d.seconds.walk);
    h.write_i64(d.seconds.forage);
    h.write_i64(d.seconds.gather);
    h.write_i64(d.seconds.cut);
    h.write_i64(d.seconds.make);
    h.write_i64(d.seconds.chores);
    h.write_i64(d.gathered_kcal);
    h.write_i64(d.spent_kcal);
    h.write_i64(d.alive);
    h.write_i64(d.deaths);
    h.write_i64(d.bush_stock_kcal);
    h.write_i64(d.hazel_stock_kcal);
    h.write_i64(d.fish_kcal);
    h.write_i64(d.gathered_berries_kcal);
    h.write_i64(d.gathered_nuts_kcal);
    h.write_i64(d.gathered_fish_kcal);
    h.write_i64(d.gathered_hare_kcal);
    h.write_i64(d.gathered_venison_kcal);
    h.write_i64(d.gathered_roots_kcal);
    h.write_i64(d.gathered_acorns_kcal);
    h.write_i64(d.gathered_mushrooms_kcal);
    h.write_i64(d.gathered_ducks_kcal);
    h.write_i64(d.gathered_eggs_kcal);
    h.write_i64(d.cooked_kcal);
    h.write_i64(d.dried_kcal);
    h.write_i64(d.wood_stock);
    h.write_slice_i64(&d.end_energy_kcal);
    h.write_i64(d.spoiled_kcal);
    h.write_i64(d.carried_kcal);
    h.write_i64(d.gathered_wood);
    h.write_i64(d.burned_wood);
    h.write_i64(d.sleep_minutes);
    h.write_i64(d.cold_sleep_minutes);
    h.write_i64(d.swaps);
    h.write_i64(d.quotes);
    h.write_i64(d.swapped_wood);
    h.write_i64(d.swapped_kcal);
    h.write_slice_i32(&d.forage_rates);
    h.write_slice_i32(&d.wood_rates);
    h.write_slice_i64(&d.forage_seconds_by_id);
    h.write_slice_i64(&d.gather_seconds_by_id);
    h.write_slice_i64(&d.walk_seconds_by_id);
    h.write_slice_i64(&d.gathered_wood_by_id);
    h.write_slice_i64(&d.climbed_cm_by_id);
    h.write_slice_i64(&d.walk_kcal_by_id);
    h.write_i64(d.groups_standing);
    h.write_i64(d.loners);
    h.write_i64(d.foundings);
    h.write_i64(d.joinings);
    h.write_i64(d.dissolutions);
    h.write_slice_i64(&d.places_seen_by_id);
    h.write_slice_i64(&d.loaded_walk_seconds_by_id);
    h.write_slice_i64(&d.sites_known_by_id);
    h.write_slice_i64(&d.sites_checked_by_id);
    h.write_slice_i64(&d.fire_given_by_id);
    h.write_slice_i64(&d.ties_by_id);
    h.write_slice_i64(&d.companions_by_id);
    h.write_slice_i64(&d.gift_kcal_given_by_id);
    h.write_slice_i64(&d.gift_kcal_received_by_id);
    h.write_slice_i64(&d.gift_wood_given_by_id);
    h.write_slice_i64(&d.gift_wood_received_by_id);
    h.write_slice_i64(&d.refusals_made_by_id);
    h.write_slice_i64(&d.refusals_met_by_id);
    h.write_i64(d.campfire_burned_wood);
    h.write_i64(d.fire_lit_hours);
    h.write_slice_i64(&d.store_kcal_by_id);
    h.write_slice_i64(&d.store_target_by_id);
    h.write_i64(d.crop_berries_kcal);
    h.write_i64(d.crop_nuts_kcal);
    h.write_i64(d.lost_berries_kcal);
    h.write_i64(d.lost_nuts_kcal);
    h.write_i64(d.overflow_berries_kcal);
    h.write_i64(d.overflow_nuts_kcal);
    h.write_i64(d.fish_grown_kcal);
    h.write_i64(d.stored_kcal);
    h.write_i64(d.store_spoiled_kcal);
    h.write_i64(d.eaten.eaten_berries_kcal);
    h.write_i64(d.eaten.eaten_nuts_kcal);
    h.write_i64(d.eaten.eaten_store_kcal);
    h.write_i64(d.eaten.eaten_fish_kcal);
    h.write_i64(d.eaten.eaten_hare_kcal);
    h.write_i64(d.eaten.eaten_venison_kcal);
    h.write_i64(d.eaten.eaten_roots_kcal);
    h.write_i64(d.eaten.eaten_acorns_kcal);
    h.write_i64(d.eaten.eaten_mushrooms_kcal);
    h.write_i64(d.eaten.eaten_ducks_kcal);
    h.write_i64(d.eaten.eaten_eggs_kcal);
    h.write_i64(d.fire_dark_hours);
    h.write_i64(d.logs_cut);
    h.write_i64(d.axes_made);
    h.write_i64(d.axes_made_for_sale);
    h.write_i64(d.axes_sold);
    h.write_i64(d.axes_worn_out);
    h.write_i64(d.member_minutes);
    h.write_i64(d.hut_whole_minutes);
    h.write_i64(d.hut_sleep_minutes);
    h.write_i64(d.huts_whole);
    h.write_slice_i64(&d.cut_seconds_by_id);
    h.write_slice_i64(&d.make_seconds_by_id);
    h.write_slice_i64(&d.logs_cut_by_id);
    h.write_slice_i64(&d.axes_made_by_id);
    h.write_slice_i64(&d.axes_sold_by_id);
    h.write_slice_i64(&d.axes_bought_by_id);
    h.write_slice_i32(&d.craft_by_id);
    h.write_slice_u32(&d.ideas_by_id);
    h.write_slice_u32(&d.known_by_id);
    h.write_slice_i64(&d.practiced_by_id);
    h.write_slice_i64(&d.attempts_by_technique);
    h.write_slice_i64(&d.breaks_by_technique);
    h.write_slice_i64(&d.axes_made_by_technique);
}

fn hash_totals(h: &mut Fnv1a64, t: &ValleyTotals) {
    h.write_i64(t.wake_ups);
    h.write_i64(t.initial_kcal);
    h.write_i64(t.regrown_kcal);
    h.write_i64(t.fish_grown_kcal);
    h.write_i64(t.hare_kcal);
    h.write_i64(t.duck_kcal);
    h.write_i64(t.venison_kcal);
    h.write_i64(t.lost_kcal);
    h.write_i64(t.metabolized_kcal);
    h.write_i64(t.gathered_kcal);
    h.write_i64(t.spoiled_kcal);
    h.write_i64(t.undigested_kcal);
    h.write_i64(t.initial_wood);
    h.write_i64(t.regrown_wood);
    h.write_i64(t.gathered_wood);
    h.write_i64(t.burned_wood);
    h.write_i64(t.swapped_wood);
    h.write_i64(t.swapped_kcal);
    h.write_opt_i64(t.first_swap_minute.map(|m| m.0));
    h.write_i64(t.fellen_wood);
    h.write_i64(t.left_wood);
    h.write_i64(t.initial_logs);
    h.write_i64(t.regrown_logs);
    h.write_i64(t.logs_cut);
    h.write_i64(t.rotted_logs);
    h.write_i64(t.initial_stones);
    h.write_i64(t.stones_worked);
    h.write_i64(t.axe_wood);
    h.write_u64(t.axes_made as u64);
    h.write_i64(t.axes_worn_out);
    h.write_i64(t.axe_sales);
    h.write_i64(t.axe_sales_kcal);
    h.write_i64(t.cooked_kcal);
    h.write_i64(t.dried_kcal);
    h.write_i64(t.gathered_leaves);
    h.write_i64(t.regrown_leaves);
    h.write_i64(t.rotted_leaves);
    for n in [t.gathered_bracken, t.regrown_bracken, t.rotted_bracken] {
        h.write_i64(n);
    }
    for n in t.cord.all() {
        h.write_i64(n);
    }
    for n in [t.water.poured, t.water.drunk, t.water.spilled] {
        h.write_i64(n);
    }
}

/// Computes deterministic FNV-1a digests for `state.days`, `state.totals`, and the combined end state.
pub fn valley_digest(state: &ValleyState) -> ValleyDigest {
    let mut days_h = Fnv1a64::new();
    days_h.write_u64(state.days.len() as u64);
    for day in &state.days {
        hash_day_summary(&mut days_h, day);
    }
    let days = days_h.finish();

    let mut totals_h = Fnv1a64::new();
    hash_totals(&mut totals_h, &state.totals);
    let totals = totals_h.finish();

    let mut combined_h = Fnv1a64::new();
    combined_h.write_u64(days);
    combined_h.write_u64(totals);
    combined_h.write_i64(state.minute.0);
    for snow in state.sky.snow {
        combined_h.write_i64(snow.water);
        combined_h.write_i64(snow.depth);
    }
    for lake in &state.sky.lakes {
        combined_h.write_i64(lake.ice_squared);
    }
    combined_h.write_u64(state.foragers.len() as u64);
    for p in &state.foragers {
        combined_h.write_bool(p.alive);
        combined_h.write_i32(p.position.x.0);
        combined_h.write_i32(p.position.y.0);
        combined_h.write_i32(p.energy_kcal.0);
        combined_h.write_i32(p.water_deficit_ml.0);
        combined_h.write_i64(p.heat.owed);
        combined_h.write_i64(p.heat.wet);
        for swim in [p.swims.began, p.swims.last] {
            combined_h.write_opt_i64(swim.map(|m| m.0));
        }
        for &other in &p.swims.with {
            combined_h.write_i64(other as i64);
        }
        combined_h.write_i64(i64::from(p.snow_mm));
        for (&lake, seen) in &p.frozen_lakes {
            combined_h.write_i64(i64::from(lake));
            combined_h.write_i64(seen.0);
        }
        combined_h.write_i32(p.wood.0);
        combined_h.write_i32(p.log);
        combined_h.write_i32(p.bark.0);
        combined_h.write_i32(p.stone);
        combined_h.write_i64(store_kcal(&p.store));
        combined_h.write_i32(p.larder.racks);
        combined_h.write_i64(p.larder.hanging_kcal());
        combined_h.write_i64(left_kcal(p));
        combined_h.write_i32(p.larder.tier as i32);
        combined_h.write_i32(p.leaves.0);
        combined_h.write_i32(p.bed.leaves.0);
        combined_h.write_i32(p.bracken.0);
        combined_h.write_i32(p.bed.bracken.0);
        combined_h.write_i32(p.bed_wet);
        for amount in p.kept.amounts() {
            combined_h.write_i64(amount);
        }
        combined_h.write_opt_i64(p.under.map(|hut| hut as i64));
        combined_h.write_i32(p.stacked.0);
        let gear = &p.gear;
        combined_h.write_i32(gear.flakes);
        combined_h.write_i32(gear.core);
        combined_h.write_i64(gear.cut_minutes);
        combined_h.write_i32(gear.strips_cm().0);
        combined_h.write_i32(gear.fibre.0);
        combined_h.write_i32(gear.cord.0);
        combined_h.write_opt_i64(gear.tray.map(|m| m.0));
        combined_h.write_opt_i64(gear.strap.map(|m| m.0));
        combined_h.write_i32(gear.birch.0);
        crate::vessels::digest(p, &mut |v| combined_h.write_i64(v));
    }
    for hut in &state.huts {
        combined_h.write_i32(hut.leaves.0);
        combined_h.write_i32(hut.bracken.0);
        combined_h.write_i32(hut.sleeps);
        combined_h.write_i32(hut.planned);
        combined_h.write_i32(hut.wood.0);
        combined_h.write_i32(hut.ties.0);
        combined_h.write_i64(hut.worked_minutes);
        combined_h.write_i32(hut.tier as i32);
        combined_h.write_i32(hut.becomes as i32);
        combined_h.write_i32(hut.bark.0);
        combined_h.write_i32(hut.logs);
        let worn = hut.worn;
        for part in [worn.wood.0, worn.ties.0, worn.bark.0, worn.logs] {
            combined_h.write_i32(part);
        }
        combined_h.write_opt_i64(hut.mending.map(|m| m.minutes));
        combined_h.write_opt_i64(hut.fallen.map(|f| f.minute.0));
    }
    for (&clump, &cut) in &state.stocks.bracken_cut {
        combined_h.write_i64(i64::from(clump));
        combined_h.write_i32(cut);
    }
    state.hares.digest(&mut |v| combined_h.write_i64(v));
    state.deer.digest(&mut |v| combined_h.write_i64(v));
    state.ducks.digest(&mut |v| combined_h.write_i64(v));
    state.traps.digest(&mut |v| combined_h.write_i64(v));
    state.sets.digest(&mut |v| combined_h.write_i64(v));
    state.arms.digest(&mut |v| combined_h.write_i64(v));
    state.carcasses.digest(&mut |v| combined_h.write_i64(v));
    crate::burial::digest(state, &mut |v| combined_h.write_i64(v));
    crate::stones::digest(state, &mut |v| combined_h.write_i64(v));
    crate::influence::digest(state, &mut |v| combined_h.write_i64(v));
    crate::camp_care::digest(state, &mut |v| combined_h.write_i64(v));
    for person in &state.foragers {
        person.skins.digest(&mut |v| combined_h.write_i64(v));
        person.clothes.digest(&mut |v| combined_h.write_i64(v));
        person.lore.digest(&mut |v| combined_h.write_i64(v));
        for spot in &person.setting.taken {
            combined_h.write_i32(spot.at.x.0);
            combined_h.write_i32(spot.at.y.0);
            combined_h.write_i64(spot.minute.0);
        }
        combined_h.write_opt_i64(person.spear.map(|s| s.used));
        combined_h.write_opt_i64(person.digging_stick.map(|s| s.used));
        let past = person.mushrooms;
        combined_h.write_i64(i64::from(past.meals));
        combined_h.write_i64(i64::from(past.ills));
        combined_h.write_i64(i64::from(past.deadly));
        combined_h.write_opt_i64(person.ill_until.map(|m| m.0));
        combined_h.write_opt_i64(person.nest.map(|n| i64::from(n.id)));
    }
    ValleyDigest {
        days,
        totals,
        combined: combined_h.finish(),
    }
}
