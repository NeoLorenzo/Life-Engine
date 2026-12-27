//! Deer that people killed. Each lies where its own way brought it, until it is cut up or rots.
//! Whoever knows of it can cut meat off it with a flake and carry it home, with its hide, antlers,
//! sinews and some bones.

use crate::burial::antlers_in_graves;
use crate::config::ValleyConfig;
use crate::cord::cut;
use crate::deer::{Antlers, Deer, Species, shoulder_mm};
use crate::engine::{Forager, ValleyState};
use crate::food::{FoodKind, FoodLot, add_lots, spoiled_by};
use crate::forager::load_of_forager;
use crate::geometry::distance;
use crate::hunting::Way;
use crate::shots::Missile;
use crate::tasks::{TaskKind, load_kg};
use crate::units::{Kcal, Minute, PointCm};

/// Live weight of a grown animal in kg, males and then females, and the share of it that is meat
/// and other soft food, bone and sinew, in thousandths. Sources in `docs/CALIBRATION.md`.
const RED_KG: [i64; 2] = [170, 110];
const ROE_KG: [i64; 2] = [26, 24];
const FOOD_PER_MILLE: [i64; 2] = [450, 500];
const BONE_PER_MILLE: i64 = 75;
const SINEW_PER_MILLE: i64 = 2;

/// What there is on a deer besides food.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Remains {
    pub hides: i32,
    pub antlers: i32,
    pub bone_grams: i32,
    pub sinew_grams: i32,
}

impl Remains {
    pub const fn plus(self, other: Self) -> Self {
        Self {
            hides: self.hides + other.hides,
            antlers: self.antlers + other.antlers,
            bone_grams: self.bone_grams + other.bone_grams,
            sinew_grams: self.sinew_grams + other.sinew_grams,
        }
    }

    pub fn is_nothing(self) -> bool {
        self == Self::default()
    }

    pub const fn all(self) -> [i64; 4] {
        [
            self.hides as i64,
            self.antlers as i64,
            self.bone_grams as i64,
            self.sinew_grams as i64,
        ]
    }
}

/// A dead deer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carcass {
    /// The number the deer had.
    pub deer: u32,
    pub species: Species,
    pub female: bool,
    pub birth: Minute,
    /// Its height at the shoulder, and its antlers.
    pub tall_mm: i32,
    pub antlers: Antlers,
    pub at: PointCm,
    pub facing: (i32, i32),
    pub died: Minute,
    /// Food on it when it fell, and now.
    pub whole: Kcal,
    pub left: Kcal,
    /// What else is still on it.
    pub remains: Remains,
    /// Minutes of work put into it.
    pub worked: i64,
    /// Who hit it, and who hunted with them.
    pub by: Vec<usize>,
    /// What they hit it with.
    pub missile: Missile,
    /// Who knows that it lies here.
    pub known_to: Vec<usize>,
    /// Where it left blood and tracks between the hit and its end, each with its second.
    pub trail: Vec<(i64, PointCm)>,
}

#[derive(Debug, Clone, Default)]
pub struct Carcasses {
    /// In the order in which they fell.
    pub list: Vec<Carcass>,
    /// Food on all that fell, and what of it was cut off and what rotted.
    pub fell: i64,
    pub cut: i64,
    pub rotted: i64,
    /// The rest of all that fell, and what of it people took and what was left lying.
    pub had: [i64; 4],
    pub taken: [i64; 4],
    pub wasted: [i64; 4],
}

/// What a deer weighs in grams.
pub fn grams(config: &ValleyConfig, deer: &Deer, minute: Minute) -> i64 {
    let sex = usize::from(deer.female);
    let full = match deer.species {
        Species::Red => RED_KG,
        Species::Roe => ROE_KG,
    }[sex];
    // Weight goes with the cube of height.
    let tall = i64::from(deer.shoulder_mm(config, minute));
    let grown = i64::from(shoulder_mm(deer.species, deer.female, 6_000));
    full * 1_000 * tall * tall / grown * tall / grown / grown
}

impl Carcass {
    pub(crate) fn of(
        config: &ValleyConfig,
        deer: &Deer,
        died: Minute,
        at: PointCm,
        facing: (i32, i32),
        trail: Vec<(i64, PointCm)>,
    ) -> Self {
        let grams = grams(config, deer, died);
        let food = grams * FOOD_PER_MILLE[deer.species as usize] / 1_000;
        let whole = Kcal((food * i64::from(config.venison_kcal_per_kg.0) / 1_000) as i32);
        let antlers = deer.antlers(config, died);
        Self {
            deer: deer.id,
            species: deer.species,
            female: deer.female,
            birth: deer.birth,
            tall_mm: deer.shoulder_mm(config, died),
            antlers,
            at,
            facing,
            died,
            whole,
            left: whole,
            remains: Remains {
                hides: 1,
                antlers: if antlers == Antlers::Hard { 2 } else { 0 },
                bone_grams: (grams * BONE_PER_MILLE / 1_000) as i32,
                sinew_grams: (grams * SINEW_PER_MILLE / 1_000) as i32,
            },
            worked: 0,
            by: Vec::new(),
            missile: Missile::Spear,
            known_to: Vec::new(),
            trail,
        }
    }
}

/// How near somebody stands to cut.
const AT_IT_CM: i32 = 200;
/// Work on a carcass: skinning takes a quarter of it.
const LEAST_WORK: i64 = 27;
const KCAL_PER_MINUTE: i64 = 1_180;
/// Bone that people take along to make things of.
const BONES_GRAMS: i32 = 2_000;

impl Carcass {
    /// Minutes to skin it and to cut it all up. A stag takes about an hour and a half.
    const fn work(&self) -> i64 {
        LEAST_WORK + self.whole.0 as i64 / KCAL_PER_MINUTE
    }

    const fn skinning(&self) -> i64 {
        self.work() / 4
    }

    fn food_in(&self, minutes: i64) -> i64 {
        i64::from(self.whole.0) * minutes / (self.work() - self.skinning())
    }

    /// What some more minutes of work cut off of it, for somebody with so much room for it.
    fn gives(&self, minutes: i64, room: i64) -> i64 {
        let cutting = self.worked + minutes - self.worked.max(self.skinning());
        let most = room.min(i64::from(self.left.0));
        self.food_in(cutting.max(0)).min(most).max(0)
    }

    /// Whether the hide is still on it after that, and the food.
    pub fn after(&self, minutes: i64, room: i64) -> (bool, Kcal) {
        let hide = self.remains.hides > 0 && self.worked + minutes < self.skinning();
        let left = i64::from(self.left.0) - self.gives(minutes, room);
        (hide, Kcal(left as i32))
    }

    pub const fn meat(&self, kcal: Kcal) -> FoodLot {
        FoodLot::new(FoodKind::Venison, kcal, self.died)
    }
}

impl Carcasses {
    pub(crate) fn add(&mut self, carcass: Carcass) {
        self.fell += i64::from(carcass.whole.0);
        for (had, v) in self.had.iter_mut().zip(carcass.remains.all()) {
            *had += v;
        }
        self.list.push(carcass);
    }

    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        for v in [self.fell, self.cut, self.rotted]
            .into_iter()
            .chain(self.taken)
        {
            write(v);
        }
        for c in &self.list {
            write(i64::from(c.deer));
            write(i64::from(c.at.x.0));
            write(i64::from(c.at.y.0));
            write(i64::from(c.left.0));
        }
    }
}

/// How much more meat somebody can carry: whole legs over the shoulder.
pub fn meat_room(config: &ValleyConfig, person: &Forager) -> i64 {
    let kg = person.nature.load_capacity_kg.0 - load_kg(config, &load_of_forager(person)).0;
    i64::from(kg.max(0)) * i64::from(config.venison_kcal_per_kg.0)
}

/// The carcass that somebody stands by and that still has food on it.
fn beside(state: &ValleyState, id: usize) -> Option<usize> {
    let here = state.foragers[id].position;
    let list = state.carcasses.list.iter();
    list.enumerate()
        .find(|(_, c)| c.left.0 > 0 && distance(c.at, here).0 <= AT_IT_CM)
        .map(|(i, _)| i)
}

/// Minutes until somebody has cut off all they can carry, or all there is.
pub(crate) fn cutting_left(state: &ValleyState, id: usize) -> i64 {
    let Some(i) = beside(state, id) else { return 1 };
    let c = &state.carcasses.list[i];
    let food = meat_room(&state.config, &state.foragers[id]).min(i64::from(c.left.0));
    let per_minute = c.food_in(1).max(1);
    (c.skinning() - c.worked).max(0) + food.div_euclid(per_minute) + 1
}

/// Somebody has worked on the carcass by them for some minutes. Returns the food they cut off.
pub(crate) fn cut_up(state: &mut ValleyState, id: usize, minutes: i64) -> i64 {
    let Some(i) = beside(state, id) else { return 0 };
    cut(state, id, minutes);
    let room = meat_room(&state.config, &state.foragers[id]);
    let c = &mut state.carcasses.list[i];
    let kcal = c.gives(minutes, room);
    let before = c.worked;
    c.worked += minutes;
    let mut bag = Remains::default();
    if before < c.skinning() && c.worked >= c.skinning() {
        bag.hides = std::mem::take(&mut c.remains.hides);
    }
    c.left.0 -= kcal as i32;
    if c.left.0 == 0 {
        bag.antlers = std::mem::take(&mut c.remains.antlers);
        bag.sinew_grams = std::mem::take(&mut c.remains.sinew_grams);
        bag.bone_grams = c.remains.bone_grams.min(BONES_GRAMS);
        c.remains.bone_grams -= bag.bone_grams;
    }
    let meat = c.meat(Kcal(kcal as i32));
    let (by, missile) = (c.by.clone(), c.missile);
    let way = if by.len() > 1 {
        Way::Together
    } else {
        Way::Alone
    };
    for &hunter in &by {
        state.foragers[hunter].hunting.ledger(missile, way).kcal += kcal / by.len() as i64;
    }
    state.carcasses.cut += kcal;
    for (taken, v) in state.carcasses.taken.iter_mut().zip(bag.all()) {
        *taken += v;
    }
    let person = &mut state.foragers[id];
    person.hunting.bag = person.hunting.bag.plus(bag);
    if kcal > 0 {
        person.hunting.brings_meat = true;
        person.carried = add_lots(&person.carried, &[meat]);
        state.totals.venison_kcal += kcal;
        state.totals.gathered_kcal += kcal;
        state.today.gathered_kcal += kcal;
        state.today.gathered_venison_kcal += kcal;
    }
    kcal
}

/// Every hour: carcasses whose meat has gone bad are left to the foxes.
pub(crate) fn age_carcasses(state: &mut ValleyState, minute: Minute) {
    let crate::engine::ValleyState {
        carcasses, config, ..
    } = state;
    let Carcasses {
        list,
        rotted,
        wasted,
        ..
    } = carcasses;
    list.retain(|c| {
        let bad = spoiled_by(config, &c.meat(c.whole), minute);
        if bad {
            *rotted += i64::from(c.left.0);
            for (wasted, v) in wasted.iter_mut().zip(c.remains.all()) {
                *wasted += v;
            }
        }
        !bad
    });
}

/// What does not add up about the deer that fell.
pub(crate) fn faults(state: &ValleyState) -> Vec<String> {
    let c = &state.carcasses;
    let mut faults = Vec::new();
    let left: i64 = c.list.iter().map(|c| i64::from(c.left.0)).sum();
    if c.fell != c.cut + c.rotted + left {
        let (fell, cut, rotted) = (c.fell, c.cut, c.rotted);
        faults.push(format!(
            "{fell} kcal fell, {cut} cut, {rotted} rotted, {left} left"
        ));
    }
    let (mut lying, mut owned) = ([0; 4], [0; 4]);
    for r in &c.list {
        lying
            .iter_mut()
            .zip(r.remains.all())
            .for_each(|(a, b)| *a += b);
    }
    for p in &state.foragers {
        let cooks = p.task.as_ref().is_some_and(|t| t.kind == TaskKind::Cook);
        if p.hunting.brings_meat && cooks {
            faults.push(format!(
                "person {} cooks and has yet to bring meat home",
                p.id
            ));
        }
        let all = p.hunting.bag.plus(p.hunting.kept).all();
        owned.iter_mut().zip(all).for_each(|(a, b)| *a += b);
        owned[0] += i64::from(p.clothes.clean_hides + p.clothes.soft_hides);
    }
    let used = &state.clothes_used;
    let used = [used.hides, 0, used.bone_grams, used.sinew_grams];
    owned.iter_mut().zip(used).for_each(|(a, b)| *a += b);
    owned[1] += antlers_in_graves(state);
    for i in 0..4 {
        if c.had[i] != c.taken[i] + c.wasted[i] + lying[i] || c.taken[i] != owned[i] {
            faults.push(format!(
                "remains {i}: {c:?} lying {lying:?} owned {owned:?}"
            ));
        }
    }
    faults
}
