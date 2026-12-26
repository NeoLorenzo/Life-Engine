//! Leaves picked from trees or gathered from under them, the beds people make of them, and the
//! cover they put over their huts.

use crate::calendar::{day_of_year, window_days};
use crate::comfort::{LEAVES, worth};
use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyState};
use crate::forager::at_hearth;
use crate::huts::{Hut, hut_leaves, hut_over, wind_kcal_per_hour};
use crate::kin::{can_walk, children_at_home, parents_at_hearth};
use crate::nature::{PersonNature, trait_factor};
use crate::places::{PlaceStocks, PlaceTable, Taken};
use crate::tasks::{ActionReason, TaskKind, Warmth, night_cost_of_rates};
use crate::trade::NIGHT_HOURS;
use crate::units::{Kcal, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};
use crate::wear::kept_out;
use crate::work::warmth_at;
use crate::year::{natural_days, share_of_year};

/// A pile of leaves someone sleeps on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bed {
    pub at: PointCm,
    pub leaves: Kg,
}

/// Where a load of leaves goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeafPlace {
    /// The bed of this person.
    Bed(usize),
    /// Over this hut.
    Hut(usize),
}

/// What someone knows of the leaves their beds and hut lack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bedding {
    /// Leaves that would fill the beds and cover the hut.
    pub missing: Kg,
    /// How many of those would keep someone warmer. They go down first; the rest only make a bed of
    /// skins softer.
    pub colder: Kg,
    /// Food the missing leaves have cost in cold nights since the beds and hut last had them all.
    pub cost_kcal: i64,
    /// Work that the comfort of a soft bed was worth over the same nights, in thousandths of a
    /// minute.
    pub comfort: i64,
    /// Where the next leaves go.
    pub next: Option<LeafPlace>,
    /// Leaves others of the household are bringing already.
    pub coming: Kg,
}

/// Leaves within reach on or under one untouched tree: all of them while it is in leaf, and less
/// each day as they rot on the ground after the fall.
pub fn leaves_of_a_tree(config: &ValleyConfig, minute: Minute) -> Kg {
    let day = day_of_year(config, minute);
    let (start, end) = window_days(config.days_per_year, config.leaf_season);
    if day < start {
        return Kg::ZERO;
    }
    let winter = (i64::from(config.days_per_year) - end).max(1);
    let left = (i64::from(config.days_per_year) - day).clamp(0, winter);
    Kg((i64::from(config.leaf_kg_per_year.0) * left / winter) as i32)
}

impl PlaceStocks {
    /// Leaves already picked at one stand of trees, or lost with a felled tree.
    pub fn leaves_gone(&self, places: &PlaceTable, id: usize, per_tree: Kg) -> i32 {
        let plants = places.plants(id);
        self.trees
            .range(plants.start as u32..plants.end as u32)
            .map(|(_, tree)| per_tree.0 - tree.leaves_left(per_tree))
            .sum()
    }

    /// Picks up to `wanted` kg of leaves, from the tree nearest to `from` first.
    pub fn take_leaves(
        &mut self,
        config: &ValleyConfig,
        places: &PlaceTable,
        id: usize,
        wanted: i32,
        from: PointCm,
        per_tree: Kg,
    ) -> Taken {
        let mut taken = Taken::default();
        for tree in places.plants_from(id, from) {
            if taken.amount >= wanted {
                break;
            }
            let mut state = self.tree(config, tree);
            let some = (wanted - taken.amount).min(state.leaves_left(per_tree));
            if some > 0 {
                state.leaves_taken += some;
                self.set_tree(config, tree, state);
                taken.amount += some;
                taken.last = Some(tree);
            }
        }
        taken
    }
}

/// Leaves someone takes in one go: they are bulky before they are heavy.
#[inline]
pub fn leaf_load(config: &ValleyConfig, nature: &PersonNature) -> Kg {
    Kg(config.leaf_load.0.min(nature.load_capacity_kg.0))
}

/// Leaves in the bed `id` lies on at home, or skins that do the work of them.
fn bed_of(state: &ValleyState, id: usize) -> Kg {
    let owner = &state.foragers[bed_owner(state, id)];
    leaves_in(owner, state.foragers[id].hearth) + owner.skins.as_leaves(&state.config)
}

/// The bed `id` has at home, against a whole one, in per mille. A soaked one keeps in half the
/// warmth.
pub(crate) fn bed_share(state: &ValleyState, id: usize) -> i64 {
    let whole = i64::from(state.config.bed_leaves.0).max(1);
    let dry = (i64::from(bed_of(state, id).0) * 1_000 / whole).min(1_000);
    let wet = i64::from(state.foragers[bed_owner(state, id)].bed_wet);
    dry * (2_000 - wet) / 2_000
}

fn leaves_in(owner: &Forager, hearth: PointCm) -> Kg {
    if owner.bed.at == hearth {
        owner.bed.leaves
    } else {
        Kg::ZERO
    }
}

/// Whose bed `id` lies in at home. Those too small to walk share the better of their parents'.
fn bed_owner(state: &ValleyState, id: usize) -> usize {
    let person = &state.foragers[id];
    if can_walk(&state.config, person) {
        return id;
    }
    let good = |&pid: &usize| {
        let owner = &state.foragers[pid];
        leaves_in(owner, person.hearth) + owner.skins.as_leaves(&state.config)
    };
    let parents = parents_at_hearth(&state.foragers, person);
    std::iter::once(id)
        .chain(parents)
        .max_by_key(good)
        .unwrap_or(id)
}

/// The leaves and the soft skins `id` lies on at home, each as a share of a whole bed.
pub fn bed_parts(state: &ValleyState, id: usize) -> (PerMille, PerMille) {
    let config = &state.config;
    let owner = &state.foragers[bed_owner(state, id)];
    let share = |amount: i32, whole: i32| PerMille(amount.min(whole) * 1_000 / whole.max(1));
    (
        share(
            leaves_in(owner, state.foragers[id].hearth).0,
            config.bed_leaves.0,
        ),
        share(owner.skins.soft, config.bed_skins),
    )
}

/// `extra` of a grown body of `reference_body_kg`, for a body of this weight.
pub(crate) fn for_body(config: &ValleyConfig, nature: &PersonNature, extra: Kcal) -> i64 {
    i64::from(extra.0) * i64::from(nature.weight_kg.0) / i64::from(config.reference_body_kg.0)
}

/// What an hour of the night costs `id` where they lie or sit. `personal` holds their own rates.
/// The bare ground draws heat from a sleeper, and a hut keeps out only as much of the wind as its
/// leaves cover.
pub(crate) fn night_rate(
    state: &ValleyState,
    id: usize,
    kind: TaskKind,
    daylight: bool,
    fire: bool,
) -> Kcal {
    let config = &state.config;
    let person = &state.foragers[id];
    let rates = &person.nature.rates;
    if config.weather {
        // What the cold asks on top comes from the weather, in `heat.rs`.
        return night_cost_of_rates(rates, kind, Warmth::FireAndHut);
    }
    let home = at_hearth(person);
    let open = night_cost_of_rates(rates, kind, warmth_at(daylight, fire, false)).0;
    let mut rate = open;
    if home && let Some(hut) = hut_over(state, id) {
        let hut = &state.huts[hut];
        let warmth = match warmth_at(daylight, fire, true) {
            Warmth::Hut if hut.tier.closed() => Warmth::ClosedHut,
            warmth => warmth,
        };
        let inside = night_cost_of_rates(rates, kind, warmth).0;
        rate -= (open - inside) * cover_of(config, hut).0 / 1_000;
    }
    if kind == TaskKind::Sleep {
        let bed = if home { bed_of(state, id).0 } else { 0 };
        let bare = (config.bed_leaves.0 - bed).clamp(0, config.bed_leaves.0);
        let extra = for_body(config, &person.nature, config.bare_ground_kcal_per_hour);
        rate += (extra * i64::from(bare) / i64::from(config.bed_leaves.0)) as i32;
    }
    Kcal(rate)
}

/// Whether a load of leaves is worth more, in food saved in warmer nights and in comfort, than what
/// its picker would find in the `minutes` it takes them.
pub fn leaves_pay(bedding: &Bedding, load: Kg, minutes: i64, food_per_hour: i32) -> bool {
    let needed = bedding.missing.0 - bedding.coming.0;
    if needed <= 0 {
        return false;
    }
    let food_per_hour = i64::from(food_per_hour);
    let share = |of: Kg| i64::from((of.0 - bedding.coming.0).clamp(0, load.0));
    let (colder, missing) = (
        i64::from(bedding.colder.0).max(1),
        i64::from(bedding.missing.0).max(1),
    );
    let warmth = bedding.cost_kcal * 60 * share(bedding.colder) * missing;
    let comfort = bedding.comfort * food_per_hour / 1_000 * share(bedding.missing) * colder;
    warmth + comfort > minutes * food_per_hour * missing * colder
}

/// Nights of one kg that `missing` kg have been lacking, if they went one at a time every `days`.
fn nights_missed(missing: i32, days: i32) -> i64 {
    i64::from(days) * i64::from(missing) * i64::from(missing + 1) / 2
}

/// Leaves in kg that the bed of `who` lacks, and how many of those would keep them warmer. Soft
/// skins keep the cold of the ground out as well as leaves do, but are not as soft to lie on.
fn bed_lacks(state: &ValleyState, who: usize) -> (i32, i32) {
    let full = state.config.bed_leaves.0;
    let sleeper = &state.foragers[who];
    let leaves = leaves_in(sleeper, sleeper.hearth).0;
    let warm = bed_of(state, who).0;
    ((full - leaves).max(0), (full - warm).max(0))
}

/// Where the leaves `id` brings go, in order, and how many kg each place has room for: the beds that
/// are cold, the thinnest first, then the hut, and last under the skins of those who are warm.
fn leaves_go(state: &ValleyState, id: usize) -> Vec<(LeafPlace, i32)> {
    let person = &state.foragers[id];
    let beds: Vec<(usize, i32, i32)> = std::iter::once(id)
        .chain(children_at_home(&state.foragers, person))
        .filter(|&who| can_walk(&state.config, &state.foragers[who]))
        .map(|who| {
            let (missing, colder) = bed_lacks(state, who);
            (who, colder.min(missing), missing - colder.min(missing))
        })
        .collect();
    let mut cold: Vec<_> = beds.iter().map(|b| (LeafPlace::Bed(b.0), b.1)).collect();
    cold.sort_by_key(|&(_, kg)| std::cmp::Reverse(kg));
    let mut soft: Vec<_> = beds.iter().map(|b| (LeafPlace::Bed(b.0), b.2)).collect();
    soft.sort_by_key(|&(_, kg)| std::cmp::Reverse(kg));
    let hut = hut_over(state, id).map(|hut| {
        (
            LeafPlace::Hut(hut),
            state.huts[hut].leaves_missing(&state.config),
        )
    });
    cold.into_iter()
        .chain(hut)
        .chain(soft)
        .filter(|&(_, kg)| kg > 0)
        .collect()
}

/// What `id` knows of the beds and the hut they see to: their own bed, those of their children who
/// have outgrown sleeping beside a parent, and the hut over them.
pub(crate) fn bedding_of(state: &ValleyState, id: usize) -> Bedding {
    let config = &state.config;
    let person = &state.foragers[id];
    let hearth = person.hearth;
    let mut found = Bedding::default();
    let mut best_cold: (i32, Option<LeafPlace>) = (0, None);
    let mut best_soft: (i32, Option<LeafPlace>) = (0, None);
    let bed_full = i64::from(config.bed_leaves.0);

    let mut weigh_sleeper = |who: usize, sleeper: &Forager| {
        if !can_walk(config, sleeper) {
            return;
        }
        let (missing, colder) = bed_lacks(state, who);
        let cold_need = colder.min(missing);
        let soft_need = missing - cold_need;
        if cold_need > best_cold.0 {
            best_cold = (cold_need, Some(LeafPlace::Bed(who)));
        }
        if soft_need > best_soft.0 {
            best_soft = (soft_need, Some(LeafPlace::Bed(who)));
        }
        let night = for_body(
            config,
            &sleeper.nature,
            state.felt.bare_ground_kcal_per_hour,
        ) * i64::from(NIGHT_HOURS);
        found.missing.0 += missing;
        found.colder.0 += cold_need;
        found.cost_kcal += night * nights_missed(colder, config.bed_kg_days) / bed_full;
        found.comfort +=
            worth(config, sleeper, LEAVES) * nights_missed(missing, config.bed_kg_days) / bed_full;
    };

    weigh_sleeper(id, person);
    let hut = hut_over(state, id);
    let mut hut_sleepers_wind = 0i64;
    let wind = if hut.is_some() {
        wind_kcal_per_hour(&state.felt, person)
    } else {
        Kcal::ZERO
    };
    let mother = person.mother_id;
    let father = person.father_id;
    let partner = person.partner_id;

    for other in &state.foragers {
        if !other.alive || other.hearth != hearth {
            continue;
        }
        if let Some(h) = hut
            && hut_over(state, other.id) == Some(h)
        {
            hut_sleepers_wind += for_body(config, &other.nature, wind);
        }
        let is_child = other.mother_id == Some(id) || other.father_id == Some(id);
        if is_child {
            weigh_sleeper(other.id, other);
        }
        let is_parent = mother == Some(other.id) || father == Some(other.id);
        let is_partner = partner == Some(other.id);
        if is_parent || is_child || is_partner {
            // Count once per relation (preserving `parents.chain(children).chain(partner)`).
            let times = usize::from(is_parent) + usize::from(is_child) + usize::from(is_partner);
            let picking = other
                .task
                .as_ref()
                .is_some_and(|t| t.reason == ActionReason::GatheringLeaves);
            let contrib = if picking {
                leaf_load(config, &other.nature).0.max(other.leaves.0)
            } else {
                other.leaves.0
            };
            found.coming.0 += contrib * times as i32;
        }
    }

    let mut hut_place: Option<LeafPlace> = None;
    if let Some(hut) = hut {
        let full = state.huts[hut].full_cover(config).0;
        let missing = state.huts[hut].leaves_missing(config);
        if missing > 0 {
            hut_place = Some(LeafPlace::Hut(hut));
        }
        found.missing.0 += missing;
        found.colder.0 += missing;
        found.cost_kcal +=
            hut_sleepers_wind * i64::from(NIGHT_HOURS) * nights_uncovered(config, missing, full)
                / i64::from(full);
    }
    found.next = best_cold.1.or(hut_place).or(best_soft.1);
    // The careful feel a thin bed sooner.
    found.cost_kcal = found.cost_kcal
        * i64::from(trait_factor(
            config.conscientiousness_rule,
            person.nature.traits.conscientiousness,
        ))
        / 1_000;
    found
}

/// Lays up to `kg` of the leaves `id` carries where they are most needed.
pub(crate) fn lay_leaves(state: &mut ValleyState, id: usize, kg: i32) {
    let mut left = kg.min(state.foragers[id].leaves.0);
    for (place, room) in leaves_go(state, id) {
        if left <= 0 {
            break;
        }
        let pile = match place {
            LeafPlace::Bed(who) => {
                let hearth = state.foragers[who].hearth;
                if state.foragers[who].bed.at != hearth {
                    state.foragers[who].bed_wet = 0;
                }
                let bed = &mut state.foragers[who].bed;
                if bed.at != hearth {
                    state.totals.rotted_leaves += i64::from(bed.leaves.0);
                    *bed = Bed {
                        at: hearth,
                        leaves: Kg::ZERO,
                    };
                }
                &mut bed.leaves
            }
            LeafPlace::Hut(hut) => &mut state.huts[hut].leaves,
        };
        let laid = left.min(room);
        pile.0 += laid;
        left -= laid;
        state.foragers[id].leaves.0 -= laid;
    }
}

/// Where the leaves someone is laying will be by the end of the task, in the order they go down. As
/// `lay_leaves`, which settles it then.
pub fn task_lays(state: &ValleyState, id: usize) -> Vec<(LeafPlace, Kg)> {
    let person = &state.foragers[id];
    let Some(task) = person.task.as_ref().filter(|t| t.kind == TaskKind::Lay) else {
        return Vec::new();
    };
    let minutes = task.end_minute.0 - task.start_minute.0;
    let made = (i64::from(task.production_per_hour) * minutes).div_euclid(60) as i32;
    let mut left = made.min(person.leaves.0);
    let mut lays: Vec<(LeafPlace, Kg)> = Vec::new();
    for (at, room) in leaves_go(state, id) {
        let laid = left.min(room);
        left -= laid;
        match lays.iter_mut().find(|(place, _)| *place == at) {
            _ if laid == 0 => {}
            Some((_, kg)) => kg.0 += laid,
            None => lays.push((at, Kg(laid))),
        }
    }
    lays
}

/// Midnight pass: beds are crushed and hut covers rot, a kg at a time and on different days for
/// different people.
pub(crate) fn crush_beds_and_covers(state: &mut ValleyState, minute: Minute) {
    let day = minute.0.div_euclid(MINUTES_PER_DAY);
    let due = |id: usize, days: i32| (day + id as i64).rem_euclid(i64::from(days)) == 0;
    for person in &mut state.foragers {
        if person.bed.leaves.0 > 0 && due(person.id, state.config.bed_kg_days) {
            person.bed.leaves.0 -= 1;
            state.totals.rotted_leaves += 1;
        }
    }
    // Leaves under bark stay dry.
    for hut in state.huts.iter_mut().filter(|hut| !hut.tier.closed()) {
        let full = hut_leaves(&state.config, hut.sleeps.max(1)).0;
        let days = i64::from(cover_kg_days(&state.config, full));
        let due = |day: &i64| (day + hut.builder_id as i64).rem_euclid(days) == 0;
        let rotted = natural_days(&state.config, minute).filter(due).count() as i32;
        let rotted = rotted.min(hut.leaves.0);
        hut.leaves.0 -= rotted;
        state.totals.rotted_leaves += i64::from(rotted);
    }
}

/// Natural days in which a kg of a cover that takes `full` kg rots.
const fn cover_kg_days(config: &ValleyConfig, full: i32) -> i32 {
    let days = config.hut_cover_days / full;
    if days < 1 { 1 } else { days }
}

/// Nights of one kg missing from a cover that takes `full` kg, which rots by nature's clock.
fn nights_uncovered(config: &ValleyConfig, missing: i32, full: i32) -> i64 {
    let natural = nights_missed(missing, cover_kg_days(config, full));
    share_of_year(config.days_per_year, natural)
}

/// How much of the wind a shelter keeps out: as much as its leaves or bark do, and no more than the
/// poles and ties that hold them.
#[inline]
pub fn cover_of(config: &ValleyConfig, hut: &Hut) -> PerMille {
    let frame = kept_out(config, hut);
    if hut.tier.closed() {
        return frame;
    }
    let full = hut.full_cover(config).0.max(1);
    PerMille(hut.leaves.0.min(full) * 1_000 / full).min(frame)
}

/// Leaves someone was carrying are dropped where they are.
pub(crate) fn drop_leaves(state: &mut ValleyState, id: usize) {
    let dropped = std::mem::replace(&mut state.foragers[id].leaves, Kg::ZERO);
    state.totals.rotted_leaves += i64::from(dropped.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::run_day_of;

    fn at(config: &ValleyConfig, per_mille: i64) -> Minute {
        let day = i64::from(config.days_per_year) * per_mille / 1_000;
        Minute::from_days(run_day_of(config, 1, day))
    }

    #[test]
    fn trees_are_bare_in_early_spring_and_their_litter_rots_over_winter() {
        let c = ValleyConfig::default();
        assert_eq!(leaves_of_a_tree(&c, at(&c, 20)), Kg::ZERO);
        assert_eq!(leaves_of_a_tree(&c, at(&c, 300)), c.leaf_kg_per_year);
        assert_eq!(leaves_of_a_tree(&c, at(&c, 700)), c.leaf_kg_per_year);
        let winter = leaves_of_a_tree(&c, at(&c, 860));
        assert!(winter > Kg::ZERO && winter < c.leaf_kg_per_year);
        assert!(leaves_of_a_tree(&c, at(&c, 990)) <= Kg(1));
    }

    #[test]
    fn a_thin_bed_costs_more_the_longer_it_is_left() {
        assert_eq!(nights_missed(0, 3), 0);
        assert_eq!(nights_missed(1, 3), 3);
        assert_eq!(nights_missed(10, 3), 165);
    }
}
