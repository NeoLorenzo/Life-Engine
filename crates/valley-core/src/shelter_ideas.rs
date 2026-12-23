//! How people come to know the kinds of shelter: they hit on the idea, see one, or are shown. Each
//! kind is a skill like any other: see [`crate::lore`].

use crate::comfort::FULL;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::forager::at_hearth;
use crate::hares::away_from_line;
use crate::huts::{Tier, hut_over};
use crate::lore::{How, ONE, Skill, learn, occurs_to, wonder};
use crate::rng::{RngStream, StreamKind};
use crate::units::{MINUTES_PER_DAY, Minute, PointCm};
use crate::year::in_a_day;

/// How near someone has to pass to see how a shelter is made.
const SEEN_CM: i64 = 1_500;

const TIERS: [Tier; 3] = [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse];

/// The skill of making a shelter of this kind.
pub const fn skill_of(tier: Tier) -> Skill {
    match tier {
        Tier::LeanTo => Skill::LeanTo,
        Tier::BarkHut => Skill::BarkHut,
        Tier::PostHouse => Skill::PostHouse,
    }
}

pub fn knows(person: &Forager, tier: Tier) -> bool {
    person.knows(skill_of(tier))
}

/// Whether someone does the work of a grown person, and so learns how it is done.
const fn learns(person: &Forager) -> bool {
    person.nature.work_per_mille.0 >= 1_000
}

/// Whom someone who looks at `hut` has it from that a shelter of this kind can be made: whoever
/// built it, else someone who lives in it.
fn shown_by(state: &ValleyState, hut: usize, tier: Tier) -> Option<usize> {
    let builder = state.huts[hut].builder_id;
    let lives_there = |p: &&Forager| p.alive && p.hut_id == Some(hut) && knows(p, tier);
    if knows(&state.foragers[builder], tier) {
        return Some(builder);
    }
    state.foragers.iter().find(lives_there).map(|p| p.id)
}

/// Someone has `hut` before them for as long as they like: they learn what a shelter of this kind
/// is made like, with all it is built on.
fn study(
    state: &mut ValleyState,
    id: usize,
    hut: usize,
    tier: Tier,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    for tier in TIERS.into_iter().filter(|&t| t <= tier) {
        if learns(&state.foragers[id])
            && !knows(&state.foragers[id], tier)
            && let Some(from) = shown_by(state, hut, tier)
        {
            let skill = skill_of(tier);
            learn(state, id, skill, How::Seen, Some(from), minute, events);
        }
    }
}

/// Someone gets up. After a night in the open they may think of a roof, and after bad ones under a
/// lean-to, which they tied together with bark, of closing it with more. One night is one chance,
/// however often they woke.
pub fn wake_with_an_idea(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let (skill, amount) = match hut_over(state, id).map(|hut| state.huts[hut].tier) {
        None => (Skill::LeanTo, ONE),
        Some(Tier::LeanTo) => {
            let bad = ONE * state.foragers[id].discomfort() / FULL;
            (Skill::BarkHut, bad)
        }
        Some(_) => return,
    };
    let noon = MINUTES_PER_DAY / 2;
    let night = Minute((minute.0 + noon).div_euclid(MINUTES_PER_DAY) * MINUTES_PER_DAY - noon);
    if occurs_to(state, id, skill, amount, night) {
        learn(state, id, skill, How::Invented, None, minute, events);
    }
}

/// Someone has been at work on what a better kind of shelter is made of: peeling bark for a hut of
/// it, or an axe, or logs, for a house of posts. They may think of it there.
pub(crate) fn work_gives_an_idea(
    state: &mut ValleyState,
    id: usize,
    tier: Tier,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    wonder(state, id, skill_of(tier), ONE, minute, events);
}

/// What a walker sees of the shelters along their `way`: its corners, and when they get to each.
/// How a lean-to is made is plain to see. How a closed one holds together is not always.
pub fn notice_shelters(
    state: &mut ValleyState,
    id: usize,
    way: &[(PointCm, i64)],
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let person = &state.foragers[id];
    let known = person.lore.known_set();
    let to_learn = |tier: &Tier| {
        let skill = skill_of(*tier);
        !known.has(skill) && known.allows(skill)
    };
    let Some(next) = TIERS.into_iter().find(to_learn).filter(|_| learns(person)) else {
        return;
    };
    let seen = state.huts.iter().position(|hut| {
        hut.stands()
            && hut.tier >= next
            && way
                .windows(2)
                .any(|w| away_from_line(hut.position, w[0].0, w[1].0).0 <= SEEN_CM)
    });
    let Some(from) = seen.and_then(|hut| shown_by(state, hut, next)) else {
        return;
    };
    let kind = StreamKind::ShelterSeen {
        minute,
        forager_id: id as u32,
    };
    let chance = i64::from(state.config.shelter_seen_per_mille.0.max(0));
    let chance = in_a_day(&state.config, chance) as u64;
    if next == Tier::LeanTo
        || RngStream::for_substream(state.config.seed, kind).chance_in(chance, 1_000)
    {
        let skill = skill_of(next);
        learn(state, id, skill, How::Seen, Some(from), minute, events);
    }
}

/// Those at their hearth know the shelter that stands there.
pub(crate) fn look_round_at_home(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let person = &state.foragers[id];
    if !learns(person) || knows(person, Tier::PostHouse) || !at_hearth(person) {
        return;
    }
    let hearth = person.hearth;
    let there = |&hut: &usize| state.huts[hut].hearth == hearth && state.huts[hut].stands();
    let best = (0..state.huts.len())
        .filter(there)
        .max_by_key(|&hut| state.huts[hut].tier);
    if let Some(hut) = best {
        study(state, id, hut, state.huts[hut].tier, minute, events);
    }
}

/// Whoever works on a shelter is shown how it is made.
pub(crate) fn work_teaches(
    state: &mut ValleyState,
    id: usize,
    hut: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    study(state, id, hut, state.huts[hut].becomes, minute, events);
}
