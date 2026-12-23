//! What people have at their hearths, and where each thing of a camp stands.
//!
//! The engine gives one point per hearth and per campfire. This finds a place round them for
//! everyone's bed, store, loose firewood and racks, on dry ground, clear of trees and of each other. A
//! place once taken is kept for as long as its owner stays at that hearth.

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use valley_core::cooking::{Structure, by_hand_per_hour};
use valley_core::engine::{Forager, ValleyState};
use valley_core::food::{FoodKind, kcal_per_kg_of};
use valley_core::kin::{can_walk, parents_at_hearth};
use valley_core::mesh::{GROUND_AREA, triangle_at};
use valley_core::tasks::{ActionReason, TaskKind};
use valley_core::tidy::loose_wood;

use crate::goods::RAW_AT;
use crate::plants::{PlantKind, PlantState, log_points};
use crate::season::visual_hash01;
use crate::shelter::{PLACE_M, Shape};
use crate::snapshot::{LiveSnapshot, PersonSnap, StaticWorld};

/// Fish or hare someone is cooking.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cooking {
    pub on_spit: bool,
    pub kg: f32,
    pub hare: bool,
}

/// Food on a rack that was hung up together.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hung {
    /// What it weighed fresh.
    pub kg: f32,
    /// From 0 to 1.
    pub dry: f32,
    pub hare: bool,
}

/// Hare skins somebody has at home, by what has been done to them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SkinPiles {
    pub fresh: usize,
    pub drying: usize,
    pub stiff: usize,
    pub soft: usize,
}

const FOOD_KINDS: usize = FoodKind::ALL.len();

/// What one person has at their hearth.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Goods {
    /// Food put by, by [`FoodKind::index`].
    pub food_kg: [f32; FOOD_KINDS],
    pub floor: bool,
    pub stacked_kg: i32,
    pub loose_kg: i32,
    pub racks: i32,
    pub hanging: Vec<Hung>,
    pub skins: SkinPiles,
    pub bed_kg: i32,
    /// Their bed against a full one.
    pub bed_share: f32,
    /// What they are putting up, and how much of the work is done.
    pub building: Option<(Structure, f32)>,
    /// Spits of someone of no camp.
    pub spits: i32,
    /// The fire of someone of no camp burns.
    pub fire_lit: bool,
    pub axes: i32,
    pub stones: i32,
    pub logs: i32,
    /// Flakes, bark strip, fibre and cord in metres, and a bark tray, while their owner is there.
    pub flakes: i32,
    pub tied_m: f32,
    pub tray: bool,
    pub cooking: Option<Cooking>,
    /// The parent whose bed someone too small to walk shares.
    pub in_bed_of: Option<usize>,
}

impl Goods {
    pub fn of(state: &ValleyState, p: &Forager) -> Self {
        let config = &state.config;
        let minute = state.minute;
        let kg =
            |food: FoodKind, kcal: i64| kcal as f32 / kcal_per_kg_of(config, food).0.max(1) as f32;
        let mut food_kg = [0.0; FOOD_KINDS];
        for lot in &p.store {
            food_kg[lot.food.index()] += kg(lot.food, i64::from(lot.kcal.0));
        }
        let kept = p.larder.at == p.hearth;
        // As `dry_enough` in the engine's drying.rs.
        let dry = 24
            * i64::from(config.dry_days_warm)
            * i64::from(config.dry_days_cold)
            * i64::from(config.dry_days_fire);
        let hanging = p.larder.hanging.iter().filter(|_| kept).map(|h| {
            let dried = h.dried as f32 / dry.max(1) as f32;
            Hung {
                kg: kg(h.food, i64::from(h.kcal.0)),
                dry: dried.min(1.0),
                hare: h.food == FoodKind::Hare,
            }
        });
        let raw = |food: FoodKind| {
            let lots = p.carried.iter().filter(|lot| lot.food == food);
            lots.map(|lot| i64::from(lot.kcal.0)).sum::<i64>()
        };
        let (raw_fish, raw_hare) = (raw(FoodKind::Fish), raw(FoodKind::Hare));
        let doing = |kind: TaskKind| p.task.as_ref().filter(|t| t.kind == kind);
        let building = p.building.filter(|b| b.at == p.hearth).map(|b| {
            let now = doing(TaskKind::Build).map_or(0, |t| (minute.0 - t.start_minute.0).max(0));
            let share = (b.worked_minutes + now) as f32 / b.what.minutes(config).max(1) as f32;
            (b.what, share.min(1.0))
        });
        let at_home = p.position == p.hearth;
        let softening = p
            .task
            .as_ref()
            .is_some_and(|t| t.reason == ActionReason::SofteningASkin);
        let here = at_home && doing(TaskKind::Walk).is_none();
        let bed_kg = if p.bed.at == p.hearth {
            p.bed.leaves.0
        } else {
            0
        };
        Self {
            food_kg,
            floor: kept && p.larder.floor,
            stacked_kg: p.stacked.0,
            loose_kg: loose_wood(p).0,
            racks: if kept { p.larder.racks } else { 0 },
            hanging: hanging.collect(),
            skins: SkinPiles {
                fresh: p.skins.fresh.len() - skins_carried(state, p),
                drying: p.skins.drying.len(),
                // The one they are rubbing is in their hands.
                stiff: (p.skins.stiff - i32::from(softening)).max(0) as usize,
                soft: p.skins.soft.max(0) as usize,
            },
            bed_kg,
            bed_share: bed_kg as f32 / config.bed_leaves.0.max(1) as f32,
            building,
            spits: if p.group_id.is_none() && p.spits_at == p.hearth {
                p.spits
            } else {
                0
            },
            fire_lit: p.group_id.is_none()
                && p.warm
                && p.fire_hour == Some(minute.0.div_euclid(60)),
            axes: i32::from(p.spare_axe.is_some())
                + i32::from(at_home && p.axe.is_some() && doing(TaskKind::Walk).is_none()),
            stones: if at_home { p.stone } else { 0 },
            logs: if at_home && doing(TaskKind::Walk).is_none() {
                p.log
            } else {
                0
            },
            flakes: if here { p.gear.flakes } else { 0 },
            tied_m: if here { tied_m(p) } else { 0.0 },
            tray: here && p.gear.tray.is_some(),
            cooking: doing(TaskKind::Cook).map(|t| Cooking {
                on_spit: t.production_per_hour > by_hand_per_hour(config),
                kg: kg(FoodKind::Fish, raw_fish) + kg(FoodKind::Hare, raw_hare),
                hare: raw_fish == 0,
            }),
            in_bed_of: (!can_walk(config, p))
                .then(|| parents_at_hearth(&state.foragers, p).first().copied())
                .flatten(),
        }
    }

    fn has_skins(&self) -> bool {
        self.skins.fresh + self.skins.drying + self.skins.stiff > 0
    }

    fn has_store(&self) -> bool {
        self.floor
            || self.food_kg.iter().any(|&kg| kg > 0.0)
            || self.stacked_kg > 0
            || self.axes + self.stones + self.logs + self.flakes > 0
            || self.tied_m > 0.0
            || self.tray
            || matches!(self.building, Some((Structure::Floor, _)))
    }

    /// Racks standing or going up.
    fn racks_drawn(&self) -> usize {
        let new = matches!(self.building, Some((Structure::Rack, _)));
        self.racks.max(0) as usize + usize::from(new)
    }
}

/// The skins someone has with them on their way home: those of the hares whose meat they carry.
pub fn skins_carried(state: &ValleyState, p: &Forager) -> usize {
    if p.position == p.hearth {
        return 0;
    }
    let raw = p.carried.iter().filter(|lot| lot.food == FoodKind::Hare);
    let kcal: i32 = raw.map(|lot| lot.kcal.0).sum();
    let hares = (kcal.max(0) as usize).div_ceil(state.config.hare_kcal.0.max(1) as usize);
    hares.min(p.skins.fresh.len())
}

/// Metres of bark strip, nettle fibre and cord someone has.
pub fn tied_m(p: &Forager) -> f32 {
    let gear = &p.gear;
    (gear.strips_cm().0 + gear.fibre.0 + gear.cord.0) as f32 * 0.01
}

/// An oriented rectangle on the plan. `way` is its own +z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plot {
    pub mid: Vec2,
    pub way: Vec2,
    pub half: Vec2,
}

/// The way to the +x of something whose +z is `way`.
pub fn right_of(way: Vec2) -> Vec2 {
    Vec2::new(way.y, -way.x)
}

pub fn plan(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}

impl Plot {
    /// The point at `x` across and `z` along.
    pub fn at(&self, x: f32, z: f32) -> Vec2 {
        self.mid + right_of(self.way) * x + self.way * z
    }

    pub fn overlaps(&self, other: &Plot, gap: f32) -> bool {
        let apart = other.mid - self.mid;
        if apart.length() > self.half.length() + other.half.length() + gap {
            return false;
        }
        [self.way, right_of(self.way), other.way, right_of(other.way)]
            .into_iter()
            .all(|axis| {
                let reach = |p: &Plot| {
                    p.half.x * right_of(p.way).dot(axis).abs() + p.half.y * p.way.dot(axis).abs()
                };
                apart.dot(axis).abs() < reach(self) + reach(other) + gap
            })
    }

    /// Points along its edge `out` metres further out, with round corners.
    pub fn rounded(&self, out: f32) -> Vec<Vec2> {
        let r = 0.2_f32.min(self.half.min_element());
        let flat = self.half - r;
        (0..32)
            .map(|i| {
                let turn = (i as f32 + 0.5) / 32.0 * TAU;
                let round = Vec2::from_angle(turn) * (r + out);
                let p = round + flat * round.signum();
                self.at(p.x, p.y)
            })
            .collect()
    }

    /// Distance from a point to the edge, 0 inside.
    pub fn distance(&self, p: Vec2) -> f32 {
        let d = p - self.mid;
        let local = Vec2::new(d.dot(right_of(self.way)), d.dot(self.way)).abs();
        (local - self.half).max(Vec2::ZERO).length()
    }
}

/// A person's store: the floor in front (+z) and the firewood stacked behind it.
pub const STORE_HALF: Vec2 = Vec2::new(0.45, 1.08);
/// Loose sticks lie about in this.
pub const LOOSE_HALF: Vec2 = Vec2::new(1.0, 0.55);
pub const RACK_HALF: Vec2 = Vec2::new(0.86, 0.48);
pub const CAMP_WOOD_HALF: Vec2 = Vec2::new(0.75, 0.45);
pub const SKINS_HALF: Vec2 = Vec2::new(0.95, 0.44);
/// How far outside that somebody kneels to scrape one.
pub const SCRAPING_FROM: f32 = 0.24;
/// Beds, and the shelter over them.
const HOUSE_HALF: Vec2 = Vec2::new(1.38, 1.50);
/// Where people sit in front of their beds.
const YARD_HALF: Vec2 = Vec2::new(1.25, 0.55);
/// From a hearth to where its people sit, on the side of the fire.
pub const YARD_M: f32 = 2.15;
/// From the bed of someone of no camp to the fire they light.
const LONE_FIRE_M: f32 = 4.0;
/// Ground a fire needs for itself and those who cook at it.
const FIRE_CLEAR_M: f32 = 2.0;

/// Something that needs a place, by whose it is and which of theirs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Store(usize),
    Loose(usize),
    Rack(usize, usize),
    /// The wood by the fire of a camp.
    CampWood(usize),
    /// Skins being dried, and those before and after that.
    Skins(usize),
}

type Cell = (i32, i32);

fn cell(p: Vec2) -> Cell {
    let at = |v: f32| (v * 50.0).round() as i32;
    (at(p.x), at(p.y))
}

/// The hearth of a household.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Home {
    pub at: Vec2,
    /// Towards their fire.
    pub way: Vec2,
    pub fire: Vec2,
    /// Places in the shelter that stands or goes up there, those of them that have a roof by now,
    /// and beds beside it.
    pub shelter: Option<(Shape, usize)>,
    beside: usize,
}

impl Home {
    fn new(at: Vec2, flag: Option<Vec2>) -> Self {
        let (way, fire) = home_way(at, flag);
        Self {
            at,
            way,
            fire,
            shelter: None,
            beside: 0,
        }
    }

    fn plot(&self, x: f32, z: f32, half: Vec2) -> Plot {
        let whole = Plot {
            mid: self.at,
            way: self.way,
            half,
        };
        Plot {
            mid: whole.at(x, z),
            ..whole
        }
    }

    fn house(&self) -> Plot {
        let Some((shape, _)) = self.shelter else {
            return self.plot(0.0, 0.0, HOUSE_HALF);
        };
        // The shelter, and the beds beside it.
        let [mut lo, mut hi] = shape.span();
        for bed in (0..self.beside).map(|k| self.beside_x(k)) {
            (lo, hi) = (lo.min(bed - 0.43), hi.max(bed + 0.43));
        }
        let (lo, hi) = (lo.min(-HOUSE_HALF.x), hi.max(HOUSE_HALF.x));
        let half = Vec2::new((hi - lo) * 0.5, HOUSE_HALF.y);
        self.plot((lo + hi) * 0.5, 0.0, half)
    }

    fn yard(&self) -> Plot {
        self.plot(0.0, YARD_M, YARD_HALF)
    }

    /// Where bed `k` beside the shelter is, along its ridge.
    fn beside_x(&self, k: usize) -> f32 {
        let [lo, hi] = self.shelter.map_or([-0.6, 0.6], |s| s.0.span());
        let out = 0.52 + 0.86 * (k / 2) as f32;
        if k.is_multiple_of(2) {
            hi + out
        } else {
            lo - out
        }
    }

    /// The bed of someone without a roof. Beds lie side by side, feet to the fire. A frame goes up
    /// over the beds that are there; once it is a roof over others, they lie beside it.
    pub fn bed(&self, seat: usize) -> Plot {
        let half = Vec2::new(0.41, 0.85);
        match self.shelter {
            None => {
                let x = [0.0, 1.0, -1.0][seat % 3] * 0.86;
                self.plot(x, -0.35 - 1.85 * (seat / 3) as f32, half)
            }
            Some((s, 0)) if seat < s.places => bed_under(self.at, self.way, s, seat),
            Some((s, 0)) => self.plot(self.beside_x(seat - s.places), -0.10, half),
            Some(_) => self.plot(self.beside_x(seat), -0.10, half),
        }
    }
}

/// The bed in place `seat` of a shelter.
pub fn bed_under(mid: Vec2, way: Vec2, shape: Shape, seat: usize) -> Plot {
    let whole = Plot {
        mid,
        way,
        half: Vec2::new(PLACE_M * 0.48, 0.85),
    };
    Plot {
        mid: whole.at(shape.place_x(seat), shape.bed_z()),
        ..whole
    }
}

/// A shelter, and how far those who build it are.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shelter {
    mid: Vec2,
    way: Vec2,
    now: Option<Shape>,
    will: Shape,
    up: f32,
}

impl Shelter {
    /// A point and a direction of its own on the plan.
    fn out(&self, at: Vec2, face: Vec2) -> (Vec2, Vec2) {
        let turn = |v: Vec2| right_of(self.way) * v.x + self.way * v.y;
        (self.mid + turn(at), turn(face))
    }
}

/// Which way a hearth faces, and where its fire is: the campfire, or else one of its own.
pub fn home_way(at: Vec2, flag: Option<Vec2>) -> (Vec2, Vec2) {
    if let Some(flag) = flag.filter(|f| (3.0..60.0).contains(&f.distance(at))) {
        return ((flag - at).normalize(), flag);
    }
    let (x, z) = cell(at);
    let turn = visual_hash01((x as u32).wrapping_mul(7_919) ^ (z as u32).wrapping_mul(104_729));
    let way = Vec2::from_angle(turn * TAU);
    (way, at + way * LONE_FIRE_M)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fire {
    pub at: Vec2,
    pub lit: bool,
    pub wood_kg: i32,
    pub spits: usize,
    /// The camp it belongs to.
    pub camp: Option<usize>,
}

/// The ends of spit `k` over a fire, and the height of it above the ground.
pub fn spit_line(fire: Vec2, k: usize) -> ([Vec2; 2], f32) {
    let (x, z) = cell(fire);
    let turn = visual_hash01((x as u32).wrapping_mul(31) ^ (z as u32).wrapping_mul(977)) * PI;
    let (along, aside, up) = match k {
        0 => (Vec2::from_angle(turn), 0.17, 0.80),
        1 => (Vec2::from_angle(turn), -0.17, 0.80),
        _ => (Vec2::from_angle(turn + PI * 0.5), 0.0, 0.95),
    };
    let mid = fire + right_of(along) * aside;
    // The second is turned from the far side.
    let along = if k == 1 { -along } else { along };
    ([mid - along * 0.86, mid + along * 0.98], up)
}

/// Where someone turning spit `k` kneels, and the way they face. The end of the stick is in their
/// right hand.
fn spit_seat(fire: Vec2, k: usize) -> (Vec2, Vec2) {
    let ([far, near], _) = spit_line(fire, k);
    let out = (near - far).normalize();
    (near + out * 0.42 + right_of(-out) * 0.16, -out)
}

/// Where someone cooking in the hand squats.
fn hand_seat(fire: Vec2, k: usize) -> (Vec2, Vec2) {
    let ([far, near], _) = spit_line(fire, 0);
    let turn = Vec2::from_angle([0.8, -0.8, 2.35, -2.35, 1.5, -1.5][k % 6]);
    let out = (near - far).normalize().rotate(turn);
    (fire + out * (1.25 + 0.5 * (k / 6) as f32), -out)
}

/// The hearths of the valley and the places of everything at them.
#[derive(Debug, Default)]
pub struct Camps {
    key: (u64, i64),
    pub homes: Vec<Home>,
    pub fires: Vec<Fire>,
    home_of: BTreeMap<usize, usize>,
    /// Which bed of the household each person has, and in which shelter.
    beds: BTreeMap<usize, ((Cell, Option<usize>), usize)>,
    /// Everything that stands, by its place among the shelters of the snapshot.
    shelters: BTreeMap<usize, Shelter>,
    /// The ground of those at no hearth of anybody's.
    others: Vec<Plot>,
    /// Which of those at work on a shelter each is.
    hands: BTreeMap<usize, usize>,
    places: BTreeMap<Item, (Cell, Plot)>,
    /// Which place at the fire each cook has.
    cooks: BTreeMap<usize, (Cell, bool, usize)>,
    /// Fires of people of no camp that have burnt.
    ashes: BTreeSet<Cell>,
}

impl Camps {
    /// Goes along with a new snapshot. Returns whether it was one.
    pub fn update(&mut self, world: &StaticWorld, snap: &LiveSnapshot) -> bool {
        if self.key == (world.run_id, snap.minute) {
            return false;
        }
        if self.key.0 != world.run_id {
            *self = Self::default();
        }
        self.key = (world.run_id, snap.minute);
        let before = (
            std::mem::take(&mut self.homes),
            std::mem::take(&mut self.others),
        );
        self.find_homes(snap);
        self.give_beds(snap);
        self.light_fires(snap);
        self.seat_cooks(snap);
        let moved = before.0 != self.homes || before.1 != self.others;
        self.place_things(world, snap, moved);
        true
    }

    fn find_homes(&mut self, snap: &LiveSnapshot) {
        let flags: BTreeMap<usize, Vec2> = snap
            .groups
            .iter()
            .map(|g| (g.id, plan(Vec3::from_array(g.flag_pos))))
            .collect();
        let mut index: BTreeMap<Cell, usize> = BTreeMap::new();
        self.home_of.clear();
        for p in &snap.persons {
            let at = plan(Vec3::from_array(p.hearth_pos));
            let flag = p.group_id.and_then(|g| flags.get(&g).copied());
            let home = *index.entry(cell(at)).or_insert_with(|| {
                self.homes.push(Home::new(at, flag));
                self.homes.len() - 1
            });
            self.home_of.insert(p.id, home);
        }
        self.shelters.clear();
        for (i, h) in snap.huts.iter().enumerate().filter(|(_, h)| h.wood_kg > 0) {
            let mid = plan(Vec3::from_array(h.world_pos));
            let way = plan(Vec3::from_array(h.door_dir)).normalize_or(Vec2::Y);
            let will = h.will();
            if let Some(&home) = index.get(&cell(mid)) {
                self.homes[home].shelter = Some((will, h.sleeps));
            } else {
                self.others.push(will.floor(mid, way));
            }
            let shelter = Shelter {
                mid,
                way,
                now: h.now(),
                will,
                up: h.up,
            };
            self.shelters.insert(i, shelter);
        }
        self.hands.clear();
        let mut at_it: BTreeMap<usize, usize> = BTreeMap::new();
        for p in &snap.persons {
            if let Some(hut) = p.frame {
                let hands = at_it.entry(hut).or_default();
                self.hands.insert(p.id, *hands);
                *hands += 1;
            }
        }
    }

    fn give_beds(&mut self, snap: &LiveSnapshot) {
        let homes = &self.homes;
        let here: BTreeMap<usize, (Cell, Option<usize>)> = snap
            .persons
            .iter()
            .map(|p| (p.id, (cell(homes[self.home_of[&p.id]].at), p.roof)))
            .collect();
        self.beds.retain(|id, (at, _)| here.get(id) == Some(at));
        for p in &snap.persons {
            let at = here[&p.id];
            if p.goods.in_bed_of.is_some() {
                self.beds.remove(&p.id);
            } else if !self.beds.contains_key(&p.id) {
                let seat = lowest_free(self.beds.values().filter(|b| b.0 == at).map(|b| b.1));
                self.beds.insert(p.id, (at, seat));
            }
        }
        for home in &mut self.homes {
            let without = (cell(home.at), None);
            let beds = self.beds.values().filter(|b| b.0 == without).map(|b| b.1);
            let most = beds.max().map_or(0, |seat| seat + 1);
            home.beside = match home.shelter {
                Some((shape, 0)) => most.saturating_sub(shape.places),
                Some(_) => most,
                None => 0,
            };
        }
    }

    fn light_fires(&mut self, snap: &LiveSnapshot) {
        self.fires.clear();
        for g in &snap.groups {
            self.fires.push(Fire {
                at: plan(Vec3::from_array(g.flag_pos)),
                lit: g.fire_lit,
                wood_kg: g.fire_wood_kg,
                spits: g.spits.max(0) as usize,
                camp: Some(g.id),
            });
        }
        let mut own: BTreeMap<Cell, Fire> = BTreeMap::new();
        for p in snap.persons.iter().filter(|p| p.group_id.is_none()) {
            let at = self.homes[self.home_of[&p.id]].fire;
            let fire = own.entry(cell(at)).or_insert(Fire {
                at,
                lit: false,
                wood_kg: 0,
                spits: 0,
                camp: None,
            });
            fire.lit |= p.goods.fire_lit;
            fire.spits += p.goods.spits.max(0) as usize;
        }
        self.ashes.retain(|c| own.contains_key(c));
        for (at, fire) in own {
            if fire.lit {
                self.ashes.insert(at);
            }
            if fire.spits > 0 || self.ashes.contains(&at) {
                self.fires.push(fire);
            }
        }
    }

    fn seat_cooks(&mut self, snap: &LiveSnapshot) {
        let before = std::mem::take(&mut self.cooks);
        let mut new = Vec::new();
        for p in &snap.persons {
            // A skin is smoked where others cook in the hand.
            let smoking = p.carrying.rubbing.then_some(false);
            let Some(on_spit) = p.goods.cooking.map(|c| c.on_spit).or(smoking) else {
                continue;
            };
            let key = (cell(self.homes[self.home_of[&p.id]].fire), on_spit);
            match before.get(&p.id) {
                Some(&(at, spit, seat)) if (at, spit) == key => {
                    self.cooks.insert(p.id, (at, spit, seat));
                }
                _ => new.push((p.id, key)),
            }
        }
        for (id, (at, spit)) in new {
            let used = self.cooks.values().filter(|c| (c.0, c.1) == (at, spit));
            let seat = lowest_free(used.map(|c| c.2));
            self.cooks.insert(id, (at, spit, seat));
        }
    }

    fn place_things(&mut self, world: &StaticWorld, snap: &LiveSnapshot, moved: bool) {
        let mut wanted: Vec<(Item, usize)> = Vec::new();
        for g in snap.groups.iter().filter(|g| g.fire_wood_kg > 0) {
            let at = plan(Vec3::from_array(g.flag_pos));
            if let Some(home) = self.homes.iter().position(|h| h.fire == at) {
                wanted.push((Item::CampWood(g.id), home));
            }
        }
        for p in &snap.persons {
            let home = self.home_of[&p.id];
            // Somebody of the household may be about to begin the stack.
            let tidying =
                |o: &PersonSnap| o.task == Some(TaskKind::Tidy) && self.home_of[&o.id] == home;
            let begun = p.goods.loose_kg > 0 && snap.persons.iter().any(tidying);
            if p.goods.has_store() || begun {
                wanted.push((Item::Store(p.id), home));
            }
            if p.goods.loose_kg > 0 {
                wanted.push((Item::Loose(p.id), home));
            }
            if p.goods.has_skins() {
                wanted.push((Item::Skins(p.id), home));
            }
            wanted.extend((0..p.goods.racks_drawn()).map(|i| (Item::Rack(p.id, i), home)));
        }
        let seen: BTreeMap<Item, Cell> = wanted
            .iter()
            .map(|&(item, home)| (item, self.root(item, home)))
            .collect();
        self.places
            .retain(|item, (at, _)| seen.get(item) == Some(at));
        if moved {
            // Somebody has settled where something stood.
            let homes = &self.homes;
            let fires: Vec<Vec2> = homes.iter().map(|h| h.fire).collect();
            self.places.retain(|_, (_, plot)| {
                !homes.iter().any(|h| in_the_way_of(h, plot))
                    && !self.others.iter().any(|o| o.overlaps(plot, 0.05))
                    && !fires.iter().any(|f| plot.distance(*f) < FIRE_CLEAR_M)
            });
        }
        wanted.retain(|(item, _)| !self.places.contains_key(item));
        // Stores first, so that each is by its own bed.
        wanted.sort_by_key(|&(item, _)| item);
        for (item, home) in wanted {
            let spot = self.find_place(world, item, home);
            self.places.insert(item, (self.root(item, home), spot));
        }
    }

    /// The hearth or campfire something belongs to.
    fn root(&self, item: Item, home: usize) -> Cell {
        let home = &self.homes[home];
        cell(match item {
            Item::CampWood(_) => home.fire,
            _ => home.at,
        })
    }

    /// The first good place for something, or the clearest one looked at.
    fn find_place(&self, world: &StaticWorld, item: Item, home: usize) -> Plot {
        let home = self.homes[home];
        let near = |p: Vec2| p.distance(home.at) < 40.0;
        let homes: Vec<&Home> = self.homes.iter().filter(|h| near(h.at)).collect();
        let plants: Vec<(Vec2, f32)> = world
            .plants
            .near(home.at, 30.0)
            .filter_map(|p| {
                let r = match (p.kind, p.state) {
                    (PlantKind::Tree, _) => 0.30 * p.size,
                    (PlantKind::Hazel | PlantKind::Berry, _) => 0.75 * p.size,
                    (PlantKind::Stone, PlantState::Stock(1..)) => 0.2,
                    // Lying sticks are only better avoided.
                    (PlantKind::WoodPile, PlantState::Stock(1..)) => -0.8 * p.size,
                    _ => return None,
                };
                Some((plan(p.pos), r))
            })
            .collect();
        let logs = world.plants.near(home.at, 38.0).flat_map(log_points);
        let plants: Vec<(Vec2, f32)> = plants.into_iter().chain(logs.map(|p| (p, 0.35))).collect();
        let bad = |plot: &Plot| {
            let taken = homes.iter().filter(|h| in_the_way_of(h, plot)).count()
                + (self.others.iter())
                    .filter(|o| o.overlaps(plot, 0.05))
                    .count()
                + self
                    .places
                    .values()
                    .filter(|(_, other)| plot.overlaps(other, 0.08))
                    .count()
                + homes
                    .iter()
                    .filter(|h| plot.distance(h.fire) < FIRE_CLEAR_M)
                    .count();
            let near = |tall: bool| {
                let near = |(at, r): &&(Vec2, f32)| plot.distance(*at) < r.abs();
                let these = plants.iter().filter(|(_, r)| (*r > 0.0) == tall);
                these.filter(near).count()
            };
            let wet = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
                .iter()
                .filter(|(x, z)| !dry(world, plot.at(x * plot.half.x, z * plot.half.y)))
                .count();
            (taken * 100 + wet * 20 + near(true)) * 1_000 + near(false) * 6
        };
        let mut best = (usize::MAX, home.house());
        // A place without sticks is worth looking a little further for.
        for (i, plot) in spots(&home, item).into_iter().enumerate() {
            if i >= best.0 {
                break;
            }
            let score = bad(&plot) + i;
            if score < best.0 {
                best = (score, plot);
            }
        }
        best.1
    }

    pub fn place(&self, item: Item) -> Option<&Plot> {
        self.places.get(&item).map(|(_, plot)| plot)
    }

    pub fn places(&self) -> impl Iterator<Item = (Item, &Plot)> {
        self.places.iter().map(|(&item, (_, plot))| (item, plot))
    }

    /// The home of someone.
    pub fn home(&self, id: usize) -> Option<&Home> {
        self.home_of.get(&id).map(|&h| &self.homes[h])
    }

    /// The bed someone sleeps in at home: their own, or the parent's they share.
    pub fn bed(&self, p: &PersonSnap) -> Option<Plot> {
        let &((_, roof), seat) = self.beds.get(&p.goods.in_bed_of.unwrap_or(p.id))?;
        let home = self.home(p.id)?;
        let mut bed = match roof.and_then(|hut| self.shelters.get(&hut)) {
            Some(s) => bed_under(s.mid, s.way, s.now.unwrap_or(s.will), seat),
            None => home.bed(seat),
        };
        if p.goods.in_bed_of.is_some() {
            bed.mid = bed.at(bed.half.x * 0.62, -0.25);
        }
        Some(bed)
    }

    /// Middle and open side of the shelter someone sleeps in.
    pub fn roof(&self, p: &PersonSnap) -> Option<(Vec2, Vec2)> {
        let shelter = self.shelters.get(&p.roof?)?;
        Some((shelter.mid, shelter.way))
    }

    /// Where someone building a shelter stands, the way they face, and whether they reach up.
    pub fn frame_spot(&self, p: &PersonSnap) -> Option<(Vec2, Vec2, bool)> {
        let s = self.shelters.get(&p.frame?)?;
        let hand = self.hands.get(&p.id).copied().unwrap_or(0);
        let (at, face, high) = s.will.work_spot(s.now, s.up, hand);
        let (at, face) = s.out(at, face);
        Some((at, face, high))
    }

    /// Where someone laying leaves on a shelter stands, and the way they face.
    pub fn cover_spot(&self, hut: usize, id: usize) -> Option<(Vec2, Vec2)> {
        let s = self.shelters.get(&hut)?;
        let (at, face) = s.now.unwrap_or(s.will).cover_spot(id % 2 == 1);
        Some(s.out(at, face))
    }

    /// The hearth someone is at, if any.
    pub fn home_at(&self, at: Vec2) -> Option<&Home> {
        self.homes.iter().find(|h| h.at.distance(at) < 1.0)
    }

    /// Spit and turner's place, or a place by the fire to cook in the hand.
    pub fn cook_seat(&self, id: usize) -> Option<(Vec2, Vec2)> {
        let &(_, on_spit, k) = self.cooks.get(&id)?;
        let fire = self.home(id)?.fire;
        Some(if on_spit {
            spit_seat(fire, k)
        } else {
            hand_seat(fire, k)
        })
    }

    /// The spit someone cooks on.
    pub fn spit_of(&self, id: usize) -> Option<(Vec2, usize)> {
        let &(_, on_spit, k) = self.cooks.get(&id)?;
        on_spit.then_some((self.home(id)?.fire, k))
    }

    /// Where someone stands to do a task at the hearth `home`, and the way they face.
    pub fn work_place(&self, p: &PersonSnap, home: &Home) -> Option<(Vec2, Vec2)> {
        let store = |id: usize| {
            let plot = self.place(Item::Store(id))?;
            Some((plot.at(0.0, plot.half.y + 0.38), -plot.way))
        };
        let rack = |i: usize| {
            let plot = self.place(Item::Rack(p.id, i))?;
            // From the side away from the fire.
            let out = if plot.way.dot(plot.mid - home.fire) < 0.0 {
                -1.0
            } else {
                1.0
            };
            Some((plot.at(0.12, out * 0.62), -plot.way * out))
        };
        match (p.task?, p.goods.building) {
            (TaskKind::Cook, _) => self.cook_seat(p.id),
            (TaskKind::Skins, _) if p.carrying.rubbing => self.cook_seat(p.id),
            (TaskKind::Skins, _) => {
                let plot = self.place(Item::Skins(p.id))?;
                Some((plot.at(RAW_AT.x, plot.half.y + SCRAPING_FROM), -plot.way))
            }
            (TaskKind::EatStore, _) => store(p.id),
            (TaskKind::Hang, _) => rack(0),
            (TaskKind::Build, Some((Structure::Floor, _))) => store(p.id),
            (TaskKind::Build, Some((Structure::Rack, _))) => rack(p.goods.racks_drawn() - 1),
            (TaskKind::Build, Some((Structure::Spit, _))) => {
                let fire = self.fires.iter().find(|f| f.at == home.fire);
                Some(spit_seat(home.fire, fire.map_or(0, |f| f.spits)))
            }
            (TaskKind::Build, _) if p.frame.is_some() => {
                self.frame_spot(p).map(|(at, face, _)| (at, face))
            }
            (TaskKind::Lay, _) => {
                let bed = self.bed(p)?;
                Some((bed.at(0.0, bed.half.y + 0.30), -bed.way))
            }
            (TaskKind::Tidy, _) => {
                // The sticks may be somebody else's of the household.
                let (_, plot) = self.places().find(
                    |&(item, _)| matches!(item, Item::Loose(o) if self.home(o) == Some(home)),
                )?;
                Some((plot.at(0.0, plot.half.y + 0.05), -plot.way))
            }
            _ => None,
        }
    }
}

fn lowest_free(used: impl Iterator<Item = usize>) -> usize {
    let used: Vec<usize> = used.collect();
    (0..).find(|s| !used.contains(s)).unwrap_or(0)
}

fn in_the_way_of(home: &Home, plot: &Plot) -> bool {
    home.house().overlaps(plot, 0.05) || home.yard().overlaps(plot, 0.0)
}

fn dry(world: &StaticWorld, p: Vec2) -> bool {
    let cm = |v: f32| (v * 100.0 + world.half_cm).round() as i32;
    let mesh = &world.nav.mesh;
    triangle_at(mesh, cm(p.x), cm(p.y)).is_some_and(|t| mesh.area[t] == GROUND_AREA)
}

/// Places to try for something, the best first.
fn spots(home: &Home, item: Item) -> Vec<Plot> {
    let mut out = Vec::new();
    let across = |half: Vec2, x: f32, z: f32| Plot {
        way: right_of(home.way),
        ..home.plot(x, z, half)
    };
    match item {
        Item::Store(_) => {
            // Beside the beds, then behind them.
            for x in [1.88, -1.88] {
                out.push(home.plot(x, 0.0, STORE_HALF));
            }
            for z in [-2.1, -3.15] {
                for (x, way) in [(1.15, 1.0), (-1.15, -1.0)] {
                    let mut plot = across(STORE_HALF, x, z);
                    plot.way *= way;
                    out.push(plot);
                }
            }
        }
        Item::Loose(_) => {
            for (x, z) in [(0.0, -2.15), (0.0, -3.35), (2.1, -2.15), (-2.1, -2.15)] {
                out.push(home.plot(x, z, LOOSE_HALF));
            }
        }
        Item::Skins(_) => {
            for (x, z) in [(2.2, -2.15), (-2.2, -2.15), (0.0, -3.2), (0.0, -2.1)] {
                out.push(home.plot(x, z, SKINS_HALF));
            }
        }
        Item::Rack(..) | Item::CampWood(_) => {
            // Round the fire between the ways to it from the homes, then outside those, end on.
            let half = match item {
                Item::CampWood(_) => CAMP_WOOD_HALF,
                _ => RACK_HALF,
            };
            for (r, end_on) in [(2.95, false), (5.0, true)] {
                for turn in [0.393, -0.393, 1.178, -1.178, 1.963, -1.963, 2.749, -2.749] {
                    let out_way = (-home.way).rotate(Vec2::from_angle(turn));
                    out.push(Plot {
                        mid: home.fire + out_way * r,
                        way: if end_on { right_of(out_way) } else { out_way },
                        half,
                    });
                }
            }
        }
    }
    // Round about, further and further off, starting behind.
    let half = out[0].half;
    for ring in 0..14 {
        let r = 3.4 + 0.7 * ring as f32;
        for k in 0..12 {
            let turn = PI + (k as f32 / 2.0).ceil() * if k % 2 == 0 { 0.52 } else { -0.52 };
            let out_way = home.way.rotate(Vec2::from_angle(turn));
            out.push(Plot {
                mid: home.at + out_way * r,
                way: out_way,
                half,
            });
        }
    }
    out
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

    fn homes(camps: &Camps) -> impl Iterator<Item = &Home> {
        camps.homes.iter()
    }

    /// A camp of six hearths round a fire, everyone owning all there is to own.
    fn rich(snap: &mut LiveSnapshot) {
        let flag = Vec3::from_array(snap.groups[0].flag_pos);
        let group = snap.groups[0].id;
        snap.groups.truncate(1);
        snap.groups[0].spits = 3;
        snap.groups[0].fire_wood_kg = 300;
        snap.huts.clear();
        snap.persons.truncate(9);
        for (i, p) in snap.persons.iter_mut().enumerate() {
            (p.roof, p.frame) = (None, None);
            let out = Vec2::from_angle((i % 6) as f32 * TAU / 6.0) * 9.0;
            p.hearth_pos = (flag + Vec3::new(out.x, 0.0, out.y)).to_array();
            p.group_id = Some(group);
            p.goods = Goods {
                floor: true,
                stacked_kg: 20,
                loose_kg: 10,
                racks: 1,
                bed_kg: 5,
                bed_share: 1.0,
                ..Goods::default()
            };
        }
    }

    #[test]
    fn nothing_in_a_camp_overlaps_and_everything_stays_where_it_is() {
        let settings = RunSettings {
            world_km: 2,
            ..RunSettings::default()
        };
        let cfg = settings.to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        advance_valley_with_cache(&mut state, Minute(600), &mut workspace);
        let world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let mut snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        rich(&mut snap);

        let mut camps = Camps::default();
        assert!(camps.update(&world, &snap));
        assert!(!camps.update(&world, &snap), "the same minute again");
        let places: Vec<(Item, Plot)> = camps.places().map(|(i, p)| (i, *p)).collect();
        // A store, loose wood and a rack each, and the wood of the camp.
        assert_eq!(places.len(), 9 * 3 + 1);
        for (i, (item, plot)) in places.iter().enumerate() {
            for (other, second) in &places[..i] {
                assert!(!plot.overlaps(second, 0.0), "{item:?} and {other:?}");
            }
            for home in homes(&camps) {
                assert!(!home.house().overlaps(plot, 0.0), "{item:?} on a bed");
                assert!(
                    !home.yard().overlaps(plot, 0.0),
                    "{item:?} where people sit"
                );
                assert!(plot.distance(home.fire) > 1.5, "{item:?} in the fire");
            }
        }
        let own = |id: usize| camps.home(id).expect("a home").at;
        for (item, plot) in &places {
            if let Item::Store(id) = item {
                assert!(plot.mid.distance(own(*id)) < 9.0, "{id}'s store is far off");
            }
        }

        // Minutes pass, and somebody has nothing left.
        snap.minute += 30;
        snap.persons[3].goods = Goods::default();
        let gone = snap.persons[3].id;
        assert!(camps.update(&world, &snap));
        for (item, plot) in &places {
            let now = camps.place(*item);
            match item {
                Item::Store(id) | Item::Loose(id) | Item::Rack(id, _) if *id == gone => {
                    assert_eq!(now, None);
                }
                _ => assert_eq!(now, Some(plot), "{item:?} has moved"),
            }
        }
    }

    #[test]
    fn beds_of_a_household_lie_clear_of_each_other() {
        let way = Some(Vec2::new(12.0, 4.0));
        use valley_core::huts::Tier;
        let of = |tier, places, covered| Some((Shape::new(tier, places), covered));
        for shelter in [
            None,
            of(Tier::LeanTo, 1, 0),
            of(Tier::LeanTo, 1, 1),
            of(Tier::LeanTo, 2, 1),
            of(Tier::LeanTo, 4, 4),
            of(Tier::BarkHut, 3, 3),
            of(Tier::PostHouse, 2, 2),
            of(Tier::PostHouse, 4, 4),
        ] {
            let home = Home {
                shelter,
                beside: 3,
                ..Home::new(Vec2::new(3.0, 4.0), way)
            };
            let covered = shelter.map_or(0, |s| s.1);
            let under = (0..covered).map(|seat| {
                let shape = shelter.expect("a shelter").0;
                bed_under(home.at, home.way, shape, seat)
            });
            let beds: Vec<Plot> = under.chain((0..3).map(|seat| home.bed(seat))).collect();
            for (i, bed) in beds.iter().enumerate() {
                let clear = beds[..i].iter().all(|b| !b.overlaps(bed, 0.0));
                assert!(clear, "{shelter:?} {i}");
                assert!(!home.yard().overlaps(bed, 0.0));
            }
            // Nobody without a place lies under a roof that is up.
            if let Some((shape, 1..)) = shelter {
                let floor = shape.floor(home.at, home.way);
                assert!(beds[covered..].iter().all(|b| !b.overlaps(&floor, 0.0)));
            }
        }
    }

    #[test]
    fn plots_that_touch_overlap_whichever_way_they_are_turned() {
        let plot = |x: f32, turn: f32| Plot {
            mid: Vec2::new(x, 0.0),
            way: Vec2::from_angle(turn),
            half: Vec2::new(0.5, 1.0),
        };
        // Lengthwise along x, then across it, then on the skew.
        assert!(plot(0.0, 0.0).overlaps(&plot(1.9, 0.0), 0.0));
        assert!(!plot(0.0, 0.0).overlaps(&plot(2.1, 0.0), 0.0));
        assert!(!plot(0.0, PI * 0.5).overlaps(&plot(1.1, PI * 0.5), 0.0));
        assert!(plot(0.0, PI * 0.5).overlaps(&plot(1.1, PI * 0.5), 0.2));
        assert!(plot(0.0, PI * 0.5).overlaps(&plot(1.2, PI * 0.25), 0.0));
        assert_eq!(plot(0.0, 0.0).distance(Vec2::new(3.0, 0.0)), 2.0);
    }
}
