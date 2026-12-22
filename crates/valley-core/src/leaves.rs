//! Leaves picked from trees or gathered from under them, the beds people make of them, and the
//! cover they put over their huts.

use crate::calendar::{day_of_year, window_days};
use crate::config::ValleyConfig;
use crate::engine::ValleyState;
use crate::forager::at_hearth;
use crate::huts::own_hut_whole;
use crate::kin::{can_walk, children_at_home, parents_at_hearth};
use crate::nature::{PersonNature, trait_factor};
use crate::places::{PlaceStocks, PlaceTable, Taken};
use crate::tasks::{ActionReason, TaskKind, night_cost_of};
use crate::trade::NIGHT_HOURS;
use crate::units::{Kcal, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};
use crate::work::warmth_at;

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
    /// Food the missing leaves have cost in cold nights since the beds and hut last had them all.
    pub cost_kcal: i64,
    /// Where the next leaves go: the thinnest bed, and then the hut.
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

/// The whole hut `id` sleeps in at their hearth: their own, else a parent's or partner's.
pub(crate) fn hut_over(state: &ValleyState, id: usize) -> Option<usize> {
    let person = &state.foragers[id];
    let mut huts = vec![person.hut_id];
    huts.extend(
        state
            .parent_huts(id)
            .into_iter()
            .filter(|&(_, hearth)| hearth == person.hearth)
            .map(|(hut, _)| hut),
    );
    huts.into_iter()
        .find(|&hut| own_hut_whole(&state.config, &state.huts, hut, person.hearth))
        .flatten()
}

/// Leaves in the bed `id` lies on at home, or skins that do the work of them. Those too small to walk share a parent's.
fn bed_of(state: &ValleyState, id: usize) -> Kg {
    let person = &state.foragers[id];
    let own = |pid: usize| {
        let owner = &state.foragers[pid];
        let leaves = if owner.bed.at == person.hearth {
            owner.bed.leaves
        } else {
            Kg::ZERO
        };
        leaves + owner.skins.as_leaves(&state.config)
    };
    if can_walk(&state.config, person) {
        return own(id);
    }
    parents_at_hearth(&state.foragers, person)
        .into_iter()
        .map(own)
        .max()
        .unwrap_or(Kg::ZERO)
        .max(own(id))
}

/// `extra` of a grown body of `reference_body_kg`, for a body of this weight.
fn for_body(config: &ValleyConfig, nature: &PersonNature, extra: Kcal) -> i64 {
    i64::from(extra.0) * i64::from(nature.weight_kg.0) / i64::from(config.reference_body_kg.0)
}

/// What an hour of the night costs `id` where they lie or sit. `personal` holds their own rates.
/// The bare ground draws heat from a sleeper, and a hut keeps out only as much of the wind as its
/// leaves cover.
pub(crate) fn night_rate(
    state: &ValleyState,
    personal: &ValleyConfig,
    id: usize,
    kind: TaskKind,
    daylight: bool,
    fire: bool,
) -> Kcal {
    let config = &state.config;
    let person = &state.foragers[id];
    let home = at_hearth(person);
    let open = night_cost_of(personal, kind, warmth_at(daylight, fire, false)).0;
    let mut rate = open;
    if home && let Some(hut) = hut_over(state, id) {
        let inside = night_cost_of(personal, kind, warmth_at(daylight, fire, true)).0;
        rate -= (open - inside) * state.huts[hut].leaves.0.min(config.hut_leaves.0)
            / config.hut_leaves.0;
    }
    if kind == TaskKind::Sleep {
        let bed = if home { bed_of(state, id).0 } else { 0 };
        let bare = (config.bed_leaves.0 - bed).clamp(0, config.bed_leaves.0);
        let extra = for_body(config, &person.nature, config.bare_ground_kcal_per_hour);
        rate += (extra * i64::from(bare) / i64::from(config.bed_leaves.0)) as i32;
    }
    Kcal(rate)
}

/// Whether a load of leaves saves more food in warmer nights than its picker would find in the
/// `minutes` it takes them.
pub fn leaves_pay(bedding: &Bedding, load: Kg, minutes: i64, food_per_hour: i32) -> bool {
    let needed = bedding.missing.0 - bedding.coming.0;
    if needed <= 0 {
        return false;
    }
    bedding.cost_kcal * i64::from(needed.min(load.0)) * 60
        > minutes * i64::from(food_per_hour) * i64::from(bedding.missing.0)
}

/// Nights of one kg that `missing` kg have been lacking, if they went one at a time every `days`.
fn nights_missed(missing: i32, days: i32) -> i64 {
    i64::from(days) * i64::from(missing) * i64::from(missing + 1) / 2
}

/// What `id` knows of the beds and the hut they see to: their own bed, those of their children who
/// have outgrown sleeping beside a parent, and the hut over them.
pub(crate) fn bedding_of(state: &ValleyState, id: usize) -> Bedding {
    let config = &state.config;
    let person = &state.foragers[id];
    let mut found = Bedding::default();
    let children = children_at_home(&state.foragers, person);
    let mut thinnest = config.bed_leaves.0;
    for who in std::iter::once(id).chain(children) {
        let sleeper = &state.foragers[who];
        if !can_walk(config, sleeper) {
            continue;
        }
        let leaves = bed_of(state, who).0;
        let missing = (config.bed_leaves.0 - leaves).max(0);
        let night = for_body(config, &sleeper.nature, config.bare_ground_kcal_per_hour)
            * i64::from(NIGHT_HOURS);
        found.missing.0 += missing;
        found.cost_kcal +=
            night * nights_missed(missing, config.bed_kg_days) / i64::from(config.bed_leaves.0);
        if leaves < thinnest {
            thinnest = leaves;
            found.next = Some(LeafPlace::Bed(who));
        }
    }
    if let Some(hut) = hut_over(state, id) {
        let missing = (config.hut_leaves.0 - state.huts[hut].leaves.0).max(0);
        let wind = if person.group_id.is_some() {
            config.fire_sleep_kcal_per_hour.0 - config.sleep_kcal_per_hour.0
        } else {
            config.cold_sleep_kcal_per_hour.0 - config.hut_sleep_kcal_per_hour.0
        };
        let sleepers = state
            .foragers
            .iter()
            .filter(|p| p.alive && p.hearth == person.hearth && hut_over(state, p.id) == Some(hut))
            .map(|p| for_body(config, &p.nature, Kcal(wind)))
            .sum::<i64>();
        found.missing.0 += missing;
        found.cost_kcal +=
            sleepers * i64::from(NIGHT_HOURS) * nights_missed(missing, config.hut_leaf_days)
                / i64::from(config.hut_leaves.0);
        if missing > 0 && found.next.is_none() {
            found.next = Some(LeafPlace::Hut(hut));
        }
    }
    // The careful feel a thin bed sooner.
    found.cost_kcal = found.cost_kcal
        * i64::from(trait_factor(
            config.conscientiousness_rule,
            person.nature.traits.conscientiousness,
        ))
        / 1_000;
    let family = parents_at_hearth(&state.foragers, person)
        .into_iter()
        .chain(children_at_home(&state.foragers, person))
        .chain(person.partner_id);
    for other in family.map(|pid| &state.foragers[pid]) {
        if !other.alive || other.hearth != person.hearth {
            continue;
        }
        let picking = other
            .task
            .as_ref()
            .is_some_and(|t| t.reason == ActionReason::GatheringLeaves);
        found.coming.0 += if picking {
            leaf_load(config, &other.nature).0.max(other.leaves.0)
        } else {
            other.leaves.0
        };
    }
    found
}

/// Lays up to `kg` of the leaves `id` carries where they are most needed.
pub(crate) fn lay_leaves(state: &mut ValleyState, id: usize, kg: i32) {
    let mut left = kg.min(state.foragers[id].leaves.0);
    while left > 0
        && let Some(place) = bedding_of(state, id).next
    {
        let room = match place {
            LeafPlace::Bed(who) => state.config.bed_leaves.0 - bed_of(state, who).0,
            LeafPlace::Hut(hut) => state.config.hut_leaves.0 - state.huts[hut].leaves.0,
        };
        let pile = match place {
            LeafPlace::Bed(who) => {
                let hearth = state.foragers[who].hearth;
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
/// `lay_leaves`, which settles it then: the thinnest bed is filled first, and the hut last.
pub fn task_lays(state: &ValleyState, id: usize) -> Vec<(LeafPlace, Kg)> {
    let config = &state.config;
    let person = &state.foragers[id];
    let Some(task) = person.task.as_ref().filter(|t| t.kind == TaskKind::Lay) else {
        return Vec::new();
    };
    let minutes = task.end_minute.0 - task.start_minute.0;
    let made = (i64::from(task.production_per_hour) * minutes).div_euclid(60) as i32;
    let mut left = made.min(person.leaves.0);
    let mut places: Vec<(LeafPlace, i32)> = std::iter::once(id)
        .chain(children_at_home(&state.foragers, person))
        .filter(|&who| can_walk(config, &state.foragers[who]))
        .map(|who| {
            (
                LeafPlace::Bed(who),
                config.bed_leaves.0 - bed_of(state, who).0,
            )
        })
        .collect();
    places.sort_by_key(|&(_, missing)| std::cmp::Reverse(missing));
    if let Some(hut) = hut_over(state, id) {
        let missing = config.hut_leaves.0 - state.huts[hut].leaves.0;
        places.push((LeafPlace::Hut(hut), missing));
    }
    places.retain_mut(|(_, missing)| {
        *missing = left.min(*missing).max(0);
        left -= *missing;
        *missing > 0
    });
    places.into_iter().map(|(at, kg)| (at, Kg(kg))).collect()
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
    for hut in &mut state.huts {
        if hut.leaves.0 > 0 && due(hut.builder_id, state.config.hut_leaf_days) {
            hut.leaves.0 -= 1;
            state.totals.rotted_leaves += 1;
        }
    }
}

/// How much of a hut's cover is there.
#[inline]
pub fn cover_of(config: &ValleyConfig, leaves: Kg) -> PerMille {
    PerMille(leaves.0.min(config.hut_leaves.0) * 1_000 / config.hut_leaves.0)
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
