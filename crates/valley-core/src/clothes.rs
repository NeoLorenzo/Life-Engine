//! Clothes. First a hide tied round the shoulders. Whoever has a bone awl to bore with and something
//! to sew with laces hides together, into leggings and shoes; an eyed needle makes seams tight
//! enough for a tunic. They are made from the hides of deer and the skins of hares, wear out as they
//! are worn, and keep in warmth as `heat.rs` reckons it. Figures are in `docs/CALIBRATION.md`.

use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyEvent, ValleyState};
use crate::forager::at_hearth;
use crate::hides::sleepers;
use crate::lore::{ONE, Skill, wonder};
use crate::tasks::{ActionReason, TaskKind, TaskRecord};
use crate::units::{Cm, Minute};

/// Something to wear, in the order in which people come to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Garment {
    Cape,
    Leggings,
    Shoes,
    Tunic,
}

impl Garment {
    pub const COUNT: usize = 4;
    pub const ALL: [Self; Self::COUNT] = [Self::Cape, Self::Leggings, Self::Shoes, Self::Tunic];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Cape => "a cape",
            Self::Leggings => "leggings",
            Self::Shoes => "shoes",
            Self::Tunic => "a tunic",
        }
    }

    pub const fn skill(self) -> Skill {
        match self {
            Self::Cape => Skill::Cape,
            Self::Leggings => Skill::Leggings,
            Self::Shoes => Skill::Shoes,
            Self::Tunic => Skill::Tunic,
        }
    }

    /// Hide in it, in square decimetres, for a grown person.
    const fn hide_dm2(self) -> i32 {
        match self {
            Self::Cape => 100,
            Self::Leggings => 90,
            Self::Shoes => 20,
            Self::Tunic => 150,
        }
    }

    /// Warmth, in thousandths of a clo.
    pub const fn clo(self) -> i32 {
        match self {
            Self::Cape => 500,
            Self::Leggings => 300,
            Self::Shoes => 100,
            Self::Tunic => 700,
        }
    }

    /// Thread in its seams. A cape of one deer hide has none.
    const fn seams(self) -> Cm {
        Cm(match self {
            Self::Cape => 1_200,
            Self::Leggings => 800,
            Self::Shoes => 300,
            Self::Tunic => 1_500,
        })
    }

    /// Minutes to cut it out, and to sew it with an awl alone.
    const fn minutes(self) -> [i64; 2] {
        match self {
            Self::Cape => [60, 360],
            Self::Leggings => [60, 420],
            Self::Shoes => [30, 150],
            Self::Tunic => [90, 900],
        }
    }

    /// Hours of being worn that it lasts.
    pub const fn lasts_hours(self) -> i64 {
        match self {
            Self::Cape => 5_000,
            Self::Leggings => 4_000,
            Self::Shoes => 500,
            Self::Tunic => 5_000,
        }
    }
}

/// What a garment is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stuff {
    /// Hides of deer.
    Deer(i32),
    /// Soft skins of hares.
    Hare(i32),
}

/// A step on the way to clothes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Making {
    /// Scraping the hide of a deer clean.
    CleanHide,
    /// Rubbing it soft and smoking it.
    SoftHide,
    /// Grinding a splinter of bone to a point.
    Awl,
    /// Grinding a finer one, and boring an eye in it.
    Needle,
    /// Splitting sinew and rolling it into thread.
    Thread,
    Sew(Garment, Stuff),
}

/// Something of clothes finished, or worn through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClothesEvent {
    pub minute: Minute,
    pub forager_id: usize,
    pub news: ClothesNews,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClothesNews {
    Made(Making),
    /// They made this for somebody of their household.
    MadeFor(Garment, usize),
    WoreOut(Garment),
}

/// What somebody wears, and what they have to make more of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Clothes {
    /// Hours each garment can still be worn, or 0 if they have none.
    pub hours: [i64; Garment::COUNT],
    /// Garments made of hares' skins, one bit for each.
    pub of_hare: u8,
    /// Hides of deer scraped clean, and those made soft.
    pub clean_hides: i32,
    pub soft_hides: i32,
    pub awl: bool,
    pub needle: bool,
    pub thread: Cm,
    /// Work begun, and minutes spent on it.
    pub begun: Option<(Making, i64)>,
}

/// Hide on a deer and on a hare, in square decimetres. Red and roe deer are not told apart.
const DEER_DM2: i32 = 120;
const HARE_DM2: i32 = 8;
/// Bone for an awl or a needle, in grams: a splinter with what is ground off it.
const SPLINTER_GRAMS: i32 = 20;
/// Thread out of a gram of dry sinew, and rolled at one sitting.
const THREAD_PER_GRAM: i32 = 50;
const THREAD_ROLLED: Cm = Cm(1_000);
/// Air, in hundredths of a degree, below which people put on what they have.
const PUT_ON_BELOW: i64 = 1_800;

/// What clothes used up of what animals give, for the books.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Used {
    pub hides: i64,
    pub bone_grams: i64,
    pub sinew_grams: i64,
    pub hare_skins: i64,
}

impl Clothes {
    pub fn has(&self, garment: Garment) -> bool {
        self.hours[garment as usize] > 0
    }

    pub fn is_of_hare(&self, garment: Garment) -> bool {
        self.of_hare >> garment as u8 & 1 == 1
    }

    /// Warmth of all of it, in thousandths of a clo.
    pub fn clo(&self) -> i32 {
        let worn = Garment::ALL.into_iter().filter(|&g| self.has(g));
        worn.map(Garment::clo).sum()
    }

    pub fn digest(&self, write: &mut impl FnMut(i64)) {
        for hours in self.hours {
            write(hours);
        }
        for v in [
            i32::from(self.of_hare),
            self.clean_hides,
            self.soft_hides,
            i32::from(self.awl),
            i32::from(self.needle),
            self.thread.0,
        ] {
            write(i64::from(v));
        }
    }
}

/// Whether air of so many hundredths of a degree has people put their clothes on.
pub const fn put_on(air: i64) -> bool {
    air < PUT_ON_BELOW
}

/// The step of work somebody is doing for this reason.
pub(crate) const fn making_of(reason: ActionReason) -> Option<Making> {
    match reason {
        ActionReason::MakingClothes(making) => Some(making),
        _ => None,
    }
}

/// What there is to learn from watching this step.
pub(crate) const fn shown_in(making: Making) -> Skill {
    match making {
        Making::CleanHide | Making::SoftHide => Skill::SoftSkins,
        Making::Awl => Skill::Awl,
        Making::Needle => Skill::Needle,
        Making::Thread => Skill::Sinew,
        Making::Sew(garment, _) => garment.skill(),
    }
}

/// Hides of one kind for a garment for somebody of this weight.
fn pieces(config: &ValleyConfig, garment: Garment, wearer: &Forager, each_dm2: i32) -> i32 {
    // Skin grows a little slower than weight; a child's things take half at a third of the weight.
    let share = (i64::from(wearer.nature.weight_kg.0) * 1_000
        / i64::from(config.reference_body_kg.0))
    .clamp(150, 1_300) as i32;
    let dm2 = garment.hide_dm2() * (share + 250) / 1_250;
    (dm2 + each_dm2 / 2).div_euclid(each_dm2).max(1)
}

/// Minutes a step takes.
fn minutes_of(making: Making, person: &Forager) -> i64 {
    match making {
        Making::CleanHide => 240,
        Making::SoftHide => 480,
        Making::Awl => 40,
        Making::Needle => 120,
        Making::Thread => 90,
        Making::Sew(garment, stuff) => {
            let [cut, sew] = garment.minutes();
            if garment == Garment::Cape && matches!(stuff, Stuff::Deer(_)) {
                return cut;
            }
            // A thread that goes through with the needle saves poking it through each hole.
            cut + if person.clothes.needle {
                sew * 3 / 5
            } else {
                sew
            }
        }
    }
}

/// Minutes still to do on this step.
pub(crate) fn making_left(state: &ValleyState, id: usize, making: Making) -> i64 {
    let person = &state.foragers[id];
    let begun = person.clothes.begun.filter(|b| b.0 == making);
    (minutes_of(making, person) - begun.map_or(0, |b| b.1)).max(1)
}

/// Whether somebody has been cold of late: out in the open they must make well over what they burn
/// at rest.
fn feels_cold(person: &Forager) -> bool {
    person.heat.open > 2 * i64::from(person.nature.rates.rest_kcal_per_hour.0)
}

/// The next step that `id` could do at home now towards something their household has not got.
pub(crate) fn clothes_work(state: &ValleyState, id: usize, firelight: bool) -> Option<Making> {
    step_towards(&Garment::ALL, state, id, firelight)
}

/// The next step that `id` could do at home now towards a cape for one of their household without.
pub(crate) fn cape_work(state: &ValleyState, id: usize) -> Option<Making> {
    // A cape may be stiff, so none of its steps waits for a fire.
    step_towards(&[Garment::Cape], state, id, false)
}

fn step_towards(
    garments: &[Garment],
    state: &ValleyState,
    id: usize,
    firelight: bool,
) -> Option<Making> {
    let (config, person) = (&state.config, &state.foragers[id]);
    let knows = |skill: Skill| person.knows(skill);
    if !config.weather
        || !knows(Skill::Cape)
        || person.nature.work_per_mille.0 < 1_000
        || !at_hearth(person)
        || !feels_cold(person)
    {
        return None;
    }
    let (own, kept) = (&person.clothes, &person.hunting.kept);
    let people = sleepers(state, person);
    let can_sew = knows(Skill::Awl)
        && (own.awl || kept.bone_grams >= SPLINTER_GRAMS)
        && (own.thread.0 > 0
            || person.gear.cord.0 > 0
            || (knows(Skill::Sinew) && kept.sinew_grams * THREAD_PER_GRAM >= THREAD_ROLLED.0));
    // The first garment that somebody here lacks and that there is hide for.
    let lacking = garments.iter().copied().filter(|g| knows(g.skill()));
    for garment in lacking {
        let sewn = garment != Garment::Cape;
        if (sewn && !can_sew) || (garment == Garment::Tunic && !knows(Skill::Needle)) {
            continue;
        }
        let Some(&wearer) = people
            .iter()
            .find(|&&who| !state.foragers[who].clothes.has(garment))
        else {
            continue;
        };
        let wearer = &state.foragers[wearer];
        let hides = pieces(config, garment, wearer, DEER_DM2);
        let skins = pieces(config, garment, wearer, HARE_DM2);
        let deer = own.clean_hides + own.soft_hides + kept.hides >= hides;
        let hare = can_sew && person.skins.soft >= skins;
        // A cape may be stiff. What goes round the legs may not.
        let ready = if sewn {
            own.soft_hides
        } else {
            own.soft_hides + own.clean_hides
        };
        let stuff = if deer && (!sewn || knows(Skill::SoftSkins)) {
            if ready < hides {
                if own.clean_hides + own.soft_hides < hides {
                    return Some(Making::CleanHide);
                }
                if !firelight {
                    continue;
                }
                return Some(Making::SoftHide);
            }
            Stuff::Deer(hides)
        } else if hare {
            Stuff::Hare(skins)
        } else {
            continue;
        };
        if sewn || matches!(stuff, Stuff::Hare(_)) {
            if !own.awl {
                return Some(Making::Awl);
            }
            if knows(Skill::Needle) && !own.needle {
                if kept.bone_grams >= SPLINTER_GRAMS {
                    return Some(Making::Needle);
                }
                if garment == Garment::Tunic {
                    continue;
                }
            }
            let seams = garment.seams();
            if own.thread.0.max(person.gear.cord.0) < seams.0 {
                if knows(Skill::Sinew) && kept.sinew_grams * THREAD_PER_GRAM >= THREAD_ROLLED.0 {
                    return Some(Making::Thread);
                }
                continue;
            }
        }
        return Some(Making::Sew(garment, stuff));
    }
    None
}

/// `minutes` of `making` by `id`. Returns what came of it once it is done.
pub(crate) fn work_on_clothes(
    state: &mut ValleyState,
    id: usize,
    making: Making,
    minutes: i64,
) -> Option<ClothesNews> {
    let left = making_left(state, id, making) - minutes;
    let whole = minutes_of(making, &state.foragers[id]);
    if left > 0 {
        state.foragers[id].clothes.begun = Some((making, whole - left));
        return None;
    }
    let wearer = match making {
        Making::Sew(garment, _) => sleepers(state, &state.foragers[id])
            .into_iter()
            .find(|&who| !state.foragers[who].clothes.has(garment)),
        _ => Some(id),
    };
    let used = &mut state.clothes_used;
    let person = &mut state.foragers[id];
    let (own, kept) = (&mut person.clothes, &mut person.hunting.kept);
    own.begun = None;
    let wearer = wearer?;
    match making {
        Making::CleanHide => {
            if kept.hides == 0 {
                return None;
            }
            kept.hides -= 1;
            own.clean_hides += 1;
        }
        Making::SoftHide => {
            if own.clean_hides == 0 {
                return None;
            }
            own.clean_hides -= 1;
            own.soft_hides += 1;
        }
        Making::Awl | Making::Needle => {
            if kept.bone_grams < SPLINTER_GRAMS {
                return None;
            }
            kept.bone_grams -= SPLINTER_GRAMS;
            used.bone_grams += i64::from(SPLINTER_GRAMS);
            if making == Making::Awl {
                own.awl = true;
            } else {
                own.needle = true;
            }
        }
        Making::Thread => {
            let grams = THREAD_ROLLED.0 / THREAD_PER_GRAM;
            if kept.sinew_grams < grams {
                return None;
            }
            kept.sinew_grams -= grams;
            used.sinew_grams += i64::from(grams);
            own.thread.0 += THREAD_ROLLED.0;
        }
        Making::Sew(garment, stuff) => {
            let sewn = garment != Garment::Cape || matches!(stuff, Stuff::Hare(_));
            if sewn {
                let seams = garment.seams();
                if own.thread.0 >= seams.0 {
                    own.thread.0 -= seams.0;
                } else if person.gear.cord.0 >= seams.0 {
                    person.gear.cord.0 -= seams.0;
                    state.totals.cord.cord_tied += i64::from(seams.0);
                    // The cord goes with what is sewn, as with an axe.
                    state.totals.cord.ties_gone += i64::from(seams.0);
                } else {
                    return None;
                }
            }
            match stuff {
                Stuff::Deer(hides) => {
                    if own.clean_hides + own.soft_hides < hides {
                        return None;
                    }
                    let stiff = if sewn { 0 } else { own.clean_hides.min(hides) };
                    if own.soft_hides < hides - stiff {
                        return None;
                    }
                    own.clean_hides -= stiff;
                    own.soft_hides -= hides - stiff;
                    used.hides += i64::from(hides);
                }
                Stuff::Hare(skins) => {
                    if person.skins.soft < skins {
                        return None;
                    }
                    person.skins.soft -= skins;
                    used.hare_skins += i64::from(skins);
                }
            }
            let bit = 1 << garment as u8;
            let theirs = &mut state.foragers[wearer].clothes;
            theirs.hours[garment as usize] = garment.lasts_hours();
            theirs.of_hare = (theirs.of_hare & !bit)
                | if matches!(stuff, Stuff::Hare(_)) {
                    bit
                } else {
                    0
                };
            if wearer != id {
                return Some(ClothesNews::MadeFor(garment, wearer));
            }
        }
    }
    Some(ClothesNews::Made(making))
}

/// Every hour: what people have on wears.
pub(crate) fn wear(state: &mut ValleyState, minute: Minute, events: &mut Vec<ValleyEvent>) {
    let air = i64::from(state.sky.now.air);
    if !put_on(air) {
        return;
    }
    for person in state.foragers.iter_mut().filter(|p| p.alive) {
        let asleep = person
            .task
            .as_ref()
            .is_some_and(|t| t.kind == TaskKind::Sleep);
        let walks = person
            .task
            .as_ref()
            .is_some_and(|t| t.kind == TaskKind::Walk);
        for garment in Garment::ALL {
            let hours = &mut person.clothes.hours[garment as usize];
            // Soles go on the way, the rest by day.
            let wears = if garment == Garment::Shoes {
                walks
            } else {
                !asleep
            };
            if *hours == 0 || !wears {
                continue;
            }
            *hours -= 1;
            if *hours == 0 {
                events.push(ValleyEvent::Clothes(ClothesEvent {
                    minute,
                    forager_id: person.id,
                    news: ClothesNews::WoreOut(garment),
                }));
            }
        }
    }
}

/// The clothes and the tools for them of someone who has died go to `heir`, who wears what they had
/// not got. Without one, they are lost with their owner.
pub(crate) fn pass_on_clothes(state: &mut ValleyState, id: usize, heir: Option<usize>) {
    let left = std::mem::take(&mut state.foragers[id].clothes);
    let Some(heir) = heir else {
        state.clothes_used.hides += i64::from(left.clean_hides + left.soft_hides);
        return;
    };
    let theirs = &mut state.foragers[heir].clothes;
    for garment in Garment::ALL {
        let i = garment as usize;
        if left.hours[i] > theirs.hours[i] {
            theirs.hours[i] = left.hours[i];
            theirs.of_hare = (theirs.of_hare & !(1 << i)) | (left.of_hare & 1 << i);
        }
    }
    theirs.clean_hides += left.clean_hides;
    theirs.soft_hides += left.soft_hides;
    theirs.awl |= left.awl;
    theirs.needle |= left.needle;
    theirs.thread.0 += left.thread.0;
}

/// What the task `id` has just done may suggest about clothes.
pub(crate) fn wonder_about_clothes(
    state: &mut ValleyState,
    id: usize,
    task: &TaskRecord,
    minute: Minute,
    events: &mut Vec<ValleyEvent>,
) {
    let hours = (minute.0 - task.start_minute.0) * ONE / 60;
    let person = &state.foragers[id];
    let cold = state.config.weather && feels_cold(person);
    let at_hides = matches!(task.kind, TaskKind::Skins);
    let bone = person.hunting.kept.bone_grams > 0;
    let hide = person.hunting.kept.hides + person.clothes.clean_hides > 0 || person.skins.soft > 0;
    let mut had: Vec<(Skill, i64)> = Vec::new();
    match task.kind {
        // A night in the cold with a hide at hand.
        TaskKind::Sleep if cold && hide => had.push((Skill::Cape, ONE)),
        TaskKind::Butcher if task.reason == ActionReason::CuttingUpADeer => {
            had.push((Skill::Sinew, ONE));
        }
        TaskKind::Skins => {
            if bone && at_hides {
                had.push((Skill::Awl, hours));
            }
            if matches!(making_of(task.reason), Some(Making::Sew(..))) {
                had.push((Skill::Needle, hours));
            }
        }
        TaskKind::Walk if cold => {
            had.push((Skill::Shoes, hours));
            had.push((Skill::Leggings, hours));
        }
        TaskKind::Gather | TaskKind::Fish | TaskKind::Pick | TaskKind::Strip if cold => {
            had.push((Skill::Tunic, hours));
            had.push((Skill::Leggings, hours));
        }
        _ => {}
    }
    for (skill, amount) in had {
        wonder(state, id, skill, amount, minute, events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{advance_valley, create_valley};
    use crate::forager::decide_task;
    use crate::heat::Nights;
    use crate::lore::{How, learn};
    use crate::units::{Kcal, Kg};

    const SKILLS: [Skill; 7] = [
        Skill::Cape,
        Skill::Awl,
        Skill::Sinew,
        Skill::Leggings,
        Skill::Shoes,
        Skill::Needle,
        Skill::Tunic,
    ];

    /// People at home on a cold morning, the first of them with what so many deer give.
    fn camp(deer: i32) -> ValleyState {
        let config = ValleyConfig {
            weather: true,
            ..ValleyConfig::flat_land()
        };
        let mut state = create_valley(config).expect("test land");
        advance_valley(&mut state, Minute(3 * 60));
        let kept = &mut state.foragers[0].hunting.kept;
        kept.hides = deer;
        kept.bone_grams = 600 * deer;
        kept.sinew_grams = 150 * deer;
        state.carcasses.taken = kept.all();
        state.carcasses.had = kept.all();
        state.foragers[0].heat.open = 400;
        state
    }

    fn teach(state: &mut ValleyState, skills: &[Skill]) {
        for &skill in skills {
            let from = Some(1);
            learn(
                state,
                0,
                skill,
                How::Shown,
                from,
                Minute(180),
                &mut Vec::new(),
            );
        }
    }

    /// Everything they can make now, one step after another.
    fn make_all(state: &mut ValleyState) -> Vec<Making> {
        let mut done = Vec::new();
        while let Some(making) = clothes_work(state, 0, true) {
            let left = making_left(state, 0, making);
            assert!(work_on_clothes(state, 0, making, left - 1).is_none());
            assert!(work_on_clothes(state, 0, making, 1).is_some(), "{making:?}");
            assert_eq!(crate::carcass::faults(state), Vec::<String>::new());
            done.push(making);
            assert!(done.len() < 200, "no end to it");
        }
        done
    }

    #[test]
    fn founders_know_the_cape_and_no_other_clothes() {
        let state = camp(1);
        for person in &state.foragers {
            assert!(
                SKILLS
                    .iter()
                    .all(|&s| person.knows(s) == (s == Skill::Cape))
            );
            assert_eq!(person.worn_clo(), 0);
        }
        assert_eq!(clothes_work(&state, 0, true), Some(Making::CleanHide));
        assert!(SKILLS.iter().all(|&s| !crate::lore::ASSUMED.has(s)));
    }

    #[test]
    fn a_cape_takes_one_clean_hide_and_no_thread() {
        let mut state = camp(1);
        teach(&mut state, &[Skill::Flakes, Skill::Cape]);
        let steps = make_all(&mut state);
        let cape = Making::Sew(Garment::Cape, Stuff::Deer(1));
        assert_eq!(steps, [Making::CleanHide, cape]);
        assert_eq!(state.foragers[0].worn_clo(), Garment::Cape.clo());
        assert_eq!(state.clothes_used.hides, 1);
    }

    #[test]
    fn cord_sewn_into_a_cape_is_accounted_for() {
        let mut state = camp(1);
        state.foragers[0].skins.soft = 100;
        state.foragers[0].gear.cord = Garment::Cape.seams() + Cm(100);
        let before = crate::cord::gear_faults(&state);
        let cape = Making::Sew(Garment::Cape, Stuff::Hare(1));
        let left = making_left(&state, 0, cape);
        assert!(work_on_clothes(&mut state, 0, cape, left).is_some());
        assert_eq!(state.foragers[0].gear.cord, Cm(100));
        assert_eq!(crate::cord::gear_faults(&state), before);
    }

    /// What the first of them does at `hour` after nights of frost, with a deer hide at home, half a bed
    /// and wood till morning. They know the cape.
    fn choice(hour: i64, change: impl Fn(&mut ValleyState)) -> ActionReason {
        let mut state = camp(1);
        teach(&mut state, &[Skill::Flakes, Skill::Cape]);
        state.nights = Nights {
            air: -500,
            wind: 500,
        };
        (state.sky.now.air, state.sky.now.wind) = (0, 200);
        let leaves = Kg(state.config.bed_leaves.0 / 2);
        let person = &mut state.foragers[0];
        person.task = None;
        person.bed.at = person.hearth;
        person.bed.leaves = leaves;
        person.wood = Kg(60);
        person.short_of_wood = false;
        person.heat.owed = 0;
        change(&mut state);
        decide_task(&state.local_view_of(0, Minute(hour * 60))).reason
    }

    const SCRAPING: ActionReason = ActionReason::MakingClothes(Making::CleanHide);

    #[test]
    fn the_hungry_make_a_cape_first_only_when_they_would_freeze_without_one() {
        let hungry = |change: fn(&mut ValleyState)| {
            choice(10, |state| {
                let person = &mut state.foragers[0];
                person.energy_kcal = Kcal(person.nature.hungry_below_kcal.0 - 1);
                person.hungry = true;
                // They have made their bed, and it is not enough.
                person.bed.leaves = state.config.bed_leaves;
                state.nights.air = -2_500;
                change(state);
            })
        };
        assert_eq!(hungry(|_| ()), SCRAPING, "frost");
        assert_ne!(hungry(|s| s.nights.air = 2_000), SCRAPING, "mild nights");
        assert_ne!(
            hungry(|s| s.foragers[0].wood = Kg(0)),
            SCRAPING,
            "wood first"
        );
        let bare = hungry(|s| s.foragers[0].bed.leaves = Kg(0));
        assert_eq!(bare, ActionReason::GatheringLeaves, "a bed first");
        assert_ne!(
            hungry(|s| s.foragers[0].hunting.kept.hides = 0),
            SCRAPING,
            "no hide"
        );
        let starving = hungry(|s| {
            let person = &mut s.foragers[0];
            person.energy_kcal = Kcal(person.nature.reserve_max_kcal.0 / 5);
        });
        assert_ne!(starving, SCRAPING, "nearly starved");
    }

    #[test]
    fn who_shivers_works_on_a_cape_by_a_fire_that_is_warm_enough_and_else_goes_to_bed() {
        let shivering = |change: fn(&mut ValleyState)| {
            choice(19, |state| {
                state.foragers[0].warm = true;
                state.foragers[0].heat.owed = 60;
                change(state);
            })
        };
        let bed = ActionReason::WarmingUp;
        assert_eq!(shivering(|_| ()), SCRAPING, "by the fire");
        assert_eq!(shivering(|s| s.foragers[0].warm = false), bed, "no fire");
        let bitter = shivering(|s| (s.sky.now.air, s.sky.now.wind) = (-2_500, 1_500));
        assert_eq!(bitter, bed, "too cold even there");
        let chilled = shivering(|s| s.foragers[0].heat.owed = 9_000);
        assert_eq!(chilled, bed, "chilled through");
    }

    #[test]
    fn nobody_lies_down_by_day_beside_a_hide_and_a_fire_that_is_warm_enough() {
        let bitter = |warm| {
            choice(10, |state| {
                let person = &mut state.foragers[0];
                (person.hungry, person.warm) = (false, warm);
                person.energy_kcal = person.nature.reserve_max_kcal;
            })
        };
        assert_eq!(bitter(true), SCRAPING);
        assert_eq!(bitter(false), ActionReason::WarmingUp);
    }

    #[test]
    fn a_tunic_has_to_wait_for_a_needle() {
        let mut state = camp(12);
        let known = [
            Skill::Flakes,
            Skill::SoftSkins,
            Skill::Cape,
            Skill::Awl,
            Skill::Sinew,
            Skill::Leggings,
            Skill::Shoes,
        ];
        teach(&mut state, &known);
        let steps = make_all(&mut state);
        let person = &state.foragers[0];
        assert!(person.clothes.has(Garment::Leggings) && person.clothes.has(Garment::Shoes));
        assert!(steps.contains(&Making::Awl) && steps.contains(&Making::Thread));
        assert!(!person.clothes.has(Garment::Tunic));
        teach(&mut state, &[Skill::Needle, Skill::Tunic]);
        assert!(make_all(&mut state).contains(&Making::Needle));
        assert!(state.foragers[0].clothes.has(Garment::Tunic));
    }

    #[test]
    fn nobody_sews_who_has_not_been_cold() {
        let mut state = camp(2);
        teach(&mut state, &[Skill::Flakes, Skill::Cape]);
        state.foragers[0].heat.open = 60;
        assert_eq!(clothes_work(&state, 0, true), None);
    }

    #[test]
    fn shoes_wear_out_on_the_way_and_the_heir_gets_the_rest() {
        let mut state = camp(0);
        state.sky.now.air = 0;
        let own = &mut state.foragers[0];
        own.clothes.hours = [100, 0, 1, 0];
        let mut task = own.task.clone().expect("they are at something");
        task.kind = TaskKind::Walk;
        own.task = Some(task);
        let mut events = Vec::new();
        wear(&mut state, Minute(240), &mut events);
        assert_eq!(state.foragers[0].clothes.hours, [99, 0, 0, 0]);
        assert_eq!(events.len(), 1);
        pass_on_clothes(&mut state, 0, Some(1));
        assert_eq!(state.foragers[1].clothes.hours[0], 99);
        assert_eq!(state.foragers[0].worn_clo(), 0);
    }

    #[test]
    fn clothes_keep_people_warmer() {
        let need = |hours| {
            let mut state = camp(0);
            state.foragers[0].clothes.hours = [hours; 4];
            state.foragers[0].energy_kcal = Kcal(2_000);
            advance_valley(&mut state, Minute(5 * 60));
            state.foragers[0].heat.open
        };
        let (naked, dressed) = (need(0), need(1_000));
        assert!(dressed * 10 < naked * 7, "{naked} {dressed}");
    }
}
