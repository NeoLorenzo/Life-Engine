//! Stones for flakes and axes: the pile a household keeps at its hearth, and what lies where people
//! lived before.

use std::collections::BTreeSet;

use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyState};
use crate::forager::{at_hearth, forager_load_kg};
use crate::geometry::distance_sq;
use crate::tasks::{ActionReason, TaskKind};
use crate::units::PointCm;
use crate::view::PlaceKind;

/// How many days back people go by for what they use of stones.
pub const DAYS: usize = 10;

/// The stones at the hearth of a household.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StonePile {
    pub stones: i32,
    /// How many it used on each of the last days, today first.
    pub used: [i32; DAYS],
}

impl StonePile {
    /// Whether there is nothing to tell of it.
    pub(crate) fn is_bare(&self) -> bool {
        *self == Self::default()
    }

    /// What they use in as many days as they look ahead.
    pub fn wanted(&self) -> i32 {
        self.used.iter().sum()
    }

    /// Puts `other` with this one.
    pub(crate) fn add(&mut self, other: &Self) {
        self.stones += other.stones;
        for (day, used) in self.used.iter_mut().zip(other.used) {
            *day += used;
        }
    }
}

/// Stones nobody has any more, on the ground where people lived or died.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeftStones {
    pub at: PointCm,
    pub stones: i32,
}

/// Stones `person` can take in hand where they stand.
pub fn within_reach(person: &Forager) -> i32 {
    let home = if at_hearth(person) {
        person.stone_pile.stones
    } else {
        0
    };
    person.stone + home
}

/// How many stones `person` takes along from where they lie: what their household uses in the days
/// ahead and does not have yet, but at least the one they came for, and no more than they can carry.
///
/// Walking home with a stone takes a few thousandths longer, and going for it again takes the way
/// there and back, so each that will be used is worth its weight.
pub fn to_bring(config: &ValleyConfig, person: &Forager) -> i32 {
    lacking(config, person).max(1)
}

/// How many more stones `person` has a use for and room to carry.
pub(crate) fn lacking(config: &ValleyConfig, person: &Forager) -> i32 {
    let pile = &person.stone_pile;
    let room = person.nature.load_capacity_kg.0 - forager_load_kg(config, person).0;
    (pile.wanted() - pile.stones - person.stone)
        .min(room / config.stone_kg.0.max(1))
        .max(0)
}

/// `person` uses up a stone they have within reach.
pub(crate) fn use_one(person: &mut Forager) {
    if person.stone > 0 {
        person.stone -= 1;
    } else {
        person.stone_pile.stones -= 1;
    }
    person.stone_pile.used[0] += 1;
}

/// Work on an axe left `stones` of those within reach: some were used, or one given back.
pub(crate) fn after_axe_work(person: &mut Forager, stones: i32) {
    let left = stones - within_reach(person);
    for _ in left..0 {
        use_one(person);
    }
    person.stone += left.max(0);
}

/// Whoever comes home puts their stones on the pile, with those that already lay there.
pub(crate) fn put_down(state: &mut ValleyState, id: usize) {
    let hearth = state.foragers[id].hearth;
    let found = take_left(state, hearth, i32::MAX);
    let person = &mut state.foragers[id];
    person.stone_pile.stones += std::mem::take(&mut person.stone) + found;
}

/// Leaves `stones` lying at `at`.
pub(crate) fn leave(state: &mut ValleyState, at: PointCm, stones: i32) {
    if stones == 0 {
        return;
    }
    match state.left_stones.iter_mut().find(|left| left.at == at) {
        Some(left) => left.stones += stones,
        None => state.left_stones.push(LeftStones { at, stones }),
    }
}

/// Takes up to `wanted` of the stones that were left at `at`.
pub(crate) fn take_left(state: &mut ValleyState, at: PointCm, wanted: i32) -> i32 {
    let Some(left) = state.left_stones.iter_mut().find(|left| left.at == at) else {
        return 0;
    };
    let taken = left.stones.min(wanted);
    left.stones -= taken;
    state.left_stones.retain(|left| left.stones > 0);
    taken
}

/// The nearest stones `id` sees that were left behind, unless somebody lives there now.
pub(crate) fn left_in_sight(state: &ValleyState, id: usize) -> Option<LeftStones> {
    let person = &state.foragers[id];
    let sight = i64::from(state.config.sight_radius_cm.0).pow(2) as u64;
    (state.left_stones.iter())
        .map(|left| (distance_sq(left.at, person.position), left))
        .filter(|&(away, left)| {
            away <= sight
                && !(state.foragers.iter())
                    .any(|p| p.alive && p.hearth == left.at && p.household != person.household)
        })
        .min_by_key(|&(away, left)| (away, left.at.x, left.at.y))
        .map(|(_, left)| *left)
}

/// The `people` who move away together take the stones they will use along, as far as the `grown` of
/// them can carry them, and leave the rest at `hearth`.
pub(crate) fn pack(
    state: &mut ValleyState,
    people: &BTreeSet<usize>,
    grown: &[usize],
    hearth: PointCm,
) {
    let mut pile = StonePile::default();
    for &id in people {
        pile.add(&std::mem::take(&mut state.foragers[id].stone_pile));
    }
    let first = grown[0];
    let mut lying = std::mem::take(&mut pile.stones);
    // Whoever speaks for them at the new hearth knows what they use.
    state.foragers[first].stone_pile = pile;
    let mut wanted = state.foragers[first].stone_pile.wanted();
    for &id in grown {
        let config = &state.config;
        let person = &mut state.foragers[id];
        let room = person.nature.load_capacity_kg.0 - forager_load_kg(config, person).0;
        let taken = (room / config.stone_kg.0.max(1))
            .min(wanted)
            .min(lying)
            .max(0);
        person.stone += taken;
        wanted -= taken;
        lying -= taken;
    }
    leave(state, hearth, lying);
}

/// The stones of someone who has died go to `heir`, or stay where they lie.
pub(crate) fn pass_on(state: &mut ValleyState, id: usize, heir: Option<usize>) {
    let person = &mut state.foragers[id];
    let (held, pile) = (
        std::mem::take(&mut person.stone),
        std::mem::take(&mut person.stone_pile),
    );
    let (position, hearth) = (person.position, person.hearth);
    leave(state, position, held);
    match heir {
        Some(heir) => {
            let home = state.foragers[heir].household;
            state.foragers[home].stone_pile.add(&pile);
        }
        None => leave(state, hearth, pile.stones),
    }
}

/// Midnight: another day to go by, and the oldest is forgotten.
pub(crate) fn turn_the_day(state: &mut ValleyState) {
    for person in &mut state.foragers {
        let used = &mut person.stone_pile.used;
        used.rotate_right(1);
        used[0] = 0;
    }
}

/// Whether someone gathers stones that were left behind, and not at an outcrop.
pub(crate) fn from_a_pile(kind: TaskKind, reason: ActionReason, place: Option<usize>) -> bool {
    let for_stones = matches!(
        reason,
        ActionReason::FetchingAStoneForFlakes
            | ActionReason::PickingUpAStone
            | ActionReason::FetchingAStoneToPractise
    );
    kind == TaskKind::Gather && place.is_none() && for_stones
}

/// How many stones lie where `id` gathers them, or `None` where they gather something else.
pub(crate) fn lying(
    state: &ValleyState,
    id: usize,
    reason: ActionReason,
    place: Option<usize>,
) -> Option<i32> {
    let Some(place) = place else {
        let at = state.foragers[id].position;
        return from_a_pile(TaskKind::Gather, reason, place)
            .then(|| (state.left_stones.iter().find(|l| l.at == at)).map_or(0, |l| l.stones));
    };
    (state.layout.places.kind[place] == PlaceKind::StoneOutcrop)
        .then(|| state.stocks.stone_stock[place])
}

/// Every stone people hold, keep at home or left behind.
pub(crate) fn held(state: &ValleyState) -> i64 {
    let people = (state.foragers.iter()).map(|p| i64::from(p.stone + p.stone_pile.stones));
    let left = state.left_stones.iter().map(|left| i64::from(left.stones));
    people.chain(left).sum()
}

/// Whether anybody holds, keeps or left fewer than no stones.
pub(crate) fn below_nothing(state: &ValleyState) -> bool {
    let person = |p: &Forager| p.stone < 0 || p.stone_pile.stones < 0;
    state.foragers.iter().any(person) || state.left_stones.iter().any(|left| left.stones <= 0)
}

pub(crate) fn digest(state: &ValleyState, write: &mut impl FnMut(i64)) {
    for person in &state.foragers {
        write(i64::from(person.stone_pile.stones));
        for used in person.stone_pile.used {
            write(i64::from(used));
        }
    }
    for left in &state.left_stones {
        for v in [left.at.x.0, left.at.y.0, left.stones] {
            write(i64::from(v));
        }
    }
}
