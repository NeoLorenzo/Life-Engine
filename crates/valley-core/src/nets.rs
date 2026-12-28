//! Things that people leave at the edge of the water and come back to: basket traps woven of hazel
//! rods, nets knotted of cord, and nooses for ducks. They catch what is in that water and no more:
//! every fish in them is one less in the lake. People learn from what they find in them.

use crate::calendar::day_of;
use crate::config::ValleyConfig;
use crate::cord::{Job, food_room_kcal, tie_up};
use crate::ducks::Doing;
use crate::engine::{FishMemory, Forager, Produced, ValleyEvent, ValleyState};
use crate::fish::fish_rate;
use crate::food::{FoodKind, FoodLot, add_lots, carried_kcal, spoiled_by};
use crate::gathering::{a_fish, in_hands};
use crate::geometry::distance_sq;
use crate::hares::away_from_line;
use crate::lore::{How, Skill, learn, wonder};
use crate::rng::{RngStream, StreamKind};
use crate::tasks::{ActionReason, TaskKind, TaskRecord};
use crate::trunks::by_a_trunk;
use crate::units::{Cm, Kcal, MINUTES_PER_DAY, Minute, PerMille, PointCm};

/// What people set at the water's edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SetKind {
    /// A funnel of rods inside a longer one. Fish find the way in and not out.
    Basket,
    /// Fish push into the meshes and stick by the gills.
    Net,
    /// A row of nooses of cord along the shore, where ducks feed.
    Nooses,
}

impl SetKind {
    pub const ALL: [Self; 3] = [Self::Basket, Self::Net, Self::Nooses];

    pub const fn skill(self) -> Skill {
        match self {
            Self::Basket => Skill::Baskets,
            Self::Net => Skill::Nets,
            Self::Nooses => Skill::Nooses,
        }
    }

    pub const fn job(self) -> Job {
        match self {
            Self::Basket => Job::Basket,
            Self::Net => Job::NetPiece,
            Self::Nooses => Job::Nooses,
        }
    }

    pub const fn is_for_fish(self) -> bool {
        !matches!(self, Self::Nooses)
    }
}

/// Settings of what people set at the water's edge. All of it is work and wear, so it goes by the
/// day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetRules {
    /// Cutting the rods for a basket trap and weaving it.
    pub basket_minutes: i64,
    pub basket_lasts_days: i32,
    /// Fish that find their way into one in a day, in a lake as full as it can be.
    pub basket_grams_per_day: i32,
    pub basket_holds: Kcal,
    /// Cord in a square metre of net, and the time to knot it.
    pub net_cord: Cm,
    pub net_knot_minutes: i64,
    /// The smallest net anybody sets, and the largest, in square metres.
    pub net_least_m2: i32,
    pub net_most_m2: i32,
    /// Fish that stick in a square metre in a day, in a lake as full as it can be.
    pub net_grams_per_m2_day: i32,
    /// Days in the water after which a square metre of net has torn and rotted away.
    pub net_lasts_days: i32,
    pub noose_cord: Cm,
    pub noose_minutes: i64,
    pub noose_lasts_days: i32,
    /// Chance that a row of nooses catches a duck in a day, where ducks feed.
    pub noose_catch_per_day: PerMille,
    /// Setting any of them, and taking out the catch and setting it straight.
    pub set_minutes: i64,
    pub tend_minutes: i64,
}

impl Default for NetRules {
    fn default() -> Self {
        Self {
            basket_minutes: 480,
            basket_lasts_days: 60,
            basket_grams_per_day: 500,
            basket_holds: Kcal(3_000),
            net_cord: Cm(4_800),
            net_knot_minutes: 60,
            net_least_m2: 6,
            net_most_m2: 12,
            net_grams_per_m2_day: 92,
            net_lasts_days: 120,
            noose_cord: Cm(960),
            noose_minutes: 25,
            noose_lasts_days: 30,
            noose_catch_per_day: PerMille(100),
            set_minutes: 20,
            tend_minutes: 10,
        }
    }
}

impl NetRules {
    /// Days that one of `kind` lasts in the water, a net each square metre of it.
    pub const fn lasts_days(&self, kind: SetKind) -> i32 {
        match kind {
            SetKind::Basket => self.basket_lasts_days,
            SetKind::Net => self.net_lasts_days,
            SetKind::Nooses => self.noose_lasts_days,
        }
    }

    /// Minutes of work to make one, a net each square metre of it, with the cord at hand.
    pub const fn make_minutes(&self, kind: SetKind) -> i64 {
        match kind {
            SetKind::Basket => self.basket_minutes,
            SetKind::Net => self.net_knot_minutes,
            SetKind::Nooses => self.noose_minutes,
        }
    }

    /// Fish that one of `m2` square metres catches in a day in a full lake, in grams.
    const fn grams_per_day(&self, kind: SetKind, m2: i32) -> i64 {
        match kind {
            SetKind::Basket => self.basket_grams_per_day as i64,
            SetKind::Net => self.net_grams_per_m2_day as i64 * m2 as i64,
            SetKind::Nooses => 0,
        }
    }

    /// The least of what they have made that is worth setting out.
    pub(crate) const fn least(&self, kind: SetKind) -> i32 {
        match kind {
            SetKind::Net => self.net_least_m2,
            SetKind::Basket | SetKind::Nooses => 1,
        }
    }

    /// The most of it that one holds.
    pub(crate) const fn most(&self, kind: SetKind) -> i32 {
        match kind {
            SetKind::Net => self.net_most_m2,
            SetKind::Basket | SetKind::Nooses => 1,
        }
    }

    /// Whether what is in one of `kind` stays alive, and so fresh, until somebody takes it out.
    pub(crate) const fn keeps_alive(kind: SetKind) -> bool {
        matches!(kind, SetKind::Basket)
    }
}

/// One of them in the water.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaterSet {
    pub id: u32,
    pub owner: usize,
    /// Who made it, whoever has it since.
    pub maker: usize,
    pub kind: SetKind,
    /// Where its owner stands to reach it.
    pub at: PointCm,
    pub body_id: i32,
    /// When its owner last took out the catch.
    pub checked: Minute,
    /// Square metres of a net, and 1 for the others.
    pub m2: i32,
    /// Days in the water, a net the days of all its square metres since the last one went.
    pub worn: i32,
    pub holds: Vec<FoodLot>,
}

/// All that stands in the water, in order of id, and what became of the catch.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WaterSets {
    pub list: Vec<WaterSet>,
    pub next_id: u32,
    /// Fish that went into them, in kcal, by kind.
    pub fish_kcal: [i64; 3],
    pub ducks: i64,
    /// Catch that went bad before anybody came.
    pub rotted_kcal: i64,
    /// Baskets, square metres of net and rows of nooses made, and worn out or lost.
    pub made: [i64; 3],
    pub gone: [i64; 3],
}

impl WaterSets {
    pub fn held_kcal(&self) -> i64 {
        self.list.iter().map(|s| carried_kcal(&s.holds)).sum()
    }

    /// Feeds everything that can differ between two runs to a digest.
    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        let totals = [self.ducks, self.rotted_kcal];
        for v in totals.iter().chain(&self.fish_kcal).chain(&self.made) {
            write(*v);
        }
        for s in &self.list {
            write(i64::from(s.id));
            write(s.owner as i64);
            write(i64::from(s.m2));
            write(i64::from(s.worn));
            write(carried_kcal(&s.holds));
        }
    }
}

/// Somewhere at the water that a person knows to be good for one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub at: PointCm,
    pub body_id: i32,
    /// Where they saw ducks, rather than caught fish.
    pub ducks: bool,
    pub minute: Minute,
}

/// What a person has and knows of nets, baskets and nooses.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Setting {
    pub spots: Vec<Spot>,
    /// Where they found that somebody else had set the same, and when.
    pub taken: Vec<Spot>,
    /// Baskets, square metres of net and rows of nooses they have made and not set yet.
    pub ready: [i32; 3],
    /// Who made those that came to them from somebody dead, while they cannot make one.
    pub made_by: [Option<usize>; 3],
    /// Minutes of work done on the next of each.
    pub work: [i64; 3],
    /// Days their nooses stood and ducks they found in them, in hundredths. Old days fade.
    pub noose_days: i64,
    pub ducks: i64,
}

/// Spots someone keeps in mind, and for how long.
const MAX_SPOTS: usize = 6;
const SPOT_DAYS: i64 = 30;
/// Two of a kind stand at least this far from each other.
const APART_CM: u64 = 3_000;
/// One this close to somebody's way does not escape them.
const SEEN_CM: i64 = 1_500;
/// Nobody works longer at one without looking up.
const SPELL_MINUTES: i64 = 120;
/// Days after which people trust what their nooses have brought more than older days.
const DAYS_REMEMBERED: i64 = 40;

impl Setting {
    /// How many ducks they expect in 1,000 days of a row of nooses. Before they have tried it is a
    /// guess of one in ten days, more for the open.
    pub fn ducks_per_mille(&self, expected_stock: PerMille) -> i64 {
        (100 * i64::from(expected_stock.0) + 1_000 * self.ducks) / (1_000 + self.noose_days)
    }

    fn remember(&mut self, spot: Spot) {
        let near = |s: &Spot| s.ducks == spot.ducks && distance_sq(s.at, spot.at) < APART_CM.pow(2);
        let fresh = |s: &Spot| spot.minute.0 - s.minute.0 < SPOT_DAYS * MINUTES_PER_DAY;
        self.taken.retain(fresh);
        if self.taken.iter().any(near) {
            return;
        }
        self.spots.retain(|s| !near(s) && fresh(s));
        let of_kind = self.spots.iter().filter(|s| s.ducks == spot.ducks).count();
        if of_kind >= MAX_SPOTS
            && let Some(i) = self.spots.iter().position(|s| s.ducks == spot.ducks)
        {
            self.spots.remove(i);
        }
        self.spots.push(spot);
    }
}

/// One of their own in the water, as its owner knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnSet {
    pub kind: SetKind,
    pub at: PointCm,
    pub body_id: i32,
    pub m2: i32,
    /// Days since they last looked.
    pub days: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetNews {
    Made(SetKind),
    Set(SetKind),
    Emptied {
        kind: SetKind,
        kcal: i64,
        ducks: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub news: SetNews,
}

/// What `id` has standing in water that they do not take to be frozen over.
pub(crate) fn own_sets(state: &ValleyState, id: usize, minute: Minute) -> Vec<OwnSet> {
    let person = &state.foragers[id];
    let own = state.sets.list.iter().filter(|s| s.owner == id);
    let own = own.filter(|s| !person.thinks_frozen(s.body_id, minute));
    own.map(|s| OwnSet {
        kind: s.kind,
        at: s.at,
        body_id: s.body_id,
        m2: s.m2,
        days: day_of(minute) - day_of(s.checked),
    })
    .collect()
}

/// Food that `person` expects from one of `kind` in a day, in thousandths of a kcal, from what they
/// know of that water.
pub(crate) fn day_worth(
    config: &ValleyConfig,
    person: &Forager,
    kind: SetKind,
    m2: i32,
    body_id: i32,
) -> i64 {
    let hope = person.nature.expected_stock_per_mille;
    if kind == SetKind::Nooses {
        return person.setting.ducks_per_mille(hope) * i64::from(config.ducks.kcal.0);
    }
    let full = config.nets.grams_per_day(kind, m2) * i64::from(config.fish_kcal_per_kg.0);
    match person.fish_memory.get(&body_id) {
        Some(m) => fish_rate(full, i64::from(m.stock), i64::from(m.capacity)),
        None => full * i64::from(hope.0) / 1_000,
    }
}

/// Every hour fish and ducks get into what stands in open water, and at midnight it wears.
pub(crate) fn age_sets(state: &mut ValleyState, minute: Minute) {
    if state.sets.list.is_empty() {
        return;
    }
    let mut rng = RngStream::for_substream(state.config.seed, StreamKind::Sets { minute });
    for i in 0..state.sets.list.len() {
        if state.sky.frozen(state.sets.list[i].body_id) {
            continue;
        }
        if state.sets.list[i].kind.is_for_fish() {
            fish_go_in(state, i, minute, &mut rng);
        } else {
            a_duck_goes_in(state, i, minute, &mut rng);
        }
    }
    let config = &state.config;
    let mut rotted = 0;
    for set in &mut state.sets.list {
        if NetRules::keeps_alive(set.kind) {
            for lot in &mut set.holds {
                lot.harvest_tick = minute;
            }
            continue;
        }
        set.holds.retain(|lot| {
            let bad = spoiled_by(config, lot, minute);
            rotted += if bad { i64::from(lot.kcal.0) } else { 0 };
            !bad
        });
    }
    lose_catch(state, rotted);
    if minute.0.rem_euclid(MINUTES_PER_DAY) == 0 {
        wear_sets(state);
    }
}

fn lose_catch(state: &mut ValleyState, kcal: i64) {
    state.sets.rotted_kcal += kcal;
    state.totals.spoiled_kcal += kcal;
}

/// The fish of the next hour, in proportion to how many swim in that water.
fn fish_go_in(state: &mut ValleyState, i: usize, minute: Minute, rng: &mut RngStream) {
    let in_hands = in_hands(state, state.sets.list[i].body_id, minute);
    let config = &state.config;
    let set = &mut state.sets.list[i];
    let Some(water) = state.fish.iter_mut().find(|w| w.body_id == set.body_id) else {
        return;
    };
    let grams = config.nets.grams_per_day(set.kind, set.m2);
    let per_day = fish_rate(
        grams * i64::from(config.fish_kcal_per_kg.0),
        water.stock,
        water.capacity,
    );
    let (kcal, count) = config.fish_kcal_and_count();
    if !rng.chance_in((per_day * count).max(0) as u64, (24_000 * kcal) as u64) {
        return;
    }
    let fish = i64::from(a_fish(config, rng).0);
    let full = NetRules::keeps_alive(set.kind)
        && carried_kcal(&set.holds) + fish > i64::from(config.nets.basket_holds.0);
    if fish > water.stock - in_hands || full {
        return;
    }
    water.stock -= fish;
    water.caught += fish;
    state.fish_kcal -= fish;
    state.sets.fish_kcal[set.kind as usize] += fish;
    *state
        .today
        .fish_catch_by_body
        .entry(set.body_id)
        .or_insert(0) += fish;
    set.holds
        .push(FoodLot::new(FoodKind::Fish, Kcal(fish as i32), minute));
}

/// A duck that feeds along this shore steps into a noose.
fn a_duck_goes_in(state: &mut ValleyState, i: usize, minute: Minute, rng: &mut RngStream) {
    let config = &state.config;
    let set = &mut state.sets.list[i];
    let caught = rng.chance_in(config.nets.noose_catch_per_day.0.max(0) as u64, 24_000);
    if !caught || !set.holds.is_empty() {
        return;
    }
    let second = minute.0 * 60;
    let at = set.at;
    let feeds = |d: &&crate::ducks::Duck| {
        let stretch = &state.ducks.land.stretches[usize::from(d.stretch)];
        distance_sq(stretch.bank, at) < APART_CM.pow(2)
            && d.can_fly(config, minute)
            && (state.ducks.pose(config, d, second))
                .is_some_and(|p| matches!(p.doing, Doing::Feeding | Doing::Swimming))
    };
    let Some(id) = state.ducks.list.iter().find(feeds).map(|d| d.id) else {
        return;
    };
    let duck = state.ducks.catch(id).expect("it was just there");
    let kcal = duck.kcal(config, minute);
    state.sets.ducks += 1;
    state.totals.duck_kcal += kcal;
    set.holds
        .push(FoodLot::new(FoodKind::Duck, Kcal(kcal as i32), minute));
}

/// A day in the water takes a day off what each of them lasts. A net loses a square metre at a time.
fn wear_sets(state: &mut ValleyState) {
    let rules = &state.config.nets;
    let mut lost = 0;
    let sets = &mut state.sets;
    let (gone, ties) = (&mut sets.gone, &mut state.totals.cord.ties_gone);
    sets.list.retain_mut(|set| {
        set.worn += set.m2;
        if set.worn < rules.lasts_days(set.kind) {
            return true;
        }
        set.worn -= rules.lasts_days(set.kind);
        set.m2 -= 1;
        gone[set.kind as usize] += 1;
        *ties += i64::from(set.kind.job().needs(&state.config).tied().0);
        if set.m2 == 0 {
            lost += carried_kcal(&set.holds);
        }
        set.m2 > 0
    });
    lose_catch(state, lost);
}

/// The cord in all that people have made and that is still in use.
pub(crate) fn tied_in_sets(state: &ValleyState) -> i64 {
    let tied = |kind: SetKind| i64::from(kind.job().needs(&state.config).tied().0);
    let in_water = state
        .sets
        .list
        .iter()
        .map(|s| i64::from(s.m2) * tied(s.kind));
    let ready = state.foragers.iter().flat_map(|p| {
        SetKind::ALL.map(|kind| i64::from(p.setting.ready[kind as usize]) * tied(kind))
    });
    in_water.sum::<i64>() + ready.sum::<i64>()
}

/// What does not add up in what people made and caught, as text for the invariants.
pub(crate) fn set_faults(state: &ValleyState) -> Vec<String> {
    let mut faults = Vec::new();
    for kind in SetKind::ALL {
        let k = kind as usize;
        let of_kind = state.sets.list.iter().filter(|s| s.kind == kind);
        let there: i64 = of_kind.map(|s| i64::from(s.m2)).sum();
        let ready: i64 = (state.foragers.iter())
            .map(|p| i64::from(p.setting.ready[k]))
            .sum();
        let missing = state.sets.made[k] - state.sets.gone[k] - there - ready;
        if missing != 0 {
            faults.push(format!("{missing} of {kind:?} went missing"));
        }
    }
    for person in &state.foragers {
        let Setting { spots, taken, .. } = &person.setting;
        let known = |s: &Spot| taken.iter().any(|t| (t.at, t.ducks) == (s.at, s.ducks));
        if spots.iter().any(known) {
            faults.push(format!(
                "person {} would set where they know it is taken",
                person.id
            ));
        }
    }
    if state.sets.ducks != state.ducks.caught {
        faults.push("ducks were caught by nothing".to_string());
    }
    faults
}

/// What a walker sees of what others have set along their way, from which they may learn it.
pub fn notice_sets(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    way: &[(PointCm, i64)],
    events: &mut Vec<ValleyEvent>,
) {
    let person = &state.foragers[id];
    let unknown = |kind: SetKind| !person.lore.knows(kind.skill());
    if person.nature.work_per_mille.0 < 1_000 || !SetKind::ALL.into_iter().any(unknown) {
        return;
    }
    let passes = |at: PointCm| {
        way.windows(2).any(|w| {
            let (a, b) = (w[0].0, w[1].0);
            let beside = |at: Cm, a: Cm, b: Cm| {
                let (at, reach) = (i64::from(at.0), SEEN_CM + 2);
                at >= i64::from(a.0.min(b.0)) - reach && at <= i64::from(a.0.max(b.0)) + reach
            };
            beside(at.x, a.x, b.x)
                && beside(at.y, a.y, b.y)
                && away_from_line(at, a, b).0 <= SEEN_CM
        })
    };
    let others = state
        .sets
        .list
        .iter()
        .filter(|s| s.owner != id && s.maker != id);
    let mut seen: Vec<(SetKind, usize)> = others
        .filter(|s| unknown(s.kind) && passes(s.at))
        .map(|s| (s.kind, s.maker))
        .collect();
    seen.sort_unstable();
    seen.dedup_by_key(|s| s.0);
    for (kind, maker) in seen {
        learn(
            state,
            id,
            kind.skill(),
            How::Seen,
            Some(maker),
            minute,
            events,
        );
    }
}

/// `id` has seen ducks feed at `at`. Whoever knows cord may think of a noose.
pub(crate) fn saw_ducks(
    state: &mut ValleyState,
    id: usize,
    at: PointCm,
    body_id: i32,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    if state.foragers[id].nature.work_per_mille.0 < 1_000 {
        return;
    }
    if !state.foragers[id].knows(Skill::Nooses) {
        wonder(state, id, Skill::Nooses, crate::lore::ONE, minute, events);
        return;
    }
    if by_a_trunk(&state.config, &state.layout.places, &state.stocks, at) {
        return;
    }
    let ducks = true;
    state.foragers[id].setting.remember(Spot {
        at,
        body_id,
        ducks,
        minute,
    });
}

/// Where `id` has just fished is where they would set a basket or a net.
pub(crate) fn fished_at(
    state: &mut ValleyState,
    id: usize,
    at: PointCm,
    body_id: i32,
    minute: Minute,
) {
    if by_a_trunk(&state.config, &state.layout.places, &state.stocks, at) {
        return;
    }
    let person = &mut state.foragers[id];
    if person.knows(Skill::Baskets) || person.knows(Skill::Nets) {
        let ducks = false;
        person.setting.remember(Spot {
            at,
            body_id,
            ducks,
            minute,
        });
    }
}

/// Someone at a spot they had in mind sees whether somebody else has set the same there.
pub(crate) fn look_at_spot(state: &mut ValleyState, id: usize, minute: Minute) {
    let here = state.foragers[id].position;
    let others = &state.sets.list;
    let taken = |ducks: bool| {
        others.iter().any(|s| {
            s.owner != id
                && s.kind.is_for_fish() != ducks
                && distance_sq(s.at, here) < APART_CM.pow(2)
        })
    };
    let (fish, ducks) = (taken(false), taken(true));
    let gone = |s: &Spot| s.at == here && if s.ducks { ducks } else { fish };
    let Setting { spots, taken, .. } = &mut state.foragers[id].setting;
    taken.retain(|s| s.at != here || gone(s));
    let found = spots.iter().filter(|s| gone(s));
    taken.extend(found.map(|&s| Spot { minute, ..s }));
    spots.retain(|s| !gone(s));
}

/// Whether `spot` is one for `kind`, and none of their own of that kind stands there.
pub(crate) fn is_free(spot: &Spot, kind: SetKind, own: &[OwnSet]) -> bool {
    spot.ducks != kind.is_for_fish()
        && own
            .iter()
            .all(|s| s.kind != kind || distance_sq(s.at, spot.at) >= APART_CM.pow(2))
}

/// Minutes that `id` is at what `reason` says, as far as one spell of it goes.
pub(crate) fn spell_minutes(state: &ValleyState, id: usize, reason: ActionReason) -> i64 {
    let rules = &state.config.nets;
    match reason {
        ActionReason::Making(kind) => {
            let done = state.foragers[id].setting.work[kind as usize];
            (rules.make_minutes(kind) - done).clamp(1, SPELL_MINUTES)
        }
        ActionReason::Setting(_) => rules.set_minutes,
        _ => rules.tend_minutes,
    }
}

/// `elapsed` minutes of work on a basket, a net or nooses, or of setting or emptying one.
pub(crate) fn work_on_sets(
    state: &mut ValleyState,
    id: usize,
    task: &TaskRecord,
    elapsed: i64,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) -> Produced {
    debug_assert_eq!(task.kind, TaskKind::Tend);
    let mut produced = Produced::default();
    let news = match task.reason {
        ActionReason::Making(kind) => make(state, id, kind, elapsed),
        // Broken off before it was done.
        reason if elapsed < spell_minutes(state, id, reason) => None,
        ActionReason::Setting(kind) => set_out(state, id, kind, minute),
        _ => empty(state, id, minute, &mut produced),
    };
    if let Some(news) = news {
        events.push(ValleyEvent::Set(SetEvent {
            minute,
            forager_id: id,
            news,
        }));
    }
    produced
}

fn make(state: &mut ValleyState, id: usize, kind: SetKind, elapsed: i64) -> Option<SetNews> {
    let k = kind as usize;
    let job = kind.job();
    let needs = job.needs(&state.config);
    let person = &mut state.foragers[id];
    if person.setting.work[k] == 0 && !person.gear.lacks(needs).nothing() {
        return None;
    }
    person.setting.work[k] += elapsed;
    if kind == SetKind::Basket {
        crate::cord::cut(state, id, elapsed / 4);
    }
    let person = &mut state.foragers[id];
    // Somebody may have been given the cord for it since.
    if person.setting.work[k] < state.config.nets.make_minutes(kind)
        || !person.gear.lacks(needs).nothing() && needs.tied().0 > 0
    {
        return None;
    }
    person.setting.work[k] = 0;
    person.setting.ready[k] += 1;
    if needs.tied().0 > 0 {
        tie_up(state, id, job);
    }
    state.foragers[id].job = None;
    state.sets.made[k] += 1;
    Some(SetNews::Made(kind))
}

/// Sets one where `id` stands, or ties what they have knotted into the net that stands there.
fn set_out(state: &mut ValleyState, id: usize, kind: SetKind, minute: Minute) -> Option<SetNews> {
    let k = kind as usize;
    let here = state.foragers[id].position;
    let spots = &state.foragers[id].setting.spots;
    let body_id = spots.iter().find(|s| s.at == here)?.body_id;
    let ready = &mut state.foragers[id].setting.ready[k];
    let m2 = (*ready).min(state.config.nets.most(kind));
    if m2 == 0 {
        return None;
    }
    *ready -= m2;
    let person = &state.foragers[id];
    let from = person.setting.made_by[k].filter(|_| !person.knows(kind.skill()));
    let sets = &mut state.sets;
    sets.list.push(WaterSet {
        id: sets.next_id,
        owner: id,
        maker: from.unwrap_or(id),
        kind,
        at: here,
        body_id,
        checked: minute,
        m2,
        worn: 0,
        holds: Vec::new(),
    });
    sets.next_id += 1;
    Some(SetNews::Set(kind))
}

/// Takes the catch out of what `id` has standing where they are, as far as they can carry it.
fn empty(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    produced: &mut Produced,
) -> Option<SetNews> {
    let here = state.foragers[id].position;
    // Two may stand in one place, and the one they have seen to today must not hide the other.
    let today = day_of(minute);
    let mine = |s: &WaterSet| s.owner == id && s.at == here && day_of(s.checked) < today;
    let i = state.sets.list.iter().position(mine)?;
    let config = &state.config;
    let person = &mut state.foragers[id];
    let set = &mut state.sets.list[i];
    let days = day_of(minute) - day_of(set.checked);
    set.checked = minute;
    let mut left = Vec::new();
    let (mut fish, mut ducks) = (0, 0);
    for lot in std::mem::take(&mut set.holds) {
        if food_room_kcal(config, person, lot.food) < i64::from(lot.kcal.0) {
            left.push(lot);
            continue;
        }
        if lot.food == FoodKind::Fish {
            fish += i64::from(lot.kcal.0);
        } else {
            ducks += 1;
        }
        produced.kcal += i64::from(lot.kcal.0);
        person.carried = add_lots(&person.carried, &[lot]);
    }
    set.holds = left;
    let kind = set.kind;
    if kind == SetKind::Net {
        // What they have knotted since goes in where it has torn.
        let ready = &mut person.setting.ready[SetKind::Net as usize];
        let patch = (*ready).min(config.nets.net_most_m2 - set.m2).max(0);
        *ready -= patch;
        set.m2 += patch;
    }
    if kind.is_for_fish() {
        // The catch tells them how full the lake is.
        if let Some(water) = state.fish.iter().find(|w| w.body_id == set.body_id)
            && days > 0
        {
            let (stock, capacity) = (water.stock as i32, water.capacity as i32);
            let memory = FishMemory {
                stock,
                capacity,
                minute,
            };
            person.fish_memory.insert(set.body_id, memory);
        }
    } else if days > 0 {
        let luck = &mut person.setting;
        luck.noose_days += 100 * days;
        luck.ducks += 100 * i64::from(ducks);
        while luck.noose_days > 100 * DAYS_REMEMBERED {
            luck.noose_days /= 2;
            luck.ducks /= 2;
        }
    }
    for spot in &mut person.setting.spots {
        if spot.at == here {
            spot.minute = minute;
        }
    }
    let duck_kcal = produced.kcal - fish;
    state.today.gathered_fish_kcal += fish;
    state.today.gathered_ducks_kcal += duck_kcal;
    state.today.gathered_kcal += produced.kcal;
    state.totals.gathered_kcal += produced.kcal;
    Some(SetNews::Emptied {
        kind,
        kcal: produced.kcal,
        ducks,
    })
}

/// What someone who has died had made and set goes to `heir`. With nobody left it is lost, and what
/// stands in the water stays there until it has rotted.
pub(crate) fn pass_on_sets(state: &mut ValleyState, id: usize, heir: Option<usize>) {
    let old = std::mem::take(&mut state.foragers[id].setting);
    let Some(heir) = heir else {
        for kind in SetKind::ALL {
            let left = i64::from(old.ready[kind as usize]);
            let tied = i64::from(kind.job().needs(&state.config).tied().0);
            state.sets.gone[kind as usize] += left;
            state.totals.cord.ties_gone += left * tied;
        }
        return;
    };
    for kind in SetKind::ALL {
        let k = kind as usize;
        if old.ready[k] > 0 && !state.foragers[heir].knows(kind.skill()) {
            let made = state.foragers[id].knows(kind.skill());
            let maker = if made { Some(id) } else { old.made_by[k] };
            state.foragers[heir].setting.made_by[k] = maker;
        }
    }
    let held = &mut state.foragers[heir].setting.ready;
    for (held, more) in held.iter_mut().zip(old.ready) {
        *held += more;
    }
    for set in &mut state.sets.list {
        if set.owner == id {
            set.owner = heir;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::create_valley;

    #[test]
    fn whoever_found_a_spot_taken_does_not_think_of_it_again_when_they_see_ducks_there() {
        let mut state = create_valley(ValleyConfig::flat_land()).expect("test land");
        let (id, minute, body_id) = (0, state.minute, 1);
        let at = state.foragers[id].hearth;
        let everything = crate::lore::Lore::arriving_with(
            (Skill::ALL.into_iter()).fold(Default::default(), crate::lore::SkillSet::with),
            minute,
        );
        state.foragers[id].lore = everything;
        state.foragers[id].position = at;
        let sees = |state: &mut ValleyState, minute| {
            saw_ducks(state, id, at, body_id, minute, &mut Vec::new());
            state.foragers[id].setting.spots.len()
        };
        assert_eq!(sees(&mut state, minute), 1);
        state.sets.list.push(WaterSet {
            id: 0,
            owner: 1,
            maker: 1,
            kind: SetKind::Nooses,
            at,
            body_id,
            checked: minute,
            m2: 1,
            worn: 0,
            holds: Vec::new(),
        });
        look_at_spot(&mut state, id, minute);
        assert_eq!(
            sees(&mut state, minute),
            0,
            "somebody else's nooses are there"
        );
        // Once those are gone they may see so, or think of trying again.
        let later = Minute(minute.0 + SPOT_DAYS * MINUTES_PER_DAY);
        assert_eq!(sees(&mut state.clone(), later), 1);
        state.sets.list.clear();
        look_at_spot(&mut state, id, minute);
        assert_eq!(sees(&mut state, minute), 1);
    }
}
