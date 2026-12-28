//! Where partners of one camp live together, and whether there is a place there for whoever moves in.

use crate::engine::ValleyState;
use crate::forager::{Partner, food_per_hour};
use crate::huts::{hut_over, settle_places};
use crate::kin::{can_walk, children_at_home};
use crate::mushrooms::is_ill;
use crate::units::Minute;
use crate::wake::address;

/// Partners who still live at two hearths of one camp.
struct Couple {
    /// Whose hearth will be that of both.
    stays: usize,
    moves: usize,
    /// Whoever moves, with the children who live with them.
    movers: Vec<usize>,
    /// Whether all of them would have a place there.
    fits: bool,
}

/// How well the partner of `id` works, if the two share a stock and nothing keeps the partner from
/// work for the household: hunger, illness or a child's years.
pub(crate) fn partner_seen(state: &ValleyState, id: usize, minute: Minute) -> Option<Partner> {
    let me = &state.foragers[id];
    let other = &state.foragers[me.partner_id?];
    let able = other.alive
        && other.household == me.household
        && other.nature.work_per_mille.0 >= 1_000
        && !other.hungry
        && !is_ill(other, minute);
    able.then(|| Partner {
        food: food_per_hour(&state.config, &other.skills, minute),
        wood: other.skills.wood_rate,
        building: other.skills.build_pace,
    })
}

/// `id` and their partner, if they live at two hearths of one camp. Whoever has the smaller shelter
/// moves, unless only the other way there is a place for all.
fn apart(state: &ValleyState, id: usize) -> Option<Couple> {
    let people = &state.foragers;
    let pid = people[id].partner_id?;
    let (p, o) = (&people[id], &people[pid]);
    if p.hearth == o.hearth || p.group_id.is_none() || p.group_id != o.group_id {
        return None;
    }
    let couple = |stays: usize, moves: usize| {
        let hearth = people[stays].hearth;
        let mut movers = children_at_home(people, &people[moves]);
        movers.push(moves);
        let walks = |id: usize| can_walk(&state.config, &people[id]);
        let there = people.iter().filter(|p| p.alive && p.hearth == hearth);
        let sleepers = there.filter(|p| walks(p.id)).count()
            + movers.iter().filter(|&&mover| walks(mover)).count();
        let huts = state.huts.iter();
        let huts = huts.filter(|hut| hut.hearth == hearth && hut.stands());
        let places: i32 = huts.map(|hut| hut.sleeps).sum();
        Couple {
            stays,
            moves,
            movers,
            fits: places as usize >= sleepers,
        }
    };
    let places = |who: usize| hut_over(state, who).map_or(0, |hut| state.huts[hut].sleeps);
    let first = if (places(id), pid) >= (places(pid), id) {
        couple(id, pid)
    } else {
        couple(pid, id)
    };
    if first.fits {
        return Some(first);
    }
    let other = couple(first.moves, first.stays);
    Some(if other.fits { other } else { first })
}

/// Those who will live with `id` once there is a place for them, and keep their own roof until then.
pub(crate) fn wait_for_a_place(state: &ValleyState, id: usize) -> Vec<usize> {
    apart(state, id)
        .filter(|c| c.stays == id && !c.fits && hut_over(state, c.moves).is_some())
        .map_or_else(Vec::new, |c| c.movers)
}

/// Partners in one camp live at one hearth: one of them moves in with the other, bringing the children
/// who live with them. Nobody leaves a roof for a hearth without a place for them. Returns whether
/// anybody moved.
pub(crate) fn move_in_with_partner(state: &mut ValleyState, id: usize, minute: Minute) -> bool {
    let Some(couple) = apart(state, id) else {
        return false;
    };
    if !couple.fits && hut_over(state, couple.moves).is_some() {
        return false;
    }
    let hearth = state.foragers[couple.stays].hearth;
    for mover in couple.movers {
        state.foragers[mover].hearth = hearth;
        if mover != id {
            address(state, mover, minute);
        }
    }
    settle_places(state, hearth);
    true
}
