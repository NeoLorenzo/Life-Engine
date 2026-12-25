//! What people decide about spears, bows and hunting.

use super::*;
use crate::food::FoodLot;
use crate::hunting::WAITS_MINUTES;
use crate::routes::walkable_triangle;
use crate::shots::Missile;
use crate::trunks::by_a_tree;
use crate::weapons::Craft;

/// Spears that hunters like to have by them.
const WANTED_SPEARS: i32 = 2;
/// Arrows that archers like to have by them. They carry 6 to 12.
const WANTED_ARROWS: i32 = 8;
/// How much nearer than they need to throw or shoot somebody creeps, and how far at once.
const CREEPS_CLOSER_CM: i64 = 200;
const CREEPS_CM: i64 = 6_000;
/// Nobody sets out to hunt with less daylight left, once they are back home.
const LEAST_LIGHT: i64 = 60;
/// How soon they go back to a place where they waited in vain.
const AGAIN_MINUTES: i64 = MINUTES_PER_DAY;
/// Days of meat that are enough for them to leave the rest of a deer.
const ENOUGH_DAYS: i64 = 4;
/// Throws at a mark that people do in a day, until they have thrown so often.
const PRACTICE_THROWS: i32 = 20;
const PRACTISED: i64 = 600;
/// How far from the camp they throw at a mark, and from how far.
const RANGE_CM: i32 = 2_500;
const MARK_CM: i32 = 800;
/// How far past the mark a spear may fly and slide.
const PAST_CM: i32 = 1_000;

/// Meat of deer that somebody has with them or their household at home.
fn venison(person: &Forager) -> i64 {
    let of_deer = |l: &&FoodLot| {
        matches!(
            l.food,
            FoodKind::Venison | FoodKind::CookedVenison | FoodKind::DriedVenison
        )
    };
    let lots = person.store.iter().chain(&person.carried);
    lots.filter(of_deer).map(|l| i64::from(l.kcal.0)).sum()
}

fn towards(
    view: &ForagerView<'_>,
    at: PointCm,
    reason: ActionReason,
    speed: i32,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let known = Some(view.person.memory.knowledge.as_ref());
    (can_visit(view, at, speed, &mut shared.height_cache)
        && walkable_triangle(&view.nav.mesh, known, at).is_some())
    .then(|| TaskChoice::walk_to(at, reason))
}

/// What cannot wait for somebody with a weapon or with a dead deer to fetch.
pub(super) fn going_on(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    let hunt = view.hunt.as_ref()?;
    let here = person.position;
    if hunt.can_throw {
        let reason = match person.hunts_with() {
            Missile::Spear => ActionReason::ThrowingASpear,
            Missile::Arrow => ActionReason::ShootingAnArrow,
        };
        return Some(TaskChoice {
            kind: TaskKind::Throw,
            ..TaskChoice::rest(reason)
        });
    }
    let work = |reason| TaskChoice {
        kind: TaskKind::Butcher,
        ..TaskChoice::rest(reason)
    };
    let mut with_edge = |job, then: TaskChoice, shared: &mut SharedNavScratch| match gear_step(
        view, job, speed, kcache, shared, first_tri,
    ) {
        GearStep::Ready => Some(then),
        GearStep::Do(step) => Some(*step),
        GearStep::Cannot => None,
    };
    // A load of meat goes home before anything else.
    let room = crate::carcass::meat_room(view.config, person);
    let meat = person.carried.iter().any(|l| l.food == FoodKind::Venison);
    if let Some(c) = hunt.carcass
        && distance(c.at, here).0 <= 100
        && room > 0
    {
        let reason = ActionReason::CuttingUpADeer;
        if let Some(step) = with_edge(Job::Butcher, work(reason), shared) {
            return Some(step);
        }
    }
    if meat && !at_hearth(person) {
        let reason = ActionReason::CarryingMeatHome;
        return Some(TaskChoice::walk_to(person.hearth, reason));
    }
    if let Some((at, missile)) = hunt.lying
        && let Some(step) = towards(view, at, fetching(missile), speed, shared)
    {
        return Some(step);
    }
    if let Some(at) = hunt.hare {
        if at == here {
            let reason = ActionReason::SkinningAHare;
            if let Some(step) = with_edge(Job::SkinHares, work(reason), shared) {
                return Some(step);
            }
        } else if let Some(step) = towards(view, at, ActionReason::PickingUpAHare, speed, shared) {
            return Some(step);
        }
    }
    if let Some(c) = hunt.carcass
        && venison(person) < ENOUGH_DAYS * view.household_day_kcal
        && distance(c.at, here).0 > 100
    {
        let way = estimate_minutes(view.config, here, c.at, speed, 0).0
            + estimate_minutes(view.config, c.at, person.hearth, speed, 0).0;
        let hour = food_per_hour(view.config, &person.skills, view.minute);
        if room.min(c.kcal) * 60 > (way + 60) * i64::from(hour)
            && let Some(step) = towards(view, c.at, ActionReason::GoingToACarcass, speed, shared)
            && let Some(step) = with_edge(Job::Butcher, step, shared)
        {
            return Some(step);
        }
    }
    if person.hungry {
        return None;
    }
    if person.hunting.trail.is_some_and(|t| t.lost) {
        return Some(TaskChoice {
            kind: TaskKind::Wait,
            ..TaskChoice::rest(ActionReason::SearchingForATrail)
        });
    }
    if let Some(step) = stalk(view, i64::MIN, speed, shared) {
        return Some(step);
    }
    if let Some(at) = hunt.trail
        && let Some(step) = towards(view, at, ActionReason::FollowingATrail, speed, shared)
    {
        return Some(step);
    }
    person.hunting.out?;
    if let Some(&leg) = person.hunting.legs.first() {
        return towards(view, leg, ActionReason::DrivingDeer, speed, shared);
    }
    (person.hunting.waited > 0)
        .then(|| wait_or_go(view, speed, shared))
        .flatten()
}

const fn fetching(missile: Missile) -> ActionReason {
    match missile {
        Missile::Spear => ActionReason::FetchingASpear,
        Missile::Arrow => ActionReason::FetchingAnArrow,
    }
}

/// Creeping up on the animal in sight: for those out hunting, or to whom it seems worth `hour`.
fn stalk(
    view: &ForagerView<'_>,
    hour: i64,
    speed: i32,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let person = view.person;
    let (mark, at) = view.hunt.as_ref()?.game?;
    let hope = person.nature.expected_stock_per_mille;
    let (way, reason) = match mark {
        Mark::Hare(_) => (Way::Hares, ActionReason::StalkingAHare),
        _ => (Way::Alone, ActionReason::StalkingDeer),
    };
    let trail = person.hunting.trail.map(|t| Mark::Deer(t.deer));
    let out = person.hunting.out.is_some() && way == Way::Alone;
    if hour == i64::MIN && !out && trail != Some(mark) {
        return None;
    }
    let missile = person.hunts_with();
    if person.hunting.expects(missile, way, hope) < hour {
        return None;
    }
    // Whoever hides stays where they are, unless the animal lies down there.
    if person.hunting.waited > 0 && trail != Some(mark) {
        return None;
    }
    let far = i64::from(distance(person.position, at).0);
    let go = (far - missile.reach().0 + CREEPS_CLOSER_CM).min(CREEPS_CM);
    if go < 100 {
        return None;
    }
    // They stop short of a trunk that stands there.
    let to = (100..=go)
        .rev()
        .step_by(20)
        .map(|go| crate::hares::between(person.position, at, go, far))
        .find(|&to| !by_a_tree(view.config, view.places, to))?;
    if person.hunting.gave_up.contains(&to) {
        return None;
    }
    towards(view, to, reason, speed, shared)
}

/// Waiting beside the way of deer, or going to where they mean to.
fn wait_or_go(
    view: &ForagerView<'_>,
    speed: i32,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let person = view.person;
    let mut places: Vec<_> = person
        .hunting
        .sights
        .iter()
        .filter(|s| {
            s.sat
                .is_none_or(|sat| view.minute.0 - sat.0 >= AGAIN_MINUTES)
        })
        .filter(|s| !person.hunting.gave_up.contains(&s.at))
        .filter(|s| view.minute.0 - s.minute.0 < MINUTES_PER_DAY)
        .collect();
    // Where most went by for the time it takes to get there and wait.
    let worth = |s: &crate::hunting::Sight| {
        let walk = estimate_minutes(view.config, person.position, s.at, speed, 0).0;
        let age = view.minute.0 - s.minute.0;
        s.times * 1_000_000_000 / ((walk + WAITS_MINUTES) * (age + MINUTES_PER_DAY))
    };
    places.sort_by_cached_key(|s| (s.at != person.position, -worth(s), s.way));
    for place in places {
        if place.at == person.position {
            return Some(TaskChoice {
                kind: TaskKind::Wait,
                ..TaskChoice::rest(ActionReason::WaitingForDeer)
            });
        }
        let reason = ActionReason::GoingToWaitForDeer;
        if let Some(step) = towards(view, place.at, reason, speed, shared) {
            return Some(step);
        }
    }
    None
}

/// Going out to hunt, or getting a spear for it, once somebody expects more food from it than the
/// time is worth to them: `hour` kcal an hour.
pub(super) fn setting_out(
    view: &ForagerView<'_>,
    hour: i32,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    let hunting = &person.hunting;
    if !person.knows(Skill::Hunting)
        || person.nature.work_per_mille.0 < 1_000
        || hands_full(view.config, person)
    {
        return None;
    }
    let hour = i64::from(hour);
    if let Some(step) = stalk(view, hour, speed, shared) {
        return Some(step);
    }
    let hope = person.nature.expected_stock_per_mille;
    let missile = person.hunts_with();
    let expects = |way: Way| hunting.expects(missile, way, hope);
    if expects(Way::Alone).max(expects(Way::Together)) < hour {
        return None;
    }
    if missile == Missile::Spear
        && person.weapons.spears < WANTED_SPEARS
        && (person.weapons.spears == 0 || person.weapons.poles > 0 || at_hearth(person))
        && let Some(step) = spear_work(view, speed, kcache, shared, first_tri)
    {
        return Some(step);
    }
    let light = dusk_minute(view.config, view.minute)
        - person.dusk_margin(view.config).0
        - minute_of_day(view.minute)
        - estimate_minutes(view.config, person.position, person.hearth, speed, 0).0;
    if !person.is_armed() || light < LEAST_LIGHT {
        return None;
    }
    wait_or_go(view, speed, shared).or_else(|| look_round(view, speed, shared))
}

/// Going through the woods to see deer or their tracks: to some place within reach of home.
fn look_round(
    view: &ForagerView<'_>,
    speed: i32,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let person = view.person;
    let reach = person.nature.exploring_range_cm.0.min(120_000);
    (0..12).find_map(|i| {
        let draw = |salt: i64| {
            let draw = crate::hares::hash(person.id as u32, view.minute.0 * 16 + i, salt);
            (draw % 2_001) as i32 - 1_000
        };
        let at = |home: Cm, salt: i64| Cm(home.0 + draw(salt) * (reach / 1_000));
        let to = PointCm::new(at(person.hearth.x, 43), at(person.hearth.y, 44));
        let far = distance(to, person.position).0;
        (far > 20_000
            && !person.hunting.gave_up.contains(&to)
            && !by_a_tree(view.config, view.places, to))
        .then(|| towards(view, to, ActionReason::LookingForDeer, speed, shared))
        .flatten()
    })
}

/// Making a spear for someone who knows how and has too few: a pole from a hazel they know, then
/// the work on it by the fire at home.
fn spear_work(
    view: &ForagerView<'_>,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    if !person.knows(Skill::Spear) {
        return None;
    }
    let next = if person.weapons.poles == 0 {
        ActionReason::CuttingAPole
    } else {
        ActionReason::MakingASpear
    };
    shape(view, next, speed, kcache, shared, first_tri)
}

/// The next step towards shaping something out of hazel: the tools and the cord for it, then the
/// way to a hazel or home, then the work.
fn shape(
    view: &ForagerView<'_>,
    reason: ActionReason,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    let craft = Craft::of(reason)?;
    let job = if craft == Craft::Bow {
        Job::Bow
    } else {
        Job::Spear
    };
    match gear_step(view, job, speed, kcache, shared, first_tri) {
        GearStep::Ready => {}
        GearStep::Do(step) => return Some(*step),
        GearStep::Cannot => return None,
    }
    if matches!(craft, Craft::Pole | Craft::Stave | Craft::Shafts) {
        let any = |_| 1;
        let hazel = PlaceKind::HazelThicket;
        let (id, _) = nearest_stand(view, hazel, speed, any, kcache, shared, first_tri)?;
        return Some(work_at(view, id, TaskKind::Shape, reason, 0, 0));
    }
    if !at_hearth(person) {
        let reason = if craft == Craft::Spear {
            ActionReason::GoingHomeToMakeASpear
        } else {
            ActionReason::GoingHomeToMakeABow
        };
        return Some(TaskChoice::walk_to(person.hearth, reason));
    }
    (view.fire.ready || !craft.takes_fire()).then(|| TaskChoice {
        kind: TaskKind::Shape,
        ..TaskChoice::rest(reason)
    })
}

/// Making a bow and arrows, for somebody who hunts, knows of both, and expects at least as much of
/// a bow as of their spear and of an hour of their time.
pub(super) fn getting_a_bow(
    view: &ForagerView<'_>,
    hour: i32,
    speed: i32,
    kcache: &mut KnowledgeCache,
    shared: &mut SharedNavScratch,
    first_tri: &mut Option<Option<usize>>,
) -> Option<TaskChoice> {
    let person = view.person;
    let (weapons, hunting) = (&person.weapons, &person.hunting);
    if !person.knows(Skill::Hunting)
        || !person.knows(Skill::Bow)
        || !person.knows(Skill::Arrows)
        || (weapons.bows > 0 && weapons.arrows >= WANTED_ARROWS)
        // Whoever is out hunting makes do with what they have.
        || hunting.out.is_some()
        || person.nature.work_per_mille.0 < 1_000
        || hands_full(view.config, person)
    {
        return None;
    }
    let hope = person.nature.expected_stock_per_mille;
    let expects = |missile: Missile| {
        let of = |way: Way| hunting.expects(missile, way, hope);
        of(Way::Alone).max(of(Way::Together)).max(of(Way::Hares))
    };
    let bow = expects(Missile::Arrow);
    if bow < i64::from(hour) || bow < expects(Missile::Spear) {
        return None;
    }
    let next = if weapons.bows == 0 {
        if weapons.staves == 0 {
            ActionReason::CuttingAStave
        } else {
            ActionReason::MakingABow
        }
    } else if weapons.shafts == 0 {
        ActionReason::CuttingShafts
    } else {
        ActionReason::MakingAnArrow
    };
    shape(view, next, speed, kcache, shared, first_tri)
}

/// Work by the light of the fire on the wood they have at home, with the cord for it at hand and a
/// flake that they have or can strike.
pub(super) fn shaping_at_home(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let person = view.person;
    let weapons = &person.weapons;
    if !person.knows(Skill::Hunting) || !at_hearth(person) || person.nature.work_per_mille.0 < 1_000
    {
        return None;
    }
    let has = |job: Job| {
        let lacks = person.gear.lacks(job.needs(view.config));
        lacks.cord.0 == 0 && lacks.sheet.0 == 0 && (!lacks.edge || person.gear.core > 0)
    };
    let reason = if weapons.staves > 0 && weapons.bows == 0 && has(Job::Bow) {
        ActionReason::MakingABow
    } else if !view.fire.ready {
        return None;
    } else if weapons.shafts > 0 && weapons.arrows < WANTED_ARROWS && has(Job::Spear) {
        ActionReason::MakingAnArrow
    } else if weapons.poles > 0 && weapons.spears < WANTED_SPEARS && has(Job::Spear) {
        ActionReason::MakingASpear
    } else {
        return None;
    };
    if person.gear.lacks(Job::Spear.needs(view.config)).edge {
        return Some(strike_a_flake());
    }
    Some(TaskChoice {
        kind: TaskKind::Shape,
        ..TaskChoice::rest(reason)
    })
}

/// The two ends of the place near camp where somebody throws at a mark on the ground. It lies
/// where they can walk behind the mark too, for that is where their spears end up, and with no tree
/// at either end.
pub(crate) fn practice_range(
    config: &ValleyConfig,
    nav: &NavMap,
    places: &PlaceTable,
    person: &Forager,
) -> Option<[PointCm; 2]> {
    let ways = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let known = Some(person.memory.knowledge.as_ref());
    (0..4).find_map(|turn| {
        let (x, y) = ways[(person.id + turn) % 4];
        let at = |far: i32| {
            let home = person.hearth;
            PointCm::new(Cm(home.x.0 + x * far), Cm(home.y.0 + y * far))
        };
        let ends = [RANGE_CM, RANGE_CM + MARK_CM];
        let ground = [
            ends[0] - PAST_CM,
            ends[0],
            ends[1],
            ends[1] + PAST_CM / 2,
            ends[1] + PAST_CM,
        ];
        let clear = |far: i32| walkable_triangle(&nav.mesh, known, at(far)).is_some();
        let free = |far: i32| !by_a_tree(config, places, at(far));
        (ground.into_iter().all(clear) && ends.into_iter().all(free)).then(|| ends.map(at))
    })
}

/// What there is still light for beside the camp: throwing or shooting at the mark, and
/// fetching the spears and arrows.
pub(super) fn by_the_camp(
    view: &ForagerView<'_>,
    speed: i32,
    shared: &mut SharedNavScratch,
) -> Option<TaskChoice> {
    let near = |p: PointCm| distance(p, view.person.hearth).0 <= RANGE_CM + 3 * MARK_CM;
    if !near(view.person.position) {
        return None;
    }
    let lying = view.hunt.as_ref()?.lying.filter(|l| near(l.0));
    lying
        .and_then(|(at, missile)| towards(view, at, fetching(missile), speed, shared))
        .or_else(|| practice(view))
}

/// Throwing their spears, or shooting their arrows, at a mark by the camp and back again, while they
/// are not sure of them.
pub(super) fn practice(view: &ForagerView<'_>) -> Option<TaskChoice> {
    let person = view.person;
    let weapons = &person.weapons;
    // Whoever has just made their first bow tries it.
    let shoots = person.knows(Skill::Arrows) && weapons.bows > 0 && weapons.arrows > 0;
    let (reason, practice) = if shoots {
        (ActionReason::PractisingShooting, weapons.shot)
    } else {
        (ActionReason::PractisingThrows, weapons.thrown)
    };
    if !person.knows(Skill::Hunting)
        || !(shoots || weapons.spears > 0)
        || weapons.practised >= PRACTICE_THROWS
        || practice >= PRACTISED
        || person.nature.work_per_mille.0 < 1_000
    {
        return None;
    }
    let ends = practice_range(view.config, view.nav, view.places, person)?;
    let near = ends[0];
    if ends
        .iter()
        .any(|&end| distance(person.position, end).0 <= MARK_CM / 2)
    {
        return Some(TaskChoice {
            kind: TaskKind::Throw,
            ..TaskChoice::rest(reason)
        });
    }
    (!person.hunting.gave_up.contains(&near)).then(|| TaskChoice::walk_to(near, reason))
}
