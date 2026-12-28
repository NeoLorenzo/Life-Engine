//! Deer that are hit. Where the point goes in decides whether and when the deer dies. It leaves its
//! group, runs with the flight that all deer have, lies down when it is left alone, and falls where
//! its own way has brought it.

use crate::carcass::Carcass;
use crate::clock::{WakeEntry, WakeKind, WakePhase};
use crate::deer::{BESIDE_MOTHER, Deers, Gait, What};
use crate::engine::ValleyState;
use crate::geometry::distance;
use crate::hunting::{HuntEvent, HuntNews};
use crate::rng::{RngStream, StreamKind};
use crate::shots::{Missile, Part};
use crate::units::{Minute, PointCm};

/// A hundredth of a second, a second and an hour of them.
const SECOND: i64 = 100;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
/// A hurt deer keeps still for this many seconds before it lives like others again.
const NURSES_SECONDS: i64 = 8 * 3_600;
/// A wound that does not kill has closed after so many midnights.
const HEALS_MINUTES: i64 = 10 * 1_440;
/// Steps of a trail.
const TRAIL_CM: i32 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wound {
    /// The hundredth of a second of the hit.
    pub cs: i64,
    pub part: Part,
    pub by: usize,
    /// What it was last hit with.
    pub missile: Missile,
    /// When it dies of it.
    pub dies: Option<i64>,
}

/// How long a deer lives with a hit there, in hundredths of a second, or `None` if it gets over it.
/// The times are those that hunters go by; the shares of the hits that kill are estimates.
fn lives_for(part: Part, missile: Missile, rng: &mut RngStream) -> Option<i64> {
    let mut between = |a: i64, b: i64| a + i64::from(rng.int((b - a) as u32));
    let share = between(0, 100);
    match part {
        // A spear makes the wider hole.
        Part::Chest => Some(match missile {
            Missile::Spear => between(4 * SECOND, 15 * SECOND),
            Missile::Arrow => between(6 * SECOND, 25 * SECOND),
        }),
        Part::Liver => Some(between(HOUR, 3 * HOUR)),
        Part::Belly => Some(between(7 * HOUR, 13 * HOUR)),
        Part::Neck if share < 40 => Some(between(2 * SECOND, 20 * SECOND)),
        Part::Head if share < 30 => Some(between(SECOND, 3 * SECOND)),
        // The great artery of the leg.
        Part::Haunch if share < 30 => Some(between(MINUTE, 10 * MINUTE)),
        Part::Neck | Part::Head | Part::Haunch | Part::Shoulder | Part::Leg => None,
    }
}

impl Deers {
    /// Whether the group is a deer that is dying or nursing a fresh wound, with its calves.
    pub(crate) fn is_hurt(&self, h: usize, second: i64) -> bool {
        self.herds[h].members.iter().any(|&m| {
            self.get(m).is_some_and(|d| {
                d.slot != BESIDE_MOTHER
                    && d.wound.is_some_and(|w| {
                        w.dies.is_some() || second < w.cs / SECOND + NURSES_SECONDS
                    })
            })
        })
    }

    /// Wounds close.
    pub(crate) fn heal(&mut self, minute: Minute) {
        for deer in &mut self.list {
            deer.wound = deer
                .wound
                .filter(|w| w.dies.is_some() || minute.0 - w.cs / MINUTE < HEALS_MINUTES);
        }
    }

    /// Where a deer went between two hundredths of a second, in steps.
    pub fn trail(&self, id: u32, from: i64, to: i64) -> Vec<(i64, PointCm)> {
        let Some(deer) = self.get(id) else {
            return Vec::new();
        };
        let (first, last) = (from.div_euclid(SECOND), to.div_euclid(SECOND));
        let mut steps = vec![(first, self.pose(deer, first).point)];
        let mut second = first;
        while second < last {
            second = (second + 3).min(last);
            let p = self.pose(deer, second).point;
            let far = distance(p, steps[steps.len() - 1].1).0;
            if far >= TRAIL_CM || (second == last && far > 0) {
                steps.push((second, p));
            }
        }
        steps
    }
}

/// A deer is hit by `who`, who stands at `from`.
pub fn wound(
    state: &mut ValleyState,
    id: u32,
    cs: i64,
    part: Part,
    who: usize,
    missile: Missile,
    from: PointCm,
) {
    let ValleyState { deer, config, .. } = state;
    deer.startle(config, id, cs, from);
    let mut rng = RngStream::for_substream(config.seed, StreamKind::Wound { cs, deer: id });
    let dies = lives_for(part, missile, &mut rng).map(|t| cs + t);
    let i = deer.index(id);
    let before = deer.list[i].wound;
    let dies = match (before.and_then(|w| w.dies), dies) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    deer.list[i].wound = Some(Wound {
        cs: before.map_or(cs, |w| w.cs),
        part,
        by: who,
        missile,
        dies,
    });
    if deer.list[i].slot != BESIDE_MOTHER {
        deer.go_off_hurt(config, id, cs);
    }
    if let Some(dies) = dies {
        state.queue.schedule(WakeEntry::new(
            Minute((dies + MINUTE - 1).div_euclid(MINUTE)),
            WakePhase::World,
            id,
            WakeKind::Dies,
        ));
    }
}

impl Deers {
    /// The deer runs on, but no longer with the others, and lies down where it stops.
    fn go_off_hurt(&mut self, config: &crate::config::ValleyConfig, id: u32, cs: i64) {
        let second = cs.div_euclid(SECOND);
        let land = std::sync::Arc::clone(&self.land);
        let h = self.herd_index(id);
        let own = |m: &u32| {
            let deer = self.get(*m).expect("a member that lives");
            deer.id == id
                || (deer.mother == Some(id) && deer.slot == BESIDE_MOTHER)
                || (deer.mother == Some(id) && deer.hides.is_some())
        };
        let (off, stay): (Vec<u32>, Vec<u32>) = self.herds[h].members.iter().partition(|m| own(m));
        let h = if stay.is_empty() {
            h
        } else {
            let mut herd = self.herds[h].clone();
            herd.id = self.next_herd;
            self.next_herd += 1;
            for &m in &off {
                let i = self.index(m);
                self.list[i].herd = herd.id;
            }
            herd.members = off;
            self.herds[h].members = stay;
            self.herds.push(herd);
            self.herds.len() - 1
        };
        let herd = &mut self.herds[h];
        let mut i = herd.stay(second);
        // A flight that starts within this second.
        if herd
            .plan
            .get(i + 1)
            .is_some_and(|s| s.from <= second + 1 && matches!(s.came, Some((_, Gait::Flee))))
        {
            i += 1;
        }
        herd.plan.truncate(i + 1);
        let from = herd.gathered(&land, i).max(second + 1) + 20;
        herd.plan[i].doing.retain(|d| d.0 < from);
        herd.plan[i].doing.push((from, What::Lie));
        herd.planned_to = from + 3_600;
        herd.going.clear();
        herd.waits = false;
        self.plan_day(config, h, second);
    }

    /// Where in the list the group of a deer is.
    pub(crate) fn herd_index(&self, id: u32) -> usize {
        let herd = self.get(id).expect("a deer that lives").herd;
        let h = self.herds.binary_search_by_key(&herd, |h| h.id);
        h.expect("its group")
    }
}

/// A hurt deer that is dead by `minute` becomes a carcass.
pub(crate) fn fall(state: &mut ValleyState, id: u32, minute: Minute) -> Option<HuntEvent> {
    let ValleyState { deer, config, .. } = state;
    let (wound, dies) = deer
        .get(id)
        .and_then(|d| d.wound)
        .and_then(|w| Some((w, w.dies?)))
        .filter(|(_, dies)| *dies <= minute.0 * MINUTE)?;
    let body = deer.get(id).expect("it was there").clone();
    let pose = deer.pose_cs(&body, dies);
    let trail = deer.trail(id, wound.cs, dies);
    let died = Minute(dies.div_euclid(MINUTE));
    let mut carcass = Carcass::of(config, &body, died, pose.point, pose.facing, trail);
    carcass.by.push(wound.by);
    carcass.missile = wound.missile;
    let with = state.foragers[wound.by].hunting.hit_with;
    carcass.by.extend(with);
    deer.remove(config, minute, &[id]);
    deer.killed[body.species as usize] += 1;
    state.carcasses.add(carcass);
    Some(HuntEvent {
        minute,
        forager_id: wound.by,
        news: HuntNews::Killed {
            species: body.species,
            female: body.female,
            missile: wound.missile,
            at: pose.point,
            with,
        },
    })
}
