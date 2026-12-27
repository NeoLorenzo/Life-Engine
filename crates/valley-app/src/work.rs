//! What someone has done of the task they are in the middle of.
//!
//! The engine settles a task when it ends. Until then this shows it on its way: which stick is picked
//! up when, how full the arms are, and how far the piles, beds and racks have shrunk or grown. By
//! the end of the task everything is as the engine then has it.

use std::collections::BTreeMap;

use glam::{Vec2, Vec3};
use valley_core::bracken::{bracken_of_a_clump, look_of};
use valley_core::clothes::{Garment, Making, put_on};
use valley_core::cooking::Structure;
use valley_core::engine::{Forager, PlantShare, ValleyState, task_takes};
use valley_core::food::{FoodKind, kcal_per_kg_of, raw_kcal, take_raw};
use valley_core::gathering::catches;
use valley_core::leaves::{LeafPlace, leaves_of_a_tree, task_lays};
use valley_core::shots::Missile;
use valley_core::tasks::{ActionReason, TaskKind, load_of};
use valley_core::units::Cm;
use valley_core::units::Kcal;
use valley_core::units::PointCm;
use valley_core::view::PlaceKind;
use valley_core::weapons::Craft;
use valley_core::wild_foods::food_of;

use crate::bucket::Held;
use crate::camp::{Camps, Goods, Hung, Item, Piece, plan, right_of, skins_carried, tied_m};
use crate::evening::Sitting;
use crate::fibre::cut_spot;
use crate::flora;
use crate::goods::{Flesh, hung_at, loose_at};
use crate::ground::Ground;
use crate::people::{Act, BERRY_M, Carrying, NUT_M, PICK_M, Peel, Reach, thrust_at};
use crate::plants::{PlantKind, PlantState, most_on, on_plan, picked, stock};
use crate::snapshot::{LiveSnapshot, PersonSnap, StaticWorld};
use crate::wild;
use crate::wound::{Bare, Trunk, pull};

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
    /// It is bracken they take for bedding.
    pub bracken: bool,
    /// Leaves laid, where they go.
    pub lays: Vec<(LeafPlace, i32)>,
    pub full_bed: i32,
    /// Kcal picked in an hour, and what they had of the next one when they began, or below 0 as long
    /// as they crack what they ate.
    pub per_hour: f32,
    pub ahead: f32,
    /// The fish they land, and in which minute.
    pub catches: Vec<(i64, Piece)>,
    /// Sticks that can be stacked in the time, or metres of cord.
    pub kg: f32,
    /// What is hung, one after the other.
    pub hangs: Vec<Piece>,
    /// What they shape, the share of it done when they began, and what a minute adds.
    pub craft: Option<Craft>,
    pub made: [f32; 2],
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
            TaskKind::Fish => Self {
                catches: (catches(state, p.id).iter())
                    .flat_map(|fish| {
                        let pieces = Piece::of(config, FoodKind::Fish, fish.kcal.0).into_iter();
                        pieces.map(|piece| (fish.minute.0, piece))
                    })
                    .collect(),
                ..work
            },
            TaskKind::Tidy => Self {
                kg: made.div_euclid(60) as f32,
                ..work
            },
            TaskKind::Twist => Self {
                kg: made.div_euclid(60) as f32 * 0.01,
                ..work
            },
            TaskKind::Hang => {
                let larder = &state.foragers[p.household].larder;
                let most = raw_kcal(&p.carried).min(larder.room_kcal(config));
                let taken = take_raw(&mut p.carried.clone(), made.div_euclid(60).min(most));
                let pieces = |(food, kcal): (FoodKind, Kcal)| Piece::of(config, food, kcal.0);
                Self {
                    hangs: taken.into_iter().flat_map(pieces).collect(),
                    ..work
                }
            }
            TaskKind::Lay => Self {
                lays: task_lays(state, p.id)
                    .into_iter()
                    .map(|(at, kg)| (at, kg.0))
                    .collect(),
                full_bed: config.bed_leaves.0,
                ..work
            },
            TaskKind::Shape => {
                let craft = Craft::of(task.reason)?;
                let all = craft.minutes(config).max(1) as f32;
                Self {
                    craft: Some(craft),
                    made: [p.weapons.worked[craft as usize] as f32 / all, 1.0 / all],
                    ..work
                }
            }
            TaskKind::Throw | TaskKind::Butcher => work,
            kind => {
                let takes = task_takes(state, p.id);
                let picking = state.stocks.pickers.get(&p.id);
                let place =
                    state.layout.places.kind[task.place_id.filter(|_| !takes.is_empty())?];
                let food = food_of(place).unwrap_or(FoodKind::Nuts);
                Self {
                    bracken: place == PlaceKind::Bracken,
                    full: match (kind, place) {
                        (TaskKind::Leaves, PlaceKind::Bracken) => {
                            bracken_of_a_clump(config, task.end_minute).0.max(1)
                        }
                        (TaskKind::Leaves, _) => config.leaf_kg_per_year.0,
                        (TaskKind::Strip, PlaceKind::BerryThicket) => config.nettles_per_bush,
                        (TaskKind::Strip, _) => config.bark_cm_per_tree.0,
                        (_, PlaceKind::WoodStand) => config.tree_wood_kg.0,
                        (_, PlaceKind::StoneOutcrop) => 1,
                        _ => most_on(config, place),
                    },
                    kcal_per_kg: kcal_per_kg_of(config, food).0.max(1) as f32,
                    takes,
                    per_hour: picking.map_or(0.0, |p| p.rate as f32),
                    ahead: picking.map_or(0.0, |p| p.left_over as f32 / 60.0),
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
    let kg = |food: FoodKind, kcal: i64| kcal as f32 / kcal_per_kg_of(config, food).0.max(1) as f32;
    // What is still raw first: that is what they hang up.
    let pieces = |raw: bool| {
        let lots = p.carried.iter().filter(move |lot| lot.food.is_raw() == raw);
        lots.flat_map(|lot| Piece::of(config, lot.food, lot.kcal.0))
    };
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
        bark: load.bark > Cm(0),
        berries_kg: kg(FoodKind::Berries, load.food.berries),
        nuts_kg: kg(FoodKind::Nuts, load.food.nuts)
            + kg(FoodKind::Acorns, load.food.acorns)
            + kg(FoodKind::SweetAcorns, load.food.sweet_acorns),
        eggs_kg: kg(FoodKind::Eggs, load.food.eggs),
        strung: (pieces(true).chain(pieces(false)))
            .filter(|piece| piece.flesh != Flesh::Venison)
            .collect(),
        venison_kg: kg(
            FoodKind::Venison,
            load.food.venison + load.food.cooked_venison,
        ) + kg(FoodKind::DriedVenison, load.food.dried_venison),
        hangs: None,
        over_fire: (goods.cooking.as_ref().filter(|c| !c.on_spit))
            .map_or_else(Vec::new, |c| c.food.clone()),
        skins: skins_carried(state, p) > 0,
        skinning: doing(ActionReason::SkinningAHare),
        worn: Garment::ALL.map(|garment| {
            let on = p.clothes.has(garment) && put_on(i64::from(state.sky.now.air));
            on.then(|| p.clothes.is_of_hare(garment))
        }),
        rubbing: p.task.as_ref().is_some_and(|t| {
            !matches!(
                t.reason,
                ActionReason::ScrapingASkin | ActionReason::MakingClothes(Making::CleanHide)
            ) && t.kind == TaskKind::Skins
        }),
        leaves_kg: load.leaves.0 as f32,
        bracken: p.bracken.0 as f32 / p.leaves.0.max(1) as f32,
        dead_bracken: look_of(config, state.minute).1.0 >= 0,
        stone: p.stone > 0,
        spit: goods.cooking.as_ref().is_some_and(|c| c.on_spit),
        low: matches!(
            goods.building,
            Some((Structure::Floor | Structure::Crib, _))
        ),
        body: state.dead.iter().any(|d| d.carrier == Some(p.id)),
        antler: doing(ActionReason::DiggingAGrave)
            && p.hunting.bag.antlers + p.hunting.kept.antlers > 0,
        craft: None,
        made: 0.0,
        works_at: None,
        digs: doing(ActionReason::DiggingAGrave) || doing(ActionReason::CoveringTheDead),
        child: false,
        fallen: false,
        pulls_bracken: false,
        axe: p.axe.is_some(),
        spear: p.spear.is_some(),
        strap: p.gear.strap.is_some(),
        // At home these lie by the store.
        tray: p.gear.tray.is_some() && goods.trays == 0,
        bucket: p.in_hand.map(|b| Held {
            litres: b.water.0 as f32 * 1e-3,
            ice: b.frozen,
        }),
        sets: if goods.sets == [0; 3] {
            p.setting.ready
        } else {
            [0; 3]
        },
        woven: match p.task.as_ref().map(|t| (t.reason, t.start_minute)) {
            Some((ActionReason::Making(kind), since)) => {
                let done = p.setting.work[kind as usize] + state.minute.0 - since.0;
                let all = config.nets.make_minutes(kind).max(1);
                (done as f32 / all as f32).clamp(0.05, 1.0)
            }
            _ => 0.0,
        },
        tied_m: if goods.tied_m > 0.0 { 0.0 } else { tied_m(p) },
        peeled_m: 0.0,
        peel: None,
        twisted_m: 0.0,
        fruit_up: None,
        thrust: None,
        act: Act::of(state, p),
        sitting: Sitting::of(state, p),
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
        huddled: p.huddles(),
        bathes: None,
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
/// A root of burdock, or a length of the rootstock of reedmace.
const ROOT_KG: f32 = 0.23;
/// Three hazelnuts, which mostly grow two to four together.
const CLUSTER_KG: f32 = 0.0072;
/// Loose sticks carried to the stack at once.
const TRIP: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
enum What {
    /// Something that is carried in out of the rain, taken up and put down.
    Fetched,
    PutInside,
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
    key: (i64, i64, Vec<PlantShare>),
    steps: Vec<Step>,
}

/// How someone is shown at their task.
#[derive(Debug, Clone, Default)]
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
    /// What is off the trees someone is peeling.
    pub bare: BTreeMap<usize, Bare>,
    /// Kcal off each bush by now, in the hands of those picking there.
    picked: BTreeMap<usize, i32>,
    /// Who is at which bush, in turn.
    pickers: Vec<(usize, usize)>,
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
        self.picked.clear();
        self.pickers.clear();
        let goods = std::mem::take(&mut self.goods);
        let covers = std::mem::take(&mut self.covers);
        let fibre = std::mem::take(&mut self.fibre);
        let bare = std::mem::take(&mut self.bare);
        if pace < MIDWAY_PACE {
            self.plans.retain(|id, plan| {
                let is = |p: &PersonSnap| {
                    p.id == *id
                        && p.work
                            .as_ref()
                            .is_some_and(|w| (w.start, w.end) == (plan.key.0, plan.key.1))
                };
                snap.persons.iter().any(is)
            });
            for p in &snap.persons {
                if let Some(work) = &p.work {
                    let doing = self.show(world, snap, camps, p, work, (minute, pace));
                    let shown = if pace <= FAITHFUL_PACE {
                        doing
                    } else {
                        Doing {
                            stand: None,
                            beat: None,
                            trunk: None,
                            with: Carrying {
                                throwing: None,
                                peel: None,
                                ..doing.with
                            },
                            ..doing
                        }
                    };
                    self.doing.insert(p.id, shown);
                }
            }
            if pace <= FAITHFUL_PACE {
                self.reach_for_fruit(world, snap);
            }
        }
        // Trees being peeled are drawn afresh in every picture.
        goods != self.goods
            || covers != self.covers
            || fibre != self.fibre
            || !bare.keys().eq(self.bare.keys())
    }

    fn show(
        &mut self,
        world: &StaticWorld,
        snap: &LiveSnapshot,
        camps: &Camps,
        p: &PersonSnap,
        work: &Work,
        (minute, pace): (f64, f32),
    ) -> Doing {
        let long = (work.end - work.start).max(1) as f64;
        let share = ((minute - work.start as f64) / long).clamp(0.0, 1.0);
        let mut doing = Doing {
            with: p.carrying.clone(),
            plant: p.plant,
            ..Doing::default()
        };
        match p.task {
            Some(TaskKind::Gather | TaskKind::Tidy) => {
                // Somebody else may take some of what they were going for.
                let key = (work.start, work.end, work.takes.clone());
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
            Some(TaskKind::Strip) => self.cut_fibre(world, snap, p, share, &mut doing),
            Some(TaskKind::Build) => {
                if let Some(grip) = camps.builds_at(p) {
                    doing.with.works_at = Some(Reach::of(&grip, p.height_cm as f32 / 170.0));
                    doing.stand = Some((grip.stand, grip.face));
                }
            }
            Some(TaskKind::Shape) => {
                let [before, a_minute] = work.made;
                let made = before + a_minute * (minute - work.start as f64) as f32;
                // One after the other, in a task that makes several.
                doing.with.craft = work.craft;
                doing.with.made = if made > 1.0 {
                    made.fract()
                } else {
                    made.max(0.0)
                };
            }
            Some(TaskKind::Twist) => {
                doing.with.twisted_m = work.kg * share as f32;
                if let Some(goods) = self.goods_of(snap, p.id) {
                    // It is made of the strips and fibre lying there.
                    goods.tied_m = (goods.tied_m - doing.with.twisted_m).max(0.0).ceil();
                }
            }
            Some(TaskKind::Leaves) if work.bracken => {
                self.pull(world, p, work, share as f32, &mut doing);
            }
            Some(TaskKind::Leaves) => self.strip(world, work, share as f32, &mut doing),
            Some(TaskKind::Pick | TaskKind::Nuts | TaskKind::Store) => {
                self.pick(world, p, work, minute, &mut doing);
            }
            Some(TaskKind::Fish) => {
                let landed = work.catches.iter().filter(|(at, _)| *at as f64 <= minute);
                doing.with.strung.extend(landed.map(|&(_, fish)| fish));
                let mut thrusts = work.catches.iter();
                doing.with.thrust =
                    thrusts.find_map(|(at, _)| thrust_at(minute - *at as f64, pace));
            }
            Some(TaskKind::Lay) => self.lay(snap, camps, p, work, share as f32, &mut doing),
            Some(TaskKind::Hang) => self.hang(snap, camps, p, work, share as f32, &mut doing),
            _ => {}
        }
        doing
    }

    /// Berries come off a few at a time and nuts by the cluster, one bush after another. What is in
    /// the hands is gone from the bushes.
    fn pick(
        &mut self,
        world: &StaticWorld,
        p: &PersonSnap,
        work: &Work,
        minute: f64,
        doing: &mut Doing,
    ) {
        let all: i32 = work.takes.iter().map(|s| s.takes).sum();
        let hours = (minute - work.start as f64) / 60.0;
        // Whoever still cracks what they ate has picked nothing yet.
        let got = (f64::from(work.ahead) + f64::from(work.per_hour) * hours.max(0.0)).max(0.0);
        let kind = |t: &PlantShare| world.plants.get(t.plant).map(|p| p.kind);
        let of = work.takes.first().and_then(kind);
        let heavy = |kg: f32| f64::from((kg * work.kcal_per_kg).round());
        // A kcal of berries is what a hand closes round once. A root takes many a push of the stick.
        let (hands, at_once) = match of {
            Some(PlantKind::Berry) => (Some(2.0), 1.0),
            Some(PlantKind::Burdock | PlantKind::Reedmace) => (None, heavy(ROOT_KG)),
            _ => (Some(1.0), heavy(CLUSTER_KG)),
        };
        doing.beat = hands.map(|hands| ((got / at_once / hands) as f32, false));
        let mut left = match got >= f64::from(all) {
            true => all,
            false => ((got / at_once).floor() * at_once) as i32,
        };
        let kg = left as f32 / work.kcal_per_kg.max(1.0);
        match of {
            Some(PlantKind::Berry) => doing.with.berries_kg += kg,
            Some(PlantKind::Burdock | PlantKind::Reedmace) if left == 0 => {}
            Some(PlantKind::Burdock | PlantKind::Reedmace) => {
                doing.with.strung.extend(Piece::cut(Flesh::Root, kg));
            }
            _ => doing.with.nuts_kg += kg,
        }
        for take in &work.takes {
            let done = left.min(take.takes);
            left -= done;
            doing.plant = Some(take.plant);
            if done > 0 {
                let gone = self.picked.entry(take.plant).or_default();
                *gone += done;
                let state = stock(take.holds - *gone, work.full);
                self.plants.insert(take.plant, state);
            }
            if done < take.takes {
                break;
            }
        }
        self.pickers.extend(doing.plant.map(|plant| (p.id, plant)));
    }

    /// Puts everyone picking beside the fruit they take next, which is still on the bush. Others at
    /// the same bush are further round it.
    fn reach_for_fruit(&mut self, world: &StaticWorld, snap: &LiveSnapshot) {
        let mut there: BTreeMap<usize, usize> = BTreeMap::new();
        for &(id, at) in &self.pickers {
            let (Some(plant), Some(person)) = (
                world.plants.get(at),
                snap.persons.iter().find(|p| p.id == id),
            ) else {
                continue;
            };
            let PlantState::Stock(percent) = *self.plants.get(&at).unwrap_or(&plant.state) else {
                continue;
            };
            let others = there.entry(at).or_default();
            let next = |of| flora::fruit_left(percent, of).saturating_sub(1 + *others * 3);
            let (fruit, reach) = match plant.kind {
                PlantKind::Berry => (flora::berry(next(flora::BERRIES)), BERRY_M),
                PlantKind::Burdock => (wild::burdock(next(wild::BURDOCKS)), BERRY_M),
                PlantKind::Reedmace => (wild::reeds(next(wild::REEDS)), BERRY_M),
                PlantKind::Acorns => (wild::acorns(next(wild::ACORNS)), BERRY_M),
                PlantKind::Mushrooms => (wild::cap(next(wild::CAPS)), BERRY_M),
                _ => (flora::nut(next(flora::NUTS)), NUT_M),
            };
            *others += 1;
            let tall = person.height_cm as f32 / 170.0;
            let foot = plan(plant.pos);
            let hangs = on_plan(plant, Vec2::new(fruit.x, fruit.z));
            let out = (hangs - foot).normalize_or(Vec2::Y);
            let doing = self.doing.get_mut(&id).expect("shown");
            doing.stand = Some((hangs + out * reach * tall, -out));
            doing.trunk = Some(foot);
            doing.with.fruit_up = Some(fruit.y * plant.size / tall);
        }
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
        if p.brings_in {
            // From where it lies to the open side of their roof, and back.
            let of = p.household;
            let lying = [Item::Store(of), Item::Loose(of), Item::Skins(p.id)];
            let lying: Vec<_> = lying.iter().filter_map(|&i| camps.place(i)).collect();
            if let (Some(roof), false) = (camps.roof(p), lying.is_empty()) {
                for trip in 0..(work.kg as usize).div_ceil(TRIP).clamp(1, 6) {
                    let plot = lying[trip % lying.len()];
                    let foot = plot.at(0.0, -plot.half.y - 0.3);
                    add(What::Fetched, HEAP_S, foot, plot.way, None);
                    add(
                        What::PutInside,
                        DOWN_S,
                        roof.0 + roof.1 * 1.1,
                        -roof.1,
                        None,
                    );
                }
            }
        } else if p.task == Some(TaskKind::Tidy) {
            let mut left = work.kg as usize;
            let home = camps.home(p.id);
            // The stock of their household comes first.
            let (own, others): (Vec<_>, Vec<_>) =
                snap.persons.iter().partition(|o| o.id == p.household);
            for owner in own.into_iter().chain(others) {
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
                // What went in is there when they are done.
                What::Fetched | What::PutInside => {}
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
            let down = matches!(step.what, What::Stack(..) | What::PutInside);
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
        p: &PersonSnap,
        share: f64,
        doing: &mut Doing,
    ) {
        let takes = p.work.as_ref().map_or(&[][..], |w| &w.takes);
        let all: i32 = takes.iter().map(|s| s.takes).sum();
        let mut left = f64::from(all) * share;
        for take in takes {
            let Some(plant) = world.plants.get(take.plant) else {
                continue;
            };
            let cm = left.min(f64::from(take.takes)) as f32;
            left -= f64::from(cm);
            let done = cm as i32;
            let had = snap.fibre.taken.get(&take.plant).copied().unwrap_or(0);
            doing.plant = Some(take.plant);
            if plant.kind == PlantKind::Tree {
                let bare = Bare {
                    cm: had as f32 + cm,
                    end: (had + take.takes) as f32,
                };
                self.bare.insert(take.plant, bare);
                let trunk = Trunk::of(take.plant, plant);
                let (k, off) = bare.now();
                let tall = p.height_cm as f32 * 0.01;
                let stand = trunk.stand(k, tall);
                let mut ground = Ground::new(&world.nav.mesh, world.half_cm);
                let tear = trunk.tear(k, bare.long(k));
                let (n, f) = pull(off);
                // What is off this strip is in their hands.
                doing.with.tied_m += (cm - off).max(0.0) * 0.01;
                doing.with.peeled_m = bare.long(k).max(0.01);
                doing.with.peel = Some(Peel {
                    tear,
                    up: (tear.y - ground.height(stand.0.x, stand.0.y)) * 1.70 / tall,
                    pull: n,
                    through: f,
                });
                doing.stand = Some(stand);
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

    /// Bracken is pulled stool by stool, here and there in a clump.
    fn pull(
        &mut self,
        world: &StaticWorld,
        p: &PersonSnap,
        work: &Work,
        share: f32,
        doing: &mut Doing,
    ) {
        let all: i32 = work.takes.iter().map(|s| s.takes).sum();
        let mut left = all as f32 * share;
        let had = doing.with.leaves_kg;
        doing.with.bracken = (had * doing.with.bracken + left) / (had + left).max(0.01);
        doing.with.leaves_kg += left;
        doing.with.pulls_bracken = true;
        for take in &work.takes {
            let done = left.min(take.takes as f32);
            left -= done;
            let Some(clump) = world.plants.get(take.plant) else {
                continue;
            };
            let full = work.full.max(1) as f32;
            let now = (take.holds as f32 - done) / full;
            if done > 0.0 {
                let state = stock((now * 1_000.0) as i32, 1_000);
                self.plants.insert(take.plant, state);
            }
            doing.plant = Some(take.plant);
            let percent = (now * 100.0).clamp(0.0, 100.0) as u8;
            let next = flora::fruit_left(percent, wild::STOOLS).saturating_sub(1);
            let stool = wild::stool(next);
            let at = on_plan(clump, Vec2::new(stool.x, stool.z));
            let out = (at - plan(clump.pos)).normalize_or(Vec2::Y);
            doing.stand = Some((at + out * 0.52 * p.height_cm as f32 / 170.0, -out));
            if done < take.takes as f32 {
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
        p: &PersonSnap,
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
                        let full = work.full_bed.max(1) as f32;
                        let had = goods.bed_kg as f32;
                        // In a full bed they take the place of wet ones.
                        let has = (had + done).min(full.max(had));
                        let ferns = had * goods.bed_bracken + done * doing.with.bracken;
                        goods.bed_bracken = (ferns / (had + done).max(0.01)).clamp(0.0, 1.0);
                        let water = had * goods.wet_bed - (had + done - has);
                        goods.wet_bed = (water / has.max(1.0)).clamp(0.0, 1.0);
                        goods.bed_share = has / full;
                        goods.bed_kg = has.ceil() as i32;
                    }
                    let bed = sleeper.and_then(|p| camps.bed(p));
                    doing.stand = bed.map(|b| (b.at(0.0, b.half.y + 0.30), -b.way));
                }
                LeafPlace::Hut(hut) => {
                    if let Some(h) = snap.huts.get(hut) {
                        let more = done / h.cover_kg.max(1) as f32;
                        self.covers.insert(hut, h.covered + more);
                    }
                    doing.stand = camps.cover_spot(hut, p.id);
                }
            }
            if left < 0.0 {
                break;
            }
        }
    }

    /// Each fish or piece of meat is opened on the ground, then hung in the next free place. A heavy one
    /// takes longer than a light one.
    fn hang(
        &mut self,
        snap: &LiveSnapshot,
        camps: &Camps,
        p: &PersonSnap,
        work: &Work,
        share: f32,
        doing: &mut Doing,
    ) {
        let all: f32 = work.hangs.iter().map(|piece| piece.kg).sum();
        let mut left = share * all;
        let mut i = 0;
        while i + 1 < work.hangs.len() && left >= work.hangs[i].kg {
            left -= work.hangs[i].kg;
            i += 1;
        }
        let Some(&piece) = work.hangs.get(i) else {
            return;
        };
        // Hanging it up is the last third, and it stays there from here on.
        const UP: f32 = 0.66;
        const LEFT: f32 = UP + (1.0 - UP) * 0.70;
        let c = (left / piece.kg).min(0.999);
        doing.beat = Some(if c < UP {
            (c / UP * 9.0, true)
        } else {
            ((c - UP) / (1.0 - UP), false)
        });
        doing.with.hangs = Some(piece);
        let hung = i + usize::from(c >= LEFT);
        let in_hand = usize::from((0.20..0.70).contains(&((c - UP) / (1.0 - UP))));
        for piece in &work.hangs[..hung + in_hand] {
            take_off(&mut doing.with, *piece);
        }
        let Some(goods) = self.goods_of(snap, p.household) else {
            return;
        };
        let there = goods.hanging.iter().map(|h| h.piece);
        let spots = hung_at(there.chain(work.hangs[..=i].iter().copied()), goods.racks);
        let spot = spots[spots.len() - 1];
        let fresh = |&piece: &Piece| Hung { piece, dry: 0.0 };
        goods.hanging.extend(work.hangs[..hung].iter().map(fresh));
        doing.stand = camps.place(Item::Rack(p.household, spot.rack)).map(|plot| {
            // From the side away from the fire.
            let fire = camps.home(p.id).map_or(plot.mid, |h| h.fire);
            let out = if plot.way.dot(plot.mid - fire) < 0.0 {
                -1.0
            } else {
                1.0
            };
            (plot.at(spot.at.x, out * 0.62), -plot.way * out)
        });
    }
}

/// Takes as much as `piece` weighs off what they carry, of the same kind and from the first on.
fn take_off(with: &mut Carrying, piece: Piece) {
    if piece.flesh == Flesh::Venison {
        with.venison_kg = (with.venison_kg - piece.kg).max(0.0);
        return;
    }
    let mut left = piece.kg;
    let strung = &mut with.strung;
    for there in strung.iter_mut().filter(|p| p.flesh == piece.flesh) {
        let kg = there.kg.min(left);
        there.kg -= kg;
        left -= kg;
    }
    strung.retain(|p| p.kg > 0.001);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::LANDS_AT;
    use crate::plants::PlantsSeen;
    use crate::settings::RunSettings;
    use crate::snapshot::{HistoryCache, extract_live_snapshot, extract_static_world, take_bed};
    use std::collections::BTreeSet;
    use std::sync::{Arc, OnceLock};
    use valley_core::engine::{
        ValleyWorkspace, advance_valley_with_cache, create_valley_with_shore,
    };
    use valley_core::terrain::Terrain;
    use valley_core::units::Minute;

    /// Two days in a small valley, seen just before each minute is over.
    fn watch(see: impl FnMut(&mut Works, &StaticWorld, &Camps, &LiveSnapshot, &LiveSnapshot)) {
        watch_from(0, see);
    }

    /// The same after so many days.
    fn watch_from(
        days: i64,
        see: impl FnMut(&mut Works, &StaticWorld, &Camps, &LiveSnapshot, &LiveSnapshot),
    ) {
        let (mut state, bed) = small_valley();
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(days * 1_440), &mut workspace);
        watch_on((state, bed), see);
    }

    /// The valley, and the bed of its lakes.
    fn small_valley() -> (ValleyState, Terrain) {
        let settings = RunSettings {
            world_km: 2,
            founders: 12,
            ..RunSettings::default()
        };
        let cfg = settings.to_valley_config().expect("valid").skilled();
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        (state, bed)
    }

    /// Two days of a valley from now on.
    fn watch_on(
        (mut state, bed): (ValleyState, Terrain),
        mut see: impl FnMut(&mut Works, &StaticWorld, &Camps, &LiveSnapshot, &LiveSnapshot),
    ) {
        let half_cm = state.config.valley_size_cm.0 as f32 * 0.5;
        let from = state.minute.0;
        let mut workspace = ValleyWorkspace::for_valley(&state);
        let mut world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut before = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        let (mut works, mut camps) = (Works::default(), Camps::default());
        for minute in from + 1..=from + 2 * 1_440 {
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
        // Those who had company at it, now or earlier.
        let mut crossed: BTreeSet<(usize, i64)> = BTreeSet::new();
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
                if before.persons.iter().any(|o| same(&o)) {
                    crossed.insert((p.id, work.start));
                }
                let settled = after.persons.iter().find(|o| o.id == p.id);
                let (Some(settled), true) = (settled, work.end == end) else {
                    continue;
                };
                if crossed.contains(&(p.id, work.start)) {
                    continue;
                }
                let shown = &works.of(p.id).expect("shown").with;
                let what = format!("{task:?} of {} at {end}", p.id);
                match task {
                    TaskKind::Gather => {
                        assert_eq!(shown.sticks, settled.carrying.sticks, "{what}");
                        assert_eq!(shown.stone, settled.carrying.stone, "{what}");
                    }
                    TaskKind::Lay => {
                        // What lies there more than before. What then finds no room is let go.
                        let cover = |s: &LiveSnapshot, hut: usize| {
                            s.huts[hut].covered * s.huts[hut].cover_kg as f32
                        };
                        let bed = |s: &LiveSnapshot, id: usize| {
                            let who = s.persons.iter().find(|o| o.id == id);
                            who.map_or(0.0, |o| o.goods.bed_kg as f32)
                        };
                        let laid: f32 = (work.lays.iter())
                            .map(|&(at, kg)| match at {
                                LeafPlace::Bed(id) => {
                                    // Wet ones are thrown out for those that find no room.
                                    let had = bed(before, id);
                                    let thrown = had + kg as f32 - work.full_bed as f32;
                                    bed(after, id) - had + thrown.max(0.0)
                                }
                                LeafPlace::Hut(hut) => cover(after, hut) - cover(before, hut),
                            })
                            .sum();
                        let off = p.carrying.leaves_kg - laid - shown.leaves_kg;
                        assert!(laid > 0.0 && off.abs() < 0.3, "{what}: {off} kg");
                    }
                    TaskKind::Leaves => {
                        let off = shown.leaves_kg - settled.carrying.leaves_kg;
                        assert!(off.abs() < 0.3, "{what}: {off} kg");
                    }
                    TaskKind::Tidy if !p.brings_in => {
                        assert_eq!(shown.sticks, p.carrying.sticks, "{what}");
                        let goods = |s: &LiveSnapshot| {
                            let keeper = s.persons.iter().find(|o| o.id == p.household);
                            let goods = &keeper.expect("the keeper").goods;
                            (goods.stacked_kg, goods.stacked_kg + goods.loose_kg)
                        };
                        // Stacking keeps all the wood. Otherwise a fire took some that minute too.
                        if goods(after).1 < goods(before).1 {
                            continue;
                        }
                        let of = |s: &LiveSnapshot| goods(s).0;
                        let now = works.goods.get(&p.household).map(|g| g.stacked_kg);
                        assert_eq!(now.unwrap_or(of(before)), of(after), "{what}");
                    }
                    TaskKind::Pick | TaskKind::Nuts => {
                        let kg = |c: &Carrying| c.food_kg() + roots_kg(c);
                        let off = kg(shown) - kg(&settled.carrying);
                        // The hungry eat all of it as they stop.
                        let ate = off > 0.0 && settled.carrying.food_kg() == 0.0;
                        assert!(ate || off.abs() < 0.3, "{what}: {off} kg");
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
                // What one leaves of a tree before this one, the other takes of this one.
                let shares = |a: &PersonSnap, b: &PersonSnap| {
                    let of = |p: &PersonSnap| p.work.iter().flat_map(|w| w.takes.clone()).collect();
                    let (a, b): (Vec<PlantShare>, Vec<PlantShare>) = (of(a), of(b));
                    a.iter().any(|t| b.iter().any(|u| u.plant == t.plant))
                };
                let mut there = before.persons.iter().filter(at_it);
                if let (Some(p), None) = (there.next(), there.next())
                    && ending(p)
                    && !(before.persons.iter()).any(|o| o.id != p.id && shares(o, p))
                {
                    let now = after.plant_changes.iter().find(|c| c.0 as usize == *i);
                    let (PlantState::Stock(shown) | PlantState::Picked(shown)) = *state else {
                        continue;
                    };
                    let settled = match now.map(|c| c.1) {
                        Some(PlantState::Stock(n) | PlantState::Picked(n)) => n,
                        _ => continue,
                    };
                    // A root comes out whole or not at all.
                    let root = 100.0 * ROOT_KG * p.work.as_ref().map_or(0.0, |w| w.kcal_per_kg);
                    let full = p.work.as_ref().map_or(1, |w| w.full).max(1) as f32;
                    let least = match world.plants.get(*i).map(|p| p.kind) {
                        Some(PlantKind::Burdock | PlantKind::Reedmace) => (root / full) as u8 + 2,
                        _ => 2,
                    };
                    assert!(
                        shown.abs_diff(settled) <= least,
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

    /// The small valley before each way of getting food, whatever days it falls on: for each task
    /// and what it is done at, the two days of the first two years with most of it.
    fn ripe() -> impl Iterator<Item = (ValleyState, Terrain)> {
        static RIPE: OnceLock<(Vec<ValleyState>, Terrain)> = OnceLock::new();
        let (starts, bed) = RIPE.get_or_init(|| {
            let (mut state, bed) = small_valley();
            let mut workspace = ValleyWorkspace::for_valley(&state);
            let mut most: BTreeMap<String, (usize, Arc<ValleyState>)> = BTreeMap::new();
            for _ in 0..state.config.days_per_year {
                let start = Arc::new(state.clone());
                let mut seen: BTreeMap<String, usize> = BTreeMap::new();
                for _ in 0..2 * 144 {
                    let next = Minute(state.minute.0 + 10);
                    advance_valley_with_cache(&mut state, next, &mut workspace);
                    for task in state.foragers.iter().filter_map(|p| p.task.as_ref()) {
                        // Fish are not at a place of the land.
                        let at = match task.place_id {
                            Some(id) if picks(Some(task.kind)) => {
                                format!("{:?}", state.layout.places.kind[id])
                            }
                            _ if task.kind == TaskKind::Fish => "water".to_string(),
                            _ => continue,
                        };
                        *seen.entry(format!("{:?} at {at}", task.kind)).or_default() += 1;
                    }
                }
                for (what, n) in seen {
                    if most.get(&what).is_none_or(|best| n > best.0) {
                        most.insert(what, (n, Arc::clone(&start)));
                    }
                }
            }
            for (what, (n, start)) in &most {
                println!("{what}: {n} from day {}", start.minute.0 / 1_440);
            }
            let starts: BTreeMap<i64, &ValleyState> =
                most.values().map(|(_, s)| (s.minute.0, &**s)).collect();
            (starts.into_values().cloned().collect(), bed)
        });
        starts.iter().map(|start| (start.clone(), bed.clone()))
    }

    #[test]
    fn hands_fill_as_the_engine_says_minute_by_minute() {
        let mut checked: BTreeMap<String, usize> = BTreeMap::new();
        for start in ripe() {
            watch_on(start, |works, world, camps, before, after| {
                let end = after.minute;
                works.update(world, before, camps, end as f64, 1.0);
                let early = before.persons.iter().filter_map(|p| {
                    let work = p.work.as_ref()?;
                    let doing = works.of(p.id)?;
                    let of = doing
                        .plant
                        .and_then(|i| world.plants.get(i))
                        .map(|p| p.kind);
                    let digs = matches!(of, Some(PlantKind::Burdock | PlantKind::Reedmace));
                    let least = if digs { ROOT_KG + 0.001 } else { 0.0076 };
                    Some((p.id, (p.task?, work.start, doing.with.clone(), least)))
                });
                let early: BTreeMap<usize, _> = early.collect();
                works.update(world, after, camps, end as f64, 1.0);
                for p in &after.persons {
                    let Some((task, start, shown, least)) = early.get(&p.id) else {
                        continue;
                    };
                    // Those still at it have in hand what this minute's state says, those who
                    // stopped what the engine gave them.
                    let now = match &p.work {
                        Some(work) if work.start == *start => &works.of(p.id).expect("shown").with,
                        _ => &p.carrying,
                    };
                    let stopped = p.work.as_ref().is_none_or(|w| w.start != *start);
                    let what = format!("{task:?} of {} at {end}", p.id);
                    match task {
                        TaskKind::Pick | TaskKind::Nuts | TaskKind::Store => {
                            // A cluster of nuts may be only half off, and a root half dug.
                            let kg = |c: &Carrying| c.food_kg() + roots_kg(c);
                            let off = kg(shown) - kg(now);
                            // The hungry eat from their hands as they stop.
                            let ate = stopped && off > 0.0;
                            assert!(ate || off.abs() < *least, "{what}: {off} kg");
                            if off.abs() >= *least {
                                continue;
                            }
                        }
                        TaskKind::Fish => {
                            // Someone may be handed it, or cook it, as soon as they stop.
                            let kg = |c: &Carrying| c.strung.iter().map(|f| f.kg).sum::<f32>();
                            let gave = stopped && kg(shown) > kg(now) + 0.001;
                            let same = |(a, b): (&Piece, &Piece)| (a.kg - b.kg).abs() < 0.001;
                            let same = shown.strung.len() == now.strung.len()
                                && shown.strung.iter().zip(&now.strung).all(same);
                            assert!(gave || same, "{what}: {shown:?} {now:?}");
                            if gave {
                                continue;
                            }
                        }
                        _ => continue,
                    }
                    *checked.entry(format!("{task:?}")).or_default() += 1;
                }
            });
        }
        println!("{checked:?}");
        for what in ["Pick", "Nuts", "Store", "Fish"] {
            assert!(checked.get(what).is_some_and(|&n| n > 50), "{checked:?}");
        }
    }

    #[test]
    fn what_is_in_the_hands_is_gone_from_the_bushes() {
        let mut shared = 0;
        let mut checked = 0;
        for start in ripe() {
            watch_on(start, |works, world, camps, before, _| {
                let now = before.minute as f64 + 0.37;
                works.update(world, before, camps, now, 1.0);
                let (mut held, mut holds) = (0.0, BTreeMap::new());
                let mut at_it = 0;
                for p in &before.persons {
                    let (Some(work), true) = (&p.work, picks(p.task)) else {
                        continue;
                    };
                    at_it += 1;
                    let with = &works.of(p.id).expect("shown").with;
                    let kg = |c: &Carrying| c.food_kg() + roots_kg(c);
                    held += (kg(with) - kg(&p.carrying)) * work.kcal_per_kg;
                    for take in &work.takes {
                        holds.insert(take.plant, (take.holds, work.full));
                    }
                }
                let off: i32 = works.picked.values().sum();
                assert!((held - off as f32).abs() < 1.0, "{held} in hand, {off} off");
                for (plant, held) in &works.picked {
                    let (holds, full) = holds[plant];
                    assert!(*held <= holds, "{held} off a bush with {holds}");
                    assert_eq!(works.plants[plant], stock(holds - held, full));
                    checked += 1;
                }
                shared += usize::from(at_it > works.picked.len() && off > 0);
            });
        }
        println!("{checked} bushes, {shared} times shared");
        assert!(checked > 500 && shared > 0, "{checked} {shared}");
    }

    #[test]
    fn whoever_still_cracks_what_they_ate_has_picked_nothing() {
        let mut checked = 0;
        watch_from(20, |_, world, _, before, _| {
            for p in before.persons.iter().filter(|p| picks(p.task)) {
                let Some(mut work) = p.work.clone() else {
                    continue;
                };
                // It takes them until the next minute.
                work.ahead = -work.per_hour * (before.minute + 1 - work.start) as f32 / 60.0;
                let mut works = Works::default();
                let mut doing = Doing {
                    with: p.carrying.clone(),
                    ..Doing::default()
                };
                works.pick(world, p, &work, before.minute as f64 + 0.37, &mut doing);
                let kg = |c: &Carrying| c.food_kg() + roots_kg(c);
                assert_eq!(kg(&doing.with), kg(&p.carrying), "{}", p.id);
                assert!(works.picked.is_empty(), "{:?}", works.picked);
                checked += 1;
            }
        });
        assert!(checked > 50, "{checked}");
    }

    #[test]
    fn hands_go_to_fruit_that_is_there() {
        let mut checked: BTreeMap<String, usize> = BTreeMap::new();
        for start in ripe() {
            watch_on(start, |works, world, camps, before, _| {
                let now = before.minute as f64 + 0.61;
                works.update(world, before, camps, now, 1.0);
                let at_it = |p: &&PersonSnap| picks(p.task) && p.work.is_some();
                for p in before.persons.iter().filter(at_it) {
                    let doing = works.of(p.id).expect("shown");
                    let plant = world.plants.get(doing.plant.expect("a bush")).expect("it");
                    let state = works.plants.get(&doing.plant.expect("a bush"));
                    let PlantState::Stock(left) = *state.unwrap_or(&plant.state) else {
                        panic!("a bush has a stock");
                    };
                    let (all, reach): (Vec<Vec3>, f32) = match plant.kind {
                        PlantKind::Burdock => {
                            ((0..wild::BURDOCKS).map(wild::burdock).collect(), BERRY_M)
                        }
                        PlantKind::Reedmace => {
                            ((0..wild::REEDS).map(wild::reeds).collect(), BERRY_M)
                        }
                        PlantKind::Acorns => {
                            ((0..wild::ACORNS).map(wild::acorns).collect(), BERRY_M)
                        }
                        PlantKind::Mushrooms => ((0..wild::CAPS).map(wild::cap).collect(), BERRY_M),
                        PlantKind::Berry => {
                            ((0..flora::BERRIES).map(flora::berry).collect(), BERRY_M)
                        }
                        _ => ((0..flora::NUTS).map(flora::nut).collect(), NUT_M),
                    };
                    let tall = p.height_cm as f32 / 170.0;
                    let (at, face) = doing.stand.expect("beside it");
                    let hand = at + face * reach * tall;
                    let up = doing.with.fruit_up.expect("known") * tall;
                    let near = (all[..flora::fruit_left(left, all.len()).max(1)].iter())
                        .map(|f| {
                            let off = on_plan(plant, Vec2::new(f.x, f.z)).distance(hand);
                            off.max((f.y * plant.size - up).abs())
                        })
                        .fold(f32::INFINITY, f32::min);
                    assert!(near < 0.01, "{near} m from any fruit left");
                    *checked.entry(format!("{:?}", plant.kind)).or_default() += 1;
                }
            });
        }
        for what in ["Berry", "Hazel", "Reedmace"] {
            assert!(checked.get(what).is_some_and(|&n| n > 50), "{checked:?}");
        }
    }

    #[test]
    fn a_thrust_goes_with_every_fish() {
        let mut landed = 0;
        watch(|works, world, camps, before, _| {
            for part in 0..60 {
                let now = before.minute as f64 + f64::from(part) / 60.0;
                works.update(world, before, camps, now, 1.0);
                for p in &before.persons {
                    let Some(work) = p.work.as_ref().filter(|_| p.task == Some(TaskKind::Fish))
                    else {
                        continue;
                    };
                    let shown = &works.of(p.id).expect("shown").with;
                    let by_now = work.catches.iter().filter(|(at, _)| *at as f64 <= now);
                    let fish: Vec<Piece> = by_now.map(|&(_, fish)| fish).collect();
                    let had = p.carrying.strung.len();
                    assert_eq!(shown.strung[..had], p.carrying.strung);
                    assert_eq!(shown.strung[had..], fish);
                    let near = (work.catches.iter())
                        .map(|(at, _)| (*at as f64 - now).abs() * 60.0)
                        .fold(f64::INFINITY, f64::min);
                    if near < 0.1 {
                        let thrust = shown.thrust.expect("a thrust");
                        assert!((thrust - LANDS_AT).abs() < 0.1, "{thrust}");
                        landed += 1;
                    }
                    assert!(near < 2.0 || shown.thrust.is_none(), "{near} s from a fish");
                }
            }
        });
        assert!(landed > 5, "{landed} fish");
    }

    fn roots_kg(with: &Carrying) -> f32 {
        let roots = with.strung.iter().filter(|p| p.flesh == Flesh::Root);
        roots.map(|p| p.kg).sum()
    }

    fn picks(task: Option<TaskKind>) -> bool {
        matches!(
            task,
            Some(TaskKind::Pick | TaskKind::Nuts | TaskKind::Store)
        )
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
                    .filter(|p| p.task == Some(TaskKind::Gather) && p.work.is_some())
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
