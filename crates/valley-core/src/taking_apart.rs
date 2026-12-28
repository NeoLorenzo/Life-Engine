//! Parts of a shelter nobody uses for the next one: what someone can take out of it and carry, what it
//! is worth to them, and what becomes of the rest.

use crate::config::ValleyConfig;
use crate::cord::stick_load;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::forager::forager_load_kg;
use crate::geometry::distance_sq;
use crate::huts::{Hut, MOST_SLEEPERS, Tier, hut_over, parts, stand_days};
use crate::kin::can_walk;
use crate::shelter_ideas::knows;
use crate::units::{Cm, Kg, Minute, PointCm};
use crate::wear::{Fallen, Stuff, days_left, lose};

/// Someone took parts out of a shelter that still stood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TookApartEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub hut_id: usize,
    /// What they have in their arms now.
    pub wood: Kg,
    pub bark: Cm,
    /// What broke.
    pub broken: Stuff,
}

/// A shelter nobody uses, and what someone would carry off from it in one go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OldShelter {
    pub at: PointCm,
    pub hut: usize,
    pub stands: bool,
    /// Good poles and sheets to take out, those that will break included.
    pub wood: Kg,
    pub bark: Cm,
    /// Work to get the sheets off whole.
    pub unlash: i64,
    /// What they will weigh.
    pub load: Kg,
}

/// Work to get `bark` off `hut` in sheets that can be used again.
fn unlash_minutes(config: &ValleyConfig, hut: &Hut, bark: Cm) -> i64 {
    if hut.fallen.is_some() || hut.tier == Tier::LeanTo {
        // It lies there loose.
        return 0;
    }
    let whole = hut.parts(config);
    whole.minutes * i64::from(config.hut_unlash_per_mille.0) * i64::from(bark.0)
        / (1_000 * i64::from(whole.bark.0.max(1)))
}

/// What is left of `out` once some of it broke.
const fn kept(config: &ValleyConfig, out: i32) -> i32 {
    out - (out as i64 * config.hut_break_per_mille.0 as i64 / 1_000) as i32
}

/// As much as gives `keeps` once some of it broke.
const fn to_keep(config: &ValleyConfig, keeps: i32) -> i32 {
    (keeps as i64 * 1_000 / (1_000 - config.hut_break_per_mille.0 as i64)) as i32
}

fn at_home<'a>(state: &'a ValleyState, person: &'a Forager) -> impl Iterator<Item = &'a Forager> {
    let people = state.foragers.iter();
    people.filter(|p| p.alive && p.hearth == person.hearth)
}

/// Sheets that `person` knows a use for at home, to close the shelter they have or will build, and
/// that are not there yet.
fn sheets_lacking(state: &ValleyState, person: &Forager) -> i32 {
    let config = &state.config;
    let over = hut_over(state, person.id).map(|hut| &state.huts[hut]);
    if over.is_some_and(|hut| hut.tier.closed()) || !knows(person, Tier::BarkHut) {
        return 0;
    }
    let sleepers = over.map_or_else(
        || {
            at_home(state, person)
                .filter(|p| can_walk(config, p))
                .count() as i32
        },
        |hut| hut.sleeps,
    );
    let there = state.huts.iter().filter(|h| h.hearth == person.hearth);
    let have: i32 = there.map(|h| h.sound().bark.0).sum();
    (parts(config, Tier::BarkHut, sleepers.min(MOST_SLEEPERS))
        .bark
        .0
        - have)
        .max(0)
}

/// Whether nobody lives at `hut` or has a use for what is in it, as far as `person` is concerned.
fn free_to_take(state: &ValleyState, person: &Forager, hut: &Hut) -> bool {
    let theirs = |p: &Forager| p.alive && p.hearth == hut.hearth && p.hearth != person.hearth;
    hut.unused() && !state.foragers.iter().any(theirs)
}

/// What `person` could carry off from `hut` now.
fn load_from(state: &ValleyState, person: &Forager, hut: &Hut) -> OldShelter {
    let config = &state.config;
    // Sheets at their own hearth are where they should be.
    let sheets = if hut.hearth == person.hearth {
        0
    } else {
        let coming: i32 = at_home(state, person).map(|p| p.bark.0).sum();
        (sheets_lacking(state, person) - coming).max(0)
    };
    let per_kg = config.bark_cm_per_kg.0.max(1);
    let held = forager_load_kg(config, person).0;
    let sticks = person.trip_wood.0 + (person.bark.0 + per_kg - 1) / per_kg;
    let room = (stick_load(config, person).0 - sticks)
        .min(person.nature.load_capacity_kg.0 - held)
        .max(0);
    let sound = hut.sound();
    let bark = sound.bark.0.min(to_keep(config, sheets.min(room * per_kg)));
    let sheets_kg = (kept(config, bark) + per_kg - 1) / per_kg;
    // Loose poles do not break.
    let left = room - sheets_kg;
    let poles = if hut.fallen.is_some() {
        left
    } else {
        to_keep(config, left)
    };
    let wood = sound.wood.0.min(poles).max(0);
    OldShelter {
        at: hut.position,
        hut: hut.id,
        stands: hut.fallen.is_none(),
        wood: Kg(wood),
        bark: Cm(bark.max(0)),
        unlash: unlash_minutes(config, hut, Cm(bark.max(0))),
        load: Kg(sheets_kg.max(0) + wood),
    }
}

/// The nearest shelter nobody uses that `id` sees, or began themselves, with something in it for them.
pub(crate) fn old_shelter(state: &ValleyState, id: usize) -> Option<OldShelter> {
    let person = &state.foragers[id];
    let sight = i64::from(state.config.sight_radius_cm.0).pow(2);
    let mut near: Vec<(i64, usize)> = (state.huts.iter())
        .filter(|hut| hut.unused() && hut.sound() != Stuff::default())
        .map(|hut| (distance_sq(hut.position, person.position) as i64, hut.id))
        .filter(|&(away, hut)| away <= sight || state.huts[hut].builder_id == id)
        .filter(|&(_, hut)| free_to_take(state, person, &state.huts[hut]))
        .collect();
    near.sort_unstable();
    near.into_iter()
        .map(|(_, hut)| load_from(state, person, &state.huts[hut]))
        .find(|old| old.wood.0 > 0 || old.bark.0 > 0)
}

/// Minutes `id` is at it to take a load out of `old`.
pub(crate) fn apart_minutes(state: &ValleyState, id: usize, old: &OldShelter) -> i64 {
    let pace = i64::from(state.foragers[id].skills.wood_rate.max(1));
    (old.unlash + (i64::from(old.wood.0) * 60 + pace - 1) / pace).max(1)
}

/// `id`, who worked `elapsed` minutes on the old shelter where they stand, has as much of a load out
/// of it. Its ties are cut, as bast that has dried in a knot does not tie again, and its leaves slide off.
pub(crate) fn take_apart(
    state: &mut ValleyState,
    id: usize,
    elapsed: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> i32 {
    // Somebody may have moved in or emptied it meanwhile.
    let person = &state.foragers[id];
    let load = (state.huts.iter())
        .filter(|hut| hut.position == person.position && free_to_take(state, person, hut))
        .map(|hut| load_from(state, person, hut))
        .find(|old| old.wood.0 > 0 || old.bark.0 > 0);
    let Some(load) = load else {
        return 0;
    };
    let hut = load.hut;
    let whole = apart_minutes(state, id, &load);
    let share = |amount: i32| (i64::from(amount) * elapsed.min(whole) / whole) as i32;
    let (wood, bark) = (share(load.wood.0), share(load.bark.0));
    let old = &mut state.huts[hut];
    let stood = old.fallen.is_none();
    let of_poles =
        |part: i32| (i64::from(part) * i64::from(wood) / i64::from(old.wood.0.max(1))) as i32;
    let (ties, leaves) = (of_poles(old.ties.0), of_poles(old.leaves.0));
    let config = &state.config;
    let keeps = if stood { kept(config, wood) } else { wood };
    let sheets = kept(config, bark);
    old.wood.0 -= wood;
    old.bark.0 -= bark;
    old.ties.0 -= ties;
    let ferns = crate::bracken::share_of(old.bracken, old.leaves, leaves);
    old.leaves.0 -= leaves;
    old.bracken.0 -= ferns;
    old.worn.ties.0 = old.worn.ties.0.min(old.ties.0);
    if stood && old.wood.0 <= 0 {
        // What else was in it lies in a heap.
        old.fallen = Some(Fallen {
            minute,
            sleeps: old.sleeps.max(old.planned),
        });
        (old.sleeps, old.planned, old.becomes) = (0, 0, old.tier);
        (old.worked_minutes, old.mending) = (0, None);
    }
    state.totals.rotted_leaves += i64::from(leaves);
    state.totals.rotted_bracken += i64::from(ferns);
    let broken = Stuff {
        wood: Kg(wood - keeps),
        ties: Cm(ties),
        bark: Cm(bark - sheets),
        logs: 0,
    };
    lose(state, broken);
    let person = &mut state.foragers[id];
    crate::tidy::settle_stack(person);
    person.wood.0 += keeps;
    person.trip_wood.0 += keeps;
    person.bark.0 += sheets;
    person.seconds_today.gather += elapsed * 60;
    person.seconds_worked.gather += elapsed * 60;
    if stood && wood + bark > 0 {
        events.push(ValleyEvent::TookApart(TookApartEvent {
            minute,
            forager_id: id,
            hut_id: hut,
            wood: Kg(keeps),
            bark: Cm(sheets),
            broken,
        }));
    }
    keeps
}

/// `id` is home with sheets for a shelter that is not closed, or not begun, yet: they lie in it, or in
/// a heap where it will stand.
pub(crate) fn lay_aside(state: &mut ValleyState, id: usize, minute: Minute) {
    let person = &state.foragers[id];
    let hearth = person.hearth;
    let bark = person.bark.0.min(sheets_lacking(state, person));
    if bark <= 0 {
        return;
    }
    let heap = (state.huts.iter())
        .find(|h| h.hearth == hearth && (h.stands() || h.ruined()))
        .map(|h| h.id);
    let hut = heap.unwrap_or_else(|| {
        let hut = state.huts.len();
        state.huts.push(Hut {
            id: hut,
            builder_id: id,
            hearth,
            position: hearth,
            tier: Tier::BarkHut,
            becomes: Tier::BarkHut,
            sleeps: 0,
            planned: 0,
            wood: Kg::ZERO,
            ties: Cm(0),
            bark: Cm(0),
            logs: 0,
            worked_minutes: 0,
            leaves: Kg::ZERO,
            bracken: Kg::ZERO,
            begun_minute: minute,
            abandoned_minute: None,
            worn: Stuff::default(),
            mending: None,
            renewed: Stuff::default(),
            fallen: Some(Fallen { minute, sleeps: 0 }),
        });
        hut
    });
    state.huts[hut].bark.0 += bark;
    state.foragers[id].bark.0 -= bark;
}

/// Work that went into `hut` and is lost to whoever leaves it: all but the peeling of sheets they can
/// take along. An old one is worth as much less as the days it has left.
pub(crate) fn work_lost(config: &ValleyConfig, hut: &Hut) -> i64 {
    let hours = |amount: i32, rate: i32| i64::from(amount) * 60 / i64::from(rate.max(1));
    let peeling = i64::from(hut.bark.0 / config.strip_cm_per_minute.0.max(1));
    let work = hut.parts(config).minutes
        + hut.worked_minutes
        + hours(hut.wood.0, config.wood_per_hour.0)
        + i64::from(hut.ties.0 / config.strip_cm_per_minute.0.max(1))
        + hours(hut.leaves.0, config.leaf_kg_per_hour.0)
        + hours(hut.leaves.0, config.leaf_lay_kg_per_hour.0)
        + peeling.min(unlash_minutes(config, hut, hut.bark));
    work * days_left(config, hut) / i64::from(stand_days(config, hut.tier).max(1))
}

/// Peeling that `who` saves by carrying as many of the sheets of `hut` as they can along for `walk`
/// minutes.
pub(crate) fn peeling_saved(config: &ValleyConfig, hut: &Hut, who: &Forager, walk: i64) -> i64 {
    let per_kg = config.bark_cm_per_kg.0.max(1);
    let most = to_keep(config, stick_load(config, who).0 * per_kg);
    let bark = hut.sound().bark.0.min(most);
    let sheets = kept(config, bark);
    let peeling = i64::from(sheets / config.strip_cm_per_minute.0.max(1));
    let work = unlash_minutes(config, hut, Cm(bark));
    (peeling - work - carrying(who, Kg(sheets / per_kg), walk)).max(0)
}

/// Peeling that taking the sheets in `old` saves, less the work to get them off.
pub(crate) fn sheets_save(config: &ValleyConfig, old: &OldShelter) -> i64 {
    i64::from(kept(config, old.bark.0) / config.strip_cm_per_minute.0.max(1)) - old.unlash
}

/// What it takes out of `who` to carry `load` for `walk` minutes, in minutes: as much more than
/// walking without as the load adds to what they weigh.
pub(crate) fn carrying(who: &Forager, load: Kg, walk: i64) -> i64 {
    walk * i64::from(load.0) / i64::from(who.nature.weight_kg.0.max(1))
}
