//! How people come to know the kinds of shelter: they hit on the idea, see one, or are shown.

use crate::comfort::FULL;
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
    pub bark_hut: bool,
    pub post_house: bool,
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

pub const fn knows_bark_hut(person: &Forager) -> bool {
    person.shelter_lore.bark_hut
}

pub const fn knows_post_house(person: &Forager) -> bool {
    person.shelter_lore.post_house
}

pub const fn knows(person: &Forager, tier: Tier) -> bool {
    match tier {
        Tier::LeanTo => knows_lean_to(person),
        Tier::BarkHut => knows_bark_hut(person),
        Tier::PostHouse => knows_post_house(person),
    }
}

/// Whether someone does the work of a grown person, and so learns how it is done.
const fn learns(person: &Forager) -> bool {
    person.nature.work_per_mille.0 >= 1_000
}

/// Whether this kind is the next one for someone to learn: each is built on the one before.
fn next_to_learn(person: &Forager, tier: Tier) -> bool {
    learns(person)
        && !knows(person, tier)
        && tier.plainer().is_none_or(|plainer| knows(person, plainer))
}

/// Someone sees or is shown how a shelter of this kind is made.
fn learn(person: &mut Forager, tier: Tier) {
    if !learns(person) {
        return;
    }
    match tier {
        Tier::LeanTo => person.shelter_lore.lean_to = true,
        Tier::BarkHut => person.shelter_lore.bark_hut = true,
        Tier::PostHouse => person.shelter_lore.post_house = true,
    }
}

/// Someone has a shelter of this kind before them for as long as they like, with all it is built
/// on.
fn study(person: &mut Forager, tier: Tier) {
    let mut kind = Some(tier);
    while let Some(tier) = kind {
        learn(person, tier);
        kind = tier.plainer();
    }
}

fn chance_comes(state: &ValleyState, id: usize, chance: i64, minute: Minute) -> bool {
    let forager_id = id as u32;
    let kind = StreamKind::ShelterIdea { minute, forager_id };
    RngStream::for_substream(state.config.seed, kind).chance_in(chance.max(0) as u64, 1_000_000)
}

/// Whether an idea that comes `per_mille` times in 1,000 to someone of average openness comes now.
fn idea_comes(state: &ValleyState, id: usize, per_mille: PerMille, minute: Minute) -> bool {
    let openness = state.foragers[id].nature.openness_invent.0;
    chance_comes(
        state,
        id,
        i64::from(per_mille.0) * i64::from(openness),
        minute,
    )
}

/// Someone gets up. After a night in the open they may think of a roof, and after bad ones under a
/// lean-to, which they tied together with bark, of closing it with more. One night is one chance,
/// however often they woke.
pub fn wake_with_an_idea(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
) -> Option<ShelterIdeaEvent> {
    let (config, person) = (&state.config, &state.foragers[id]);
    let (tier, per_mille) = match hut_over(state, id).map(|hut| state.huts[hut].tier) {
        None => (Tier::LeanTo, config.idea_lean_to_per_mille),
        Some(Tier::LeanTo) => {
            let bad = i64::from(config.idea_bark_hut_per_mille.0) * person.discomfort() / FULL;
            (Tier::BarkHut, PerMille(bad as i32))
        }
        Some(_) => return None,
    };
    if !next_to_learn(person, tier) {
        return None;
    }
    let noon = MINUTES_PER_DAY / 2;
    let night = Minute((minute.0 + noon).div_euclid(MINUTES_PER_DAY) * MINUTES_PER_DAY - noon);
    if !idea_comes(state, id, per_mille, night) {
        return None;
    }
    learn(&mut state.foragers[id], tier);
    Some(ShelterIdeaEvent {
        minute,
        forager_id: id,
        tier,
    })
}

/// Someone has been at work on what a better kind of shelter is made of: peeling bark for a hut of
/// it, or an axe, or logs, for a house of posts. They may think of it there.
pub(crate) fn work_gives_an_idea(
    state: &mut ValleyState,
    id: usize,
    tier: Tier,
    minute: Minute,
) -> Option<ShelterIdeaEvent> {
    let per_mille = match tier {
        Tier::LeanTo => return None,
        Tier::BarkHut => state.config.idea_bark_hut_per_mille,
        Tier::PostHouse => state.config.idea_post_house_per_mille,
    };
    if !next_to_learn(&state.foragers[id], tier) || !idea_comes(state, id, per_mille, minute) {
        return None;
    }
    learn(&mut state.foragers[id], tier);
    Some(ShelterIdeaEvent {
        minute,
        forager_id: id,
        tier,
    })
}

/// What a walker sees of the shelters along their `way`: its corners, and when they get to each.
/// How a lean-to is made is plain to see. How a closed one holds together is not always.
pub fn notice_shelters(state: &mut ValleyState, id: usize, way: &[(PointCm, i64)]) {
    let person = &state.foragers[id];
    let tiers = [Tier::LeanTo, Tier::BarkHut, Tier::PostHouse];
    let Some(next) = tiers.into_iter().find(|&tier| next_to_learn(person, tier)) else {
        return;
    };
    let seen = state.huts.iter().any(|hut| {
        hut.stands()
            && hut.tier >= next
            && way
                .windows(2)
                .any(|w| away_from_line(hut.position, w[0].0, w[1].0).0 <= SEEN_CM)
    });
    let chance = i64::from(state.config.idea_seen_per_mille.0) * 1_000;
    if seen && (next == Tier::LeanTo || chance_comes(state, id, chance, state.minute)) {
        learn(&mut state.foragers[id], next);
    }
}

/// Those at their hearth know the shelter that stands there.
pub(crate) fn look_round_at_home(state: &mut ValleyState, id: usize) {
    let person = &state.foragers[id];
    if !learns(person) || knows_post_house(person) || !at_hearth(person) {
        return;
    }
    let hearth = person.hearth;
    let there = |hut: &&crate::huts::Hut| hut.hearth == hearth && hut.stands();
    if let Some(best) = state.huts.iter().filter(there).map(|hut| hut.tier).max() {
        study(&mut state.foragers[id], best);
    }
}

/// Whoever works on a shelter is shown how it is made.
pub(crate) fn work_teaches(state: &mut ValleyState, id: usize, tier: Tier) {
    study(&mut state.foragers[id], tier);
}
