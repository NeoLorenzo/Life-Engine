//! Where people live: households weigh staying, joining a camp they know or settling somewhere new,
//! and those who agree set off together the next morning.
//!
//! Everything is weighed in one currency, minutes a day: the time it takes to feed the household
//! from there, against the good of the people they would live with. Nothing rewards a camp for its
//! size, and nobody decides for anyone else. A camp grows where people do better together, splits
//! where they do not, and moves when enough of them would rather be elsewhere.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::iter::successors;

use crate::asking::{Guest, Host, PleaEvent, PleaNews, hunger_of, tried};
use crate::bracken::roof_to_be_had;
use crate::burial::bodies_near;
use crate::calendar::{dawn_minute, day_of, dusk_minute, in_window, is_daylight, minute_of_day};
use crate::comfort::of_leaving;
use crate::config::ValleyConfig;
use crate::cooking::{abandon_building, inherit_spits};
use crate::cord::{Gear, Job, bark_peels, food_load, gear_minutes};
use crate::engine::{Forager, ValleyEvent, ValleyState, ValleyWorkspace};
use crate::food::kcal_per_kg_of;
use crate::forager::{FoodSource, at_hearth, food_sources, route_for_scratch};
use crate::geometry::{distance, distance_sq};
use crate::growth::{age_milli, day_need};
use crate::household;
use crate::huts::{Hut, Tier, hut_over, whole_minutes, wind_kcal_per_hour};
use crate::influence::{ProposedEvent, believed};
use crate::kin::{are_kin_foragers, can_walk, carrier_of, closeness};
use crate::leaves::{cover_of, drop_leaves};
use crate::left_food::{LeftFood, leave};
use crate::nature::trait_factor;
use crate::routes::{self, chunk_of, learn_triangle};
use crate::shelter_ideas::knows;
use crate::social::{
    CAMP_REACH_CM, choose_camp_flag, choose_home, clear_of_huts, dissolve_if_alone, new_group,
};
use crate::stores::{day_kcal, store_kcal, unshelled_per_hour};
use crate::taking_apart::{peeling_saved, work_lost};
use crate::tasks::TaskKind;
use crate::ties::tie_of;
use crate::trade::NIGHT_HOURS;
use crate::units::{Cm, Kcal, Kg, MINUTES_PER_DAY, Minute, PointCm};
use crate::ways::find_walk_scratch;
use crate::year::days_by_year;

/// Minutes a day people have for one another: what good company can be worth at most.
const LEISURE_MINUTES: i64 = 240;
/// What living with one's partner is worth, in minutes a day.
const PARTNER_MINUTES: i64 = 480;
/// Share of a day, per mille, that people expect to spend with someone they know but have yet to
/// live with.
const ACQUAINTANCE: i64 = 100;
/// Working time lost in getting ready to leave.
const PACKING_MINUTES: i64 = 180;
/// Nobody settles anew closer than this to where they live: the same food would be in reach.
const NEW_GROUND_CM: i32 = 50_000;
/// How far around a new camp those who know it tell the others of its water.
const TOLD_CM: i32 = 100_000;
/// How far around the fire of a camp its ground is described to someone who is to come there.
const CAMP_GROUND_CM: i32 = 5_000;
/// New places looked at in an evening.
const NEW_PLACES: usize = 4;

/// Where someone means to live from the morning of `day`, and with whose party they go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovePlan {
    pub proposer: usize,
    pub day: i64,
    /// The camp they join, or `None` to settle at `flag`.
    pub group_id: Option<usize>,
    pub flag: PointCm,
    /// Who took them in, if they go as guests.
    pub host: Option<usize>,
}

/// A party set off to live somewhere else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovedEvent {
    pub minute: Minute,
    pub proposer: usize,
    pub from_group: Option<usize>,
    pub to_group: Option<usize>,
    pub flag: PointCm,
    /// Everyone who goes, children included.
    pub people: Vec<usize>,
    /// Whether the whole camp goes and keeps together.
    pub whole_camp: bool,
    /// Whether they join a camp that already stands.
    pub joins: bool,
}

/// People who live as one: a grown-up with their partner, and the children they look after.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Household {
    heads: Vec<usize>,
    young: Vec<usize>,
}

impl Household {
    fn people(&self) -> impl Iterator<Item = usize> + '_ {
        self.heads.iter().chain(&self.young).copied()
    }
}

/// Somewhere to live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Home {
    Camp(usize, PointCm),
    New(PointCm),
}

impl Home {
    const fn at(self) -> PointCm {
        match self {
            Self::Camp(_, p) | Self::New(p) => p,
        }
    }
}

pub(crate) fn grown(state: &ValleyState, id: usize) -> bool {
    let p = &state.foragers[id];
    age_milli(&state.config, p.birth_minute, state.minute) >= state.config.pair_from_years * 1_000
}

/// The household `id` is a head of.
fn household_of(state: &ValleyState, id: usize) -> Household {
    let me = &state.foragers[id];
    let mut heads = vec![id];
    if let Some(pid) = me.partner_id {
        let o = &state.foragers[pid];
        if o.alive && o.hearth == me.hearth && o.group_id == me.group_id {
            heads.push(pid);
        }
    }
    heads.sort_unstable();
    let young = state
        .foragers
        .iter()
        .filter(|c| c.alive && (!grown(state, c.id) || c.raised_by.is_some()))
        .filter(|c| c.group_id == me.group_id)
        .filter(|c| {
            let parents = [c.mother_id, c.father_id].into_iter().flatten();
            let mut near = parents.filter(|&p| {
                let o = &state.foragers[p];
                o.alive
                    && o.group_id == c.group_id
                    && (c.hearth == o.hearth || c.group_id.is_some())
            });
            // Children go with their mother, else their father, else whoever took them in.
            near.next()
                .or(c.raised_by)
                .is_some_and(|with| heads.contains(&with))
        })
        .map(|c| c.id)
        .collect();
    Household { heads, young }
}

/// The households of a camp, in order of their lowest head.
fn households(state: &ValleyState, group_id: usize) -> Vec<Household> {
    let mut out: Vec<Household> = Vec::new();
    for p in &state.foragers {
        if p.alive
            && p.group_id == Some(group_id)
            && grown(state, p.id)
            && p.raised_by.is_none()
            && !out.iter().any(|h| h.heads.contains(&p.id))
        {
            out.push(household_of(state, p.id));
        }
    }
    out
}

/// What the household eats in a day.
fn need_kcal(state: &ValleyState, home: &Household) -> i64 {
    let config = &state.config;
    let heads = home.heads.iter().map(|&id| {
        let p = &state.foragers[id];
        let unborn = if p.nature.pregnant {
            i64::from(config.pregnancy_kcal_per_day.0)
        } else {
            0
        };
        day_kcal(config, p.nature.weight_kg) + unborn
    });
    let young = home.young.iter().map(|&id| {
        let c = &state.foragers[id];
        let age = age_milli(config, c.birth_minute, state.minute);
        i64::from(day_need(config, c.nature.weight_kg, age).0)
    });
    heads.chain(young).sum()
}

/// Whether `a` could make a partner of `b`: both free and grown, of opposite sex and not close kin.
fn could_pair(state: &ValleyState, a: usize, b: usize) -> bool {
    let (p, o) = (&state.foragers[a], &state.foragers[b]);
    let free = |f: &Forager| f.partner_id.is_none() && grown(state, f.id);
    free(p) && free(o) && p.nature.sex != o.nature.sex && !are_kin_foragers(&state.foragers, p, o)
}

/// Days of the valley that people look ahead when they choose a home.
fn outlook_days(config: &ValleyConfig) -> i64 {
    days_by_year(config.days_per_year, i64::from(config.home_outlook_days))
}

/// What the people of a camp are worth to `id` as neighbours, in minutes a day. Company fills a
/// limited leisure: each friend or relative takes a share of what is left, by how much of their
/// days they spend together or how closely they are related. Help received is remembered as
/// thankfully as refusals are bitterly. Someone free to pair sees hope in company where there is
/// anyone they could pair with.
fn company(state: &ValleyState, id: usize, neighbours: &[usize]) -> i64 {
    let me = &state.foragers[id];
    let config = &state.config;
    let outlook = outlook_days(config);
    let mut lonely = 1_000i64;
    let (mut owed, mut hope) = (0, 0);
    for &oid in neighbours {
        let o = &state.foragers[oid];
        let tie = me.ties.get(&oid);
        // A familiarity that holds steady against its fading means so many minutes together a day.
        let together = tie.map_or(0, |t| {
            (i128::from(t.familiarity) * i128::from(config.tie_fade_per_million_per_day)
                / 1_000_000) as i64
        });
        let share = (together * 1_000 / MINUTES_PER_DAY)
            .max(ACQUAINTANCE)
            .max(i64::from(closeness(&state.foragers, me, o)))
            .min(900);
        lonely = lonely * (1_000 - share) / 1_000;
        if let Some(t) = tie {
            owed += (-t.credit).max(0) - t.grievance;
        }
        if me.partner_id == Some(oid) {
            owed += PARTNER_MINUTES * outlook;
        } else if could_pair(state, id, oid) {
            hope = PARTNER_MINUTES / 2;
        }
    }
    let outgoing = i64::from(trait_factor(
        config.extraversion_rule,
        me.nature.traits.extraversion,
    ));
    LEISURE_MINUTES * (1_000 - lonely) / 1_000 * outgoing / 1_000 + hope + owed / outlook
}

/// Minutes a day to bring `need` home to `at` from the best of `sources`, when `mouths` people live
/// off the same water for as long as they look ahead. `skill` is their own
/// catch and that of whoever knows the sources.
fn toil(
    state: &ValleyState,
    who: &Forager,
    skill: (i32, i32),
    sources: &[FoodSource],
    at: PointCm,
    need: i64,
    mouths: i64,
) -> i64 {
    let config = &state.config;
    let speed = i64::from(who.nature.walk_cm_per_second.0.max(1)) * 60;
    let eaten = mouths * i64::from(config.store_kcal_per_day.0) * outlook_days(config);
    let mut best = MINUTES_PER_DAY;
    let mut farthest_sq = {
        let f = best * speed / 2;
        (f * f) as u64
    };
    let effort = i64::from(who.nature.rates.effort_kcal_per_hour());
    let skill_num = i64::from(skill.0);
    let skill_den = i64::from(skill.1.max(1));
    let half_eaten = eaten / 2;
    for s in sources {
        let way = distance_sq(at, s.at);
        // Too far to beat the best so far, however little work it is there.
        if way >= farthest_sq {
            continue;
        }
        let full = s.rate * skill_num / skill_den;
        let left = s.stock_kcal - half_eaten.min(s.stock_kcal);
        let rate = full * left / s.stock_kcal.max(1);
        if rate <= effort {
            continue;
        }
        let work = need * 60 / rate;
        // Nearer than this it beats the best so far.
        let within = (best - work) * speed / 2;
        if within > 0 && way < (within * within) as u64 {
            best = work + 2 * i64::from(distance(at, s.at).0) / speed;
            let f = best.max(0) * speed / 2;
            farthest_sq = (f * f) as u64;
        }
    }
    best
}

/// Whose work, by whose knowledge, at which place in cm and with how many mouths there.
type Toil = (usize, usize, (i32, i32), i64);

/// One evening's weighing: what each person knows of the food around, gathered once, and what they
/// made of it for each place, which is asked again each time word goes round.
struct Evening<'a> {
    state: &'a ValleyState,
    sources: BTreeMap<usize, Vec<FoodSource>>,
    toils: RefCell<BTreeMap<Toil, i64>>,
}

impl<'a> Evening<'a> {
    fn new(state: &'a ValleyState) -> Self {
        Self {
            state,
            sources: BTreeMap::new(),
            toils: RefCell::default(),
        }
    }

    /// Minutes a day for `worker` to feed `home` from `place`, by what `knower` knows of the food. A
    /// place someone tells of feeds you by your own skill, not theirs.
    fn toil_at(
        &self,
        home: &Household,
        worker: usize,
        knower: usize,
        place: PointCm,
        mouths: i64,
    ) -> i64 {
        let key = (worker, knower, (place.x.0, place.y.0), mouths);
        if let Some(&known) = self.toils.borrow().get(&key) {
            return known;
        }
        let state = self.state;
        let who = &state.foragers[worker];
        let skill = (
            who.skills.fish_rate,
            state.foragers[knower].skills.fish_rate,
        );
        let need = need_kcal(state, home);
        let toil = toil(
            state,
            who,
            skill,
            &self.sources[&knower],
            place,
            need,
            mouths,
        );
        self.toils.borrow_mut().insert(key, toil);
        toil
    }

    /// Whether `id` knows of food within reach of `place`.
    fn knows_food_near(&self, id: usize, place: PointCm) -> bool {
        let reach = i64::from(NEW_GROUND_CM);
        let near = |s: &FoodSource| distance_sq(place, s.at) <= (reach * reach) as u64;
        self.sources[&id].iter().any(near)
    }

    /// What `head` expects the daily work at `place` to be once `teller` has told them of it. Whoever
    /// knows of no food there takes it to be like where they live, and a teller who knows of none
    /// has no say.
    fn toil_as_told(
        &self,
        home: &Household,
        head: usize,
        teller: usize,
        place: PointCm,
        mouths: i64,
    ) -> i64 {
        let me = &self.state.foragers[head];
        let like = if self.knows_food_near(head, place) {
            place
        } else {
            me.hearth
        };
        let own = self.toil_at(home, head, head, like, mouths);
        if !self.knows_food_near(teller, place) {
            return own;
        }
        let told = self.toil_at(home, head, teller, place, mouths);
        believed(own, told, me.brought, tie_of(&me.ties, teller).seen)
    }

    fn learn(&mut self, id: usize) {
        let state = self.state;
        self.sources.entry(id).or_insert_with(|| {
            food_sources(
                &state.config,
                &state.nav,
                &state.layout.places,
                &state.foragers[id],
                state.minute,
            )
        });
    }

    /// What living at `place` is worth to `home`, in minutes a day, sharing food and fire with
    /// everyone `living_there`, of whom they know `neighbours`, going by
    /// what its heads know, and what `teller` has told them.
    fn worth(
        &self,
        home: &Household,
        place: PointCm,
        neighbours: &[usize],
        living_there: &[usize],
        teller: Option<usize>,
    ) -> i64 {
        let hunger = hunger_of(self.state, home.people());
        self.worth_when(home, place, neighbours, living_there, teller, hunger)
    }

    /// As [`Self::worth`], for people as hungry as `hunger`.
    fn worth_when(
        &self,
        home: &Household,
        place: PointCm,
        neighbours: &[usize],
        living_there: &[usize],
        teller: Option<usize>,
        hunger: i64,
    ) -> i64 {
        let state = self.state;
        let mouths = (living_there.len() + home.heads.len() + home.young.len()) as i64;
        let toil = home
            .heads
            .iter()
            .map(|&id| match teller {
                Some(teller) => self.toil_as_told(home, id, teller, place, mouths),
                None => self.toil_at(home, id, id, place, mouths),
            })
            .min()
            .unwrap_or(MINUTES_PER_DAY);
        let company: i64 = home
            .heads
            .iter()
            .map(|&id| company(state, id, neighbours))
            .sum();
        // One fire warms the whole camp, and its wood is gathered by everyone.
        let wood_rate = i64::from(state.foragers[home.heads[0]].skills.wood_rate).max(1);
        let burn = i64::from(state.config.campfire_wood_per_hour.0) * i64::from(NIGHT_HOURS);
        let fire = burn * 60 / wood_rate / (hearths_of(state, living_there) + 1);
        let bodies: i64 = home
            .heads
            .iter()
            .map(|&id| bodies_near(state, id, place))
            .sum();
        let bodies = bodies * i64::from(state.config.body_minutes_per_day);
        company - toil * (1_000 + hunger) / 1_000 - fire - bodies
    }

    /// What it costs `home` to leave for `place`, spread over the days they look ahead.
    fn cost(&self, home: &Household, place: PointCm, has_hut_there: bool) -> i64 {
        let state = self.state;
        let config = &state.config;
        let head = &state.foragers[home.heads[0]];
        let load: i64 = home
            .heads
            .iter()
            .map(|&id| i64::from(food_load(config, &state.foragers[id]).0))
            .sum();
        // Their part of each stock they live off, by what they eat of it.
        let part = |amount: i64, stock: usize| {
            let eats = |id: &usize| state.foragers[*id].household == stock;
            let theirs: i64 = home
                .people()
                .filter(eats)
                .map(|id| household::need_kcal(state, id))
                .sum();
            amount * theirs / household::day_need_kcal(state, stock).max(1)
        };
        let stocks: BTreeSet<usize> = home
            .people()
            .map(|id| state.foragers[id].household)
            .collect();
        let stored: i64 = stocks
            .iter()
            .map(|&stock| {
                let p = &state.foragers[stock];
                part(store_kcal(&p.store) + p.larder.hanging_kcal(), stock)
            })
            .sum();
        let load = (load * i64::from(config.nut_kcal_per_kg.0)).max(1);
        let left = (stored - load).max(0);
        // Without a roof they sleep colder and eat more for it, and less comfortably: for one night
        // if they can build again, or every night when they do not know how, there is nothing to
        // build it of or it takes longer. Under a plainer roof than they had they miss the rest.
        let colder = wind_kcal_per_hour(&state.felt, head).0;
        let hut = hut_over(state, head.id)
            .filter(|_| !has_hut_there)
            .map(|hut| &state.huts[hut]);
        let cover = hut.map_or(0, |hut| cover_of(config, hut).0);
        let people = || home.people().map(|id| &state.foragers[id]);
        let missed = |next: Option<Tier>| -> i64 {
            hut.map_or(0, |hut| {
                let wind = |p| wind_kcal_per_hour(&state.felt, p);
                let each = people().map(|p| of_leaving(config, p, hut, next, wind(p)));
                each.sum::<i64>() / 1_000
            })
        };
        let chill = i64::from(colder)
            * i64::from(NIGHT_HOURS)
            * home.people().count() as i64
            * i64::from(cover)
            / 1_000;
        let days = outlook_days(config);
        let bare = chill * 60 / i64::from(head.skills.fish_rate.max(1)) + missed(None);
        let places = people().filter(|p| can_walk(config, p)).count() as i32;
        let bracken = crate::view::PlaceKind::Bracken as usize;
        let ferns = people().any(|p| p.memory.known_places[bracken] > 0);
        let can_build = |tier: &Tier| {
            roof_to_be_had(config, state.minute, ferns)
                && (!tier.closed() || bark_peels(config, state.minute))
                && people().any(|p| knows(p, *tier))
        };
        let had = hut.map_or(Tier::LeanTo, |hut| hut.tier);
        let speed = i64::from(head.nature.walk_cm_per_second.0.max(1)) * 60;
        let walk = i64::from(distance(head.hearth, place).0) / speed;
        // They take the sheets of a closed one along.
        let build = |tier: Tier| {
            let old = hut.filter(|_| tier.closed());
            let saved = old.map_or(0, |hut| peeling_saved(config, hut, head, walk));
            whole_minutes(config, tier, places) - saved
        };
        let cold = successors(Some(had), |tier| tier.plainer())
            .filter(can_build)
            .map(|tier| (bare + build(tier)) / days + missed(Some(tier)))
            .fold(bare, i64::min);
        // One they have begun would be left for nothing.
        let begun = |hut: &&Hut| hut.stands() && hut.sleeps <= 0 && hut.hearth == head.hearth;
        let begun = state.huts.iter().filter(begun).filter(|_| !has_hut_there);
        let begun: i64 = begun.map(|hut| work_lost(config, hut)).sum();
        // They go back for the rest load by load, or gather as much again while there are nuts.
        let anew = in_window(config, config.nut_season, state.minute)
            .then(|| i64::from(unshelled_per_hour(config, head.skills.nut_rate).max(1)));
        let fetching = |kcal: i64, from: PointCm, to: PointCm| {
            let way = i64::from(distance(from, to).0) / speed;
            let carrying = kcal * 2 * way * home.heads.len() as i64 / load;
            anew.map_or(carrying, |rate| carrying.min(kcal * 60 / rate))
        };
        let nearer = |heap: &LeftFood, kcal: i64| {
            fetching(kcal, heap.at, place) - fetching(kcal, heap.at, head.hearth)
        };
        let still_there: i64 = stocks
            .iter()
            .flat_map(|&stock| {
                state.foragers[stock]
                    .left_food
                    .iter()
                    .map(move |h| (stock, h))
            })
            .map(|(stock, heap)| nearer(heap, part(store_kcal(&heap.lots), stock)))
            .sum();
        let refill = fetching(left, head.hearth, place) + still_there;
        // The walk, and the morning spent packing and waiting for the others.
        let lost = (walk + PACKING_MINUTES) * home.heads.len() as i64;
        // Racks and what the store lies in stay behind, so whoever has them has them to build again.
        let rebuild: i64 = stocks
            .iter()
            .map(|&stock| {
                let larder = &state.foragers[stock].larder;
                let work = larder.rebuild_minutes(config, head.skills.wood_rate, |what| {
                    gear_minutes(config, &Gear::default(), Job::Build(what), state.minute)
                });
                part(work, stock)
            })
            .sum();
        cold + (refill + lost + rebuild + begun) / days
    }
}

/// Whether the household can walk to `place` in half a day, carrying everyone who must be carried.
fn can_reach(state: &ValleyState, home: &Household, place: PointCm) -> bool {
    let config = &state.config;
    let mut loads: BTreeMap<usize, i32> = BTreeMap::new();
    let mut slowest = i32::MAX;
    for id in home.people() {
        let p = &state.foragers[id];
        if can_walk(config, p) {
            slowest = slowest.min(p.nature.walk_cm_per_second.0);
            continue;
        }
        let Some(carrier) = carrier_of(config, &state.foragers, p) else {
            return false;
        };
        if !home.heads.contains(&carrier) {
            return false;
        }
        *loads.entry(carrier).or_default() += p.nature.weight_kg.0;
    }
    let carried = loads
        .iter()
        .all(|(&id, &kg)| kg <= state.foragers[id].nature.load_capacity_kg.0);
    let daylight = dusk_minute(config, state.minute) - dawn_minute(config, state.minute);
    let way = i64::from(distance(state.foragers[home.heads[0]].hearth, place).0);
    carried && way <= i64::from(slowest) * 60 * daylight / 3
}

/// Everyone who lives in a camp.
fn living_in(state: &ValleyState, group_id: usize) -> Vec<usize> {
    let people = state.foragers.iter();
    people
        .filter(|o| o.alive && o.group_id == Some(group_id))
        .map(|o| o.id)
        .collect()
}

/// People `id` knows to live in a camp: those they have met.
pub(crate) fn known_in(state: &ValleyState, id: usize, group_id: usize) -> Vec<usize> {
    let met = &state.foragers[id].memory.met_minute;
    let mut out = living_in(state, group_id);
    out.retain(|&o| met.get(o).is_some_and(|&m| m >= 0));
    out
}

fn hearths_of(state: &ValleyState, people: &[usize]) -> i64 {
    let all: BTreeSet<(i32, i32)> = people
        .iter()
        .map(|&id| &state.foragers[id].hearth)
        .map(|h| (h.x.0, h.y.0))
        .collect();
    all.len() as i64
}

/// An evening at home: the head of a household weighs where to live. If somewhere else is better,
/// they put it to the rest of the camp, and everyone who would rather come along plans to leave
/// with them in the morning.
pub(crate) fn weigh_home(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    workspace: &mut ValleyWorkspace,
    events: &mut Vec<ValleyEvent>,
) {
    let today = day_of(minute);
    let me = &state.foragers[id];
    if me.weighed_day == today
        || !at_hearth(me)
        || me.move_to.is_some()
        || me.nature.work_per_mille.0 < 1_000
        || !grown(state, id)
        || minute_of_day(minute) < dusk_minute(&state.config, minute)
    {
        return;
    }
    let home = household_of(state, id);
    for &head in &home.heads {
        state.foragers[head].weighed_day = today;
    }
    if state.foragers[id].guest.is_some() {
        weigh_going_home(state, &home, minute, events);
        return;
    }
    let Some((proposer, place, party)) = better_home(state, &home, minute, workspace, events)
    else {
        return;
    };
    let plan = MovePlan {
        proposer,
        day: today + 1,
        group_id: match place {
            Home::Camp(gid, _) => Some(gid),
            Home::New(_) => None,
        },
        flag: place.at(),
        host: None,
    };
    for member in party.iter().flat_map(|h| &h.heads) {
        state.foragers[*member].move_to = Some(plan);
    }
}

/// `id`, taken in at the camp of `plan`, stays there if they live alone; whoever has others at home,
/// or a camp of their own, goes back for them and moves in the next morning. Returns whether they
/// live there from now on, or `None` if they cannot.
pub(crate) fn go_as_guest(
    state: &mut ValleyState,
    id: usize,
    plan: MovePlan,
    minute: Minute,
    workspace: &mut ValleyWorkspace,
) -> Option<bool> {
    if let Some(host) = plan.host {
        show_the_way(state, host, id, plan.flag, minute, workspace);
    }
    let home = household_of(state, id);
    if state.foragers[id].group_id.is_some() || home.people().count() > 1 {
        let free = home.heads.iter().all(|&h| {
            let p = &state.foragers[h];
            p.move_to.is_none() && !p.on_the_move
        });
        if !free || !can_reach(state, &home, plan.flag) {
            return None;
        }
        for &head in &home.heads {
            state.foragers[head].move_to = Some(plan);
            state.foragers[head].plea = None;
        }
        return Some(false);
    }
    let hearth = new_hearths(state, &[home], plan, minute, workspace)?[0];
    let guest = as_guests(state, &[id], plan.host, minute);
    let person = &mut state.foragers[id];
    person.guest = guest;
    person.hearth = hearth;
    person.on_the_move = person.position != hearth;
    person.settled = false;
    person.visiting = None;
    person.trip = None;
    person.store_trip = false;
    person.fire_seen = Kg::ZERO;
    enter(state, id, plan.group_id, minute);
    Some(true)
}

/// What `people` of one household are as guests of `host`, before they leave home.
fn as_guests(
    state: &ValleyState,
    people: &[usize],
    host: Option<usize>,
    minute: Minute,
) -> Option<Guest> {
    host.map(|host| Guest {
        host,
        since: minute,
        home: state.foragers[people[0]].hearth,
        hunger: hunger_of(state, people.iter().copied()),
    })
}

/// Guests who have recovered weigh going back to where they lived, remembering how hungry they were
/// there, against staying for good.
fn weigh_going_home(
    state: &mut ValleyState,
    home: &Household,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let id = home.heads[0];
    let me = &state.foragers[id];
    let Some(guest) = me.guest else { return };
    let today = day_of(minute);
    let Some(gid) = me.group_id else {
        // Their hosts are gone.
        for &head in &home.heads {
            state.foragers[head].guest = None;
        }
        return;
    };
    if hunger_of(state, home.people()) > 0
        || today < day_of(guest.since) + i64::from(state.config.guest_days)
    {
        return;
    }
    let mut evening = Evening::new(state);
    for &head in &home.heads {
        evening.learn(head);
    }
    let mut camp = living_in(state, gid);
    camp.retain(|&o| !home.people().any(|mine| mine == o));
    let stay = evening.worth(home, me.hearth, &camp, &camp, None);
    let back = evening.worth_when(home, guest.home, &[], &[], None, guest.hunger)
        - evening.cost(home, guest.home, false);
    let leaves = back > stay && can_reach(state, home, guest.home);
    let plan = leaves.then_some(MovePlan {
        proposer: id,
        day: today + 1,
        group_id: None,
        flag: guest.home,
        host: None,
    });
    for &head in &home.heads {
        state.foragers[head].guest = None;
        state.foragers[head].move_to = plan;
    }
    events.push(ValleyEvent::Plea(PleaEvent {
        minute,
        forager_id: id,
        group_id: Some(gid),
        news: if leaves {
            PleaNews::GoesHome
        } else {
            PleaNews::Stays
        },
    }));
}

fn better_home(
    state: &ValleyState,
    home: &Household,
    minute: Minute,
    workspace: &mut ValleyWorkspace,
    events: &mut Vec<ValleyEvent>,
) -> Option<(usize, Home, Vec<Household>)> {
    let id = home.heads[0];
    let me = &state.foragers[id];
    let mut evening = Evening::new(state);
    for &head in &home.heads {
        evening.learn(head);
    }
    let others: Vec<Household> = me.group_id.map_or_else(Vec::new, |gid| {
        households(state, gid)
            .into_iter()
            .filter(|h| h != home)
            .filter(|h| {
                h.heads.iter().all(|&o| {
                    let p = &state.foragers[o];
                    p.move_to.is_none()
                        && at_hearth(p)
                        && p.task.as_ref().is_none_or(|t| t.kind != TaskKind::Sleep)
                })
            })
            .collect()
    });
    let mut camp: Vec<usize> = me
        .group_id
        .map_or_else(Vec::new, |gid| living_in(state, gid));
    let everyone = camp.clone();
    camp.retain(|&o| !home.people().any(|mine| mine == o));
    let stay = evening.worth(home, me.hearth, &camp, &camp, None);

    let knows = |p: PointCm| {
        crate::routes::route_triangle(&state.nav, &me.memory.knowledge, p, None).is_some()
    };
    let campmates: Vec<usize> = others.iter().flat_map(Household::people).collect();
    let mut places: Vec<(i64, Home)> = Vec::new();
    for &gid in &me.memory.known_flags {
        let group = &state.groups[gid];
        // Nobody moves in uninvited where they were turned away.
        let welcome = !tried(&state.config, me, Host::Camp(gid), day_of(minute));
        if group.dissolved_minute.is_none()
            && me.group_id != Some(gid)
            && welcome
            && knows(group.flag)
        {
            places.push((0, Home::Camp(gid, group.flag)));
        }
    }
    // The nearest shore of each water far enough off to be new ground.
    let mut shores: BTreeMap<i32, (u64, &FoodSource)> = BTreeMap::new();
    let new_ground_sq = (i64::from(NEW_GROUND_CM) * i64::from(NEW_GROUND_CM)) as u64;
    for s in &evening.sources[&id] {
        let Some(body) = s.body_id else { continue };
        let way_sq = distance_sq(s.at, me.hearth);
        if way_sq > new_ground_sq && distance(s.at, me.hearth).0 > NEW_GROUND_CM {
            let replace = match shores.get(&body) {
                None => true,
                Some(&(best_sq, best)) => {
                    way_sq < best_sq && distance(s.at, me.hearth).0 < distance(best.at, me.hearth).0
                }
            };
            if replace {
                shores.insert(body, (way_sq, s));
            }
        }
    }
    let need = need_kcal(state, home);
    let mut shores: Vec<(i64, PointCm)> = shores
        .values()
        .map(|&(_, s)| {
            (
                toil(state, me, (1, 1), std::slice::from_ref(s), s.at, need, 0),
                s.at,
            )
        })
        .collect();
    shores.sort_unstable_by_key(|&(t, p)| (t, distance(p, me.hearth).0, p.x.0, p.y.0));
    places.extend(
        shores
            .into_iter()
            .take(NEW_PLACES)
            .map(|(_, p)| (0, Home::New(p))),
    );

    let hut_there = |h: &Household, place: Home| match place {
        Home::Camp(gid, _) => h.heads.iter().any(|&o| {
            state.foragers[o]
                .partner_id
                .is_some_and(|p| state.foragers[p].group_id == Some(gid))
        }),
        Home::New(_) => false,
    };
    let gain = |evening: &Evening<'_>, h: &Household, place: Home, with: &[usize], teller, stay| {
        let (mut known, mut all) = match place {
            Home::Camp(gid, _) => (known_in(state, h.heads[0], gid), living_in(state, gid)),
            Home::New(_) => (Vec::new(), Vec::new()),
        };
        known.extend_from_slice(with);
        all.extend_from_slice(with);
        evening.worth(h, place.at(), &known, &all, teller)
            - evening.cost(h, place.at(), hut_there(h, place))
            - stay
    };
    for (best, place) in &mut places {
        *best = if can_reach(state, home, place.at()) {
            let move_cost = evening.cost(home, place.at(), hut_there(home, *place));
            let (known_base, all_base) = match *place {
                Home::Camp(gid, _) => (known_in(state, home.heads[0], gid), living_in(state, gid)),
                Home::New(_) => (Vec::new(), Vec::new()),
            };
            let alone =
                evening.worth(home, place.at(), &known_base, &all_base, None) - move_cost - stay;
            if campmates.is_empty() {
                alone
            } else {
                let mut known_with = known_base;
                let mut all_with = all_base;
                known_with.extend_from_slice(&campmates);
                all_with.extend_from_slice(&campmates);
                let with_camp = evening.worth(home, place.at(), &known_with, &all_with, None)
                    - move_cost
                    - stay;
                alone.max(with_camp)
            }
        } else {
            i64::MIN
        };
    }
    places.sort_by_key(|&(best, place)| (-best.max(i64::MIN + 1), place.at().x.0, place.at().y.0));
    for (best, place) in places.into_iter().take(NEW_PLACES) {
        if best <= 0 {
            break;
        }
        for h in &others {
            for &head in &h.heads {
                evening.learn(head);
            }
        }
        // What a household gains by going along if all these people go, itself aside.
        let joins = |evening: &Evening<'_>, h: &Household, going: &BTreeSet<usize>| {
            let mine: BTreeSet<usize> = h.people().collect();
            let with: Vec<usize> = going.difference(&mine).copied().collect();
            let stays = |o: &usize| !going.contains(o) && !mine.contains(o);
            let left: Vec<usize> = everyone.iter().copied().filter(stays).collect();
            let hearth = state.foragers[h.heads[0]].hearth;
            let stay = evening.worth(h, hearth, &left, &left, Some(id));
            gain(evening, h, place, &with, Some(id), stay) > 0
        };
        let people = |homes: &[Household]| homes.iter().flat_map(Household::people).collect();
        let able: Vec<&Household> = others
            .iter()
            .filter(|h| can_reach(state, h, place.at()))
            .collect();
        // "Shall we all go?" Those who would rather have everyone there than everyone here form a
        // party, and whoever would no longer go with those who really do drops out.
        let all: BTreeSet<usize> = home.people().chain(campmates.iter().copied()).collect();
        let mut party = vec![home.clone()];
        for h in &able {
            let mine: BTreeSet<usize> = h.people().collect();
            let with: Vec<usize> = all.difference(&mine).copied().collect();
            let here: Vec<usize> = everyone
                .iter()
                .copied()
                .filter(|o| !mine.contains(o))
                .collect();
            let hearth = state.foragers[h.heads[0]].hearth;
            let stay = evening.worth(h, hearth, &here, &here, Some(id));
            if gain(&evening, h, place, &with, Some(id), stay) > 0 {
                party.push((*h).clone());
            }
        }
        while let Some(out) =
            (1..party.len()).find(|&i| !joins(&evening, &party[i], &people(&party)))
        {
            party.remove(out);
        }
        // Then word goes round the fire until nobody else wants to come.
        while let Some(h) = able
            .iter()
            .find(|h| !party.contains(h) && joins(&evening, h, &people(&party)))
        {
            party.push((*h).clone());
        }
        let with: Vec<usize> = party[1..].iter().flat_map(Household::people).collect();
        let goes = gain(&evening, home, place, &with, None, stay) > 0;
        let site = match place {
            _ if !goes => None,
            Home::Camp(..) => Some(place),
            Home::New(near) => camp_site(state, id, near).map(Home::New),
        };
        let site = site.filter(|site| way_there(state, id, site.at(), workspace));
        if let Some(group_id) = me.group_id
            && !others.is_empty()
        {
            let heads = |homes: &[Household]| homes.iter().map(|h| h.heads[0]).collect();
            events.push(ValleyEvent::Proposed(ProposedEvent {
                minute,
                proposer: id,
                group_id,
                to_group: match place {
                    Home::Camp(gid, _) => Some(gid),
                    Home::New(_) => None,
                },
                to: site.unwrap_or(place).at(),
                asked: heads(&others),
                came: site.map_or_else(Vec::new, |_| heads(&party[1..])),
            }));
        }
        if let Some(site) = site {
            return Some((id, site, party));
        }
    }
    None
}

/// Whether `id` knows a way on foot from where they are.
fn way_there(
    state: &ValleyState,
    id: usize,
    place: PointCm,
    workspace: &mut ValleyWorkspace,
) -> bool {
    workspace.ensure_people(state.foragers.len());
    let ValleyWorkspace { nav, persons, .. } = workspace;
    route_for_scratch(
        &state.config,
        &state.nav,
        &state.foragers[id],
        state.minute,
        place,
        false,
        &mut persons[id],
        nav,
    )
    .is_some()
}

fn camp_site(state: &ValleyState, id: usize, near: PointCm) -> Option<PointCm> {
    let flags: Vec<PointCm> = state
        .groups
        .iter()
        .filter(|g| g.dissolved_minute.is_none())
        .map(|g| g.flag)
        .collect();
    let known = &state.foragers[id].memory.knowledge;
    let walkable = |p: PointCm| {
        clear_of_huts(&state.huts, p)
            && crate::routes::route_triangle(&state.nav, known, p, None).is_some()
    };
    choose_camp_flag(
        &state.config,
        &state.nav.mesh,
        &state.layout.places,
        near,
        &flags,
        &walkable,
    )
}

/// In the morning a party leaves once all its grown-ups are up and at home. Returns everyone who
/// went, for the caller to address.
pub(crate) fn set_off(
    state: &mut ValleyState,
    id: usize,
    minute: Minute,
    workspace: &mut ValleyWorkspace,
    events: &mut Vec<ValleyEvent>,
) -> Vec<usize> {
    let Some(plan) = state.foragers[id].move_to else {
        return Vec::new();
    };
    let today = day_of(minute);
    if today < plan.day || (today == plan.day && !is_daylight(&state.config, minute)) {
        return Vec::new();
    }
    let heads: Vec<usize> = state
        .foragers
        .iter()
        .filter(|p| p.alive && p.move_to == Some(plan))
        .map(|p| p.id)
        .collect();
    let gone = plan
        .group_id
        .is_some_and(|gid| state.groups[gid].dissolved_minute.is_some());
    let proposer_lost = !heads.contains(&plan.proposer);
    let late = today > plan.day || minute_of_day(minute) >= MINUTES_PER_DAY / 2;
    let cold = crate::warming::too_cold_to_move(state, plan.proposer, minute);
    if gone || proposer_lost || late || cold {
        for h in heads {
            state.foragers[h].move_to = None;
        }
        return Vec::new();
    }
    let ready = heads.iter().all(|&h| {
        let p = &state.foragers[h];
        at_hearth(p) && p.task.as_ref().is_none_or(|t| t.kind != TaskKind::Sleep)
    });
    if !ready {
        return Vec::new();
    }

    let mut homes: Vec<Household> = Vec::new();
    for &h in &heads {
        if !homes.iter().any(|home| home.heads.contains(&h)) {
            homes.push(household_of(state, h));
        }
    }
    let from = state.foragers[plan.proposer].group_id;
    for &h in &heads {
        state.foragers[h].move_to = None;
    }
    let Some(hearths) = new_hearths(state, &homes, plan, minute, workspace) else {
        return Vec::new();
    };
    let people: Vec<usize> = homes.iter().flat_map(Household::people).collect();
    let whole_camp = plan.group_id.is_none()
        && from.is_some_and(|gid| {
            state
                .foragers
                .iter()
                .all(|p| !p.alive || p.group_id != Some(gid) || people.contains(&p.id))
        });
    let to = if whole_camp {
        from
    } else if plan.group_id.is_some() {
        plan.group_id
    } else if people.len() > 1 {
        let gid = state.groups.len();
        state.groups.push(new_group(gid, plan.flag, minute));
        state.today.foundings += 1;
        Some(gid)
    } else {
        None
    };
    // Those whose shelter is near the new fire stay in it, with all they have.
    let stays: Vec<bool> = (homes.iter().zip(&hearths))
        .map(|(home, &hearth)| state.foragers[home.heads[0]].hearth == hearth)
        .collect();
    let going: Vec<&Household> = (homes.iter().zip(&stays))
        .filter_map(|(home, stay)| (!stay).then_some(home))
        .collect();
    let guests: Vec<Option<Guest>> = homes
        .iter()
        .map(|home| {
            let people: Vec<usize> = home.people().collect();
            as_guests(state, &people, plan.host, minute)
        })
        .collect();
    pack(state, &going, from);
    for (((home, &hearth), &stay), &guest) in homes.iter().zip(&hearths).zip(&stays).zip(&guests) {
        for p in home.people() {
            let person = &mut state.foragers[p];
            person.hearth = hearth;
            person.store_at = hearth;
            person.on_the_move = !stay;
            person.plea = None;
            if !whole_camp {
                person.guest = guest.filter(|_| home.heads.contains(&p));
            }
            person.settled = to.is_none();
            person.visiting = None;
            person.trip = None;
            person.store_trip = false;
            person.fire_seen = Kg::ZERO;
            if !whole_camp {
                enter(state, p, to, minute);
            }
        }
    }
    if whole_camp && let Some(gid) = from {
        let group = &mut state.groups[gid];
        group.flag = plan.flag;
        state.totals.left_wood += i64::from(group.fire_wood.0)
            + i64::from(group.spits) * i64::from(state.config.spit_wood.0);
        group.spits = 0;
        group.fire_wood = Kg::ZERO;
        group.fire_lit = false;
        // Whoever did not come along has yet to hear where they went.
        for p in &mut state.foragers {
            if p.group_id != Some(gid) {
                p.memory.known_flags.retain(|&g| g != gid);
            }
        }
    }
    if !whole_camp && let Some(gid) = from {
        let mut members = state.social_members();
        let dissolved = dissolve_if_alone(&mut state.groups, &mut members, gid, minute);
        state.apply_social_members(members);
        if let Some(d) = dissolved {
            inherit_spits(state, gid, d.survivor_id);
            state.today.dissolutions += 1;
            events.push(ValleyEvent::GroupDissolved(d));
        }
    }
    events.push(ValleyEvent::Moved(MovedEvent {
        minute,
        proposer: plan.proposer,
        from_group: from,
        to_group: to,
        flag: plan.flag,
        people: people.clone(),
        whole_camp,
        joins: plan.group_id.is_some(),
    }));
    people
}

/// What it would cost the household of `id` to live by a fire at `flag`, in minutes of work: the walk
/// there, the way to their food over the days they look ahead, and the work in a shelter they have or
/// have begun, if it is too far from there to live in.
pub(crate) fn spot_cost(state: &ValleyState, id: usize, flag: PointCm) -> i64 {
    let person = &state.foragers[id];
    let home = household_of(state, id);
    let mut evening = Evening::new(state);
    evening.learn(id);
    let mouths = home.people().count() as i64;
    let speed = i64::from(person.nature.walk_cm_per_second.0.max(1)) * 60;
    let walk = |to: PointCm| i64::from(distance(person.position, to).0) / speed;
    let near = distance(person.hearth, flag).0 <= CAMP_REACH_CM;
    let lost: i64 = (state.huts.iter())
        .filter(|hut| !near && hut.stands() && hut.hearth == person.hearth)
        .map(|hut| work_lost(&state.config, hut))
        .sum();
    walk(flag) + evening.toil_at(&home, id, id, flag, mouths) * outlook_days(&state.config) + lost
}

/// A clear spot by the new fire for each household, which the proposer can walk to. They show
/// the others the way.
fn new_hearths(
    state: &mut ValleyState,
    homes: &[Household],
    plan: MovePlan,
    minute: Minute,
    workspace: &mut ValleyWorkspace,
) -> Option<Vec<PointCm>> {
    let lead = plan.proposer;
    workspace.ensure_people(state.foragers.len());
    let moving: Vec<usize> = homes.iter().flat_map(Household::people).collect();
    let mut taken: Vec<PointCm> = state
        .foragers
        .iter()
        .filter(|p| p.alive && !moving.contains(&p.id))
        .map(|p| p.hearth)
        .collect();
    let group_seed = plan.group_id.unwrap_or(state.groups.len());
    let first = plan
        .group_id
        .and_then(|gid| state.groups[gid].hearth_slots.iter().max())
        .map_or(0, |s| s + 1);
    let mut hearths = Vec::new();
    for (i, home) in homes.iter().enumerate() {
        // Those who shared a hearth still do.
        let old = |h: &Household| state.foragers[h.heads[0]].hearth;
        if let Some(j) = homes[..i].iter().position(|h| old(h) == old(home)) {
            hearths.push(hearths[j]);
            continue;
        }
        let cell = core::cell::RefCell::new(&mut *workspace);
        let can_route = |p: PointCm| {
            let mut ws = cell.borrow_mut();
            let ValleyWorkspace { nav, persons, .. } = &mut **ws;
            let who = &state.foragers[lead];
            route_for_scratch(
                &state.config,
                &state.nav,
                who,
                minute,
                p,
                false,
                &mut persons[lead],
                nav,
            )
            .is_some()
        };
        // Nobody takes a shelter whose people come along but have yet to choose.
        let mut lived_in = taken.clone();
        lived_in.extend(homes[i..].iter().map(old).filter(|&h| h != old(home)));
        let need = homes[i..].iter().filter(|h| old(h) == old(home));
        let need = need
            .flat_map(Household::people)
            .filter(|&p| can_walk(&state.config, &state.foragers[p]))
            .count();
        let hearth = choose_home(
            &state.config,
            &state.nav.mesh,
            &state.layout.places,
            &state.huts,
            plan.flag,
            group_seed,
            first + i,
            old(home),
            need as i32,
            &lived_in,
            &can_route,
        )?;
        taken.push(hearth);
        hearths.push(hearth);
    }
    for (home, &hearth) in homes.iter().zip(&hearths) {
        let walk = route_for_scratch(
            &state.config,
            &state.nav,
            &state.foragers[lead],
            minute,
            hearth,
            false,
            &mut workspace.persons[lead],
            &mut workspace.nav,
        )?;
        let way: BTreeSet<usize> = walk.route.segments.iter().map(|s| s.triangle).collect();
        for id in home.people().filter(|&id| id != lead) {
            let known = state.foragers[id].memory.own_knowledge();
            for &t in &way {
                learn_triangle(known, t);
            }
            known.revision += 1;
            tell_of_water(state, lead, id, plan.flag);
        }
    }
    Some(hearths)
}

/// `teller` tells `listener`, who stands beside them, the way from there to the camp at `flag` and
/// what the ground there is like, as far as they know it.
pub(crate) fn show_the_way(
    state: &mut ValleyState,
    teller: usize,
    listener: usize,
    flag: PointCm,
    minute: Minute,
    workspace: &mut ValleyWorkspace,
) {
    workspace.ensure_people(state.foragers.len());
    let from = state.foragers[listener].position;
    let guide = &state.foragers[teller];
    let ValleyWorkspace { nav, persons, .. } = workspace;
    let Some(walk) = find_walk_scratch(
        &state.nav,
        &state.config,
        &guide.nature,
        minute,
        from,
        &guide.memory.knowledge,
        &guide.ways.ways,
        flag,
        false,
        Kg::ZERO,
        &mut persons[teller],
        nav,
    ) else {
        return;
    };
    let mesh = &state.nav.mesh;
    let camp = CAMP_GROUND_CM;
    let around = [(-camp, -camp), (-camp, camp), (camp, -camp), (camp, camp)]
        .map(|(x, y)| chunk_of(&state.nav, PointCm::new(Cm(flag.x.0 + x), Cm(flag.y.0 + y))));
    let ground = around.iter().flat_map(|&chunk| {
        let range = mesh.chunk_start[chunk] as usize..mesh.chunk_start[chunk + 1] as usize;
        mesh.chunk_triangles[range].iter().map(|&t| t as usize)
    });
    let told: Vec<usize> = ground
        .filter(|&t| routes::knows(&guide.memory.knowledge, t))
        .chain(walk.route.segments.iter().map(|s| s.triangle))
        .collect();
    let known = state.foragers[listener].memory.own_knowledge();
    for t in told {
        learn_triangle(known, t);
    }
    known.revision += 1;
}

/// `teller` tells `listener` of the water around a camp to be: where one can fish, and how well.
fn tell_of_water(state: &mut ValleyState, teller: usize, listener: usize, flag: PointCm) {
    let mut shores = Vec::new();
    let banks = &state.foragers[teller].memory.known_banks;
    banks.for_each_in(&state.nav, |bank| {
        if distance(bank.point, flag).0 <= TOLD_CM {
            shores.push((state.nav.bank_slot_by_halfedge[bank.id], bank.body_id));
        }
    });
    for (slot, body_id) in shores {
        if let Ok(slot) = usize::try_from(slot) {
            let listener = &mut state.foragers[listener];
            listener.memory.learn_bank_slot(slot, body_id);
        }
        let Some(&told) = state.foragers[teller].fish_memory.get(&body_id) else {
            continue;
        };
        let known = state.foragers[listener]
            .fish_memory
            .entry(body_id)
            .or_insert(told);
        if known.minute < told.minute {
            *known = told;
        }
    }
}

/// Has the party take up what it can carry of its stores. Those of a household who stay behind keep
/// the rest, with its firewood, racks and floor; else the food rots and the wood stays at the old
/// fire, or lies where it is if nobody lives there any more.
fn pack(state: &mut ValleyState, homes: &[&Household], from: Option<usize>) {
    let mut left: BTreeSet<usize> = homes
        .iter()
        .flat_map(|home| home.people())
        .map(|id| state.foragers[id].household)
        .collect();
    while let Some(&stock) = left.first() {
        // Homes that live off one stock pack it together.
        let mut stocks = BTreeSet::from([stock]);
        let mut party: Vec<&Household> = Vec::new();
        while let Some(home) = homes.iter().find(|home| {
            let lives_off = |id: usize| stocks.contains(&state.foragers[id].household);
            !party.contains(home) && home.people().any(lives_off)
        }) {
            stocks.extend(home.people().map(|id| state.foragers[id].household));
            party.push(home);
        }
        left.retain(|stock| !stocks.contains(stock));
        pack_stocks(state, &party, &stocks, from);
    }
}

/// Packs the `stocks` that the homes of `party` live off.
fn pack_stocks(
    state: &mut ValleyState,
    party: &[&Household],
    stocks: &BTreeSet<usize>,
    from: Option<usize>,
) {
    let people: BTreeSet<usize> = party.iter().flat_map(|home| home.people()).collect();
    let mut lots = Vec::new();
    let mut stays = None;
    for &stock in stocks {
        let (leavers, stayers): (Vec<usize>, Vec<usize>) = household::members(state, stock)
            .map(|p| p.id)
            .partition(|id| people.contains(id));
        if let Some(&first) = stayers.first() {
            stays = Some(first);
            lots.append(&mut household::part_with(
                state,
                &leavers,
                &stayers,
                state.minute,
            ));
        }
    }
    for &id in &people {
        lots.append(&mut abandon_building(state, id, state.minute));
        drop_leaves(state, id);
        lots.append(&mut state.foragers[id].store);
        let wood = std::mem::replace(&mut state.foragers[id].wood, Kg::ZERO);
        state.foragers[id].trip_wood = Kg::ZERO;
        state.foragers[id].stacked = Kg::ZERO;
        state.foragers[id].kept = crate::damp::Kept::default();
        state.foragers[id].skins.inside = 0;
        state.foragers[id].short_of_wood = false;
        match from {
            Some(gid) => {
                let fire = &mut state.groups[gid].fire_wood;
                *fire = Kg(fire.0 + wood.0);
            }
            None => state.totals.left_wood += i64::from(wood.0),
        }
    }
    // The freshest keeps longest.
    lots.sort_by_key(|lot| std::cmp::Reverse(lot.harvest_tick));
    for &id in party.iter().flat_map(|home| &home.heads) {
        let person = &mut state.foragers[id];
        let free = Kg((person.nature.load_capacity_kg.0 - person.child_kg.0).max(0));
        let room = food_load(&state.config, person).min(free);
        // Grams, as foods weigh differently.
        let mut held = 0i64;
        while let Some(lot) = lots.first_mut() {
            let per_kg = i64::from(kcal_per_kg_of(&state.config, lot.food).0);
            let fits = (i64::from(room.0) * 1_000 - held) * per_kg / 1_000;
            let take = i64::from(lot.kcal.0).min(fits);
            if take <= 0 {
                break;
            }
            let mut part = *lot;
            part.kcal = Kcal(take as i32);
            person.carried.push(part);
            held += (take * 1_000 + per_kg - 1) / per_kg;
            lot.kcal = Kcal(lot.kcal.0 - take as i32);
            if lot.kcal.0 == 0 {
                lots.remove(0);
            }
        }
        person.carried.sort_by_key(|lot| lot.harvest_tick);
    }
    if let Some(stays) = stays {
        let store = &mut state.foragers[stays].store;
        store.append(&mut lots);
        store.sort_by_key(|lot| lot.harvest_tick);
    }
    let grown: Vec<usize> = party.iter().flat_map(|home| home.heads.clone()).collect();
    let first = grown[0];
    let hearth = state.foragers[first].hearth;
    leave(state, first, hearth, lots);
    crate::stones::pack(state, &people, &grown, hearth);
}

/// Leaves the camp `id` belongs to and joins `to`.
pub(crate) fn enter(state: &mut ValleyState, id: usize, to: Option<usize>, minute: Minute) {
    let person = &mut state.foragers[id];
    person.group_id = to;
    person.joined_minute = to.map(|_| minute);
    let Some(gid) = to else { return };
    if !person.memory.known_flags.contains(&gid) {
        person.memory.known_flags.push(gid);
    }
    let group = &mut state.groups[gid];
    if !group.members.contains(&id) {
        let slot = group.hearth_slots.iter().max().map_or(0, |s| s + 1);
        group.members.push(id);
        group.hearth_slots.push(slot);
        group.given.push(0);
    }
}
