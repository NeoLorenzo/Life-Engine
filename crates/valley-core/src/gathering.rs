//! What people have caught and picked by any minute of their work.

use std::collections::BTreeMap;

use crate::clock::{WakeEntry, WakeKind, WakePhase};
use crate::config::ValleyConfig;
use crate::engine::{PlantShare, ValleyState};
use crate::forager::ceil_div;
use crate::places::{PlaceStocks, Taken};
use crate::rng::{RngStream, StreamKind, chance_in, derive_stream_seed};
use crate::tasks::{TaskKind, TaskRecord};
use crate::units::{Kcal, Minute};

/// A fish out of the water, and the minute from which it is somebody's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landed {
    pub minute: Minute,
    pub kcal: Kcal,
}

/// The fish someone lands where `rate` kcal an hour is what the water gives them on average. A fish
/// may come in any minute, however long they have waited. The lighter the fish are, the more often
/// they come, so that the average is `rate` whatever the sizes.
pub fn landings(
    config: &ValleyConfig,
    id: usize,
    rate: i32,
    from: Minute,
    until: Minute,
) -> impl Iterator<Item = Landed> {
    let seed = config.seed;
    let (kcal, count) = config.fish_kcal_and_count();
    // Fish in a minute, as `due` parts of `of`.
    let (due, of) = (i64::from(rate.max(0)) * count, 60 * kcal);
    (from.0..until.0).flat_map(move |minute| {
        let (minute, forager_id) = (Minute(minute), id as u32);
        let draw = derive_stream_seed(seed, StreamKind::Fish { minute, forager_id });
        let one_more = chance_in(draw, (due % of) as u64, of as u64).0;
        let mut sizes = RngStream::for_substream(seed, StreamKind::FishSize { minute, forager_id });
        (0..due / of + i64::from(one_more)).map(move |_| Landed {
            minute: Minute(minute.0 + 1),
            kcal: a_fish(config, &mut sizes),
        })
    })
}

/// Food in the next fish that comes.
pub(crate) fn a_fish(config: &ValleyConfig, sizes: &mut RngStream) -> Kcal {
    let count = config.fish_sizes.iter().map(|size| size.count).sum::<i32>();
    let mut left = sizes.int(count as u32) as i32;
    let size = (config.fish_sizes.iter())
        .find(|size| {
            left -= size.count;
            left < 0
        })
        .expect("a fish is of one of the sizes");
    let (least, most) = config.fish_kcal(*size);
    Kcal(least as i32 + sizes.int((most - least + 1) as u32) as i32)
}

/// Those of `fish` that are in a water with `stock` kcal of them. None is heavier than all that is
/// left.
pub(crate) fn from_water(
    fish: impl Iterator<Item = Landed>,
    mut stock: i64,
) -> impl Iterator<Item = Landed> {
    fish.filter(move |fish| {
        let there = i64::from(fish.kcal.0) <= stock;
        stock -= if there { i64::from(fish.kcal.0) } else { 0 };
        there
    })
}

/// The water someone fishes in at `task`.
fn water_of(state: &ValleyState, id: usize, task: &TaskRecord) -> Option<i32> {
    let place = task.place_id.filter(|_| task.kind == TaskKind::Fish)?;
    let bank = (state.foragers[id].memory.known_banks).get_in(&state.nav, place)?;
    Some(bank.body_id)
}

/// The fish that everyone at the water `body_id` lands by `until`, and who lands each. Whoever is
/// first has it. `fisher` is somebody whose task is no longer with them.
fn landed_from(
    state: &ValleyState,
    body_id: i32,
    fisher: Option<(usize, &TaskRecord)>,
    until: Minute,
) -> Vec<(usize, Landed)> {
    let others = (state.foragers.iter())
        .filter(|p| fisher.is_none_or(|(id, _)| id != p.id))
        .filter_map(|p| Some((p.id, p.task.as_ref()?)));
    let mut landed: Vec<(usize, Landed)> = others
        .chain(fisher)
        .filter(|&(id, task)| water_of(state, id, task) == Some(body_id))
        .flat_map(|(id, task)| {
            let end = until.min(task.end_minute);
            let rate = task.production_per_hour;
            landings(&state.config, id, rate, task.start_minute, end).map(move |fish| (id, fish))
        })
        .collect();
    landed.sort_by_key(|&(id, fish)| (fish.minute, id));
    let water = state.fish.iter().find(|w| w.body_id == body_id);
    let mut stock = water.map_or(0, |w| w.stock);
    landed.retain(|(_, fish)| {
        let there = i64::from(fish.kcal.0) <= stock;
        stock -= if there { i64::from(fish.kcal.0) } else { 0 };
        there
    });
    landed
}

/// The fish `id` lands at `task` by `until`.
pub(crate) fn landed_by(
    state: &ValleyState,
    id: usize,
    task: &TaskRecord,
    until: Minute,
) -> Vec<Landed> {
    let Some(body_id) = water_of(state, id, task) else {
        return Vec::new();
    };
    landed_from(state, body_id, Some((id, task)), until)
        .into_iter()
        .filter_map(|(who, fish)| (who == id).then_some(fish))
        .collect()
}

/// Kcal of fish that people still fishing in a water have out of it by `minute`.
pub(crate) fn in_hands(state: &ValleyState, body_id: i32, minute: Minute) -> i64 {
    let landed = landed_from(state, body_id, None, minute);
    landed.iter().map(|(_, fish)| i64::from(fish.kcal.0)).sum()
}

/// The fish someone lands as far as their task goes on.
pub fn catches(state: &ValleyState, id: usize) -> Vec<Landed> {
    let task = state.foragers[id].task.as_ref();
    task.map_or(Vec::new(), |t| landed_by(state, id, t, t.end_minute))
}

/// Someone picking berries or nuts: how fast, and which fruit they have settled on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picking {
    pub place: usize,
    start: Minute,
    /// In kcal an hour.
    pub rate: i32,
    /// Sixtieths of a kcal left over from the last time they picked, or below 0 for what they could
    /// pick in the time it takes to crack what they ate.
    pub left_over: i64,
    /// The bushes they go to one after the other, and the kcal they take from each.
    pub picks: Vec<(usize, i32)>,
}

impl Picking {
    fn whole(&self) -> i64 {
        self.picks.iter().map(|&(_, kcal)| i64::from(kcal)).sum()
    }

    /// Sixtieths of a kcal they have had time for by `minute`.
    fn worked(&self, minute: Minute) -> i64 {
        self.left_over + i64::from(self.rate) * (minute.0 - self.start.0)
    }

    /// What they have off each bush by `minute`.
    fn picked(&self, minute: Minute) -> impl Iterator<Item = (usize, i32)> {
        let mut left = self.worked(minute).div_euclid(60);
        self.picks.iter().map_while(move |&(plant, kcal)| {
            let some = left.min(i64::from(kcal)) as i32;
            left -= i64::from(some);
            (some > 0).then_some((plant, some))
        })
    }

    /// The minute they have it all.
    fn done(&self) -> Minute {
        let work = self.whole() * 60 - self.left_over;
        Minute(self.start.0 + ceil_div(work.into(), self.rate.max(1).into()))
    }

    /// Lets go of `kcal` of the bushes they would come to last.
    fn give(&mut self, mut kcal: i64) -> Vec<(usize, i32)> {
        let mut given = Vec::new();
        while kcal > 0
            && let Some((plant, has)) = self.picks.last_mut()
        {
            let some = kcal.min(i64::from(*has)) as i32;
            given.push((*plant, some));
            *has -= some;
            kcal -= i64::from(some);
            if *has == 0 {
                self.picks.pop();
            }
        }
        given
    }
}

/// Settles which fruit someone beginning `task` will pick: the nearest that nobody else is about to,
/// as much as they have time for. Where that is not enough for all, those there share what still
/// hangs by how fast they pick, and are done sooner.
pub(crate) fn settle_on_fruit(state: &mut ValleyState, id: usize, task: &mut TaskRecord) {
    if !picks(task.kind) {
        return;
    }
    let (minute, rate) = (task.start_minute, task.production_per_hour);
    let place = task.place_id.expect("forage requires place id");
    let person = &mut state.foragers[id];
    let cracks = i64::from(state.config.store_kcal_per_hour.0);
    person.pick_remainder -= std::mem::take(&mut person.to_crack) * 60 * i64::from(rate) / cracks;
    let order = state.layout.places.plants_from(place, person.position);
    let pickers = &mut state.stocks.pickers;
    let mut mine = Picking {
        place,
        start: minute,
        rate,
        left_over: person.pick_remainder,
        picks: Vec::new(),
    };
    let most = task.room_kcal.map_or(i64::MAX, |k| i64::from(k.0));
    let mut left = mine.worked(task.end_minute).div_euclid(60).min(most);

    let mut free: BTreeMap<usize, i32> = BTreeMap::new();
    for &plant in &order {
        free.insert(plant, state.stocks.food[plant]);
    }
    let (mut hanging, mut rates) = (0, i64::from(rate));
    for other in pickers.values().filter(|o| o.place == place) {
        for (plant, kcal) in &other.picks {
            *free.get_mut(plant).expect("a bush of this place") -= kcal;
        }
        let has: i64 = other.picked(minute).map(|(_, kcal)| i64::from(kcal)).sum();
        hanging += other.whole() - has;
        rates += i64::from(other.rate);
    }
    let spare: i64 = free.values().map(|&kcal| i64::from(kcal)).sum();
    let share = |rate: i32| (hanging + spare) * i64::from(rate) / rates.max(1);
    let mut short = left.min(share(rate).max(spare)) - spare;
    left = left.min(spare);

    let mut picks: BTreeMap<usize, i32> = BTreeMap::new();
    for &plant in &order {
        let some = left.min(i64::from(free[&plant])) as i32;
        if some > 0 {
            picks.insert(plant, some);
            left -= i64::from(some);
        }
    }
    for (&who, other) in pickers.iter_mut().filter(|(_, o)| o.place == place) {
        if short <= 0 {
            break;
        }
        let has: i64 = other.picked(minute).map(|(_, kcal)| i64::from(kcal)).sum();
        let over = (other.whole() - has - share(other.rate)).clamp(0, short);
        if over == 0 {
            continue;
        }
        short -= over;
        for (plant, kcal) in other.give(over) {
            *picks.entry(plant).or_insert(0) += kcal;
        }
        let done = other.done().max(Minute(minute.0 + 1));
        let theirs = state.foragers[who].task.as_mut().expect("someone picking");
        if done < theirs.end_minute {
            theirs.end_minute = done;
            state.queue.schedule(WakeEntry::new(
                done,
                WakePhase::Person,
                who as u32,
                WakeKind::End,
            ));
        }
    }
    mine.picks = (order.iter())
        .filter_map(|plant| Some((*plant, *picks.get(plant)?)))
        .collect();
    let done = mine.done().max(Minute(minute.0 + 1));
    task.end_minute = task.end_minute.min(done);
    pickers.insert(id, mine);
}

/// Takes what someone has picked by `minute` off the bushes. Returns how much it was, and the last
/// bush they were at.
pub(crate) fn settle_picked(state: &mut ValleyState, id: usize, minute: Minute) -> Taken {
    let mut taken = Taken::default();
    let Some(picking) = state.stocks.pickers.remove(&id) else {
        return taken;
    };
    for (plant, kcal) in picking.picked(minute) {
        let some = kcal.min(state.stocks.food[plant]);
        state.stocks.food[plant] -= some;
        taken.amount += some;
        taken.last = Some(plant);
    }
    let stock = &mut state.stocks.food_stock[picking.place];
    *stock -= taken.amount;
    let worked = picking.worked(minute);
    let person = &mut state.foragers[id];
    if worked < 0 {
        // The nuts still to crack take as long whatever they pick next.
        let cracks = i64::from(state.config.store_kcal_per_hour.0);
        let hour = 60 * i64::from(picking.rate.max(1));
        person.to_crack += ceil_div((-worked * cracks).into(), hour.into());
    }
    person.pick_remainder = if *stock > 0 { worked.max(0) % 60 } else { 0 };
    taken
}

const fn picks(kind: TaskKind) -> bool {
    matches!(kind, TaskKind::Pick | TaskKind::Nuts | TaskKind::Store)
}

/// What someone picking has off each bush by `minute`, one bush after the other.
pub fn picked(state: &ValleyState, id: usize, minute: Minute) -> Vec<PlantShare> {
    let Some(picking) = state.stocks.pickers.get(&id) else {
        return Vec::new();
    };
    let share = |(plant, takes)| PlantShare {
        plant,
        holds: state.stocks.food[plant],
        takes,
    };
    picking.picked(minute).map(share).collect()
}

/// The bush someone picking is at in `minute`.
pub(crate) fn bush_at_work(state: &ValleyState, id: usize, minute: Minute) -> Option<usize> {
    let picking = state.stocks.pickers.get(&id)?;
    let emptied = (picking.picked(minute).zip(&picking.picks))
        .take_while(|(has, whole)| has == *whole)
        .count();
    let at = picking.picks.get(emptied).or(picking.picks.last())?;
    Some(at.0)
}

impl PlaceStocks {
    /// The food still hanging at one place at `minute`, with what is in the hands of those picking
    /// there taken off.
    pub fn hanging(&self, place: usize, minute: Minute) -> i32 {
        let there = self.pickers.values().filter(|p| p.place == place);
        let held: i32 = there.flat_map(|p| p.picked(minute)).map(|(_, k)| k).sum();
        self.food_stock[place] - held
    }

    /// The food still hanging on one berry clump or hazel at `minute`.
    pub fn hanging_on(&self, plant: usize, minute: Minute) -> i32 {
        let held = (self.pickers.values())
            .flat_map(|p| p.picked(minute))
            .filter(|&(at, _)| at == plant);
        self.food[plant] - held.map(|(_, kcal)| kcal).sum::<i32>()
    }
}
