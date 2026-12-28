//! Fast structural and conservation invariant framework.
//!
//! Checks explicit accounting conservation (energy, water, food/wood/stone stocks) and
//! structural bounds in O(entities) integer operations — intentionally NOT a duplicate
//! full behavioural replay engine.

use std::collections::BTreeMap;

use crate::cooking::built_wood;
use crate::engine::{DeathCause, Forager, ValleyEvent, ValleyState};
use crate::evenings::talk_violations;
use crate::food::carried_kcal;
use crate::gathering::Picking;
use crate::geometry::distance;
use crate::growth::death_hazard;
use crate::household::holds_stock;
use crate::kin::are_kin_foragers;
use crate::left_food::left_kcal;
use crate::lifecycle::{age_of, body_age, fate_draws};
use crate::lore::lore_violations;
use crate::nature::{PersonNature, derive_nature, nature_violations};
use crate::nursing::milk_only;
use crate::skills::{MakingCheck, skill_violations};
use crate::spear::held;
use crate::stores::store_kcal;
use crate::tales::tale_violations;
use crate::tasks::TaskKind;
use crate::ties::tie_violations;
use crate::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, Ml, PointCm};
use crate::wading::{in_water, wades};
use crate::ways::way_violations;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvariantKind {
    MonotonicClock,
    EnergyConservation,
    WaterConservation,
    FoodStockConservation,
    WoodStockConservation,
    LeafConservation,
    LogStockConservation,
    StoneStockConservation,
    HareConservation,
    DeerConservation,
    DuckConservation,
    /// Baskets, nets and nooses, and what they caught.
    SetConservation,
    HuntingConservation,
    CordConservation,
    StructuralBounds,
    GenerationConsistency,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantViolation {
    pub kind: InvariantKind,
    pub message: String,
}

impl InvariantViolation {
    fn new(kind: InvariantKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Conservation balance over a simulation interval for system energy in kilocalories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnergyAccount {
    /// Total living body reserves + carried food + stored food at interval start.
    pub start_total_kcal: i64,
    /// Food harvested/fished/gathered from places/lake during interval.
    pub harvested_kcal: i64,
    /// Metabolic + task + warming expenditure burned by people.
    pub burned_kcal: i64,
    /// Carried + stored food spoiled during interval.
    pub spoiled_kcal: i64,
    /// Body reserve remaining on people who died during interval.
    pub lost_on_death_kcal: i64,
    /// Total living body reserves + carried food + stored food at interval end.
    pub end_total_kcal: i64,
}

impl EnergyAccount {
    #[inline]
    pub const fn discrepancy_kcal(&self) -> i64 {
        (self.start_total_kcal + self.harvested_kcal)
            - (self.end_total_kcal + self.burned_kcal + self.spoiled_kcal + self.lost_on_death_kcal)
    }
}

/// Conservation balance over an interval for individual or aggregate hydration deficits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WaterAccount {
    pub start_deficit_ml: i64,
    pub metabolic_loss_ml: i64,
    pub activity_loss_ml: i64,
    pub drunk_ml: i64,
    pub died_deficit_ml: i64,
    pub end_deficit_ml: i64,
}

impl WaterAccount {
    #[inline]
    pub const fn discrepancy_ml(&self) -> i64 {
        (self.start_deficit_ml + self.metabolic_loss_ml + self.activity_loss_ml)
            - (self.end_deficit_ml + self.drunk_ml + self.died_deficit_ml)
    }
}

/// Generic integer conservation balance for land/carried/stored commodity stocks (food, wood, stones, logs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StockAccount {
    pub label: &'static str,
    pub start_total: i64,
    pub regrown: i64,
    pub consumed: i64,
    pub spoiled_or_lost: i64,
    pub end_total: i64,
}

impl StockAccount {
    #[inline]
    pub const fn discrepancy(&self) -> i64 {
        (self.start_total + self.regrown) - (self.end_total + self.consumed + self.spoiled_or_lost)
    }
}

/// Structural checks on an entity's bounded state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonBounds {
    pub id: u32,
    pub alive: bool,
    pub position: PointCm,
    pub energy: Kcal,
    pub reserve_max: Kcal,
    pub water_deficit: Ml,
    pub fatal_water: Ml,
    pub carried_wood: Kg,
}

/// Structural checks on a resource place stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceBounds {
    pub id: u32,
    pub position: PointCm,
    pub stock: i32,
    pub capacity: i32,
}

/// Lightweight snapshot checked at interval boundaries.
#[derive(Debug, Clone)]
pub struct AccountingSnapshot<'a> {
    pub prev_minute: Minute,
    pub now_minute: Minute,
    pub valley_size: Cm,
    pub energy: EnergyAccount,
    pub water: WaterAccount,
    pub food_stock: StockAccount,
    pub wood_stock: StockAccount,
    pub people: &'a [PersonBounds],
    pub places: &'a [PlaceBounds],
}

/// Verifies all conservation and structural invariants, returning every violation found.
pub fn check_world_invariants(
    snapshot: &AccountingSnapshot<'_>,
) -> Result<(), Vec<InvariantViolation>> {
    let mut violations = Vec::new();

    if snapshot.now_minute < snapshot.prev_minute {
        violations.push(InvariantViolation::new(
            InvariantKind::MonotonicClock,
            format!(
                "clock moved backwards: {} -> {}",
                snapshot.prev_minute, snapshot.now_minute
            ),
        ));
    }

    let energy_diff = snapshot.energy.discrepancy_kcal();
    if energy_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::EnergyConservation,
            format!("energy conservation discrepancy: {energy_diff} kcal"),
        ));
    }

    let water_diff = snapshot.water.discrepancy_ml();
    if water_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::WaterConservation,
            format!("water conservation discrepancy: {water_diff} ml"),
        ));
    }

    let food_diff = snapshot.food_stock.discrepancy();
    if food_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::FoodStockConservation,
            format!(
                "{} stock conservation discrepancy: {food_diff}",
                snapshot.food_stock.label
            ),
        ));
    }

    let wood_diff = snapshot.wood_stock.discrepancy();
    if wood_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::WoodStockConservation,
            format!(
                "{} stock conservation discrepancy: {wood_diff}",
                snapshot.wood_stock.label
            ),
        ));
    }

    for person in snapshot.people {
        if !in_bounds(person.position, snapshot.valley_size) {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!(
                    "person {} out of valley bounds: {:?}",
                    person.id, person.position
                ),
            ));
        }
        if person.water_deficit < Ml::ZERO {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!(
                    "person {} has negative water deficit {}",
                    person.id, person.water_deficit
                ),
            ));
        }
        if person.carried_wood < Kg::ZERO {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!(
                    "person {} has negative wood {}",
                    person.id, person.carried_wood
                ),
            ));
        }
        if person.alive {
            if person.energy <= Kcal::ZERO || person.energy > person.reserve_max {
                violations.push(InvariantViolation::new(
                    InvariantKind::StructuralBounds,
                    format!(
                        "living person {} energy {} outside 1..={}",
                        person.id, person.energy, person.reserve_max
                    ),
                ));
            }
            if person.water_deficit >= person.fatal_water {
                violations.push(InvariantViolation::new(
                    InvariantKind::StructuralBounds,
                    format!(
                        "living person {} water deficit {} reached fatal {}",
                        person.id, person.water_deficit, person.fatal_water
                    ),
                ));
            }
        }
    }

    for place in snapshot.places {
        if !in_bounds(place.position, snapshot.valley_size) {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!(
                    "place {} out of valley bounds: {:?}",
                    place.id, place.position
                ),
            ));
        }
        if place.stock < 0 || place.stock > place.capacity {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!(
                    "place {} stock {} outside 0..={}",
                    place.id, place.stock, place.capacity
                ),
            ));
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

#[inline]
const fn in_bounds(pos: PointCm, valley_size: Cm) -> bool {
    pos.x.0 >= 0 && pos.x.0 <= valley_size.0 && pos.y.0 >= 0 && pos.y.0 <= valley_size.0
}

/// Checks full O(entities) conservation accounts, structural bounds, and Stage C–F rules on `state`.
/// Intentionally does NOT replay individual task choices (`replay.ts` is not ported).
pub fn check_valley_invariants(state: &ValleyState) -> Result<(), Vec<InvariantViolation>> {
    let mut violations = Vec::new();
    let config = &state.config;

    if state.minute < Minute::ZERO {
        violations.push(InvariantViolation::new(
            InvariantKind::MonotonicClock,
            format!("negative clock minute: {}", state.minute),
        ));
    }

    let food_on_places: i64 = state.stocks.food_stock.iter().map(|&v| i64::from(v)).sum();
    let body_kcal: i64 = state
        .foragers
        .iter()
        .map(|p| i64::from(p.energy_kcal.0))
        .sum();
    let carried_total_kcal: i64 = state
        .foragers
        .iter()
        .map(|p| carried_kcal(&p.carried))
        .sum();
    let stored_total_kcal: i64 = state.foragers.iter().map(|p| store_kcal(&p.store)).sum();
    let hanging_kcal: i64 = state.foragers.iter().map(|p| p.larder.hanging_kcal()).sum();
    let left_kcal: i64 = state.foragers.iter().map(left_kcal).sum();
    let end_energy_total = food_on_places
        + state.fish_kcal
        + body_kcal
        + carried_total_kcal
        + stored_total_kcal
        + hanging_kcal
        + left_kcal
        + state.sets.held_kcal();
    let energy_diff = (state.totals.initial_kcal
        + state.totals.regrown_kcal
        + state.totals.fish_grown_kcal
        + state.totals.hare_kcal
        + state.totals.venison_kcal
        + state.totals.duck_kcal)
        - (end_energy_total
            + state.totals.metabolized_kcal
            + state.totals.lost_kcal
            + state.totals.spoiled_kcal
            + state.totals.undigested_kcal);
    if energy_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::EnergyConservation,
            format!("valley energy conservation discrepancy: {energy_diff} kcal"),
        ));
    }

    let founder_count = config.founders.max(0) as i64;
    let start_deficit_ml = founder_count * i64::from(config.initial_water_deficit_ml.0);
    let lost_ml: i64 = state.foragers.iter().map(|p| p.water_lost_ml).sum();
    let drunk_ml: i64 = state.foragers.iter().map(|p| p.water_drunk_ml).sum();
    let end_deficit_ml: i64 = state
        .foragers
        .iter()
        .map(|p| i64::from(p.water_deficit_ml.0))
        .sum();
    let water_diff = (start_deficit_ml + lost_ml) - (end_deficit_ml + drunk_ml);
    if water_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::WaterConservation,
            format!("valley water conservation discrepancy: {water_diff} ml"),
        ));
    }
    for fault in crate::vessels::water_faults(state) {
        violations.push(InvariantViolation::new(
            InvariantKind::WaterConservation,
            fault,
        ));
    }

    let place_wood: i64 = state.stocks.wood_stock.iter().map(|&v| i64::from(v)).sum();
    let person_wood: i64 = state.foragers.iter().map(|p| i64::from(p.wood.0)).sum();
    let fire_wood: i64 = state.groups.iter().map(|g| i64::from(g.fire_wood.0)).sum();
    let wood_diff =
        (state.totals.initial_wood + state.totals.regrown_wood + state.totals.fellen_wood)
            - (place_wood
                + person_wood
                + fire_wood
                + built_wood(state)
                + state.totals.burned_wood
                + state.totals.axe_wood
                + state.totals.left_wood);
    if wood_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::WoodStockConservation,
            format!("valley wood conservation discrepancy: {wood_diff} kg"),
        ));
    }

    let spears = state.totals.spears;
    if spears.made != held(&state.foragers) + spears.gone {
        violations.push(InvariantViolation::new(
            InvariantKind::StructuralBounds,
            format!("valley spears do not add up: {spears:?}"),
        ));
    }
    let sticks = state.totals.digging_sticks;
    if sticks.made != crate::digging::held(&state.foragers) + sticks.gone {
        violations.push(InvariantViolation::new(
            InvariantKind::StructuralBounds,
            format!("valley digging sticks do not add up: {sticks:?}"),
        ));
    }
    let told = tale_violations(state)
        .into_iter()
        .chain(talk_violations(state))
        .chain(crate::swimming::swim_violations(state))
        .chain(crate::camp_care::faults(state));
    for err in lore_violations(state).into_iter().chain(told) {
        violations.push(InvariantViolation::new(
            InvariantKind::StructuralBounds,
            err,
        ));
    }

    let place_logs: i64 = state.stocks.log_stock.iter().map(|&v| i64::from(v)).sum();
    let person_logs: i64 = state.foragers.iter().map(|p| i64::from(p.log)).sum();
    let hut_logs: i64 = state.huts.iter().map(|h| i64::from(h.logs)).sum();
    let log_diff = (state.totals.initial_logs + state.totals.regrown_logs)
        - (place_logs + person_logs + hut_logs + state.totals.rotted_logs);
    if log_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::LogStockConservation,
            format!("valley log conservation discrepancy: {log_diff}"),
        ));
    }

    let taken_leaves: i64 = state
        .stocks
        .trees
        .values()
        .map(|t| i64::from(t.leaves_taken))
        .sum();
    let kept_leaves: i64 = state
        .foragers
        .iter()
        .map(|p| i64::from(p.leaves.0 + p.bed.leaves.0))
        .chain(state.huts.iter().map(|h| i64::from(h.leaves.0)))
        .sum();
    let totals = &state.totals;
    let leaf_diff = totals.gathered_leaves - (kept_leaves + totals.rotted_leaves);
    let picked = totals.gathered_leaves - totals.gathered_bracken;
    if leaf_diff != 0 || picked != totals.regrown_leaves + taken_leaves {
        violations.push(InvariantViolation::new(
            InvariantKind::LeafConservation,
            format!(
                "valley leaf conservation discrepancy: {leaf_diff} kg kept, {} kg on trees",
                picked - totals.regrown_leaves - taken_leaves
            ),
        ));
    }

    // Every heap of leaves with the part of it that is bracken.
    let heaps = (state.foragers.iter())
        .flat_map(|p| [(p.leaves, p.bracken), (p.bed.leaves, p.bed.bracken)])
        .chain(state.huts.iter().map(|h| (h.leaves, h.bracken)));
    let whole = (heaps.clone()).all(|(heap, ferns)| (0..=heap.0).contains(&ferns.0));
    let kept: i64 = heaps.map(|(_, ferns)| i64::from(ferns.0)).sum();
    let cut: i64 = (state.stocks.bracken_cut.values().copied().map(i64::from)).sum();
    let held = totals.gathered_bracken - (kept + totals.rotted_bracken);
    let grows = totals.gathered_bracken - (totals.regrown_bracken + cut);
    if !whole || held != 0 || grows != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::LeafConservation,
            format!("bracken: {held} kg not held, {grows} kg not cut, or more than its heap"),
        ));
    }

    let place_stones: i64 = state.stocks.stone_stock.iter().map(|&v| i64::from(v)).sum();
    let person_stones = crate::stones::held(state);
    let stone_diff = state.totals.initial_stones
        - (place_stones + person_stones + state.totals.stones_worked)
        - state.totals.cord.stones_flaked;
    if crate::stones::below_nothing(state) {
        violations.push(InvariantViolation::new(
            InvariantKind::StructuralBounds,
            "fewer than no stones in a pile".to_string(),
        ));
    }
    if stone_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::StoneStockConservation,
            format!("valley stone conservation discrepancy: {stone_diff}"),
        ));
    }

    let hares = &state.hares;
    let traps = &state.traps;
    let hare_diff = hares.born + hares.came
        - hares.left
        - hares.list.len() as i64
        - hares.died
        - traps.trapped
        - state.arms.hares_hit;
    let held = traps.list.iter().filter(|t| t.holds.is_some()).count() as i64;
    let catch_diff = traps.trapped - held - traps.skinned - traps.rotted;
    let skins: i64 = state.foragers.iter().map(|p| p.skins.count()).sum();
    let skin_diff = traps.skinned + state.arms.hares_skinned
        - skins
        - state.clothes_used.hare_skins
        - traps.skins_rotted;
    if hare_diff != 0 || catch_diff != 0 || skin_diff != 0 {
        violations.push(InvariantViolation::new(
            InvariantKind::HareConservation,
            format!(
                "valley hare conservation discrepancy: {hare_diff}, {catch_diff} caught, \
                 {skin_diff} skins"
            ),
        ));
    }
    for fault in state.deer.faults(config, state.minute) {
        violations.push(InvariantViolation::new(
            InvariantKind::DeerConservation,
            fault,
        ));
    }
    for fault in state.ducks.faults() {
        violations.push(InvariantViolation::new(
            InvariantKind::DuckConservation,
            fault,
        ));
    }
    for fault in crate::nets::set_faults(state) {
        violations.push(InvariantViolation::new(
            InvariantKind::SetConservation,
            fault,
        ));
    }
    let hunting = crate::weapons::faults(state);
    for fault in hunting
        .into_iter()
        .chain(crate::carcass::faults(state))
        .chain(crate::burial::faults(state))
    {
        violations.push(InvariantViolation::new(
            InvariantKind::HuntingConservation,
            fault,
        ));
    }
    for fault in crate::cord::gear_faults(state) {
        violations.push(InvariantViolation::new(
            InvariantKind::CordConservation,
            fault,
        ));
    }

    for person in &state.foragers {
        if !in_bounds(person.position, config.valley_size_cm) {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!(
                    "person {} out of valley bounds: {:?}",
                    person.id, person.position
                ),
            ));
        }
        // A walk's place is worked out on the way, so `position` is where it began.
        if let Some(task) = &person.task
            && person.alive
            && !matches!(task.kind, TaskKind::Walk | TaskKind::Carried)
            && in_water(&state.nav, person.position)
        {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!(
                    "person {} is at {:?} in the water at {:?}",
                    person.id, task.kind, person.position
                ),
            ));
        }
        if person.water_deficit_ml < Ml::ZERO {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!(
                    "person {} negative water deficit {}",
                    person.id, person.water_deficit_ml
                ),
            ));
        }
        if person.wood < Kg::ZERO || person.stacked < Kg::ZERO || person.log < 0 || person.stone < 0
        {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!("person {} negative carried material", person.id),
            ));
        }
        if !(0..=1_000).contains(&person.bed_wet)
            || !(0..=1_000).contains(&person.skins.soft_wet)
            || person.kept.amounts().iter().any(|&amount| amount < 0)
            || person.skins.inside > person.skins.drying.len()
        {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!("person {} has a wrong count of what is wet", person.id),
            ));
        }
        let home = &state.foragers[person.household];
        if person.alive
            && home.id != person.id
            && (holds_stock(person) || home.household != home.id || home.hearth != person.hearth)
        {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!("person {} lives apart from their household", person.id),
            ));
        }
        if person.alive
            && let Some(by) = person.raised_by
        {
            let carer = &state.foragers[by];
            let parents = person.family().parents().into_iter().flatten();
            if by == person.id
                || !carer.alive
                || carer.nature.work_per_mille.0 < 1_000
                || carer.hearth != person.hearth
                || person.nature.work_per_mille.0 >= 1_000
                || person.partner_id.is_some()
                || parents.into_iter().any(|p| state.foragers[p].alive)
            {
                violations.push(InvariantViolation::new(
                    InvariantKind::GenerationConsistency,
                    format!("person {} cannot be raised by person {by}", person.id),
                ));
            }
        }
        if person.alive && !person.store.is_empty() && person.store_at != person.hearth {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!("the store of person {} is not at their hearth", person.id),
            ));
        }
        if person.alive {
            if person.energy_kcal <= Kcal::ZERO
                || person.energy_kcal > person.nature.reserve_max_kcal
            {
                violations.push(InvariantViolation::new(
                    InvariantKind::StructuralBounds,
                    format!(
                        "living person {} energy {} outside 1..={}",
                        person.id, person.energy_kcal, person.nature.reserve_max_kcal
                    ),
                ));
            }
            if person.water_deficit_ml >= person.nature.thirst_thresholds.fatal {
                violations.push(InvariantViolation::new(
                    InvariantKind::StructuralBounds,
                    format!(
                        "living person {} water deficit {} reached fatal {}",
                        person.id, person.water_deficit_ml, person.nature.thirst_thresholds.fatal
                    ),
                ));
            }
            let expected_age = body_age(config, person.birth_minute, person.nature_minute);
            let mut draw = person.nature.body_draw();
            draw.age_milli = expected_age;
            draw.pregnant = person.pregnancy.is_some();
            // Snow slows them down for as long as they stand in it.
            let pace = person.nature.pace;
            let grown = PersonNature {
                pace,
                ..derive_nature(config, &draw)
            };
            if person.nature != grown || !(1..=1_000).contains(&pace.0) {
                violations.push(InvariantViolation::new(
                    InvariantKind::GenerationConsistency,
                    format!("person {} grown body differs", person.id),
                ));
            }
        }
        for err in nature_violations(config, &person.nature) {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!("person {}: {err}", person.id),
            ));
        }
        let ss = person.skill_state();
        let making = person.making.map(|m| MakingCheck {
            technique: m.technique,
            worked: m.worked,
            needed: m.needed,
            break_at: m.break_at,
            practice: m.practice,
        });
        for err in skill_violations(
            config,
            &ss,
            making,
            person.axe.map(|a| a.technique),
            person.spare_axe.map(|a| a.technique),
        ) {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                err,
            ));
        }
        for err in way_violations(
            &state.nav,
            config,
            &person.memory.knowledge,
            wades(&person.nature),
            &person.ways.ways,
            None,
        ) {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                err,
            ));
        }
    }

    let tie_people = state.tie_people();
    let counts = crate::influence::faults(state);
    for err in (tie_violations(config, &tie_people, state.minute).into_iter()).chain(counts) {
        violations.push(InvariantViolation::new(
            InvariantKind::StructuralBounds,
            err,
        ));
    }

    for id in 0..state.layout.places.count {
        let pos = PointCm::new(Cm(state.layout.places.x[id]), Cm(state.layout.places.y[id]));
        if !in_bounds(pos, config.valley_size_cm) {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!("place {id} out of valley bounds"),
            ));
        }
        let kind = state.layout.places.kind[id];
        if kind.bears_food() {
            let cap = state.layout.places.capacity(config, id);
            if state.stocks.food_stock[id] < 0 || state.stocks.food_stock[id] > cap {
                violations.push(InvariantViolation::new(
                    InvariantKind::StructuralBounds,
                    format!(
                        "place {id} food stock {} outside 0..={cap}",
                        state.stocks.food_stock[id]
                    ),
                ));
            }
        }
        if state.stocks.wood_stock[id] < 0
            || state.stocks.log_stock[id] < 0
            || state.stocks.stone_stock[id] < 0
        {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!("place {id} negative stock"),
            ));
        }
    }

    let mut picking = BTreeMap::new();
    for &(plant, kcal) in state.stocks.pickers.values().flat_map(|p| &p.picks) {
        *picking.entry(plant).or_insert(0) += kcal;
    }
    let over = |(&plant, &kcal): (&usize, &i32)| kcal > state.stocks.food[plant];
    let at_it = |(&id, p): (&usize, &Picking)| {
        let task = state.foragers[id].task.as_ref();
        task.is_some_and(|t| t.place_id == Some(p.place))
    };
    if picking.iter().any(over) || !state.stocks.pickers.iter().all(at_it) {
        violations.push(InvariantViolation::new(
            InvariantKind::StructuralBounds,
            "people pick fruit that is not there, or that someone else picks".to_string(),
        ));
    }
    for hut in &state.huts {
        let under = |p: &&Forager| p.alive && p.hut_id == Some(hut.id);
        let sleepers = state.foragers.iter().filter(under).count() as i32;
        if sleepers > hut.sleeps {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!("shelter {} for {} has {sleepers}", hut.id, hut.sleeps),
            ));
        }
        if state
            .foragers
            .iter()
            .filter(under)
            .any(|p| p.hearth != hut.hearth)
        {
            violations.push(InvariantViolation::new(
                InvariantKind::StructuralBounds,
                format!("shelter {} has someone from another hearth", hut.id),
            ));
        }
    }

    for id in state.stocks.mismatches(config, &state.layout.places) {
        violations.push(InvariantViolation::new(
            InvariantKind::StructuralBounds,
            format!("place {id} total differs from the sum of its plants"),
        ));
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

/// Checks valley conservation/structural invariants plus Life 19 interval event checks between
/// `before` and `after` (without duplicating behavioural task replay).
pub fn check_interval_invariants(
    before: &ValleyState,
    after: &ValleyState,
) -> Result<(), Vec<InvariantViolation>> {
    let mut violations = check_valley_invariants(after).err().unwrap_or_default();
    if after.minute < before.minute {
        violations.push(InvariantViolation::new(
            InvariantKind::MonotonicClock,
            format!(
                "interval clock moved backwards: {} -> {}",
                before.minute, after.minute
            ),
        ));
    }

    let config = &after.config;
    for event in &after.last_interval {
        match event {
            ValleyEvent::Fed(fed) => {
                let child = after.foragers.get(fed.forager_id);
                // Only a motherless baby gets milk from another, who has borne a child herself.
                let other_nurse = |c: &Forager| {
                    let bore = |o: &Forager| o.mother_id == Some(fed.mother_id);
                    c.mother_id.is_some_and(|m| !after.foragers[m].alive)
                        && after.foragers.iter().any(bore)
                };
                if fed.kcal < Kcal::ZERO
                    || fed.water_ml < Ml::ZERO
                    || child.is_none_or(|c| c.mother_id != Some(fed.mother_id) && !other_nurse(c))
                    || fed.forager_id == fed.mother_id
                {
                    violations.push(InvariantViolation::new(
                        InvariantKind::GenerationConsistency,
                        format!(
                            "impossible feed: child {} mother {} kcal {} ml {}",
                            fed.forager_id, fed.mother_id, fed.kcal, fed.water_ml
                        ),
                    ));
                }
            }
            ValleyEvent::TaskEnd(end) => {
                if let Some(person) = after.foragers.get(end.forager_id)
                    && milk_only(config, person, end.minute)
                    && end.ate_kcal.unwrap_or(0) > 0
                {
                    violations.push(InvariantViolation::new(
                        InvariantKind::GenerationConsistency,
                        format!(
                            "a baby on milk ate: person {} ate {}",
                            end.forager_id,
                            end.ate_kcal.unwrap_or(0)
                        ),
                    ));
                }
            }
            ValleyEvent::TaskStart(start) => {
                if let Some(person) = after.foragers.get(start.forager_id) {
                    if start.task.kind == TaskKind::Carried {
                        let ok = start.task.carrier_id.is_some_and(|cid| {
                            after.last_interval.iter().any(|ev| {
                                matches!(
                                    ev,
                                    ValleyEvent::TaskStart(w)
                                        if w.forager_id == cid
                                            && w.task.kind == TaskKind::Walk
                                            && w.task.route_id == start.task.route_id
                                            && Some(w.task.start_minute)
                                                == start.task.walk_start_minute
                                            && w.task.carried_ids.contains(&start.forager_id)
                                )
                            })
                        });
                        if !ok {
                            violations.push(InvariantViolation::new(
                                InvariantKind::GenerationConsistency,
                                format!(
                                    "carried away from their carrier's walk: person {}",
                                    start.forager_id
                                ),
                            ));
                        }
                    }
                    if matches!(
                        start.task.kind,
                        TaskKind::Pick
                            | TaskKind::Nuts
                            | TaskKind::Fish
                            | TaskKind::Gather
                            | TaskKind::Cut
                            | TaskKind::Store
                    ) && let Some(range) = person.nature.range_cm
                    {
                        // Their range lies around the home they had when they worked: the one
                        // they moved from, or the one they moved to.
                        let old = before.foragers.get(start.forager_id).map(|p| p.hearth);
                        let homes = [Some(person.hearth), old];
                        let near = |h: &PointCm| distance(start.position, *h).0 <= range.0;
                        if !homes.iter().flatten().any(near) {
                            violations.push(InvariantViolation::new(
                                InvariantKind::GenerationConsistency,
                                format!("worked beyond their range: person {}", start.forager_id),
                            ));
                        }
                    }
                }
            }
            ValleyEvent::Paired(paired) => {
                if let (Some(a), Some(b)) = (
                    after.foragers.get(paired.forager_id),
                    after.foragers.get(paired.other_id),
                ) && are_kin_foragers(&after.foragers, a, b)
                {
                    violations.push(InvariantViolation::new(
                        InvariantKind::GenerationConsistency,
                        format!(
                            "impossible pairing of kin: {} and {}",
                            paired.forager_id, paired.other_id
                        ),
                    ));
                }
            }
            ValleyEvent::Born(born) => {
                let was_pregnant = before
                    .foragers
                    .get(born.mother_id)
                    .is_some_and(|m| m.pregnancy.is_some());
                let conceived_in_interval = after.last_interval.iter().any(|ev| {
                    matches!(
                        ev,
                        ValleyEvent::Conceived(c)
                            if c.forager_id == born.mother_id && c.minute < born.minute
                    )
                });
                if !was_pregnant && !conceived_in_interval {
                    violations.push(InvariantViolation::new(
                        InvariantKind::GenerationConsistency,
                        format!("birth with no pregnancy: mother {}", born.mother_id),
                    ));
                }
            }
            ValleyEvent::Conceived(conceived) => {
                let blocked_by_nursing = after.foragers.iter().any(|child| {
                    child.mother_id == Some(conceived.forager_id)
                        // A child who has died, even at this midnight, no longer holds it off.
                        && child.death_minute.is_none_or(|died| died > conceived.minute)
                        && child.birth_minute < conceived.minute
                        && age_of(config, child, conceived.minute) < config.amenorrhea_milli_years
                        && (child.birth_minute.0 > conceived.minute.0 - MINUTES_PER_DAY
                            || (child.last_fed_minute >= 0
                                && child.last_fed_minute > conceived.minute.0 - MINUTES_PER_DAY))
                });
                if blocked_by_nursing {
                    violations.push(InvariantViolation::new(
                        InvariantKind::GenerationConsistency,
                        format!(
                            "impossible conception while nursing: person {}",
                            conceived.forager_id
                        ),
                    ));
                }
            }
            ValleyEvent::Death(death) if death.cause == DeathCause::Illness => {
                let draws = fate_draws(config, &after.foragers, death.minute);
                let expected = draws.get(&death.forager_id).copied();
                let hazard = after
                    .foragers
                    .get(death.forager_id)
                    .map(|p| death_hazard(config, age_of(config, p, death.minute)));
                let valid = expected.is_some()
                    && death.draw == expected
                    && hazard.is_some_and(|h| (expected.unwrap() as i64) < i64::from(h));
                if !valid {
                    violations.push(InvariantViolation::new(
                        InvariantKind::GenerationConsistency,
                        format!(
                            "Wrong death minute or cause for person {}",
                            death.forager_id
                        ),
                    ));
                }
            }
            _ => {}
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn balanced_snapshot<'a>(
        people: &'a [PersonBounds],
        places: &'a [PlaceBounds],
    ) -> AccountingSnapshot<'a> {
        AccountingSnapshot {
            prev_minute: Minute(0),
            now_minute: Minute(60),
            valley_size: Cm(400_000),
            energy: EnergyAccount {
                start_total_kcal: 66_000,
                harvested_kcal: 500,
                burned_kcal: 250,
                spoiled_kcal: 0,
                lost_on_death_kcal: 0,
                end_total_kcal: 66_250,
            },
            water: WaterAccount {
                start_deficit_ml: 0,
                metabolic_loss_ml: 83,
                activity_loss_ml: 160,
                drunk_ml: 200,
                died_deficit_ml: 0,
                end_deficit_ml: 43,
            },
            food_stock: StockAccount {
                label: "food",
                start_total: 10_000,
                regrown: 200,
                consumed: 500,
                spoiled_or_lost: 50,
                end_total: 9_650,
            },
            wood_stock: StockAccount {
                label: "wood",
                start_total: 1_000,
                regrown: 10,
                consumed: 5,
                spoiled_or_lost: 0,
                end_total: 1_005,
            },
            people,
            places,
        }
    }

    #[test]
    fn balanced_snapshot_passes() {
        let people = [PersonBounds {
            id: 0,
            alive: true,
            position: PointCm::new(Cm(200_000), Cm(200_000)),
            energy: Kcal(66_000),
            reserve_max: Kcal(70_000),
            water_deficit: Ml(43),
            fatal_water: Ml(6_000),
            carried_wood: Kg(0),
        }];
        let places = [PlaceBounds {
            id: 0,
            position: PointCm::new(Cm(150_000), Cm(180_000)),
            stock: 500,
            capacity: 5_400,
        }];
        let snap = balanced_snapshot(&people, &places);
        assert_eq!(check_world_invariants(&snap), Ok(()));
    }

    #[test]
    fn detects_energy_water_stock_and_clock_violations() {
        let people = [PersonBounds {
            id: 0,
            alive: true,
            position: PointCm::new(Cm(200_000), Cm(200_000)),
            energy: Kcal(66_000),
            reserve_max: Kcal(70_000),
            water_deficit: Ml(43),
            fatal_water: Ml(6_000),
            carried_wood: Kg(0),
        }];
        let places = [PlaceBounds {
            id: 0,
            position: PointCm::new(Cm(150_000), Cm(180_000)),
            stock: 6_000,
            capacity: 5_400,
        }];
        let mut snap = balanced_snapshot(&people, &places);
        snap.now_minute = Minute(-1);
        snap.energy.end_total_kcal += 1;
        snap.water.end_deficit_ml -= 1;
        snap.food_stock.end_total += 1;
        snap.wood_stock.end_total -= 1;

        let errs = check_world_invariants(&snap).expect_err("must detect all violations");
        let kinds: Vec<InvariantKind> = errs.iter().map(|e| e.kind).collect();
        assert!(kinds.contains(&InvariantKind::MonotonicClock));
        assert!(kinds.contains(&InvariantKind::EnergyConservation));
        assert!(kinds.contains(&InvariantKind::WaterConservation));
        assert!(kinds.contains(&InvariantKind::FoodStockConservation));
        assert!(kinds.contains(&InvariantKind::WoodStockConservation));
        assert!(kinds.contains(&InvariantKind::StructuralBounds));
    }
}
