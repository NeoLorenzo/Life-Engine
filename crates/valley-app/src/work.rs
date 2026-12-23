//! What someone has done of the task they are in the middle of.
//!
//! The engine settles a task when it ends. Until then this shows it on its way: which stick is picked
//! up when, how full the arms are, and how far the piles, beds and racks have shrunk or grown. By
//! the end of the task everything is as the engine then has it.

use std::collections::BTreeMap;

use glam::{Vec2, Vec3};
use valley_core::cooking::Structure;
use valley_core::engine::{Forager, PlantShare, ValleyState, task_takes};
use valley_core::food::{FoodKind, kcal_per_kg_of, raw_kcal, take_raw};
use valley_core::leaves::{LeafPlace, leaves_of_a_tree, task_lays};
use valley_core::places::capacity_of;
use valley_core::shots::Missile;
use valley_core::tasks::{ActionReason, TaskKind, load_of};
use valley_core::units::PointCm;
use valley_core::view::PlaceKind;

use crate::camp::{Camps, Goods, Hung, Item, plan, right_of, skins_carried, tied_m};
use crate::fibre::{STRIP_CM, cut_spot, peel_spot};
use crate::flora;
use crate::goods::{FISH_KG, Flesh, hung_at, hut_tie_at, loose_at};
use crate::people::{Act, Carrying, PICK_M};
use crate::plants::{PlantKind, PlantState, on_plan, picked, stock};
use crate::snapshot::{LiveSnapshot, PersonSnap, StaticWorld};

/// The task someone is at, and all of what it does by its end.
#[derive(Debug, Clone, Default)]
pub struct Work {
    pub start: i64,
    pub end: i64,
    /// What it takes from which plants, and what a plant of the kind holds when it is full.
    pub takes: Vec<PlantShare>,
    pub full: i32,
    /// Food in a kilogram of what is picked.
    pub kcal_per_kg: f32,
    /// The leaves within reach are on the ground by now.
    pub fallen: bool,
    /// Leaves laid, where they go.
    pub lays: Vec<(LeafPlace, i32)>,
    pub full_bed: i32,
    pub full_cover: i32,
    /// Sticks that can be stacked in the time, or metres of cord.
    pub kg: f32,
    /// What is hung, in kilograms.
    pub hangs: Vec<(f32, Flesh)>,
}

impl Work {
    pub fn of(state: &ValleyState, p: &Forager) -> Option<Self> {
        let task = p.task.as_ref()?;
        let config = &state.config;
        let made = i64::from(task.production_per_hour) * (task.end_minute.0 - task.start_minute.0);

        let work = Self {
            start: task.start_minute.0,
            end: task.end_minute.0,
            ..Self::default()
        };
        Some(match task.kind {
            TaskKind::Tidy => Self {
                kg: made.div_euclid(60) as f32,
                ..work
            },
            TaskKind::Twist => Self {
                kg: made.div_euclid(60) as f32 * 0.01,
                ..work
            },
            TaskKind::Hang => {
                let most = raw_kcal(&p.carried).min(p.larder.room_kcal(config));
                let taken = take_raw(&mut p.carried.clone(), made.div_euclid(60).min(most));
                let hangs = taken.into_iter().map(|(food, kcal)| {
                    let kg = kcal.0 as f32 / kcal_per_kg_of(config, food).0.max(1) as f32;
                    (kg, Flesh::of(food))
                });
                Self {
                    hangs: hangs.collect(),
                    ..work
                }
            }
            TaskKind::Lay => Self {
                lays: task_lays(state, p.id)
                    .into_iter()
                    .map(|(at, kg)| (at, kg.0))
                    .collect(),
                full_bed: config.bed_leaves.0,
                full_cover: config.hut_leaves.0,
                ..work
            },
            TaskKind::Throw | TaskKind::Butcher => work,
            kind => {
                let takes = task_takes(state, p.id);
                let place =
                    state.layout.places.kind[task.place_id.filter(|_| !takes.is_empty())?];
                let food = match place {
                    PlaceKind::BerryThicket => FoodKind::Berries,
                    _ => FoodKind::Nuts,
                };
                Self {
                    full: match (kind, place) {
                        (TaskKind::Leaves, _) => config.leaf_kg_per_year.0,
                        (TaskKind::Strip, PlaceKind::BerryThicket) => config.nettles_per_bush,
                        (TaskKind::Strip, _) => config.bark_cm_per_year.0,
                        (_, PlaceKind::WoodStand) => config.tree_wood_kg.0,
                        (_, PlaceKind::StoneOutcrop) => 1,
                        _ => capacity_of(config, place),
                    },
                    kcal_per_kg: kcal_per_kg_of(config, food).0.max(1) as f32,
                    takes,
                    fallen: leaves_of_a_tree(config, task.start_minute) < config.leaf_kg_per_year,
                    ..work
                }
            }
        })
    }
}

/// Everything someone has with them now, before anything their task adds to it.
pub fn carrying_of(state: &ValleyState, p: &Forager, goods: &Goods) -> Carrying {
    let load = load_of(&p.task_actor());
    let config = &state.config;
    let kg = |food: FoodKind, kcal: i32| kcal as f32 / kcal_per_kg_of(config, food).0.max(1) as f32;
    let some = |kg: f32| (kg.round() as usize).max(usize::from(kg > 0.0));
    let fresh = kg(FoodKind::Fish, load.fish_kcal.0) / FISH_KG;
    // Dried, a fish weighs a quarter.
    let dried = kg(FoodKind::DriedFish, load.dried_fish_kcal.0) / (FISH_KG * 0.25);
    let hare = kg(FoodKind::Hare, load.hare_kcal.0) / FISH_KG;
    let dried_hare = kg(FoodKind::DriedHare, load.dried_hare_kcal.0) / (FISH_KG * 0.25);
    let doing = |reason| p.task.as_ref().is_some_and(|t| t.reason == reason);
    Carrying {
        sticks: load.wood.0.max(0) as usize,
        in_hand: false,
        on_back: if p.gear.strap.is_some() {
            load.wood.0.max(0) as usize
        } else {
            0
        },
        log: load.log > 0,
        berries_kg: kg(FoodKind::Berries, load.berries_kcal.0),
        nuts_kg: kg(FoodKind::Nuts, load.nuts_kcal.0),
        fish: some(fresh) + some(dried),
        hares: some(hare) + some(dried_hare),
        venison_kg: kg(FoodKind::Venison, load.venison_kcal.0)
            + kg(FoodKind::DriedVenison, load.dried_venison_kcal.0),
        hangs: Flesh::Fish,
        skins: skins_carried(state, p) > 0,
        skinning: doing(ActionReason::SkinningAHare),
        rubbing: doing(ActionReason::SofteningASkin),
        leaves_kg: load.leaves.0 as f32,
        stone: p.stone > 0,
        spit: goods.cooking.is_some_and(|c| c.on_spit),
        low: matches!(goods.building, Some((Structure::Floor, _))),
        high: false,
        fallen: false,
        axe: p.axe.is_some(),
        strap: p.gear.strap.is_some(),
        // At home these lie by the store.
        tray: p.gear.tray.is_some() && !goods.tray,
        tied_m: if goods.tied_m > 0.0 { 0.0 } else { tied_m(p) },
        peeled_m: 0.0,
        twisted_m: 0.0,
        act: Act::of(state, p),
        throwing: None,
        with_bow: false,
        spears: if goods.spears > 0 {
            0
        } else {
            p.weapons.spears.max(0) as usize
        },
        bows: if goods.bows > 0 {
            0
        } else {
            p.weapons.bows.max(0) as usize
        },
        arrows: if goods.arrows > 0 {
            0
        } else {
            p.weapons.arrows.max(0) as usize
        },
        bag: p.hunting.bag,
    }
}

/// Faster than this, single movements cannot be made out: people then just keep at it where they are.
pub const FAITHFUL_PACE: f32 = 15.0;
/// From here on the piles themselves are only as the engine last settled them.
const MIDWAY_PACE: f32 = 3_600.0;

/// Seconds for squatting to a stick and coming up again, and the same for one of a heap, a stone and
/// putting an armful down.
const STICK_S: f64 = 2.4;
const HEAP_S: f64 = 1.7;
const STONE_S: f64 = 3.0;
const DOWN_S: f64 = 2.6;
/// Loose sticks carried to the stack at once.
const TRIP: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
enum What {
    /// A stick from this pile, or the stone.
    Plant(usize),
    /// A stick from the loose ones of this person.
    Loose(usize),
    /// So many onto the stack of this person.
    Stack(usize, usize),
}

/// One movement at one spot.
#[derive(Debug, Clone, Copy)]
struct Step {
    /// The minute the hand closes round it, or lets go.
    at: f64,
    /// How long the movement takes, half of it before `at`, in minutes.
    long: f64,
    stand: Vec2,
    face: Vec2,
    what: What,
    /// The tree or stone they are at.
    plant: Option<usize>,
    trunk: Option<Vec2>,
}

#[derive(Debug, Clone)]
struct Plan {
    key: (i64, i64),
    steps: Vec<Step>,
}

/// How someone is shown at their task.
#[derive(Debug, Clone, Copy, Default)]
pub struct Doing {
    pub with: Carrying,
    /// The plant they are at.
    pub plant: Option<usize>,
    /// Where they stand and which way they face, when it is known to the hand's breadth.
    pub stand: Option<(Vec2, Vec2)>,
    /// See [`Goal::beat`](crate::people::Goal::beat).
    pub beat: Option<(f32, bool)>,
    pub trunk: Option<Vec2>,
}

/// Where somebody kneels to cut up a deer, and the way they face: at its belly, its back, its
/// belly again and so on, among all who are at it.
fn butchering_at(snap: &LiveSnapshot, p: &PersonSnap) -> Option<(Vec2, Vec2)> {
    let here = plan(Vec3::from_array(p.world_pos));
    let (at, way, half) = snap.hunt.carcass_by(here)?;
    let before = snap.persons.iter().filter(|o| {
        o.id < p.id
            && o.task == Some(TaskKind::Butcher)
            && plan(Vec3::from_array(o.world_pos)).distance(at) <= 2.0
    });
    let k = before.count();
    let out = right_of(way) * if k % 2 == 0 { 1.0 } else { -1.0 };
    // By the hindquarters first, then by the shoulders.
    let along = way * [-0.30, 0.25, 0.30, -0.35][k % 4] * half;
    Some((at + along + out * (half * 0.35 + 0.42), -out))
}

/// All tasks under way, and the things they are changing.
#[derive(Debug, Default)]
pub struct Works {
    plans: BTreeMap<usize, Plan>,
    doing: BTreeMap<usize, Doing>,
    pub plants: BTreeMap<usize, PlantState>,
    /// By person.
    pub goods: BTreeMap<usize, Goods>,
    /// Share of the cover, by hut.
    pub covers: BTreeMap<usize, f32>,
    /// What is off trees and nettle clumps by now, as in [`crate::fibre::Fibre::taken`].
    pub fibre: BTreeMap<usize, i32>,
}

impl Works {
    pub fn of(&self, id: usize) -> Option<&Doing> {
        self.doing.get(&id)
    }

    /// Goes on to `minute`. Returns whether the things of a camp changed.
    pub fn update(
        &mut self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        camps: &Camps,
        minute: f64,
        pace: f32,
    ) -> bool {
        self.doing.clear();
        self.plants.clear();
        let goods = std::mem::take(&mut self.goods);
        let covers = std::mem::take(&mut self.covers);
        let fibre = std::mem::take(&mut self.fibre);
        if pace < MIDWAY_PACE {
            self.plans.retain(|id, plan| {
                let is = |p: &PersonSnap| {
                    p.id == *id
                        && p.work
                            .as_ref()
                            .is_some_and(|w| (w.start, w.end) == plan.key)
                };
                snap.persons.iter().any(is)
            });
            for p in &snap.persons {
                if let Some(work) = &p.work {
                    let doing = self.show(world, snap, camps, p, work, minute);
                    let still = Doing {
                        stand: None,
                        beat: None,
                        trunk: None,
                        with: Carrying {
                            throwing: None,
                            ..doing.with
                        },
                        ..doing
                    };
                    let faithful = pace <= FAITHFUL_PACE;
                    self.doing
                        .insert(p.id, if faithful { doing } else { still });
                }
            }
        }
        goods != self.goods || covers != self.covers || fibre != self.fibre
    }

    fn show(
        &mut self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        camps: &Camps,
        p: &PersonSnap,
        work: &Work,
        minute: f64,
    ) -> Doing {
        let long = (work.end - work.start).max(1) as f64;
        let share = ((minute - work.start as f64) / long).clamp(0.0, 1.0);
        let mut doing = Doing {
            with: p.carrying,
            plant: p.plant,
            ..Doing::default()
        };
        match p.task {
            Some(TaskKind::Gather | TaskKind::Tidy) => {
                let key = (work.start, work.end);
                if self.plans.get(&p.id).is_none_or(|plan| plan.key != key) {
                    let steps = self.steps(world, snap, camps, p, work);
                    self.plans.insert(p.id, Plan { key, steps });
                }
                self.pick_up(world, snap, p, minute, &mut doing);
            }
            Some(TaskKind::Throw) => {
                let cs = minute * 6_000.0;
                let hunt = &snap.hunt;
                doing.with.spears = hunt.in_hand(p.id, Missile::Spear, p.carrying.spears, cs);
                doing.with.arrows = hunt.in_hand(p.id, Missile::Arrow, p.carrying.arrows, cs);
                if let Some((since, shot)) = hunt.throwing(p.id, cs) {
                    doing.with.with_bow = shot.missile == Missile::Arrow;
                    let place = |p: PointCm| {
                        Vec2::new(p.x.0 as f32, p.y.0 as f32) * 0.01
                            - Vec2::splat(world.half_cm * 0.01)
                    };
                    let from = place(shot.from);
                    doing.with.throwing = Some(since);
                    doing.stand = Some((from, (place(shot.to) - from).normalize_or(Vec2::Y)));
                }
            }
            Some(TaskKind::Butcher) => doing.stand = butchering_at(snap, p),
            Some(TaskKind::Strip) => self.cut_fibre(world, snap, work, share, &mut doing),
            Some(TaskKind::Build) => {
                if let Some((Structure::Hut, share)) = p.goods.building {
                    doing.with.high = hut_tie_at(share).2;
                }
            }
            Some(TaskKind::Twist) => {
                doing.with.twisted_m = work.kg * share as f32;
                if let Some(goods) = self.goods_of(snap, p.id) {
                    // It is made of the strips and fibre lying there.
                    goods.tied_m = (goods.tied_m - doing.with.twisted_m).max(0.0).ceil();
                }
            }
            Some(TaskKind::Leaves) => self.strip(world, work, share as f32, &mut doing),
            Some(TaskKind::Pick | TaskKind::Nuts | TaskKind::Store) => {
                let all: i32 = work.takes.iter().map(|s| s.takes).sum();
                let mut left = (f64::from(all) * share) as i32;
                let kg = left as f32 / work.kcal_per_kg.max(1.0);
                if world.plants.get(work.takes[0].plant).map(|p| p.kind) == Some(PlantKind::Berry) {
                    doing.with.berries_kg += kg;
                } else {
                    doing.with.nuts_kg += kg;
                }
                for take in &work.takes {
                    let done = left.min(take.takes);
                    left -= done;
                    doing.plant = Some(take.plant);
                    if done > 0 {
                        self.plants
                            .insert(take.plant, stock(take.holds - done, work.full));
                    }
                    if left == 0 && done < take.takes {
                        break;
                    }
                }
            }
            Some(TaskKind::Lay) => self.lay(snap, camps, work, share as f32, &mut doing),
            Some(TaskKind::Hang) => self.hang(camps, p, work, share as f32, &mut doing),
            _ => {}
        }
        doing
    }

    /// The things of someone, as far as the tasks shown so far have changed them.
    fn goods_of(&mut self, snap: &LiveSnapshot, id: usize) -> Option<&mut Goods> {
        let person = snap.persons.iter().find(|p| p.id == id)?;
        Some(self.goods.entry(id).or_insert_with(|| person.goods.clone()))
    }

    /// Every movement of gathering or tidying, spread over the time the engine gives it.
    fn steps(
        &self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        camps: &Camps,
        p: &PersonSnap,
        work: &Work,
    ) -> Vec<Step> {
        let reach = PICK_M * p.height_cm as f32 / 170.0;
        // Everything picked up, with the seconds it takes.
        let mut steps: Vec<(Step, f64)> = Vec::new();
        let mut from = plan(Vec3::from_array(p.world_pos));
        let mut add = |what: What, long: f64, stand: Vec2, face: Vec2, trunk: Option<Vec2>| {
            let way = from.distance(stand);
            let walk = f64::from(if way > 0.05 { way / 1.2 + 0.7 } else { 0.0 });
            from = stand;
            let step = Step {
                at: 0.0,
                long,
                stand,
                face,
                what,
                plant: None,
                trunk,
            };
            steps.push((step, walk));
        };
        if p.task == Some(TaskKind::Tidy) {
            let mut left = work.kg as usize;
            let home = camps.home(p.id);
            let others = snap.persons.iter().filter(|o| o.id != p.id);
            for owner in std::iter::once(p).chain(others) {
                let (Some(loose), Some(store)) = (
                    camps.place(Item::Loose(owner.id)),
                    camps.place(Item::Store(owner.id)),
                ) else {
                    continue;
                };
                if camps.home(owner.id) != home {
                    continue;
                }
                let lying = owner.goods.loose_kg.max(0) as usize;
                let some = left.min(lying);
                left -= some;
                let sticks: Vec<usize> = (lying - some..lying).rev().collect();
                for trip in sticks.chunks(TRIP) {
                    for &i in trip {
                        let at = loose_at(loose, i, owner.id);
                        // From whichever side is outside the heap.
                        let out = (at - loose.mid).normalize_or(loose.way);
                        add(What::Loose(owner.id), HEAP_S, at + out * reach, -out, None);
                    }
                    let what = What::Stack(owner.id, trip.len());
                    add(what, DOWN_S, store.at(0.0, -1.42), store.way, None);
                }
            }
        } else {
            let mut plants = Vec::new();
            for take in &work.takes {
                plants.extend(std::iter::repeat_n(take.plant, take.takes as usize));
                let Some(plant) = world.plants.get(take.plant) else {
                    continue;
                };
                if plant.kind == PlantKind::Stone {
                    let at = plan(plant.pos);
                    let out = (plan(Vec3::from_array(p.world_pos)) - at).normalize_or(Vec2::Y);
                    let what = What::Plant(take.plant);
                    add(what, STONE_S, at + out * reach, -out, None);
                    continue;
                }
                // Somebody else may have their eye on the topmost ones.
                let pile = world.plants.pile_of(take.plant);
                let claimed = (self.plans.iter().filter(|(id, _)| **id != p.id))
                    .flat_map(|(_, plan)| &plan.steps)
                    .filter(|s| s.what == What::Plant(pile))
                    .count();
                let sticks = flora::sticks();
                let top = (take.holds as usize).saturating_sub(claimed);
                for k in 0..take.takes as usize {
                    let i = (top + flora::STICKS * 8 - 1 - k) % flora::STICKS;
                    let [a, b] = sticks[i].ends;
                    let (at, foot) = (on_plan(plant, (a + b) * 0.5), plan(plant.pos));
                    let out = (at - foot).normalize_or(Vec2::Y);
                    let what = What::Plant(pile);
                    add(what, STICK_S, at + out * reach, -out, Some(foot));
                }
            }
            for ((step, _), plant) in steps.iter_mut().zip(plants) {
                step.plant = Some(plant);
            }
        }
        let all: f64 = steps.iter().map(|(step, walk)| step.long + walk).sum();
        let scale = (work.end - work.start) as f64 / all.max(1.0);
        let mut now = work.start as f64;
        steps
            .into_iter()
            .map(|(step, walk)| {
                now += (walk + step.long) * scale;
                // With time to spare they are slower about it, but not in slow motion.
                let long = step.long * scale.min(1.4 / 60.0);
                Step {
                    at: now - long * 0.5,
                    long,
                    ..step
                }
            })
            .collect()
    }

    fn pick_up(
        &mut self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        p: &PersonSnap,
        minute: f64,
        doing: &mut Doing,
    ) {
        let steps = std::mem::take(&mut self.plans.get_mut(&p.id).expect("planned").steps);
        let done = steps.partition_point(|s| s.at <= minute);
        let mut gone: BTreeMap<usize, i32> = BTreeMap::new();
        for step in &steps[..done] {
            match step.what {
                What::Plant(i) => {
                    *gone.entry(i).or_default() += 1;
                    let stone = world.plants.get(i).map(|p| p.kind) == Some(PlantKind::Stone);
                    doing.with.stone |= stone;
                    doing.with.sticks += usize::from(!stone);
                }
                What::Loose(owner) => {
                    doing.with.sticks += 1;
                    if let Some(goods) = self.goods_of(snap, owner) {
                        goods.loose_kg -= 1;
                    }
                }
                What::Stack(owner, n) => {
                    doing.with.sticks -= n.min(doing.with.sticks);
                    if let Some(goods) = self.goods_of(snap, owner) {
                        goods.stacked_kg += n as i32;
                    }
                }
            }
        }
        for (i, n) in gone {
            // More than one may be at the same pile.
            let now = self.plants.get(&i).copied();
            let shown = now.or_else(|| world.plants.get(i).map(|p| p.state));
            if let Some(PlantState::Stock(percent)) = shown {
                let whole = match world.plants.get(i).map(|p| p.kind) {
                    Some(PlantKind::Stone) => 1,
                    _ => flora::STICKS as i32,
                };
                let mut left = (i32::from(percent) * whole + 99) / 100;
                if now.is_none() {
                    // Under a felled tree lies more than a whole pile shows.
                    let takes = p.work.iter().flat_map(|w| &w.takes);
                    let here = takes.filter(|t| world.plants.pile_of(t.plant) == i);
                    left = here.map(|t| t.holds).fold(left, i32::max);
                }
                self.plants.insert(i, stock(left - n, whole));
            }
        }
        // The movement they are in, or the next one.
        let i = steps.partition_point(|s| s.at + s.long * 0.5 < minute);
        if let Some(step) = steps.get(i).or(steps.last()) {
            let c = (0.5 + (minute - step.at) / step.long) as f32;
            let c = if (0.0..1.0).contains(&c) { c } else { 0.0 };
            let down = matches!(step.what, What::Stack(..));
            doing.with.in_hand = !down && (0.5..0.88).contains(&c) && doing.with.sticks > 0;
            doing.beat = Some((c, down && c > 0.0));
            doing.stand = Some((step.stand, step.face));
            doing.trunk = step.trunk;
            doing.plant = step.plant;
        }
        self.plans.get_mut(&p.id).expect("planned").steps = steps;
    }

    /// A strip of bark comes off a trunk after another, or one nettle after another is cut.
    fn cut_fibre(
        &mut self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        work: &Work,
        share: f64,
        doing: &mut Doing,
    ) {
        let all: i32 = work.takes.iter().map(|s| s.takes).sum();
        let mut left = (f64::from(all) * share) as i32;
        for take in &work.takes {
            let Some(plant) = world.plants.get(take.plant) else {
                continue;
            };
            let done = left.min(take.takes);
            left -= done;
            let had = snap.fibre.taken.get(&take.plant).copied().unwrap_or(0);
            doing.plant = Some(take.plant);
            if plant.kind == PlantKind::Tree {
                // Redrawn a hand's breadth at a time.
                let off = had + done / 10 * 10;
                self.fibre.insert(take.plant, off);
                doing.with.tied_m += (done / STRIP_CM * STRIP_CM) as f32 * 0.01;
                doing.with.peeled_m = (done % STRIP_CM).max(1) as f32 * 0.01;
                doing.stand = Some(peel_spot(take.plant, plant, had + done));
                doing.trunk = Some(plan(plant.pos));
            } else {
                self.fibre.insert(take.plant, had + done);
                doing.with.tied_m += (done * snap.fibre.cord_cm) as f32 * 0.01;
                let spot = cut_spot(take.plant, plant, had + done, snap.fibre.per_bush);
                doing.stand = Some(spot);
            }
            if done < take.takes {
                break;
            }
        }
    }

    /// Leaves come off one shoot after another, all the way round.
    fn strip(&mut self, world: &StaticWorld, work: &Work, share: f32, doing: &mut Doing) {
        let all: i32 = work.takes.iter().map(|s| s.takes).sum();
        let mut left = all as f32 * share;
        doing.with.leaves_kg += left;
        doing.with.fallen = work.fallen;
        for take in &work.takes {
            let done = left.min(take.takes as f32);
            left -= done;
            let Some(tree) = world.plants.get(take.plant) else {
                continue;
            };
            let before = match tree.state {
                PlantState::Picked(percent) => f32::from(percent) * 0.01,
                _ => 0.0,
            };
            let gone = before + done / work.full.max(1) as f32;
            if done > 0.0 {
                let state = picked((gone * 100.0) as i32, 100);
                self.plants.insert(take.plant, state);
            }
            doing.plant = Some(take.plant);
            let shoot = ((gone * flora::SHOOTS as f32) as usize).min(flora::SHOOTS - 1);
            let foot = plan(tree.pos);
            let out = (on_plan(tree, flora::shoot(shoot).0) - foot).normalize_or(Vec2::Y);
            doing.stand = Some((foot + out * (0.62 * tree.size + 0.62), -out));
            doing.trunk = Some(foot);
            if done < take.takes as f32 {
                break;
            }
        }
    }

    fn lay(
        &mut self,
        snap: &LiveSnapshot,
        camps: &Camps,
        work: &Work,
        share: f32,
        doing: &mut Doing,
    ) {
        let all: i32 = work.lays.iter().map(|l| l.1).sum();
        let mut left = all as f32 * share;
        doing.with.leaves_kg = (doing.with.leaves_kg - left).max(0.0);
        for &(place, kg) in &work.lays {
            // A bunch at a time.
            let done = (left.min(kg as f32) * 5.0).floor() / 5.0;
            left -= kg as f32;
            match place {
                LeafPlace::Bed(who) => {
                    let sleeper = snap.persons.iter().find(|p| p.id == who);
                    if let Some(goods) = self.goods_of(snap, who) {
                        let has = goods.bed_kg as f32 + done;
                        goods.bed_share = has / work.full_bed.max(1) as f32;
                        goods.bed_kg = has.ceil() as i32;
                    }
                    let bed = sleeper.and_then(|p| camps.bed(p));
                    doing.stand = bed.map(|b| (b.at(0.0, b.half.y + 0.30), -b.way));
                }
                LeafPlace::Hut(hut) => {
                    if let Some(h) = snap.huts.get(hut) {
                        let more = done / work.full_cover.max(1) as f32;
                        self.covers.insert(hut, h.covered + more);
                    }
                    doing.stand = None;
                }
            }
            if left < 0.0 {
                break;
            }
        }
    }

    /// Each fish, half hare or cut of venison is opened on the ground, then hung in the next free place.
    fn hang(&mut self, camps: &Camps, p: &PersonSnap, work: &Work, share: f32, doing: &mut Doing) {
        let kg: f32 = work.hangs.iter().map(|h| h.0).sum();
        let n = (kg / FISH_KG).round().max(1.0);
        let now = (share * n).min(n - 0.001);
        // Hanging it up is the last third, and it stays there from here on.
        const UP: f32 = 0.66;
        const LEFT: f32 = UP + (1.0 - UP) * 0.70;
        let c = now.fract();
        let hung = now.floor() + f32::from(u8::from(c >= LEFT));
        doing.beat = Some(if c < UP {
            (c / UP * 9.0, true)
        } else {
            ((c - UP) / (1.0 - UP), false)
        });
        let in_hand = usize::from((0.20..0.70).contains(&((c - UP) / (1.0 - UP))));
        // What the piece that is this far along is of.
        let of = |i: usize| {
            let mut upto = 0.0;
            let at = (i as f32 + 0.5) * kg / n;
            let lot = work.hangs.iter().find(|h| {
                upto += h.0;
                at < upto
            });
            lot.map_or(Flesh::Fish, |h| h.1)
        };
        doing.with.hangs = of(now.floor() as usize);
        let gone = hung as usize + in_hand;
        for i in 0..gone {
            let with = &mut doing.with;
            match of(i) {
                Flesh::Fish => with.fish = with.fish.saturating_sub(1),
                Flesh::Hare => with.hares = with.hares.saturating_sub(1),
                Flesh::Venison => with.venison_kg = (with.venison_kg - kg / n).max(0.0),
            }
        }
        let mut goods = p.goods.clone();
        let hanging = goods.hanging.iter().map(|h| h.kg).sum::<f32>() + now.floor();
        if hung > 0.0 {
            let mut left = kg * hung / n;
            for &(most, flesh) in &work.hangs {
                let kg = most.min(left);
                left -= kg;
                if kg > 0.0 {
                    let dry = 0.0;
                    goods.hanging.push(Hung { kg, dry, flesh });
                }
            }
            self.goods.insert(p.id, goods);
        }
        let (rack, across) = hung_at((hanging / FISH_KG).round() as usize, p.goods.racks);
        doing.stand = camps.place(Item::Rack(p.id, rack)).map(|plot| {
            // From the side away from the fire.
            let fire = camps.home(p.id).map_or(plot.mid, |h| h.fire);
            let out = if plot.way.dot(plot.mid - fire) < 0.0 {
                -1.0
            } else {
                1.0
            };
            (plot.at(across, out * 0.62), -plot.way * out)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plants::PlantsSeen;
    use crate::settings::RunSettings;
    use crate::snapshot::{HistoryCache, extract_live_snapshot, extract_static_world, take_bed};
    use valley_core::engine::{
        ValleyWorkspace, advance_valley_with_cache, create_valley_with_shore,
    };
    use valley_core::units::Minute;

    /// Two days in a small valley, seen just before each minute is over.
    fn watch(mut see: impl FnMut(&mut Works, &StaticWorld, &Camps, &LiveSnapshot, &LiveSnapshot)) {
        let settings = RunSettings {
            world_km: 2,
            founders: 12,
            ..RunSettings::default()
        };
        let cfg = settings.to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut before = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        let (mut works, mut camps) = (Works::default(), Camps::default());
        for minute in 1..=2 * 1_440 {
            camps.update(&world, &before);
            advance_valley_with_cache(&mut state, Minute(minute), &mut workspace);
            let after = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
            see(&mut works, &world, &camps, &before, &after);
            for &(index, state) in &after.plant_changes {
                world.plants.set_state(index as usize, state);
            }
            before = after;
        }
    }

    /// They have no place of the valley to work at, and are still shown at it.
    #[test]
    fn throwing_and_butchering_are_shown() {
        let settings = RunSettings {
            world_km: 2,
            ..RunSettings::default()
        };
        let config = settings.to_valley_config().expect("valid");
        let mut state = valley_core::engine::create_valley(config).expect("valley");
        valley_core::engine::advance_valley(&mut state, Minute(10));
        let busy = state.foragers.iter().find(|p| p.task.is_some());
        let mut p = busy.expect("somebody does something").clone();
        for kind in [TaskKind::Throw, TaskKind::Butcher] {
            let task = p.task.as_mut().expect("a task");
            (task.kind, task.place_id) = (kind, None);
            let work = Work::of(&state, &p).expect("work to show");
            assert_eq!(work.start, p.task.as_ref().expect("a task").start_minute.0);
        }
    }

    #[test]
    fn a_task_ends_as_the_engine_settles_it() {
        let mut checked: BTreeMap<String, usize> = BTreeMap::new();
        watch(|works, world, camps, before, after| {
            let end = after.minute;
            works.update(world, before, camps, end as f64 - 1e-4, 1.0);
            for p in &before.persons {
                let (Some(work), Some(task)) = (&p.work, p.task) else {
                    continue;
                };
                // Two at the same thing may get in each other's way.
                let same = |o: &&PersonSnap| {
                    o.id != p.id
                        && o.work.is_some()
                        && (o.task == Some(task)
                            && plan(Vec3::from_array(o.hearth_pos))
                                .distance(plan(Vec3::from_array(p.hearth_pos)))
                                < 1.0
                            || o.plant.is_some() && o.plant == p.plant)
                };
                let settled = after.persons.iter().find(|o| o.id == p.id);
                let (Some(settled), true) = (settled, work.end == end) else {
                    continue;
                };
                if before.persons.iter().any(|o| same(&o)) {
                    continue;
                }
                let shown = works.of(p.id).expect("shown").with;
                let what = format!("{task:?} of {} at {end}", p.id);
                match task {
                    TaskKind::Gather => {
                        assert_eq!(shown.sticks, settled.carrying.sticks, "{what}");
                        assert_eq!(shown.stone, settled.carrying.stone, "{what}");
                    }
                    TaskKind::Leaves | TaskKind::Lay => {
                        let off = shown.leaves_kg - settled.carrying.leaves_kg;
                        assert!(off.abs() < 0.3, "{what}: {off} kg");
                    }
                    TaskKind::Tidy => {
                        assert_eq!(shown.sticks, p.carrying.sticks, "{what}");
                        let goods = works.goods.get(&p.id).unwrap_or(&p.goods);
                        assert_eq!(goods.stacked_kg, settled.goods.stacked_kg, "{what}");
                    }
                    TaskKind::Pick | TaskKind::Nuts => {
                        let kg = |c: &Carrying| c.berries_kg + c.nuts_kg;
                        let off = kg(&shown) - kg(&settled.carrying);
                        assert!(off.abs() < 0.3, "{what}: {off} kg");
                    }
                    _ => continue,
                }
                *checked.entry(format!("{task:?}")).or_default() += 1;
            }
            for (i, state) in &works.plants {
                let ending = |p: &PersonSnap| {
                    p.work.as_ref().is_some_and(|w| {
                        w.end == end
                            && w.takes
                                .iter()
                                .any(|t| t.plant == *i || world.plants.pile_of(t.plant) == *i)
                    })
                };
                let at_it = |p: &&PersonSnap| {
                    p.work.as_ref().is_some_and(|w| {
                        w.takes
                            .iter()
                            .any(|t| t.plant == *i || world.plants.pile_of(t.plant) == *i)
                    })
                };
                let mut there = before.persons.iter().filter(at_it);
                if let (Some(p), None) = (there.next(), there.next())
                    && ending(p)
                {
                    let now = after.plant_changes.iter().find(|c| c.0 as usize == *i);
                    let (PlantState::Stock(shown) | PlantState::Picked(shown)) = *state else {
                        continue;
                    };
                    let settled = match now.map(|c| c.1) {
                        Some(PlantState::Stock(n) | PlantState::Picked(n)) => n,
                        _ => continue,
                    };
                    assert!(
                        shown.abs_diff(settled) <= 2,
                        "plant {i}: {shown} for {settled}"
                    );
                    *checked.entry("plants".to_string()).or_default() += 1;
                }
            }
        });
        println!("{checked:?}");
        for what in ["Gather", "Leaves", "Lay", "Tidy", "plants"] {
            assert!(
                checked.get(what).is_some_and(|&n| n > 1),
                "{what}: {checked:?}"
            );
        }
    }

    #[test]
    fn sticks_are_picked_up_one_at_a_time_by_someone_beside_them() {
        let mut picked = 0;
        watch(|works, world, camps, before, _| {
            for part in 0..12 {
                let now = before.minute as f64 + f64::from(part) / 12.0;
                let had = |works: &Works| -> BTreeMap<usize, usize> {
                    (before.persons.iter())
                        .filter_map(|p| Some((p.id, works.of(p.id)?.with.sticks)))
                        .collect()
                };
                works.update(world, before, camps, now, 1.0);
                let first = had(works);
                works.update(world, before, camps, now + 1.0 / 60.0, 1.0);
                for p in before
                    .persons
                    .iter()
                    .filter(|p| p.task == Some(TaskKind::Gather))
                {
                    let doing = works.of(p.id).expect("shown");
                    let more = doing.with.sticks - first[&p.id];
                    assert!(more <= 1, "{} picked up {more} within a second", p.id);
                    if more == 1 && doing.with.in_hand {
                        // The stick just gone from the pile is the one in front of them.
                        let (at, face) = doing.stand.expect("beside it");
                        let hand = at + face * PICK_M * p.height_cm as f32 / 170.0;
                        let tree = world
                            .plants
                            .get(doing.plant.expect("a tree"))
                            .expect("tree");
                        let near = flora::sticks()
                            .iter()
                            .map(|s| on_plan(tree, (s.ends[0] + s.ends[1]) * 0.5).distance(hand))
                            .fold(f32::INFINITY, f32::min);
                        assert!(
                            near < 0.05 || doing.beat.is_none(),
                            "{near} m from any stick"
                        );
                        picked += 1;
                    }
                }
            }
        });
        assert!(picked > 50, "{picked}");
    }
}
