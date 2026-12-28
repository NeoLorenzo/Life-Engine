//! Drawing evenings by the fire: where people sit, how they talk and listen, and what is told in words.

use std::f32::consts::TAU;

use glam::Vec3;
use valley_core::camp_care::ground_at;
use valley_core::engine::{Forager, ValleyEvent, ValleyState};
use valley_core::evenings::{PLACES, sits_at, sitting_at};
use valley_core::tales::{Happening, Tale};
use valley_core::tasks::TaskKind;
use valley_core::units::Minute;
use valley_core::view::PlaceKind;

use crate::feed::{Part, say, who};
use crate::people::{Pose, pulse, resting};
use crate::season::visual_hash01;

/// From the middle of the fire to those who sit round it, and to those behind them.
pub const RING_M: f32 = 1.65;
const ROW_M: f32 = 0.95;

/// Someone who sits at a fire of an evening.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sitting {
    pub role: Role,
    /// Their place round the fire.
    pub place: usize,
    /// They sit on a log.
    pub on_a_log: bool,
    /// Who is talking, unless it is they.
    pub teller: Option<usize>,
    /// How far they turn their head to whoever that is.
    pub look: f32,
    /// Someone else sits here too.
    pub company: bool,
    /// Has a small child asleep on their lap.
    pub holds: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Quiet,
    Tells,
    /// Hears something that makes people laugh.
    Laughs,
    /// Hears something they want to know more of.
    LeansIn,
    /// Hears of a death.
    Still,
    /// Puts wood on the fire.
    Feeds,
}

/// What a tale does to those who hear it.
const fn hearing(what: Happening) -> Role {
    match what {
        Happening::Died => Role::Still,
        Happening::Born | Happening::Learned { .. } | Happening::Gave { .. } => Role::Laughs,
        _ => Role::LeansIn,
    }
}

/// Whether `p` is so small that they are held.
fn small(p: &Forager) -> bool {
    p.nature.height_cm.0 < 95
}

/// Whose lap `child` sleeps on: a parent's who sits at the same fire.
pub fn lap_of(state: &ValleyState, child: &Forager) -> Option<usize> {
    let asleep = child
        .task
        .as_ref()
        .is_some_and(|t| t.kind == TaskKind::Sleep);
    if !asleep || !small(child) {
        return None;
    }
    let sits = |&id: &usize| sits_at(state, id) == Some(child.position);
    let holds = |&id: &usize| held_by(state, id) == Some(child.id);
    [child.mother_id, child.father_id]
        .into_iter()
        .flatten()
        .filter(sits)
        .find(holds)
}

/// The smallest of their children asleep where `id` sits. One lap holds one child, their mother's
/// first.
fn held_by(state: &ValleyState, id: usize) -> Option<usize> {
    let at = state.foragers[id].position;
    let sits = |other: Option<usize>| other.is_some_and(|o| sits_at(state, o) == Some(at));
    (state.foragers.iter())
        .filter(|c| c.alive && small(c) && c.position == at)
        .filter(|c| c.task.as_ref().is_some_and(|t| t.kind == TaskKind::Sleep))
        .filter(|c| c.mother_id == Some(id) || c.father_id == Some(id) && !sits(c.mother_id))
        .min_by_key(|c| (c.nature.height_cm.0, c.id))
        .map(|c| c.id)
}

impl Sitting {
    pub fn of(state: &ValleyState, p: &Forager) -> Option<Self> {
        let fire = sits_at(state, p.id)?;
        let feeds = state.last_interval.iter().any(|e| {
            matches!(e, ValleyEvent::Fed(f) if f.forager_id == p.id && f.minute.0 + 1 >= state.minute.0)
        });
        let talk = state.talks.iter().find(|t| t.fire == fire);
        let role = match talk {
            _ if feeds => Role::Feeds,
            Some(t) if t.teller == p.id => Role::Tells,
            Some(t) if t.listeners.contains(&p.id) => hearing(t.tale.what),
            _ => Role::Quiet,
        };
        let place = p.evening.place.unwrap_or(0);
        Some(Self {
            role,
            place,
            on_a_log: ground_at(state, fire).is_some_and(|g| g.seats(place)),
            teller: talk.map(|t| t.teller).filter(|&t| t != p.id),
            look: 0.0,
            company: sitting_at(state, fire).len() > 1,
            holds: held_by(state, p.id).is_some(),
        })
    }

    /// What tells one way of sitting from another, for passing smoothly between them.
    pub fn style(self) -> u32 {
        let teller = self.teller.map_or(0, |t| 1 + t as u32);
        self.role as u32 * 2 + u32::from(self.holds) + 16 * teller
    }
}

/// Place `k` at a fire: ten side by side round it, and the next ten behind those.
pub fn seat(fire: Vec3, k: usize, id: usize) -> (Vec3, Vec3) {
    let row = k / PLACES;
    let place = (k % PLACES) as f32 + 0.5 * row as f32;
    // Nobody sits just so.
    let about = |salt: u32| visual_hash01((id as u32).wrapping_mul(7_919) ^ salt) - 0.5;
    let a = (place + 0.35 * about(17)) / PLACES as f32 * TAU;
    let out = Vec3::new(a.sin(), 0.0, a.cos());
    let far = RING_M + ROW_M * row as f32 + 0.2 * about(91);
    (fire + out * far, -out)
}

/// How far someone at `from`, who faces along `facing`, turns their head to look at `to`.
pub fn look(from: Vec3, facing: Vec3, to: Vec3) -> f32 {
    let way = to - from;
    let turn = way.x.atan2(way.z) - facing.x.atan2(facing.z);
    let turn = (turn + TAU * 1.5).rem_euclid(TAU) - TAU * 0.5;
    turn.clamp(-1.15, 1.15)
}

/// How someone sits there at a moment of their movement, which takes about 22 seconds in life.
pub fn pose(c: f32, id: usize, sitting: &Sitting) -> Pose {
    let base = resting(c, id);
    // Everyone keeps their own time, in words of a second or two.
    let own = visual_hash01((id as u32).wrapping_mul(104_729) ^ 5);
    let word = |n: u32| visual_hash01((id as u32 * 31) ^ (c * 14.0) as u32 ^ (n * 7_919));
    let beat = (c * 14.0).fract();
    let look = sitting.look;
    // Now and then they look into the fire instead.
    let away = pulse((c * 3.0 + own).fract(), 0.70, 0.98);
    let head_yaw = look * (1.0 - away);
    let mut p = match sitting.role {
        Role::Quiet => base,
        Role::Tells => {
            let raise =
                |i: u32| pulse(beat, 0.05, 0.95) * if word(i) > 0.35 { word(i + 2) } else { 0.0 };
            let (l, r) = (raise(0), raise(1));
            Pose {
                lean: base.lean + 0.05 + 0.06 * l.max(r),
                // They look from one to another.
                head_yaw: 1.0 * (c * 3.0 * TAU + own * TAU).sin(),
                head_pitch: -0.05 - 0.10 * r,
                shoulder: [0.70 + 0.65 * l, 0.70 + 0.75 * r],
                arm_out: [0.05 + 0.40 * l, 0.05 + 0.45 * r],
                elbow: [1.25 - 0.45 * l, 1.30 - 0.55 * r],
                ..base
            }
        }
        Role::Laughs => {
            // Not all of the time, and nobody just when the next one does.
            let laugh = pulse((c * 2.0 + own).fract(), 0.15, 0.40);
            let shake = laugh * 0.035 * (c * 90.0 * TAU).sin();
            Pose {
                lean: base.lean - 0.16 * laugh + shake,
                head_yaw,
                head_pitch: -0.28 * laugh,
                ..base
            }
        }
        Role::LeansIn => {
            let near = pulse((c * 1.5 + own).fract(), 0.10, 0.75);
            let nod = pulse((c * 5.0 + own).fract(), 0.45, 0.60);
            Pose {
                lean: base.lean + 0.20 * near,
                head_yaw,
                head_pitch: -0.12 * near + 0.16 * nod,
                ..base
            }
        }
        Role::Still => Pose {
            head_yaw: head_yaw * 0.4,
            head_pitch: 0.30 + 0.05 * (c * TAU).sin(),
            ..base
        },
        Role::Feeds => {
            let put = pulse((c * 5.0).fract(), 0.10, 0.90);
            Pose {
                lean: base.lean + 0.45 * put,
                head_yaw: 0.0,
                head_pitch: 0.15,
                shoulder: [base.shoulder[0], 0.60 + 0.75 * put],
                arm_out: [base.arm_out[0], 0.0],
                elbow: [base.elbow[0], 1.20 - 1.0 * put],
                ..base
            }
        }
    };
    if sitting.holds {
        // One arm under the child, and the legs crossed to lay it on.
        let lap = Pose::cross_legged();
        (p.hips, p.hip, p.hip_out, p.knee) = (lap.hips, lap.hip, lap.hip_out, lap.knee);
        (p.shoulder[0], p.arm_out[0], p.elbow[0]) = (0.55, 0.12, 1.35);
        p.arm_in[0] = 0.55;
    }
    p
}

/// How high a lap is.
pub const LAP_M: f32 = 0.20;

/// Where a child asleep on the lap of someone at `at`, who faces `facing`, lies, and which way.
pub fn on_lap(at: Vec3, facing: Vec3) -> (Vec3, Vec3) {
    (at + facing * 0.24, Vec3::Y.cross(facing))
}

/// "3 days ago", in a valley with years of `year` days.
fn ago(minute: Minute, now: Minute, year: i32) -> String {
    let year = i64::from(year.max(1));
    match now.day() - minute.day() {
        ..=0 => "today".to_string(),
        1 => "yesterday".to_string(),
        n if n < 2 * year => format!("{n} days ago"),
        n => format!("{} years ago", n / year),
    }
}

/// What people call the food that they pick at a place.
fn crop_name(kind: PlaceKind) -> &'static str {
    match kind {
        PlaceKind::HazelThicket => "nuts",
        PlaceKind::Burdock | PlaceKind::Reedmace => "roots",
        PlaceKind::Oak => "acorns",
        PlaceKind::Mushrooms => "mushrooms",
        _ => "berries",
    }
}

/// What `tale` is about, as something one can tell of.
pub fn told_of(state: &ValleyState, tale: &Tale, now: Minute) -> Vec<Part> {
    let when = say(format!(
        " {}",
        ago(tale.minute, now, state.config.days_per_year)
    ));
    let who_did = who(tale.who);
    let mut words = match tale.what {
        Happening::Picked { place, .. } => {
            let food = crop_name(state.layout.places.kind[place]);
            vec![say(format!("{food} ")), who_did, say(" picked")]
        }
        Happening::Fished { .. } => vec![say("fish "), who_did, say(" caught")],
        Happening::CutMeat { .. } => vec![say("a deer "), who_did, say(" cut up")],
        Happening::Learned { skill } => vec![
            say("how "),
            who_did,
            say(" learned "),
            Part::Name(skill.name().to_string()),
        ],
        Happening::Born => vec![say("the birth of "), who_did],
        Happening::Died => vec![say("the death of "), who_did],
        Happening::Visited { group_id } => {
            vec![
                say("a stay of "),
                who_did,
                say(" with "),
                Part::Camp(group_id),
            ]
        }
        Happening::Gave { to } => vec![say("how "), who_did, say(" gave something to "), who(to)],
        Happening::Refused { to } => vec![say("how "), who_did, say(" refused "), who(to)],
    };
    words.push(when);
    words
}

/// What someone has to do with the talk of the evening, for their panel.
#[derive(Debug, Clone, Default)]
pub struct EveningDetail {
    /// What they tell or hear now.
    pub now: Option<Vec<Part>>,
    /// What they were last told.
    pub heard: Option<Vec<Part>>,
    pub tales: usize,
    /// How many of the living were told good of them, and how many bad.
    pub well_spoken: usize,
    pub ill_spoken: usize,
}

impl EveningDetail {
    pub fn of(state: &ValleyState, p: &Forager) -> Self {
        let now = state.minute;
        let part =
            |t: &&valley_core::evenings::Talk| t.teller == p.id || t.listeners.contains(&p.id);
        let talk = state.talks.iter().find(part).map(|t| {
            let mut words = match t.teller == p.id {
                true => vec![say("Tells of ")],
                false => vec![say("Hears "), who(t.teller), say(" tell of ")],
            };
            words.extend(told_of(state, &t.tale, now));
            words
        });
        let heard = p.tales.last_heard().map(|h| {
            let mut words = vec![say("Last heard of ")];
            words.extend(told_of(state, &h.tale, now));
            let from = h.from.map_or_else(|| say("nobody"), who);
            words.extend([
                say(", from "),
                from,
                say(format!(
                    ", {}",
                    ago(h.minute, now, state.config.days_per_year)
                )),
            ]);
            words
        });
        let regards = (state.foragers.iter())
            .filter(|o| o.alive && o.id != p.id)
            .map(|o| o.tales.regard(&state.config, p.id).signum());
        let (mut well_spoken, mut ill_spoken) = (0, 0);
        for regard in regards {
            well_spoken += usize::from(regard > 0);
            ill_spoken += usize::from(regard < 0);
        }
        Self {
            now: talk,
            heard,
            tales: p.tales.0.len(),
            well_spoken,
            ill_spoken,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tale_names_the_food_and_counts_the_years_of_the_valley() {
        let day = |n: i64| Minute::from_days(n);
        assert_eq!(ago(day(5), day(100), 90), "95 days ago");
        assert_eq!(ago(day(5), day(275), 90), "3 years ago");
        assert_eq!(crop_name(PlaceKind::HazelThicket), "nuts");
        assert_eq!(crop_name(PlaceKind::Reedmace), "roots");
        assert_eq!(crop_name(PlaceKind::Oak), "acorns");
        assert_eq!(crop_name(PlaceKind::Mushrooms), "mushrooms");
    }

    #[test]
    fn people_sit_round_the_fire_facing_it_with_room_between_them() {
        let fire = Vec3::new(10.0, 0.0, -4.0);
        let seats: Vec<_> = (0..2 * PLACES).map(|k| seat(fire, k, k * 13)).collect();
        for (i, (at, face)) in seats.iter().enumerate() {
            let far = at.distance(fire);
            assert!((1.4..2.9).contains(&far), "{far}");
            assert!(face.dot((fire - *at).normalize()) > 0.999);
            for (other, _) in &seats[..i] {
                assert!(at.distance(*other) > 0.6);
            }
        }
        // Those of places next to each other sit side by side.
        assert!(seats[0].0.distance(seats[1].0) < 1.4);
        assert!(seats[0].1.dot(seats[PLACES / 2].1) < -0.9);
    }

    #[test]
    fn listeners_look_at_whoever_talks_and_nobody_moves_in_step() {
        let ahead = look(Vec3::ZERO, Vec3::Z, Vec3::new(0.0, 0.0, 3.0));
        assert!(ahead.abs() < 1e-5);
        assert!(look(Vec3::ZERO, Vec3::Z, Vec3::new(3.0, 0.0, 3.0)) > 0.7);
        assert!(look(Vec3::ZERO, Vec3::Z, Vec3::new(-3.0, 0.0, 3.0)) < -0.7);
        let laughs = Sitting {
            role: Role::Laughs,
            place: 0,
            on_a_log: false,
            teller: Some(9),
            look: 0.4,
            company: true,
            holds: false,
        };
        let backs = |id: usize| -> Vec<i32> {
            let at = |i: usize| (pose(i as f32 / 40.0, id, &laughs).head_pitch * 100.0) as i32;
            (0..40).map(at).collect()
        };
        for (a, b) in [(1, 2), (2, 3), (1, 3)] {
            assert_ne!(backs(a), backs(b));
        }
    }
}
