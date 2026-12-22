//! How people come to know the kinds of shelter: they hit on the idea, see one, or are shown.

use crate::engine::{Forager, ValleyState};
use crate::forager::at_hearth;
use crate::hares::away_from_line;
use crate::huts::{Tier, hut_over};
use crate::rng::{RngStream, StreamKind};
use crate::units::{MINUTES_PER_DAY, Minute, PerMille, PointCm};

/// How near someone has to pass to see how a shelter is made.
const SEEN_CM: i64 = 1_500;

/// The kinds of shelter someone knows how to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShelterLore {
    pub lean_to: bool,
}

/// Someone hit on a kind of shelter that nobody showed them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShelterIdeaEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub tier: Tier,
}

pub const fn knows_lean_to(person: &Forager) -> bool {
    person.shelter_lore.lean_to
}

/// Whether someone does the work of a grown person, and so learns how it is done.
const fn learns(person: &Forager) -> bool {
    person.nature.work_per_mille.0 >= 1_000
}

/// Someone sees or is shown how a shelter of this kind is made.
fn learn(person: &mut Forager, tier: Tier) {
    if !learns(person) {
        return;
    }
    match tier {
        Tier::LeanTo => person.shelter_lore.lean_to = true,
    }
}

/// Whether an idea that comes `per_mille` times in 1,000 to someone of average openness comes now.
fn idea_comes(state: &ValleyState, id: usize, per_mille: PerMille, minute: Minute) -> bool {
    let chance = i64::from(per_mille.0) * i64::from(state.foragers[id].nature.openness_invent.0);
    let forager_id = id as u32;
    let kind = StreamKind::ShelterIdea { minute, forager_id };
    RngStream::for_substream(state.config.seed, kind).chance_in(chance.max(0) as u64, 1_000_000)
}

/// Someone gets up. After a night in the open they may think of a roof. One night is one chance,
/// however often they woke.
pub(crate) fn wake_with_an_idea(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
) -> Option<ShelterIdeaEvent> {
    let person = &state.foragers[id];
    if !learns(person) || knows_lean_to(person) || hut_over(state, id).is_some() {
        return None;
    }
    let noon = MINUTES_PER_DAY / 2;
    let night = Minute((minute.0 + noon).div_euclid(MINUTES_PER_DAY) * MINUTES_PER_DAY - noon);
    if !idea_comes(state, id, state.config.idea_lean_to_per_mille, night) {
        return None;
    }
    learn(&mut state.foragers[id], Tier::LeanTo);
    Some(ShelterIdeaEvent {
        minute,
        forager_id: id,
        tier: Tier::LeanTo,
    })
}

/// What a walker sees of the shelters along their `way`: its corners, and when they get to each.
pub fn notice_shelters(state: &mut ValleyState, id: usize, way: &[(PointCm, i64)]) {
    let person = &state.foragers[id];
    if !learns(person) || knows_lean_to(person) {
        return;
    }
    let seen = state.huts.iter().any(|hut| {
        hut.stands()
            && way
                .windows(2)
                .any(|w| away_from_line(hut.position, w[0].0, w[1].0).0 <= SEEN_CM)
    });
    if seen {
        learn(&mut state.foragers[id], Tier::LeanTo);
    }
}

/// Those at their hearth know the shelter that stands there.
pub(crate) fn look_round_at_home(state: &mut ValleyState, id: usize) {
    let person = &state.foragers[id];
    if !learns(person) || knows_lean_to(person) || !at_hearth(person) {
        return;
    }
    let hearth = person.hearth;
    if state.huts.iter().any(|h| h.hearth == hearth && h.stands()) {
        learn(&mut state.foragers[id], Tier::LeanTo);
    }
}

/// Whoever works on a shelter is shown how it is made.
pub(crate) fn work_teaches(state: &mut ValleyState, id: usize, tier: Tier) {
    learn(&mut state.foragers[id], tier);
}
