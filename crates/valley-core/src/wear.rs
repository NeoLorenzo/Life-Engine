//! How shelters wear, how people mend them, and what becomes of those nobody mends: every day some
//! of the poles, ties, bark and logs in one go bad, until it comes down and rots away where it lies.

use crate::comfort::of_a_mended_roof;
use crate::config::ValleyConfig;
use crate::cord::{Job, bark_peels, tie_up};
use crate::engine::{ValleyEvent, ValleyState};
use crate::geometry::distance_sq;
use crate::huts::{
    FallEvent, Hut, Parts, Roof, Tier, hut_over, parts, ready_minutes, stand_days, whole_minutes,
    wind_kcal_per_hour,
};
use crate::leaves::for_body;
use crate::shelter_ideas::knows;
use crate::tasks::{TaskKind, TaskRecord};
use crate::trade::NIGHT_HOURS;
use crate::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PerMille, PointCm};

/// Poles, ties, bark and logs of a shelter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stuff {
    pub wood: Kg,
    /// Strips and cord.
    pub ties: Cm,
    /// Sheets of bark, as the length of strip they would have made.
    pub bark: Cm,
    pub logs: i32,
}

impl Stuff {
    const fn all(self) -> [i32; 4] {
        [self.wood.0, self.ties.0, self.bark.0, self.logs]
    }

    const fn of([wood, ties, bark, logs]: [i32; 4]) -> Self {
        Self {
            wood: Kg(wood),
            ties: Cm(ties),
            bark: Cm(bark),
            logs,
        }
    }

    pub(crate) const fn add(&mut self, more: Self) {
        self.wood.0 += more.wood.0;
        self.ties.0 += more.ties.0;
        self.bark.0 += more.bark.0;
        self.logs += more.logs;
    }

    const fn whole(parts: &Parts) -> Self {
        Self {
            wood: parts.wood,
            ties: parts.ties,
            bark: parts.bark,
            logs: parts.logs,
        }
    }
}

/// Work on a shelter to put new parts in the place of the bad ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mending {
    /// What had gone bad and was taken out.
    pub lacked: Stuff,
    /// Work it takes from beginning to end.
    pub minutes: i64,
    /// How much of the wind it kept out when they began. It keeps out no more until they are done.
    pub cover: PerMille,
    /// Days it would have stood if they had left it.
    pub left: i64,
}

/// A shelter that came down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fallen {
    pub minute: Minute,
    /// Sleepers it covered.
    pub sleeps: i32,
}

/// Someone put the last hand to mending a shelter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MendedEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub hut_id: usize,
}

impl Hut {
    /// Whether it lies in a heap where it came down.
    pub const fn ruined(&self) -> bool {
        self.fallen.is_some() && (self.wood.0 > 0 || self.bark.0 > 0 || self.logs > 0)
    }

    /// What is still good in it.
    pub const fn sound(&self) -> Stuff {
        Stuff {
            wood: Kg(self.wood.0 - self.worn.wood.0),
            ties: Cm(self.ties.0 - self.worn.ties.0),
            bark: Cm(self.bark.0 - self.worn.bark.0),
            logs: self.logs - self.worn.logs,
        }
    }

    /// Whether nobody lives here or will again, so that its poles are there for the taking.
    const fn unused(&self) -> bool {
        self.fallen.is_some() || (self.abandoned_minute.is_some() && self.stands())
    }

    const fn stuff(&self) -> Stuff {
        Stuff {
            wood: self.wood,
            ties: self.ties,
            bark: self.bark,
            logs: self.logs,
        }
    }

    const fn hold(&mut self, stuff: Stuff) {
        (self.wood, self.ties) = (stuff.wood, stuff.ties);
        (self.bark, self.logs) = (stuff.bark, stuff.logs);
    }
}

/// The places it has, or will have once it is up.
const fn places(hut: &Hut) -> i32 {
    if hut.sleeps > 0 {
        hut.sleeps
    } else {
        hut.planned
    }
}

/// The parts its wear is measured by.
const fn measure(config: &ValleyConfig, hut: &Hut) -> Stuff {
    Stuff::whole(&parts(config, hut.tier, places(hut)))
}

/// How much is lost of a whole part by the time an unmended shelter comes down, in thousandths.
const fn lost_at_the_fall(config: &ValleyConfig) -> i64 {
    1_000 - config.hut_fall_per_mille.0 as i64
}

/// How good its frame is: the worst of its poles, ties and posts.
pub fn soundness(config: &ValleyConfig, hut: &Hut) -> PerMille {
    if hut.sleeps <= 0 {
        return PerMille(1_000);
    }
    let (whole, sound) = (measure(config, hut), hut.sound());
    let share = |part: i32, of: i32| match of {
        ..=0 => 1_000,
        _ => (i64::from(part.clamp(0, of)) * 1_000 / i64::from(of)) as i32,
    };
    PerMille(
        share(sound.wood.0, whole.wood.0)
            .min(share(sound.ties.0, whole.ties.0))
            .min(share(sound.logs, whole.logs)),
    )
}

/// How much of the wind its frame and bark keep out, leaves aside.
pub(crate) fn kept_out(config: &ValleyConfig, hut: &Hut) -> PerMille {
    let (whole, sound) = (measure(config, hut).bark.0, hut.sound().bark.0);
    let bark = match whole {
        ..=0 => 1_000,
        _ => (i64::from(sound.clamp(0, whole)) * 1_000 / i64::from(whole)) as i32,
    };
    let now = PerMille(bark).min(soundness(config, hut));
    hut.mending.map_or(now, |work| now.min(work.cover))
}

/// Days a shelter of this kind stands yet if nobody mends it, with `worn` of it gone.
pub(crate) fn days_with(config: &ValleyConfig, tier: Tier, sleeps: i32, worn: Stuff) -> i64 {
    let days = i64::from(stand_days(config, tier));
    let whole = Stuff::whole(&parts(config, tier, sleeps));
    // Bark falls off a frame that still stands.
    [
        (whole.wood.0, worn.wood.0),
        (whole.ties.0, worn.ties.0),
        (whole.logs, worn.logs),
    ]
    .into_iter()
    .filter(|&(whole, _)| whole > 0)
    .map(|(whole, worn)| {
        let bears = i64::from(whole) * lost_at_the_fall(config);
        (days - days * i64::from(worn.max(0)) * 1_000 / bears.max(1)).max(0)
    })
    .min()
    .unwrap_or(days)
}

/// Days `hut` stands yet if nobody mends it.
pub(crate) fn days_left(config: &ValleyConfig, hut: &Hut) -> i64 {
    let worn = if hut.sleeps > 0 {
        let (whole, sound) = (measure(config, hut).all(), hut.sound().all());
        Stuff::of(std::array::from_fn(|i| (whole[i] - sound[i]).max(0)))
    } else {
        hut.worn
    };
    days_with(config, hut.tier, places(hut), worn)
}

/// Days in which so much of `hut` goes bad as it `lacks`.
fn days_to_lack(config: &ValleyConfig, hut: &Hut, lacks: Stuff) -> i64 {
    let days = i64::from(stand_days(config, hut.tier));
    let (whole, lacks) = (measure(config, hut).all(), lacks.all());
    let of = |i: usize| match whole[i] {
        ..=0 => 0,
        part => {
            days * i64::from(lacks[i]) * 1_000 / (i64::from(part) * lost_at_the_fall(config)).max(1)
        }
    };
    (0..4).map(of).max().unwrap_or(0)
}

/// One more day in the wind and the wet, `age` days after it was begun.
fn wear(config: &ValleyConfig, hut: &mut Hut, age: i64) {
    let days = i64::from(stand_days(config, hut.tier)) * 1_000;
    let (whole, here, worn) = (
        measure(config, hut).all(),
        hut.stuff().all(),
        hut.worn.all(),
    );
    hut.worn = Stuff::of(std::array::from_fn(|i| {
        let by = |age: i64| i64::from(whole[i]) * lost_at_the_fall(config) * age / days;
        (worn[i] + (by(age) - by(age - 1)) as i32).min(here[i])
    }));
}

/// Whether what is left of the frame no longer holds it up.
fn gives_way(config: &ValleyConfig, hut: &Hut) -> bool {
    let whole = measure(config, hut);
    let (sound, worn) = (hut.sound(), hut.worn.ties.0);
    if hut.sleeps <= 0 {
        // One that is going up has not got all its poles yet.
        return i64::from(worn) * 1_000 >= i64::from(whole.ties.0) * lost_at_the_fall(config);
    }
    let fall = i64::from(config.hut_fall_per_mille.0);
    [
        (sound.wood.0, whole.wood.0),
        (sound.ties.0, whole.ties.0),
        (sound.logs, whole.logs),
    ]
    .into_iter()
    .any(|(sound, whole)| whole > 0 && i64::from(sound) * 1_000 <= i64::from(whole) * fall)
}

/// Counts what is gone from a shelter for good.
fn lose(state: &mut ValleyState, gone: Stuff) {
    let totals = &mut state.totals;
    totals.left_wood += i64::from(gone.wood.0);
    totals.cord.ties_gone += i64::from(gone.ties.0);
    totals.cord.strips_lost += i64::from(gone.bark.0);
    totals.rotted_logs += i64::from(gone.logs);
}

/// A day of rot in the heap a fallen shelter left: it is gone after as many days as it would have stood.
fn rot_away(state: &mut ValleyState, hut: usize, fallen: Minute, minute: Minute) {
    let ruin = &mut state.huts[hut];
    let days = i64::from(stand_days(&state.config, ruin.tier));
    let left = (days - (minute.0 - fallen.0) / MINUTES_PER_DAY).max(0);
    let (here, bad) = (ruin.stuff().all(), ruin.worn.all());
    let shrunk = |amount: i32| (i64::from(amount) * left / (left + 1)) as i32;
    let stays = here.map(shrunk);
    // The good poles go bad at the same pace.
    let sound: [i32; 4] = std::array::from_fn(|i| shrunk(here[i] - bad[i]));
    ruin.hold(Stuff::of(stays));
    ruin.worn = Stuff::of(std::array::from_fn(|i| stays[i] - sound[i].min(stays[i])));
    lose(
        state,
        Stuff::of(std::array::from_fn(|i| here[i] - stays[i])),
    );
}

/// Midnight in the life of one shelter: it wears, comes down, or rots where it lies.
pub(crate) fn weather(
    state: &mut ValleyState,
    hut: usize,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    if let Some(fallen) = state.huts[hut].fallen {
        rot_away(state, hut, fallen.minute, minute);
        return;
    }
    let old = &mut state.huts[hut];
    let age = (minute.0 - old.begun_minute.0) / MINUTES_PER_DAY;
    if age > 0 {
        wear(&state.config, old, age);
    }
    if !gives_way(&state.config, old) {
        return;
    }
    events.push(ValleyEvent::Fall(FallEvent {
        minute,
        hut_id: hut,
        builder_id: old.builder_id,
        sleeps: old.sleeps,
        abandoned: old.abandoned_minute.is_some(),
    }));
    // The leaves blow away. The rest lies where it fell.
    state.totals.rotted_leaves += i64::from(old.leaves.0);
    old.leaves = Kg::ZERO;
    old.fallen = Some(Fallen {
        minute,
        sleeps: old.sleeps.max(old.planned),
    });
    (old.sleeps, old.planned, old.becomes) = (0, 0, old.tier);
    (old.worked_minutes, old.mending) = (0, None);
}

/// What someone would put new parts in for: all that has gone bad, but bark only while it peels,
/// and logs only for whoever has an axe.
fn to_mend(state: &ValleyState, id: usize, hut: &Hut, minute: Minute) -> Stuff {
    let config = &state.config;
    let person = &state.foragers[id];
    let (whole, sound) = (measure(config, hut).all(), hut.sound().all());
    let mut lacks = Stuff::of(std::array::from_fn(|i| (whole[i] - sound[i]).max(0)));
    if !bark_peels(config, minute) {
        lacks.bark = Cm(0);
    }
    if person.axe.is_none() && person.spare_axe.is_none() {
        lacks.logs = 0;
    }
    lacks
}

/// Work to put in `lacks`: each kind of part is an equal share of the work of building it, and the
/// cover has to come off and go on again.
fn mend_minutes(config: &ValleyConfig, hut: &Hut, lacks: Stuff) -> i64 {
    let whole = measure(config, hut).all();
    let lacks = lacks.all();
    let kinds = whole.iter().filter(|&&w| w > 0).count().max(1) as i64;
    let work = hut.parts(config).minutes;
    let share = |i: usize| match whole[i] {
        ..=0 => 0,
        _ => work * i64::from(lacks[i]) / (i64::from(whole[i]) * kinds),
    };
    let opening = i64::from(config.hut_mend_minutes);
    (opening + (0..4).map(share).sum::<i64>()).max(1)
}

/// `hut` with new parts in the place of what it `lacks`.
fn mended(config: &ValleyConfig, hut: &Hut, lacks: Stuff) -> Hut {
    let (whole, sound) = (measure(config, hut).all(), hut.sound().all());
    let lacks = lacks.all();
    let mut after = *hut;
    after.hold(Stuff::of(std::array::from_fn(|i| {
        (sound[i] + lacks[i]).min(whole[i].max(sound[i]))
    })));
    (after.worn, after.mending) = (Stuff::default(), None);
    after.leaves = hut.full_cover(config);
    after
}

/// What `id` knows of the mending that the shelter over them could do with.
pub(crate) fn mend_of(state: &ValleyState, id: usize, minute: Minute) -> Roof {
    let config = &state.config;
    let person = &state.foragers[id];
    let mut roof = Roof::default();
    let Some(hut) = hut_over(state, id).map(|hut| &state.huts[hut]) else {
        return roof;
    };
    if person.nature.work_per_mille.0 < 1_000 || hut.improving() || hut.planned > hut.sleeps {
        return roof;
    }
    roof.begun = hut.mending.is_some();
    // Whoever cannot make one can still lend a hand.
    if !roof.begun && !knows(person, hut.tier) {
        return roof;
    }
    let lacks = hut.mending.map_or_else(
        || to_mend(state, id, hut, minute),
        |work| Stuff {
            wood: hut.poles_missing(config).min(work.lacked.wood),
            ties: Cm(0),
            bark: hut.bark_missing(config).min(work.lacked.bark),
            logs: hut.logs_missing(config).min(work.lacked.logs),
        },
    );
    if !roof.begun && lacks == Stuff::default() {
        return roof;
    }
    let at_home = || {
        state
            .foragers
            .iter()
            .filter(|p| p.alive && p.hearth == person.hearth)
    };
    let others = || at_home().filter(|p| p.id != id);
    roof.mends = true;
    roof.hut = Some(hut.id);
    roof.tier = hut.tier;
    (roof.from, roof.to) = (hut.sleeps, hut.sleeps);
    roof.poles = Kg(lacks.wood.0.max(0));
    roof.ties = lacks.ties;
    let coming: i32 = others().map(|p| p.bark.0).sum();
    roof.bark = Cm((lacks.bark.0 - coming).max(0));
    let cutting = |t: &TaskRecord| t.kind == TaskKind::Cut;
    let coming: i32 = others()
        .map(|p| p.log.max(i32::from(p.task.as_ref().is_some_and(cutting))))
        .sum();
    roof.logs = (lacks.logs - coming).max(0);
    roof.minutes = hut.mending.map_or_else(
        || mend_minutes(config, hut, lacks),
        |work| work.minutes - hut.worked_minutes,
    );
    roof.ready = ready_minutes(state, hut.id, id, minute);
    roof.others_at_it = !roof.begun && others().any(|p| matches!(p.job, Some(Job::Mend { .. })));

    let after = mended(config, hut, lacks);
    let still = hut
        .mending
        .map_or_else(|| days_left(config, hut), |work| work.left);
    // What they gain lasts until it is as bad again, or would have come down.
    let bad = hut.mending.map_or(lacks, |work| work.lacked);
    roof.nights = days_to_lack(config, hut, bad).min(still).max(1);
    roof.spares = (days_left(config, &after) - still).max(0)
        * whole_minutes(config, hut.tier, hut.sleeps)
        / i64::from(stand_days(config, hut.tier));
    // Leaves are laid on their own account.
    let gain = i64::from(kept_out(config, &after).0 - kept_out(config, hut).0).max(0);
    let inside = if hut.tier.closed() && person.group_id.is_none() {
        state.felt.hut_sleep_kcal_per_hour.0 - state.felt.closed_sleep_kcal_per_hour.0
    } else {
        0
    };
    roof.night_kcal = at_home()
        .filter(|p| hut_over(state, p.id) == Some(hut.id))
        .map(|p| {
            let wind = Kcal(wind_kcal_per_hour(&state.felt, p).0 + inside);
            for_body(config, &p.nature, wind) * i64::from(NIGHT_HOURS) * gain / 1_000
        })
        .sum();
    roof.comfort = of_a_mended_roof(state, hut, PerMille(gain as i32));
    roof
}

/// `id` takes the bad parts out of the shelter over them and ties in what they have brought.
pub(crate) fn begin_mending(state: &mut ValleyState, id: usize, minute: Minute) -> Option<usize> {
    let hut = hut_over(state, id)?;
    let old = state.huts[hut];
    let lacks = to_mend(state, id, &old, minute);
    let config = &state.config;
    let job = Job::Mend { ties: lacks.ties };
    let gear = &state.foragers[id].gear;
    if lacks == Stuff::default() || !gear.lacks(job.needs(config)).nothing() {
        return None;
    }
    let work = Mending {
        lacked: lacks,
        minutes: mend_minutes(config, &old, lacks),
        cover: kept_out(config, &old),
        left: days_left(config, &old),
    };
    tie_up(state, id, job);
    let (here, worn, wanted) = (old.stuff().all(), old.worn.all(), lacks.all());
    // What they do not mend stays in it, bad or not.
    let out: [i32; 4] = std::array::from_fn(|i| if wanted[i] > 0 { worn[i] } else { 0 });
    lose(state, Stuff::of(out));
    let frame = &mut state.huts[hut];
    frame.hold(Stuff::of(std::array::from_fn(|i| here[i] - out[i])));
    frame.worn = Stuff::of(std::array::from_fn(|i| worn[i] - out[i]));
    frame.ties.0 += lacks.ties.0;
    (frame.mending, frame.worked_minutes) = (Some(work), 0);
    Some(hut)
}

impl Mending {
    /// Work that the poles, bark and logs brought to `hut` so far allow.
    pub(crate) fn ready(&self, config: &ValleyConfig, hut: &Hut) -> i64 {
        [
            (self.lacked.wood.0, hut.poles_missing(config).0),
            (self.lacked.bark.0, hut.bark_missing(config).0),
            (self.lacked.logs, hut.logs_missing(config)),
        ]
        .into_iter()
        .filter(|&(lacked, _)| lacked > 0)
        .map(|(lacked, still)| {
            self.minutes * i64::from(lacked - still.clamp(0, lacked)) / i64::from(lacked)
        })
        .min()
        .unwrap_or(self.minutes)
    }
}

/// The nearest shelter that nobody uses, in sight of `id`, and the good poles in it.
pub(crate) fn old_poles(state: &ValleyState, id: usize) -> Option<(PointCm, Kg)> {
    let from = state.foragers[id].position;
    let sight = i64::from(state.config.sight_radius_cm.0).pow(2);
    state
        .huts
        .iter()
        .filter(|hut| hut.unused() && hut.sound().wood.0 > 0)
        .map(|hut| (distance_sq(hut.position, from) as i64, hut))
        .filter(|&(away, _)| away <= sight)
        .min_by_key(|&(away, hut)| (away, hut.id))
        .map(|(_, hut)| (hut.position, hut.sound().wood))
}

/// Takes up to `wanted` kg of good poles out of the unused shelter at `at`.
pub(crate) fn take_old_poles(state: &mut ValleyState, at: PointCm, wanted: i32) -> i32 {
    let unused = |hut: &&mut Hut| hut.position == at && hut.unused() && hut.sound().wood.0 > 0;
    let Some(hut) = state.huts.iter_mut().find(unused) else {
        return 0;
    };
    let taken = wanted.clamp(0, hut.sound().wood.0);
    hut.wood.0 -= taken;
    taken
}

/// Good poles in the heap where the next shelter at `site` goes.
pub(crate) fn poles_at(huts: &[Hut], site: PointCm) -> Kg {
    let there = |hut: &&Hut| hut.fallen.is_some() && hut.position == site;
    Kg(huts.iter().filter(there).map(|h| h.sound().wood.0).sum())
}

/// Clears the heap at `site` for a new shelter that takes up to `wanted` kg of the good poles in it.
/// Returns how many it got.
pub(crate) fn clear_site(state: &mut ValleyState, site: PointCm, wanted: Kg) -> Kg {
    let mut got = 0;
    for hut in 0..state.huts.len() {
        let ruin = &mut state.huts[hut];
        if ruin.fallen.is_none() || ruin.position != site {
            continue;
        }
        let some = ruin.sound().wood.0.min(wanted.0 - got);
        got += some;
        ruin.wood.0 -= some;
        let rest = ruin.stuff();
        ruin.hold(Stuff::default());
        ruin.worn = Stuff::default();
        lose(state, rest);
    }
    Kg(got)
}
