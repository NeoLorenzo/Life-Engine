//! The things of a camp under the pointer: which one it is, and what is in it.

use glam::{Vec2, Vec3};
use valley_core::burial::Offering;
use valley_core::food::FoodKind;
use valley_core::huts::Tier;
use valley_core::store_tiers::StoreTier;

use crate::camera::Camera;
use crate::camp::{Camps, Goods, Hung, Item, Plot, household_goods, plan};
use crate::flora;
use crate::goods::{Flesh, LeftSnap, food_hanging};
use crate::ground::Ground;
use crate::indoors::Inside;
use crate::pick::Drawn;
use crate::plants::{PlantKind, PlantState};
use crate::renderer::set_plot;
use crate::ruin::{BARK, LOGS, POLES, TIES};
use crate::shelter;
use crate::snapshot::{LiveSnapshot, PersonSnap, StaticWorld};
use crate::traps::TrapSnap;
use crate::work::Works;
use valley_core::nets::SetKind;

/// Fresh leaves in a kilogram, for telling roughly how many there are. An estimate: a leaf of a
/// lime, hazel or oak weighs from half a gram to a gram and a half.
const LEAVES_IN_A_KG: f32 = 1_000.0;
/// Things further from the camera are too small to point at.
const REACH_M: f32 = 160.0;
/// People are marked with dots from further up than this, because the trees hide them.
pub const MARKED_M: f32 = 350.0;

fn kind_name(tier: Tier) -> &'static str {
    match tier {
        Tier::LeanTo => "Lean-to",
        Tier::BarkHut => "Bark hut",
        Tier::PostHouse => "Post house",
    }
}

/// Something that can be pointed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    Person(usize),
    Hare(u32),
    Deer(u32),
    /// What is left of a hunted deer, by the number it had.
    Carcass(u32),
    /// A whole camp, by its group.
    Camp(usize),
    /// A bush or a stone.
    Plant(usize),
    /// Dropped sticks of someone.
    Loose(usize),
    /// Their stacked firewood.
    Stack(usize),
    /// The floor they keep food and tools on.
    Store(usize),
    /// What there is no room for in it.
    Heaps(usize),
    Rack(usize, usize),
    Bed(usize),
    Hut(usize),
    /// The wood by a camp's fire.
    CampWood(usize),
    /// A fire, by its place in centimetres.
    Fire(i32, i32),
    /// Fallen sticks, by the index of their pile.
    Pile(usize),
    /// Hare skins someone is at work on.
    Skins(usize),
    /// A hare trap, by its place in centimetres.
    Trap(i32, i32),
    /// Food left at an old home, by its place in centimetres.
    Left(i32, i32),
    /// Someone dead, or their grave.
    Grave(usize),
    /// A basket trap, a net or nooses in the water, by its number.
    Set(u32),
}

impl Found {
    pub fn fire(at: Vec2) -> Self {
        let (x, z) = key_of(at);
        Self::Fire(x, z)
    }

    pub fn trap(at: Vec2) -> Self {
        let (x, z) = key_of(at);
        Self::Trap(x, z)
    }
}

/// What there is to say of it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub title: String,
    /// The count to show beside the pointer.
    pub short: String,
    pub lines: Vec<(String, String)>,
}

/// Everything that is known of the valley as it is drawn just now.
pub struct Scene<'a> {
    pub world: &'a StaticWorld,
    pub snap: &'a LiveSnapshot,
    pub camps: &'a Camps,
    pub works: &'a Works,
    /// The second of the run that is shown.
    pub second: f64,
}

/// Its place in centimetres.
fn key_of(at: Vec2) -> (i32, i32) {
    ((at.x * 100.0).round() as i32, (at.y * 100.0).round() as i32)
}

fn part(plot: &Plot, z: f32, half: Vec2) -> Plot {
    Plot {
        mid: plot.at(0.0, z),
        way: plot.way,
        half,
    }
}

/// How long ago something was, in whole days.
fn days_ago(days: f32) -> String {
    match days as i32 {
        ..=0 => "today".to_string(),
        1 => "yesterday".to_string(),
        n => format!("{n} days ago"),
    }
}

pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn kilos(kg: f32) -> String {
    if kg >= 9.95 || (kg - kg.round()).abs() < 0.05 {
        format!("{kg:.0} kg")
    } else {
        format!("{kg:.1} kg")
    }
}

fn leaves(kg: f32) -> String {
    let n = (kg * LEAVES_IN_A_KG / 100.0).round() as usize * 100;
    let thousands = n / 1_000;
    let n = if thousands > 0 {
        format!("{thousands},{:03}", n % 1_000)
    } else {
        n.to_string()
    };
    format!("{} of leaves (about {n})", kilos(kg))
}

/// `kg` of what people lie on or under, `bracken` of it from 0 to 1.
fn litter(kg: f32, bracken: f32) -> String {
    let ferns = kg * bracken;
    match (kg - ferns > 0.05 || ferns <= 0.05, ferns > 0.05) {
        (true, true) => format!("{} and {} of bracken", leaves(kg - ferns), kilos(ferns)),
        (false, true) => format!("{} of bracken", kilos(ferns)),
        _ => leaves(kg),
    }
}

impl Scene<'_> {
    fn person(&self, id: usize) -> Option<&PersonSnap> {
        self.snap.persons.iter().find(|p| p.id == id)
    }

    fn goods(&self, id: usize) -> Option<Goods> {
        let person = self.person(id)?;
        Some(household_goods(self.snap, &self.works.goods, person))
    }

    /// Everybody of the household that `id` keeps the stock of.
    fn household(&self, id: usize) -> String {
        let all = self.snap.persons.iter().filter(|p| p.household == id);
        let mut names: Vec<String> = all.map(|p| (p.id + 1).to_string()).collect();
        let Some(last) = names.pop() else {
            return format!("Forager {}", id + 1);
        };
        if names.is_empty() {
            return format!("Forager {last}");
        }
        format!("Household of foragers {} and {last}", names.join(", "))
    }

    fn pile_kg(&self, i: usize) -> usize {
        let state = (self.works.plants.get(&i).copied())
            .or_else(|| self.world.plants.get(i).map(|p| p.state));
        match state {
            Some(PlantState::Stock(percent)) => {
                (usize::from(percent) * flora::STICKS).div_ceil(100)
            }
            _ => 0,
        }
    }

    /// Its outline on the plan and its height.
    pub fn outline(&self, thing: Found) -> Option<(Plot, f32)> {
        Some(match thing {
            // They have a shape of their own, or are too large for one.
            Found::Person(_) | Found::Hare(_) | Found::Deer(_) | Found::Camp(_) => return None,
            Found::Carcass(id) => {
                let cut = self.carcass(id)?;
                let long = cut.carcass.tall_mm as f32 * 0.001;
                let plot = Plot {
                    mid: cut.at,
                    way: Vec2::Y,
                    half: Vec2::splat(0.75 * long),
                };
                (plot, 0.4)
            }
            Found::Plant(i) => {
                let plant = self.world.plants.get(i)?;
                let (wide, high) = match plant.kind {
                    PlantKind::Hazel => (1.3, 3.0),
                    PlantKind::Berry => (0.8, 0.5),
                    _ => (0.4, 0.3),
                };
                let plot = Plot {
                    mid: plan(plant.pos),
                    way: Vec2::Y,
                    half: Vec2::splat(wide * plant.size),
                };
                (plot, high * plant.size)
            }
            Found::Loose(id) => (*self.camps.place(Item::Loose(id))?, 0.2),
            Found::Heaps(id) => (*self.camps.place(Item::Heaps(id))?, 0.5),
            Found::Stack(id) => {
                let store = self.camps.place(Item::Store(id))?;
                let kg = self.goods(id)?.stacked_kg;
                (kg > 0).then_some(())?;
                (part(store, -0.70, Vec2::new(0.45, 0.42)), 0.5)
            }
            Found::Store(id) => {
                let store = self.camps.place(Item::Store(id))?;
                let g = self.goods(id)?;
                let any = g.tier > StoreTier::Heap
                    || g.food_kg.iter().any(|&kg| kg > 0.0)
                    || g.axes
                        + g.fish_spears
                        + g.digging_sticks
                        + g.stones
                        + g.logs
                        + g.flakes
                        + g.trays
                        > 0
                    || g.sets != [0; 3]
                    || g.tied_m > 0.0
                    || g.bucket.is_some()
                    || g.store_begun.is_some();
                any.then_some(())?;
                (part(store, 0.40, Vec2::new(0.45, 0.68)), 0.35)
            }
            Found::Rack(id, i) => (*self.camps.place(Item::Rack(id, i))?, 1.5),
            Found::Bed(id) => {
                let g = self.goods(id)?;
                (g.bed_kg > 0 || g.skins.soft > 0).then_some(())?;
                let high = if g.bed_kg > 0 { 0.25 } else { 0.08 };
                (self.camps.bed(self.person(id)?)?, high)
            }
            Found::Hut(i) => {
                let hut = self.snap.huts.get(i)?;
                hut.seen().then_some(())?;
                let way = plan(Vec3::from_array(hut.door_dir)).normalize_or(Vec2::Y);
                let mid = plan(Vec3::from_array(hut.world_pos));
                (hut.will().floor(mid, way), hut.will().high())
            }
            Found::CampWood(id) => (*self.camps.place(Item::CampWood(id))?, 0.5),
            Found::Fire(x, z) => {
                let fire = self.camps.fires.iter().find(|f| key_of(f.at) == (x, z))?;
                let plot = Plot {
                    mid: fire.at,
                    way: Vec2::Y,
                    half: Vec2::splat(0.6),
                };
                (plot, 0.4)
            }
            Found::Pile(i) => {
                (self.pile_kg(i) > 0).then_some(())?;
                let pile = self.world.plants.get(i)?;
                let plot = Plot {
                    mid: plan(pile.pos),
                    way: Vec2::Y,
                    half: Vec2::splat(2.4 * pile.size),
                };
                (plot, 0.1)
            }
            Found::Skins(id) => (*self.camps.place(Item::Skins(id))?, 0.2),
            Found::Trap(x, z) => {
                let trap = self.trap(x, z)?;
                let plot = Plot {
                    mid: trap.at,
                    way: trap.way,
                    half: Vec2::new(0.65, 0.30),
                };
                (plot, 0.5)
            }
            Found::Left(x, z) => (self.left(x, z)?.plot(), 0.5),
            Found::Grave(person) => {
                let grave = self.snap.graves.iter().find(|g| g.person == person)?;
                let plot = Plot {
                    mid: grave.shown(self.camps)?,
                    way: grave.along(),
                    half: grave.half(),
                };
                (plot, grave.high())
            }
            Found::Set(id) => {
                let set = self.snap.sets.iter().find(|s| s.id == id)?;
                let (mid, way, half) = set_plot(self.world, set);
                (Plot { mid, way, half }, 0.4)
            }
        })
    }

    fn trap(&self, x: i32, z: i32) -> Option<&TrapSnap> {
        self.snap.traps.iter().find(|t| key_of(t.at) == (x, z))
    }

    fn left(&self, x: i32, z: i32) -> Option<&LeftSnap> {
        self.snap.left_food.iter().find(|l| key_of(l.at) == (x, z))
    }

    fn all(&self, near: Vec2) -> Vec<Found> {
        let mut all: Vec<Found> = Vec::new();
        for (item, _) in self.camps.places() {
            match item {
                Item::Store(id) => all.extend([Found::Stack(id), Found::Store(id)]),
                Item::Loose(id) => all.push(Found::Loose(id)),
                Item::Rack(id, i) => all.push(Found::Rack(id, i)),
                Item::CampWood(id) => all.push(Found::CampWood(id)),
                Item::Skins(id) => all.push(Found::Skins(id)),
                Item::Heaps(id) => all.push(Found::Heaps(id)),
            }
        }
        let sleepers = (self.snap.persons.iter()).filter(|p| p.goods.in_bed_of.is_none());
        all.extend(sleepers.map(|p| Found::Bed(p.id)));
        all.extend((0..self.snap.huts.len()).map(Found::Hut));
        all.extend(self.camps.fires.iter().map(|f| Found::fire(f.at)));
        all.extend(self.snap.traps.iter().map(|t| Found::trap(t.at)));
        all.extend(self.snap.sets.iter().map(|s| Found::Set(s.id)));
        all.extend(self.snap.left_food.iter().map(|l| {
            let (x, z) = key_of(l.at);
            Found::Left(x, z)
        }));
        let fallen = self.snap.hunt.carcasses.iter();
        all.extend(fallen.map(|c| Found::Carcass(c.carcass.deer)));
        all.extend(self.snap.graves.iter().map(|g| Found::Grave(g.person)));
        all.extend(self.world.plants.near_index(near, 12.0).filter_map(|i| {
            let kind = self.world.plants.get(i)?.kind;
            (kind == PlantKind::WoodPile).then_some(Found::Pile(i))
        }));
        all
    }

    /// How far along the way from the eye something of a shelter is met that one cannot see through.
    fn wall(&self, i: usize, eye: Vec3, way: Vec3, foot: f32) -> Option<f32> {
        let (plot, high) = self.outline(Found::Hut(i))?;
        let hut = &self.snap.huts[i];
        if hut.now().is_some_and(|s| s.tier.closed()) {
            return enters(eye, way, &plot, [foot - 0.4, foot + high]);
        }
        let covered = hut.covered > 0.5;
        shelter::roof_hit(eye - Vec3::Y * foot, way, &plot).filter(|_| covered)
    }

    /// Whether neither the ground nor a shelter hides a place from the eye. From high up everybody
    /// is marked, hidden or not.
    pub fn seen(&self, camera: &Camera, at: Vec3) -> bool {
        if camera.distance > MARKED_M {
            return true;
        }
        let eye = camera.eye();
        let (far, way) = (at.distance(eye), (at - eye).normalize_or(Vec3::NEG_Y));
        let mut ground = Ground::new(&self.world.nav.mesh, self.world.half_cm);
        let walls = (0..self.snap.huts.len()).any(|i| {
            let mid = plan(Vec3::from_array(self.snap.huts[i].world_pos));
            let foot = ground.height(mid.x, mid.y);
            let wall = self.wall(i, eye, way, foot);
            wall.is_some_and(|w| w < far - 0.4)
        });
        // Up to a little above them, for what lies on the ground.
        let mut on = 0.0;
        while !walls && on < far - 1.5 {
            let p = eye + way * on;
            let above = p.y - ground.height(p.x, p.z);
            if above < -0.3 {
                return false;
            }
            on += (above * 0.7).max(0.5);
        }
        !walls
    }

    /// Who or what the pointer is on, whoever is in view before the things behind them.
    pub fn pointed(&self, drawn: &Drawn, camera: &Camera, px: Vec2, size: Vec2) -> Option<Found> {
        let body = drawn.under(camera, px, size, |at| self.seen(camera, at));
        body.map(|hit| hit.who)
            .or_else(|| self.under(camera, px, size))
    }

    /// The thing the pointer is on, `px` from the top left of a view of `size`.
    pub fn under(&self, camera: &Camera, px: Vec2, size: Vec2) -> Option<Found> {
        let (eye, way) = camera.ray(px, size);
        if way.y > -0.01 {
            return None;
        }
        let mut ground = Ground::new(&self.world.nav.mesh, self.world.half_cm);
        // Where the pointer meets the ground: down the line until it is under it.
        let mut far = 0.0_f32;
        let hit = loop {
            let p = eye + way * far;
            let above = p.y - ground.height(p.x, p.z);
            if above < 0.02 {
                break p;
            }
            far += (above * 0.7).max(0.02);
            if far > REACH_M {
                return None;
            }
        };
        let mut best: Option<(f32, Found)> = None;
        for thing in self.all(plan(hit)) {
            let Some((plot, high)) = self.outline(thing) else {
                continue;
            };
            let foot = ground.height(plot.mid.x, plot.mid.y);
            if plot.mid.distance(plan(eye)) > REACH_M {
                continue;
            }
            let Some(at) = enters(eye, way, &plot, [foot - 0.4, foot + high]) else {
                continue;
            };
            // Beds are found through the open front of their shelter, not through its roof, and
            // anything else among fallen sticks.
            let at = match thing {
                Found::Hut(i) => self.wall(i, eye, way, foot).unwrap_or(at + 3.0),
                Found::Pile(_) => at + 1_000.0,
                _ => at,
            };
            if best.is_none_or(|(b, _)| at < b) {
                best = Some((at, thing));
            }
        }
        best.map(|(_, thing)| thing)
    }

    /// What there is of it, or nothing when it is gone.
    pub fn facts(&self, thing: Found) -> Option<Facts> {
        if let Some(facts) = self.living(thing) {
            return Some(facts);
        }
        self.outline(thing)?;
        let of = |id: usize| format!("Forager {}", id + 1);
        let mut lines: Vec<(String, String)> = Vec::new();
        let mut line = |what: &str, much: String| lines.push((what.to_string(), much));
        let sticks = |kg: usize| count(kg, "stick", "sticks");
        let (title, short) = match thing {
            Found::Person(_)
            | Found::Hare(_)
            | Found::Deer(_)
            | Found::Carcass(_)
            | Found::Camp(_)
            | Found::Plant(_) => return None,
            Found::Loose(id) => {
                let n = self.goods(id)?.loose_kg.max(0) as usize;
                line("Sticks", n.to_string());
                line("Weight", kilos(n as f32));
                line("Dropped by", of(id));
                (
                    "Loose sticks",
                    format!("{}, {}", sticks(n), kilos(n as f32)),
                )
            }
            Found::Stack(id) => {
                let n = self.goods(id)?.stacked_kg.max(0) as usize;
                line("Sticks", n.to_string());
                line("Weight", kilos(n as f32));
                line("Belongs to", self.household(id));
                (
                    "Stacked firewood",
                    format!("{}, {}", sticks(n), kilos(n as f32)),
                )
            }
            Found::CampWood(id) => {
                let group = self.snap.groups.iter().find(|g| g.id == id)?;
                let n = group.fire_wood_kg.max(0) as usize;
                line("Sticks", n.to_string());
                line("Weight", kilos(n as f32));
                line("Belongs to", format!("Group {}", id + 1));
                (
                    "Camp firewood",
                    format!("{}, {}", sticks(n), kilos(n as f32)),
                )
            }
            Found::Pile(i) => {
                let n = self.pile_kg(i);
                line("Sticks", n.to_string());
                line("Weight", kilos(n as f32));
                (
                    "Fallen sticks",
                    format!("{}, {}", sticks(n), kilos(n as f32)),
                )
            }
            Found::Skins(id) => {
                let skins = self.goods(id)?.skins;
                let mut short = Vec::new();
                for (n, what) in [
                    (skins.fresh, "fresh"),
                    (skins.drying, "drying"),
                    (skins.stiff, "dry and stiff"),
                ] {
                    if n > 0 {
                        line(&capital(what), n.to_string());
                        short.push(format!("{n} {what}"));
                    }
                }
                let inside = self.goods(id)?.skins_inside;
                if inside > 0 {
                    line("Under their roof", inside.to_string());
                }
                line("Belongs to", of(id));
                ("Hare skins", short.join(", "))
            }
            Found::Trap(x, z) => {
                let trap = self.trap(x, z)?;
                let how = match (trap.holds, trap.set) {
                    _ if trap.built < 1.0 => {
                        format!("being built, {:.0}% done", trap.built * 100.0)
                    }
                    (Some(_), _) => "a hare is in it".to_string(),
                    (None, true) => "set".to_string(),
                    (None, false) => "fallen shut, empty".to_string(),
                };
                line("Now", how.clone());
                ("Hare trap", how)
            }
            Found::Set(id) => {
                let set = self.snap.sets.iter().find(|s| s.id == id)?;
                let fish = kilos(set.fish.iter().map(|f| f.kg).sum());
                let (title, how) = match set.kind {
                    SetKind::Basket => ("Basket trap", format!("{fish} of fish in it")),
                    SetKind::Net => ("Fishing net", format!("{fish} of fish in it")),
                    SetKind::Nooses => (
                        "Nooses for ducks",
                        count(set.ducks, "duck in them", "ducks in them"),
                    ),
                };
                if set.kind == SetKind::Net {
                    line("Size", format!("{} square metres", set.m2));
                }
                line("Now", how.clone());
                line("Belongs to", of(set.owner));
                (title, how)
            }
            Found::Heaps(id) => {
                let much = kilos(self.goods(id)?.beside_kg);
                line("Nuts", much.clone());
                line("Kept on", "the bare ground, for want of room".to_string());
                line("Belongs to", self.household(id));
                ("Nuts beside a store", much)
            }
            Found::Store(id) => {
                let g = self.goods(id)?;
                let mut short = Vec::new();
                for food in FoodKind::ALL {
                    let kg = g.food_kg[food.index()];
                    if kg > 0.0 {
                        line(food_name(food), kilos(kg));
                        short.push(format!("{} {}", kilos(kg), food_name(food).to_lowercase()));
                    }
                }
                for (n, one, many) in [
                    (g.axes, "axe", "axes"),
                    (g.fish_spears, "fishing spear", "fishing spears"),
                    (g.digging_sticks, "digging stick", "digging sticks"),
                    (g.stones, "stone", "stones"),
                    (g.logs, "log", "logs"),
                    (g.flakes, "stone flake", "stone flakes"),
                    (g.trays, "bark tray", "bark trays"),
                    (g.sets[0], "basket trap", "basket traps"),
                    (g.sets[1], "square metre of net", "square metres of net"),
                    (g.sets[2], "row of nooses", "rows of nooses"),
                ] {
                    if n > 0 {
                        let much = count(n as usize, one, many);
                        line("Beside it", much.clone());
                        short.push(much);
                    }
                }
                if g.tied_m > 0.0 {
                    let much = format!("{:.1} m of bark strip and cord", g.tied_m);
                    line("Beside it", much.clone());
                    short.push(much);
                }
                if let Some(held) = g.bucket {
                    line("Beside it", held.words());
                    short.push(held.words());
                }
                let kept = match g.tier {
                    StoreTier::Heap => "a heap on the ground",
                    StoreTier::Floor => "a floor of sticks",
                    StoreTier::Crib => "a floor with walls of sticks",
                };
                line("Kept on", format!("{kept}, {:.0}% full", g.taken * 100.0));
                if g.beside_kg > 0.0 {
                    line("No room for", format!("{} of the nuts", kilos(g.beside_kg)));
                }
                if let Some((tier, share)) = g.store_begun {
                    let what = match tier {
                        StoreTier::Heap | StoreTier::Floor => "a floor of sticks",
                        StoreTier::Crib => "walls round the floor",
                    };
                    line("Building", format!("{what}, {:.0}% done", share * 100.0));
                }
                line("Belongs to", self.household(id));
                if short.is_empty() {
                    short.push("empty".to_string());
                }
                ("Store", short.join(", "))
            }
            Found::Rack(id, i) => {
                let g = self.goods(id)?;
                line("Belongs to", self.household(id));
                match g.rack_begun {
                    Some(share) if i >= g.racks.max(0) as usize => {
                        line("Built", format!("{:.0}%", share * 100.0));
                        let short = format!("being built, {:.0}% done", share * 100.0);
                        ("Drying rack", short)
                    }
                    _ => {
                        let here: Vec<Hung> = (food_hanging(&g).into_iter())
                            .filter(|(_, spot)| spot.rack == i)
                            .map(|(hung, _)| hung)
                            .collect();
                        let of = |kind| here.iter().filter(|h| h.piece.flesh == kind).count();
                        let (fish, halves) = (of(Flesh::Fish), of(Flesh::Hare));
                        let cuts = of(Flesh::Venison);
                        let mut short = count(fish, "fish", "fish");
                        line("Fish", fish.to_string());
                        if cuts > 0 {
                            short +=
                                &format!(", {}", count(cuts, "cut of venison", "cuts of venison"));
                            line("Cuts of venison", cuts.to_string());
                        }
                        let roots = of(Flesh::Root);
                        if roots > 0 {
                            short += &format!(
                                ", {}",
                                count(roots, "bunch of roots", "bunches of roots")
                            );
                            line("Bunches of roots", roots.to_string());
                        }
                        let ducks = of(Flesh::Duck);
                        if ducks > 0 {
                            short += &format!(", {}", count(ducks, "duck", "ducks"));
                            line("Ducks", ducks.to_string());
                        }
                        if halves > 0 {
                            short += &format!(", {}", count(halves, "half hare", "half hares"));
                            line("Halves of hare", halves.to_string());
                        }
                        if !here.is_empty() {
                            let kg: f32 = here.iter().map(|h| h.piece.kg).sum();
                            let dry = here.iter().map(|h| h.dry * h.piece.kg).sum::<f32>() / kg;
                            line("Weight when fresh", kilos(kg));
                            line("Dried so far", format!("{:.0}%", dry * 100.0));
                        }
                        ("Drying rack", short)
                    }
                }
            }
            Found::Bed(id) => {
                let g = self.goods(id)?;
                let full = self.world.bed_leaves_max as f32;
                let kg = g.bed_share * full;
                let heap = litter(kg, g.bed_bracken);
                line("Bedding", heap.clone());
                line("A full bed", kilos(full));
                let hides = count(g.skins.soft, "hide", "hides");
                line("Soft hides", hides.clone());
                line("Belongs to", of(id));
                let short = match (kg > 0.0, g.skins.soft > 0) {
                    (true, true) => format!("{heap} under {hides}"),
                    (false, true) => hides,
                    _ => heap,
                };
                let ferns = kg * g.bed_bracken;
                let name = bed_name(kg - ferns > 0.05, ferns > 0.05, g.skins.soft > 0);
                (name, short)
            }
            Found::Hut(i) => {
                let hut = self.snap.huts.get(i)?;
                let share = self.works.covers.get(&i).copied().unwrap_or(hut.covered);
                let sleepers = |n: usize| count(n, "sleeper", "sleepers");
                let under = (self.snap.persons.iter())
                    .filter(|p| p.roof == Some(i))
                    .count();
                if hut.sleeps > 0 {
                    line("Room for", sleepers(hut.sleeps));
                    line("Sleep here", count(under, "person", "people"));
                    line("Cover", litter(share * hut.cover_kg as f32, hut.bracken));
                    line("Covered", format!("{:.0}%", share * 100.0));
                    let inside = Inside::of(self.snap, &self.works.goods, i);
                    if inside.wood_kg > 0 {
                        line("Firewood inside", kilos(inside.wood_kg as f32));
                    }
                    if inside.food_kg() > 0.0 {
                        line("Food inside", kilos(inside.food_kg()));
                    }
                    if inside.skins > 0 {
                        line("Skins drying inside", inside.skins.to_string());
                    }
                }
                if let Some(ruin) = hut.ruin {
                    // Sheets laid ready for a shelter are no ruin.
                    let title = if ruin.laid {
                        line("Laid here", days_ago(ruin.days));
                        "Bark for a shelter".to_string()
                    } else {
                        line("Came down", days_ago(ruin.days));
                        format!("Fallen {}", kind_name(hut.tier).to_lowercase())
                    };
                    line("Poles left", kilos(hut.wood_kg as f32));
                    if hut.whole[0] > 0.0 {
                        line("Bark left", format!("{:.0} m²", hut.bark_m2));
                    }
                    if hut.whole[1] > 0.0 {
                        line("Logs left", hut.logs.to_string());
                    }
                    line("Built by", of(hut.builder_id));
                    return Some(Facts {
                        title,
                        short: days_ago(ruin.days),
                        lines,
                    });
                }
                let (now, will) = (hut.now(), hut.will());
                if now.is_some() {
                    let wear = &hut.wear;
                    for (what, k, there) in [
                        ("Poles gone bad", POLES, true),
                        ("Ties gone loose", TIES, true),
                        ("Bark split", BARK, hut.whole[0] > 0.0),
                        ("Posts rotted", LOGS, hut.whole[1] > 0.0),
                    ] {
                        if there {
                            line(what, format!("{:.0}%", wear.bad[k] * 100.0));
                        }
                    }
                    if let Some(up) = wear.mending {
                        line("Being mended", format!("{:.0}% done", up * 100.0));
                    }
                    let new = wear.renewed.into_iter().fold(0.0, f32::max);
                    if new > 0.0 {
                        line("Mended so far", format!("{:.0}% new parts", new * 100.0));
                    }
                }
                if hut.becomes != hut.tier {
                    line("Becomes", kind_name(will.tier).to_string());
                }
                if now != Some(will) {
                    line("Going up, for", sleepers(will.places));
                    line("Work done", format!("{:.0}%", hut.up * 100.0));
                }
                let poles = kilos(hut.wood_kg as f32);
                let all = kilos(hut.frame_kg[1] as f32);
                line("Poles", format!("{poles} of {all}"));
                let [bark, logs] = hut.whole;
                if bark > 0.0 {
                    line("Bark", format!("{:.0} of {bark:.0} m²", hut.bark_m2));
                }
                if logs > 0.0 {
                    line("Logs", format!("{} of {logs:.0}", hut.logs));
                }
                line("Built by", of(hut.builder_id));
                if hut.abandoned {
                    line("Left behind", "nobody lives here".to_string());
                }
                let short = if now.is_some_and(|s| s.tier.closed()) {
                    format!("for {}", hut.sleeps)
                } else if hut.sleeps > 0 {
                    format!("for {}, {:.0}% covered", hut.sleeps, share * 100.0)
                } else {
                    format!("for {}, frame {:.0}% done", hut.planned, hut.up * 100.0)
                };
                (kind_name(now.unwrap_or(will).tier), short)
            }
            Found::Left(x, z) => {
                let left = self.left(x, z)?;
                let stones = count(left.stones.max(0) as usize, "stone", "stones");
                if left.stones > 0 {
                    line("Stones", format!("{stones}, for whoever takes them"));
                }
                if left.owners.is_empty() {
                    ("Stones left behind", stones)
                } else {
                    let much = kilos(left.kg);
                    line("Food", much.clone());
                    line(
                        "Kept on",
                        "the bare ground, where they lived before".to_string(),
                    );
                    let whose = left.owners.iter().map(|&id| self.household(id));
                    line("Belongs to", whose.collect::<Vec<_>>().join(", "));
                    ("Food at an old home", much)
                }
            }
            Found::Grave(person) => {
                let g = self.snap.graves.iter().find(|g| g.person == person)?;
                let names = |ids: Vec<usize>| {
                    let all: Vec<String> = ids.into_iter().map(of).collect();
                    all.join(", ")
                };
                line(
                    "Who",
                    format!("{}, {:.0} years old", of(person), g.age_years.floor()),
                );
                line("Died", days_ago(g.days_dead));
                match g.buried {
                    Some((days, _)) => {
                        line("Buried", days_ago(days));
                        line("By", names(g.hands.iter().map(|h| h.0).collect()));
                        let minutes: i64 = g.hands.iter().map(|h| h.1).sum();
                        line("Work", format!("{:.1} hours", minutes as f32 / 60.0));
                        for (giver, gift) in &g.gifts {
                            let what = match gift {
                                Offering::Antler => "a pair of antlers",
                                Offering::Axe(_) => "an axe",
                            };
                            line("Laid in", format!("{what}, by {}", of(*giver)));
                        }
                        if g.stood > 0 {
                            line("Stood here", count(g.stood, "person", "people"));
                        }
                    }
                    None if g.way.is_some() => {
                        line(
                            "Being buried by",
                            names(g.hands.iter().map(|h| h.0).collect()),
                        );
                        line("Grave", format!("{:.0}% done", g.done * 100.0));
                    }
                    None => line("Buried", "not yet".to_string()),
                }
                if g.wood_kg > 0 {
                    line("Branches over it", kilos(g.wood_kg as f32));
                }
                let title = if g.way.is_some() {
                    "Grave"
                } else {
                    "Someone dead"
                };
                (title, of(person))
            }
            Found::Fire(x, z) => {
                let fire = self.camps.fires.iter().find(|f| key_of(f.at) == (x, z))?;
                let state = if fire.lit { "burning" } else { "out" };
                line("Fire", state.to_string());
                line("Spits", fire.spits.to_string());
                if let Some(camp) = fire.camp {
                    line("Wood beside it", kilos(fire.wood_kg as f32));
                    line("Belongs to", format!("Group {}", camp + 1));
                }
                let wood = match fire.camp {
                    Some(_) => format!(", {} of wood beside it", kilos(fire.wood_kg as f32)),
                    None => String::new(),
                };
                ("Hearth", format!("{state}{wood}"))
            }
        };
        Some(Facts {
            title: title.to_string(),
            short,
            lines,
        })
    }
}

/// What someone lies on.
pub fn bed_name(leaves: bool, bracken: bool, hides: bool) -> &'static str {
    if bracken {
        return match (leaves, hides) {
            (false, false) => "Bed of bracken",
            (true, false) => "Bed of leaves and bracken",
            (false, true) => "Hides over bracken",
            (true, true) => "Hides over leaves and bracken",
        };
    }
    match (leaves, hides) {
        (false, false) => "Bare ground",
        (true, false) => "Bed of leaves",
        (false, true) => "Hides on the ground",
        (true, true) => "Hides over leaves",
    }
}

pub fn capital(what: &str) -> String {
    let (first, rest) = what.split_at(1);
    first.to_uppercase() + rest
}

fn food_name(food: FoodKind) -> &'static str {
    match food {
        FoodKind::Berries => "Berries",
        FoodKind::Nuts => "Nuts",
        FoodKind::Fish => "Fresh fish",
        FoodKind::DriedFish => "Dried fish",
        FoodKind::CookedFish => "Cooked fish",
        FoodKind::Hare => "Fresh hare",
        FoodKind::DriedHare => "Dried hare",
        FoodKind::CookedHare => "Cooked hare",
        FoodKind::Venison => "Fresh venison",
        FoodKind::DriedVenison => "Dried venison",
        FoodKind::CookedVenison => "Cooked venison",
        FoodKind::Roots => "Fresh roots",
        FoodKind::CookedRoots => "Roasted roots",
        FoodKind::DriedRoots => "Dried roots",
        FoodKind::Acorns => "Bitter acorns",
        FoodKind::SweetAcorns => "Rinsed acorns",
        FoodKind::Mushrooms => "Mushrooms",
        FoodKind::BadMushrooms => "Mushrooms (poisonous)",
        FoodKind::Duck => "Fresh duck",
        FoodKind::CookedDuck => "Cooked duck",
        FoodKind::DriedDuck => "Dried duck",
        FoodKind::Eggs => "Duck eggs",
    }
}

/// How far along the line it goes into the box over `plot`, if it does.
fn enters(eye: Vec3, way: Vec3, plot: &Plot, [low, high]: [f32; 2]) -> Option<f32> {
    let right = crate::camp::right_of(plot.way);
    let from = plan(eye) - plot.mid;
    let flat = plan(way);
    let axes = [
        (from.dot(right), flat.dot(right), -plot.half.x, plot.half.x),
        (
            from.dot(plot.way),
            flat.dot(plot.way),
            -plot.half.y,
            plot.half.y,
        ),
        (eye.y, way.y, low, high),
    ];
    let (mut first, mut last) = (0.0_f32, f32::INFINITY);
    for (at, goes, a, b) in axes {
        if goes.abs() < 1e-6 {
            if at < a || at > b {
                return None;
            }
            continue;
        }
        let (s, t) = ((a - at) / goes, (b - at) / goes);
        first = first.max(s.min(t));
        last = last.min(s.max(t));
    }
    (first <= last).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_of_sight_finds_the_box_it_goes_through() {
        let plot = Plot {
            mid: Vec2::new(4.0, 0.0),
            way: Vec2::new(0.6, 0.8),
            half: Vec2::new(1.0, 0.5),
        };
        let eye = Vec3::new(4.0, 10.0, 0.0);
        assert_eq!(enters(eye, Vec3::NEG_Y, &plot, [0.0, 0.5]), Some(9.5));
        let beside = Vec3::new(5.5, 10.0, 0.0);
        assert_eq!(enters(beside, Vec3::NEG_Y, &plot, [0.0, 0.5]), None);
        let slanted = (Vec3::new(4.0, 0.2, 0.0) - Vec3::new(-6.0, 5.0, 3.0)).normalize();
        let from = Vec3::new(-6.0, 5.0, 3.0);
        assert!(enters(from, slanted, &plot, [0.0, 0.5]).is_some());
    }

    #[test]
    fn amounts_are_told_in_plain_words() {
        assert_eq!(kilos(8.0), "8 kg");
        assert_eq!(kilos(2.34), "2.3 kg");
        assert_eq!(leaves(8.0), "8 kg of leaves (about 8,000)");
        assert_eq!(leaves(0.4), "0.4 kg of leaves (about 400)");
        assert_eq!(litter(8.0, 1.0), "8 kg of bracken");
        let both = "2 kg of leaves (about 2,000) and 6 kg of bracken";
        assert_eq!(litter(8.0, 0.75), both);
        assert_eq!(litter(8.0, 0.0), leaves(8.0));
        assert_eq!(count(1, "stick", "sticks"), "1 stick");
    }

    #[test]
    fn everything_in_a_camp_can_be_pointed_at_and_tells_what_the_engine_holds() {
        use crate::plants::PlantsSeen;
        use crate::settings::RunSettings;
        use crate::snapshot::{
            HistoryCache, extract_live_snapshot, extract_static_world, take_bed,
        };
        use valley_core::engine::{
            ValleyWorkspace, advance_valley_with_cache, create_valley_with_shore,
        };
        use valley_core::units::Minute;

        let settings = RunSettings {
            world_km: 2,
            founders: 12,
            ..RunSettings::default()
        };
        let cfg = settings.to_valley_config().expect("valid").skilled();
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = create_valley_with_shore(cfg, true).expect("valley");
        let bed = take_bed(&mut state);
        let mut workspace = ValleyWorkspace::for_valley(&state);
        // Two of them are a couple.
        let (hearth, group_id) = (state.foragers[0].hearth, state.foragers[0].group_id);
        for id in [0, 1] {
            let p = &mut state.foragers[id];
            p.partner_id = Some(1 - id);
            (p.hearth, p.position, p.group_id) = (hearth, hearth, group_id);
        }
        advance_valley_with_cache(&mut state, Minute(3 * 1_440 + 720), &mut workspace);
        let world = extract_static_world(1, &state, bed);
        let mut seen = PlantsSeen::new(&state);
        let history = &mut HistoryCache::default();
        let snap = extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        let mut camps = Camps::default();
        camps.update(&world, &snap);
        let works = Works::default();
        let scene = Scene {
            world: &world,
            snap: &snap,
            camps: &camps,
            works: &works,
            second: snap.minute as f64 * 60.0,
        };
        let size = Vec2::new(1_200.0, 800.0);
        let mut ground = Ground::new(&world.nav.mesh, half_cm);
        let (mut found, mut all, mut shared) = (0, 0, 0);
        for thing in scene.all(Vec2::splat(1e6)) {
            let Some((plot, high)) = scene.outline(thing) else {
                continue;
            };
            let foot = ground.height(plot.mid.x, plot.mid.y);
            let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
            camera.target = Vec3::new(plot.mid.x, foot + high * 0.5, plot.mid.y);
            (camera.distance, camera.pitch) = (8.0, 1.3);
            // Shelters from behind, and beds from their feet.
            let from = match thing {
                Found::Hut(_) => -plot.way,
                Found::Bed(_) => {
                    camera.pitch = 0.6;
                    plot.way
                }
                _ => Vec2::from_angle(1.19),
            };
            camera.yaw = from.x.atan2(from.y);
            let (px, _) = camera
                .project_to_screen(camera.target, size)
                .expect("in view");
            all += 1;
            let under = scene.under(&camera, px, size);
            // A closed shelter hides the bed in it.
            let hidden = matches!((thing, under), (Found::Bed(_), Some(Found::Hut(i)))
                if snap.huts[i].now().is_some_and(|s| s.tier.closed()));
            found += usize::from(under == Some(thing) || hidden);
            let facts = scene.facts(thing).expect("facts");
            assert!(
                !facts.short.is_empty() && !facts.lines.is_empty(),
                "{thing:?}"
            );
            let sticks = |kg: i32| {
                facts
                    .lines
                    .contains(&("Sticks".to_string(), kg.to_string()))
            };
            if let Found::Stack(id) | Found::Store(id) | Found::Rack(id, _) = thing {
                let whose = facts.lines.iter().find(|(what, _)| what == "Belongs to");
                let whose = &whose.expect("an owner").1;
                let all = state.foragers.iter();
                let all: Vec<_> = all.filter(|p| p.alive && p.household == id).collect();
                shared += usize::from(all.len() > 1);
                for p in all {
                    let mut names = whose.split([',', ' ']);
                    let name = (p.id + 1).to_string();
                    assert!(names.any(|n| n == name), "{whose} without {name}");
                }
            }
            match thing {
                Found::Stack(id) => {
                    // The rest is under their roof.
                    let p = &state.foragers[id];
                    let inside = p.kept.wood_inside.0.min(p.stacked.0);
                    assert!(sticks(p.stacked.0 - inside), "{facts:?}");
                }
                Found::Bed(id) => {
                    let p = &state.foragers[id];
                    let ferns = p.bed.bracken.0;
                    let kg = p.bed.leaves.0 - ferns;
                    let starts = if kg > 0 {
                        format!("{kg} kg of leaves")
                    } else if ferns > 0 {
                        format!("{ferns} kg of bracken")
                    } else {
                        count(p.skins.soft as usize, "hide", "hides")
                    };
                    assert!(facts.short.starts_with(&starts), "{facts:?}");
                    assert_eq!(facts.title, bed_name(kg > 0, ferns > 0, p.skins.soft > 0));
                }
                _ => {}
            }
        }
        println!("{found} of {all}, {shared} of a household");
        assert!(shared > 0);
        assert!(all > 20 && found * 10 >= all * 9, "{found} of {all}");
    }

    #[test]
    fn a_grave_can_be_pointed_at_and_tells_who_lies_there() {
        let settings = crate::settings::RunSettings {
            world_km: 2,
            founders: 12,
            ..Default::default()
        };
        let cfg = settings.to_valley_config().expect("valid");
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = valley_core::engine::create_valley_with_shore(cfg, true).expect("valley");
        let bed = crate::snapshot::take_bed(&mut state);
        let world = crate::snapshot::extract_static_world(1, &state, bed);
        let mut seen = crate::plants::PlantsSeen::new(&state);
        let history = &mut crate::snapshot::HistoryCache::default();
        let mut snap =
            crate::snapshot::extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        let home = plan(Vec3::from_array(snap.persons[0].world_pos));
        let at = home + Vec2::new(40.0, 0.0);
        snap.graves = vec![crate::graves::GraveSnap {
            person: 4,
            group_id: None,
            height_cm: 165,
            weight_kg: 60,
            age_years: 31.4,
            at,
            days_dead: 200.0,
            carrier: None,
            way: Some(valley_core::burial::Way::Pit),
            done: 1.0,
            wood_kg: 0,
            buried: Some((199.0, 2.2)),
            hands: vec![(0, 90), (2, 150)],
            gifts: vec![(2, Offering::Antler)],
            stood: 3,
        }];
        let mut camps = Camps::default();
        camps.update(&world, &snap);
        let works = Works::default();
        let scene = Scene {
            world: &world,
            snap: &snap,
            camps: &camps,
            works: &works,
            second: snap.minute as f64 * 60.0,
        };
        let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
        let foot = Ground::new(&world.nav.mesh, half_cm).height(at.x, at.y);
        camera.target = Vec3::new(at.x, foot + 0.1, at.y);
        (camera.distance, camera.pitch) = (8.0, 1.3);
        let size = Vec2::new(1_200.0, 800.0);
        let (px, _) = camera
            .project_to_screen(camera.target, size)
            .expect("in view");
        assert_eq!(scene.under(&camera, px, size), Some(Found::Grave(4)));
        let facts = scene.facts(Found::Grave(4)).expect("facts");
        let told = |what: &str| {
            let line = facts.lines.iter().find(|(name, _)| name == what);
            line.map_or("", |(_, said)| said.as_str())
        };
        assert!(told("Who").ends_with("31 years old"), "{facts:?}");
        assert!(
            told("By").contains('1') && told("By").contains('3'),
            "{facts:?}"
        );
        assert_eq!(told("Work"), "4.0 hours");
        assert!(
            told("Laid in").starts_with("a pair of antlers"),
            "{facts:?}"
        );
        assert_eq!(told("Stood here"), "3 people");
    }

    #[test]
    fn a_roof_hides_who_is_under_it_from_behind_and_not_from_the_open_front() {
        let settings = crate::settings::RunSettings {
            world_km: 2,
            founders: 12,
            ..Default::default()
        };
        let cfg = settings.to_valley_config().expect("valid").skilled();
        let half_cm = cfg.valley_size_cm.0 as f32 * 0.5;
        let mut state = valley_core::engine::create_valley_with_shore(cfg, true).expect("valley");
        let bed = crate::snapshot::take_bed(&mut state);
        let mut workspace = valley_core::engine::ValleyWorkspace::for_valley(&state);
        // Later they have closed all their shelters, or used the poles of the open ones again.
        let noon = valley_core::units::Minute(1_440 + 720);
        valley_core::engine::advance_valley_with_cache(&mut state, noon, &mut workspace);
        let world = crate::snapshot::extract_static_world(1, &state, bed);
        let mut seen = crate::plants::PlantsSeen::new(&state);
        let history = &mut crate::snapshot::HistoryCache::default();
        let mut snap =
            crate::snapshot::extract_live_snapshot(&state, half_cm, None, 0.0, history, &mut seen);
        for hut in &mut snap.huts {
            hut.covered = 1.0;
        }
        let (camps, works) = (Camps::default(), Works::default());
        let scene = Scene {
            world: &world,
            snap: &snap,
            camps: &camps,
            works: &works,
            second: 0.0,
        };
        let mut open = 0;
        for (i, hut) in snap.huts.iter().enumerate() {
            let Some((plot, _)) = scene.outline(Found::Hut(i)) else {
                continue;
            };
            let Some(stands) = hut.now() else {
                continue;
            };
            let closed = stands.tier.closed();
            let mut camera = Camera::for_valley(world.valley_size_m, world.mean_height_m);
            let foot = Ground::new(&world.nav.mesh, half_cm).height(plot.mid.x, plot.mid.y);
            let sleeper = Vec3::new(plot.mid.x, foot + 0.3, plot.mid.y);
            (camera.target, camera.distance, camera.pitch) = (sleeper, 8.0, 0.35);
            camera.yaw = plot.way.x.atan2(plot.way.y);
            assert_eq!(
                scene.seen(&camera, sleeper),
                !closed,
                "from the front of {i}"
            );
            camera.yaw += std::f32::consts::PI;
            assert!(!scene.seen(&camera, sleeper), "from behind {i}");
            open += usize::from(!closed);
        }
        assert!(open > 0, "{} shelters", snap.huts.len());
    }
}
