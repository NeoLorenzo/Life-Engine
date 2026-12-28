//! Kinship relatedness, closeness, home-hearth family queries, fire warmth sharing, and child
//! carrying rules ported from `archive/ts-browser-life19:src/valley/kin.ts`.

use crate::config::ValleyConfig;
use crate::engine::Forager;
use crate::social::Group;
use crate::units::PointCm;
use crate::wading::{LAND, wades};

/// Minimal parentage record needed to compute relatedness between any two individuals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Family {
    pub id: usize,
    pub mother_id: Option<usize>,
    pub father_id: Option<usize>,
}

impl Family {
    #[inline]
    pub const fn new(id: usize, mother_id: Option<usize>, father_id: Option<usize>) -> Self {
        Self {
            id,
            mother_id,
            father_id,
        }
    }

    #[inline]
    pub(crate) fn parents(self) -> [Option<usize>; 2] {
        [self.mother_id, self.father_id]
    }
}

#[inline]
const fn is_parent(parent: Family, child: Family) -> bool {
    matches!(child.mother_id, Some(id) if id == parent.id)
        || matches!(child.father_id, Some(id) if id == parent.id)
}

/// Siblings' relatedness: 500 sharing both recorded parents, 250 sharing one, else 0.
#[inline]
pub(crate) const fn siblings(a: Family, b: Family) -> i32 {
    if a.id == b.id {
        return 0;
    }
    let mother = matches!((a.mother_id, b.mother_id), (Some(ma), Some(mb)) if ma == mb);
    let father = matches!((a.father_id, b.father_id), (Some(fa), Some(fb)) if fa == fb);
    if mother && father {
        500
    } else if mother || father {
        250
    } else {
        0
    }
}

/// Relatedness in per mille from the parents recorded at birth (Life 19):
/// - 500: parent and child, or full siblings;
/// - 250: half siblings, grandparent and grandchild, or aunt/uncle and niece/nephew via a full sibling;
/// - 125: first cousins, or aunt/uncle via a half sibling;
/// - 0 otherwise. Founders have no kin.
pub fn relatedness(people: &[Family], a: Family, b: Family) -> i32 {
    if a.id == b.id {
        return 0;
    }
    if is_parent(a, b) || is_parent(b, a) {
        return 500;
    }
    let sib = siblings(a, b);
    if sib > 0 {
        return sib;
    }
    let mut best = 0;
    for (x, y) in [(a, b), (b, a)] {
        for parent_id in y.parents().into_iter().flatten() {
            let parent = people[parent_id];
            if is_parent(x, parent) {
                best = best.max(250);
            }
            let s = siblings(x, parent);
            if s == 500 {
                best = best.max(250);
            } else if s == 250 {
                best = best.max(125);
            }
        }
    }
    for pa in a.parents().into_iter().flatten() {
        for pb in b.parents().into_iter().flatten() {
            if siblings(people[pa], people[pb]) == 500 {
                best = best.max(125);
            }
        }
    }
    best
}

/// Convenience wrapper computing relatedness directly over a slice of [`Forager`] records.
pub fn relatedness_of(people: &[Forager], a: &Forager, b: &Forager) -> i32 {
    if a.id == b.id {
        return 0;
    }
    let fa = a.family();
    let fb = b.family();
    if is_parent(fa, fb) || is_parent(fb, fa) {
        return 500;
    }
    let sib = siblings(fa, fb);
    if sib > 0 {
        return sib;
    }
    let mut best = 0;
    for (x, y) in [(fa, fb), (fb, fa)] {
        for parent_id in y.parents().into_iter().flatten() {
            let parent = people[parent_id].family();
            if is_parent(x, parent) {
                best = best.max(250);
            }
            let s = siblings(x, parent);
            if s == 500 {
                best = best.max(250);
            } else if s == 250 {
                best = best.max(125);
            }
        }
    }
    for pa in fa.parents().into_iter().flatten() {
        for pb in fb.parents().into_iter().flatten() {
            if siblings(people[pa].family(), people[pb].family()) == 500 {
                best = best.max(125);
            }
        }
    }
    best
}

/// Kin: relatedness of 125 per mille or more. Kin never pair.
#[inline]
pub fn are_kin(people: &[Family], a: Family, b: Family) -> bool {
    relatedness(people, a, b) >= 125
}

/// Kin check directly over a slice of [`Forager`] records.
#[inline]
pub fn are_kin_foragers(people: &[Forager], a: &Forager, b: &Forager) -> bool {
    relatedness_of(people, a, b) >= 125
}

/// Relatedness that weighs in giving and asking: a partner counts as 500.
#[inline]
pub fn closeness(people: &[Forager], a: &Forager, b: &Forager) -> i32 {
    if a.partner_id == Some(b.id) {
        500
    } else {
        relatedness_of(people, a, b)
    }
}

/// Whether a person can walk on their own: their walking factor is at least `carry_below_per_mille`.
#[inline]
pub const fn can_walk(config: &ValleyConfig, person: &Forager) -> bool {
    person.nature.walk_per_mille.0 >= config.carry_below_per_mille.0
}

/// Whether others carry `child`: one who cannot walk, or, while their home moves, one too small to
/// wade, who would have to go round every river alone.
pub const fn is_carried(config: &ValleyConfig, child: &Forager) -> bool {
    !can_walk(config, child) || (child.on_the_move && wades(&child.nature) == LAND)
}

#[inline]
const fn same_hearth(a: PointCm, b: PointCm) -> bool {
    a.x.0 == b.x.0 && a.y.0 == b.y.0
}

/// Whether nobody looks after `child`: they are under 18, both their parents are dead, and they
/// have neither a partner nor anybody who took them in.
pub(crate) fn needs_raising(foragers: &[Forager], child: &Forager) -> bool {
    child.alive
        && child.nature.work_per_mille.0 < 1_000
        && child.raised_by.is_none()
        && child.partner_id.is_none()
        && !(child.family().parents().into_iter().flatten()).any(|id| foragers[id].alive)
}

/// Living children of `person`, their own and those they took in, who share their hearth, in ID
/// order.
pub fn children_at_home(foragers: &[Forager], person: &Forager) -> Vec<usize> {
    let parent = person.family();
    foragers
        .iter()
        .filter(|child| {
            child.alive
                && (is_parent(parent, child.family()) || child.raised_by == Some(person.id))
                && same_hearth(person.hearth, child.hearth)
        })
        .map(|child| child.id)
        .collect()
}

/// The parents of `person` and whoever took them in.
fn raisers(person: &Forager) -> impl Iterator<Item = usize> {
    [person.mother_id, person.father_id, person.raised_by]
        .into_iter()
        .flatten()
}

/// Whether `person` shares the hearth of a living parent or of whoever took them in; such a person
/// founds and joins groups only with them.
pub fn lives_with_parent(foragers: &[Forager], person: &Forager) -> bool {
    raisers(person).any(|id| {
        let parent = &foragers[id];
        parent.alive && same_hearth(parent.hearth, person.hearth)
    })
}

/// IDs of living parents, or of whoever took them in, who share `person`'s hearth.
pub fn parents_at_hearth(foragers: &[Forager], person: &Forager) -> Vec<usize> {
    raisers(person)
        .filter(|&id| {
            let parent = &foragers[id];
            parent.alive && same_hearth(parent.hearth, person.hearth)
        })
        .collect()
}

/// Whether a fire warms someone: the one they sit at away from home, else their group's, or with no
/// group their own or that of an ungrouped living parent or carer at their hearth.
pub fn fire_warms(foragers: &[Forager], groups: &[Group], person: &Forager) -> bool {
    if !crate::forager::at_hearth(person)
        && let Some(burns) = crate::evenings::fire_away_burns(foragers, groups, person)
    {
        return burns;
    }
    match person.group_id {
        Some(group_id) => groups[group_id].fire_lit,
        None => {
            person.warm
                || raisers(person).any(|id| {
                    let parent = &foragers[id];
                    parent.alive
                        && same_hearth(parent.hearth, person.hearth)
                        && parent.group_id.is_none()
                        && parent.warm
                })
        }
    }
}

/// Person who carries a child who cannot walk: their mother if living, else their father if
/// living, else whoever took them in. While nobody has, it is the eldest of the brothers and sisters
/// left with them who can walk and is strong enough.
pub fn carrier_of(config: &ValleyConfig, foragers: &[Forager], child: &Forager) -> Option<usize> {
    let living = |id: &usize| foragers[*id].alive;
    child
        .mother_id
        .filter(living)
        .or(child.father_id.filter(living))
        .or(child.raised_by)
        .or_else(|| {
            foragers
                .iter()
                .filter(|other| {
                    siblings(child.family(), other.family()) > 0
                        && other.id != child.id
                        && same_hearth(other.hearth, child.hearth)
                        && needs_raising(foragers, other)
                        && can_walk(config, other)
                        && other.nature.load_capacity_kg.0 >= child.nature.weight_kg.0
                })
                .min_by_key(|other| (other.birth_minute, other.id))
                .map(|other| other.id)
        })
}

/// IDs of living kin who share `person`'s hearth.
pub fn kin_at_hearth(foragers: &[Forager], person: &Forager) -> Vec<usize> {
    foragers
        .iter()
        .filter(|other| {
            other.alive
                && other.id != person.id
                && same_hearth(person.hearth, other.hearth)
                && are_kin_foragers(foragers, person, other)
        })
        .map(|other| other.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relatedness_covers_full_life19_pedigree_table() {
        // 0, 1: founders (grandparents)
        // 2, 3: full siblings (children of 0, 1)
        // 4: half sibling of 2, 3 (child of 0, 5)
        // 6: outsider
        // 7: child of 2, 6 (niece/nephew of 3 and 4; grandchild of 0, 1)
        // 8: outsider
        // 9: child of 3, 8 (first cousin of 7)
        let people = vec![
            Family::new(0, None, None),
            Family::new(1, None, None),
            Family::new(2, Some(0), Some(1)),
            Family::new(3, Some(0), Some(1)),
            Family::new(4, Some(0), Some(5)),
            Family::new(5, None, None),
            Family::new(6, None, None),
            Family::new(7, Some(2), Some(6)),
            Family::new(8, None, None),
            Family::new(9, Some(3), Some(8)),
        ];
        assert_eq!(relatedness(&people, people[0], people[0]), 0);
        assert_eq!(relatedness(&people, people[0], people[1]), 0);
        assert_eq!(relatedness(&people, people[0], people[2]), 500);
        assert_eq!(relatedness(&people, people[2], people[3]), 500);
        assert_eq!(relatedness(&people, people[2], people[4]), 250);
        assert_eq!(relatedness(&people, people[0], people[7]), 250);
        assert_eq!(relatedness(&people, people[3], people[7]), 250);
        assert_eq!(relatedness(&people, people[4], people[7]), 125);
        assert_eq!(relatedness(&people, people[7], people[9]), 125);
        assert!(!are_kin(&people, people[0], people[1]));
        assert!(are_kin(&people, people[7], people[9]));
        assert!(!are_kin(&people, people[6], people[8]));
    }
}
