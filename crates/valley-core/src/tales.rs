//! What people tell each other. A tale is something that really happened, and each person holds
//! their own: what they lived through, and what others told them.

use crate::config::ValleyConfig;
use crate::engine::{Forager, ValleyState};
use crate::geometry::distance;
use crate::lore::{Skill, WATCHING};
use crate::ties::{TieEvent, tie_of};
use crate::units::{MINUTES_PER_DAY, Minute, PointCm};
use crate::view::PlaceKind;

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Happening {
    /// Food picked that day at a place, and what was left there.
    Picked {
        place: usize,
        kcal: i64,
        left: i32,
    },
    /// Fish caught that day in a water, and what was left in it.
    Fished {
        body_id: i32,
        at: PointCm,
        kcal: i64,
        stock: i32,
        capacity: i32,
    },
    /// Meat cut from a deer that day.
    CutMeat {
        kcal: i64,
    },
    Learned {
        skill: Skill,
    },
    Born,
    Died,
    /// A stay at another camp.
    Visited {
        group_id: usize,
    },
    Gave {
        to: usize,
    },
    /// Something asked for and refused by one who had it to spare.
    Refused {
        to: usize,
    },
}

impl Happening {
    /// How much there is to tell, and for how many days it stays news. By the fire people tell of
    /// each other far more than of food and work (`docs/CALIBRATION.md`, evenings by the fire).
    const fn weight(self) -> (i64, i64) {
        match self {
            Self::Picked { .. } => (8, 2),
            Self::Fished { .. } => (10, 3),
            Self::CutMeat { .. } => (100, 30),
            Self::Learned { .. } => (20, 10),
            Self::Born => (100, 120),
            Self::Died => (100, 360),
            Self::Visited { .. } => (60, 20),
            Self::Gave { .. } | Self::Refused { .. } => (40, 20),
        }
    }

    /// Whether news of `self` takes the place of `older` about the same person.
    fn renews(self, older: Self) -> bool {
        match (self, older) {
            (Self::Picked { place: a, .. }, Self::Picked { place: b, .. }) => a == b,
            (Self::Fished { body_id: a, .. }, Self::Fished { body_id: b, .. }) => a == b,
            (Self::CutMeat { .. }, Self::CutMeat { .. }) => false,
            (a, b) => a == b,
        }
    }

    /// The food in it, and the same with more food.
    const fn plus(self, more: i64) -> Self {
        match self {
            Self::Picked { place, kcal, left } => Self::Picked {
                place,
                kcal: kcal + more,
                left,
            },
            Self::Fished {
                body_id,
                at,
                kcal,
                stock,
                capacity,
            } => Self::Fished {
                body_id,
                at,
                kcal: kcal + more,
                stock,
                capacity,
            },
            Self::CutMeat { kcal } => Self::CutMeat { kcal: kcal + more },
            other => other,
        }
    }

    const fn kcal(self) -> i64 {
        match self {
            Self::Picked { kcal, .. } | Self::Fished { kcal, .. } | Self::CutMeat { kcal } => kcal,
            _ => 0,
        }
    }

    /// Whether it is about getting food today rather than about people.
    pub const fn is_of_food(self) -> bool {
        matches!(self, Self::Picked { .. } | Self::Fished { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tale {
    /// When it happened.
    pub minute: Minute,
    /// Whom it happened to, or who did it.
    pub who: usize,
    pub what: Happening,
}

/// A tale as one person holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held {
    pub tale: Tale,
    /// Who told them. `None` if they were there.
    pub from: Option<usize>,
    /// When they came by it.
    pub minute: Minute,
    /// How many people it passed through on its way from someone who was there.
    pub mouths: u32,
    /// When they last told it or heard it told.
    pub told: Option<Minute>,
}

/// Days after which people are ready to hear or tell the same thing again.
const TELLS_AGAIN_DAYS: i64 = 5;

impl Held {
    /// What the tale is worth telling at `minute`, however often it has been told.
    pub fn worth(&self, minute: Minute) -> i64 {
        let (weight, days) = self.tale.what.weight();
        let lasts = days * MINUTES_PER_DAY;
        weight * 1_000 * lasts / (lasts + (minute.0 - self.tale.minute.0).max(0))
    }

    /// How much they want to tell it at `minute`: not again right after it was told.
    pub fn urge(&self, minute: Minute) -> i64 {
        let Some(told) = self.told else {
            return self.worth(minute);
        };
        let since = (minute.0 - told.0).max(0);
        self.worth(minute) * since / (since + TELLS_AGAIN_DAYS * MINUTES_PER_DAY)
    }

    /// How far they trust it, in thousandths of what they saw themselves.
    pub fn trust_per_mille(&self, config: &ValleyConfig) -> i64 {
        (0..self.mouths).fold(1_000, |trust, _| {
            trust * i64::from(config.hearsay_trust_per_mille.0) / 1_000
        })
    }
}

/// The tales one person holds, in the order they came by them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tales(pub Vec<Held>);

impl Tales {
    pub fn get(&self, tale: &Tale) -> Option<&Held> {
        self.0.iter().find(|h| h.tale == *tale)
    }

    /// What they were last told, and by whom.
    pub fn last_heard(&self) -> Option<&Held> {
        self.0
            .iter()
            .filter(|h| h.from.is_some())
            .max_by_key(|h| h.minute)
    }

    /// Keeps `held`, in place of older news of the same thing. Beyond `limit` they forget what is
    /// least worth telling.
    fn keep(&mut self, held: Held, limit: usize) {
        let same = |h: &Held| h.tale.who == held.tale.who && held.tale.what.renews(h.tale.what);
        if (self.0.iter()).any(|h| same(h) && h.tale.minute >= held.tale.minute) {
            return;
        }
        self.0.retain(|h| !same(h));
        self.0.push(held);
        while self.0.len() > limit {
            let (least, _) = (self.0.iter().enumerate())
                .min_by_key(|(i, h)| (h.worth(held.minute), *i))
                .expect("more than none");
            self.0.remove(least);
        }
    }

    /// Something they lived through. Food from one place on one day makes one tale.
    fn live_through(&mut self, mut tale: Tale, limit: usize) {
        let today = |h: &&Held| {
            let meat = matches!(
                (tale.what, h.tale.what),
                (Happening::CutMeat { .. }, Happening::CutMeat { .. })
            );
            h.from.is_none()
                && h.tale.who == tale.who
                && h.tale.minute.day() == tale.minute.day()
                && (meat || tale.what.renews(h.tale.what))
        };
        if let Some(earlier) = self.0.iter().find(today).map(|h| h.tale) {
            tale.what = tale.what.plus(earlier.what.kcal());
            if matches!(tale.what, Happening::CutMeat { .. }) {
                self.0.retain(|h| h.tale != earlier);
            }
        }
        let held = Held {
            tale,
            from: None,
            minute: tale.minute,
            mouths: 0,
            told: None,
        };
        self.keep(held, limit);
    }

    /// Whom they hear `told` from tells it at `minute`.
    pub(crate) fn hear(&mut self, teller: usize, told: &Held, minute: Minute, limit: usize) {
        if let Some(held) = self.0.iter_mut().find(|h| h.tale == told.tale) {
            held.told = Some(minute);
            return;
        }
        let held = Held {
            from: Some(teller),
            minute,
            mouths: told.mouths + 1,
            told: Some(minute),
            ..*told
        };
        self.keep(held, limit);
    }

    pub(crate) fn mark_told(&mut self, tale: &Tale, minute: Minute) {
        if let Some(held) = self.0.iter_mut().find(|h| h.tale == *tale) {
            held.told = Some(minute);
        }
    }

    /// What they were told of `other`, in minutes of acquaintance: for giving and for what they can
    /// do, against refusing.
    pub fn regard(&self, config: &ValleyConfig, other: usize) -> i64 {
        let tales = self.0.iter().filter(|h| h.from.is_some());
        let speaks = |h: &Held| match h.tale.what {
            Happening::Gave { .. } | Happening::Learned { .. } => 1,
            Happening::Refused { .. } => -1,
            _ => 0,
        };
        let sum: i64 = tales.filter(|h| h.tale.who == other).map(speaks).sum();
        sum * config.said_goodwill_minutes.0
    }

    /// Whether they were told that `other` can do `skill`.
    pub fn told_of_skill(&self, other: usize, skill: Skill) -> bool {
        self.0.iter().any(|h| {
            h.from.is_some() && h.tale.who == other && h.tale.what == (Happening::Learned { skill })
        })
    }
}

/// What `person` makes of what they were told of `other`: the less, the better they know them.
pub fn regard_for(config: &ValleyConfig, person: &Forager, other: usize) -> i64 {
    let familiarity = tie_of(&person.ties, other).familiarity;
    person.tales.regard(config, other) * MINUTES_PER_DAY / (MINUTES_PER_DAY + familiarity)
}

/// `id` lived through `what`, which happened to `who`.
pub(crate) fn live_through(
    state: &mut ValleyState,
    id: usize,
    who: usize,
    what: Happening,
    minute: Minute,
) {
    let limit = state.config.tales_remembered as usize;
    let tale = Tale { minute, who, what };
    state.foragers[id].tales.live_through(tale, limit);
}

/// Everybody alive near `who` lived through what happened to them, and so did they.
pub(crate) fn seen_by_all_near(
    state: &mut ValleyState,
    who: usize,
    what: Happening,
    minute: Minute,
) {
    let at = state.foragers[who].position;
    for id in 0..state.foragers.len() {
        let p = &state.foragers[id];
        if p.alive && (id == who || distance(p.position, at) <= WATCHING) {
            live_through(state, id, who, what, minute);
        }
    }
}

/// What `event` leaves with the two it is between. People who share a hearth make nothing of it.
pub(crate) fn after_asking(state: &mut ValleyState, event: &TieEvent, minute: Minute) {
    let (who, other, what) = match event {
        TieEvent::Gift(g) => {
            let to = g.receiver_id;
            (g.giver_id, to, Happening::Gave { to })
        }
        TieEvent::Refusal(r) if r.reason == crate::ties::RefusalReason::Goodwill => {
            let to = r.asker_id;
            (r.forager_id, to, Happening::Refused { to })
        }
        _ => return,
    };
    if state.foragers[who].hearth == state.foragers[other].hearth {
        return;
    }
    live_through(state, who, who, what, minute);
    live_through(state, other, who, what, minute);
}

/// A water somebody was told of, with news from after they last fished there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HeardWater {
    body_id: i32,
    at: PointCm,
    stock: i32,
    capacity: i32,
    trust: i64,
    minute: Minute,
}

/// A thicket somebody was told of, with news from after they were last there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HeardPlace {
    place: usize,
    left: i32,
    trust: i64,
    minute: Minute,
}

/// What someone was told of food that is newer than what they saw.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Hearsay {
    waters: Vec<HeardWater>,
    places: Vec<HeardPlace>,
}

/// `own` guess, moved towards what was `told` as far as that is trusted.
fn swayed(own: i32, told: i32, trust: i64) -> i32 {
    ((i64::from(told) * trust + i64::from(own) * (1_000 - trust)) / 1_000) as i32
}

impl Hearsay {
    pub(crate) fn of(config: &ValleyConfig, person: &Forager) -> Self {
        let mut told = Self::default();
        for h in person.tales.0.iter().filter(|h| h.from.is_some()) {
            let (minute, trust) = (h.tale.minute, h.trust_per_mille(config));
            match h.tale.what {
                Happening::Fished {
                    body_id,
                    at,
                    stock,
                    capacity,
                    ..
                } => {
                    let own = person.fish_memory.get(&body_id);
                    if own.is_some_and(|own| own.minute >= minute) {
                        continue;
                    }
                    let news = HeardWater {
                        body_id,
                        at,
                        stock,
                        capacity,
                        trust,
                        minute,
                    };
                    match told.waters.iter_mut().find(|w| w.body_id == body_id) {
                        Some(w) if w.minute < minute => *w = news,
                        Some(_) => {}
                        None => told.waters.push(news),
                    }
                }
                Happening::Picked { place, left, .. } => {
                    let seen = |kind: PlaceKind| {
                        let own = person.memory.checked[kind as usize].get(&(place as u32));
                        own.is_some_and(|own| own.minute >= minute.0)
                    };
                    if seen(PlaceKind::BerryThicket) || seen(PlaceKind::HazelThicket) {
                        continue;
                    }
                    let news = HeardPlace {
                        place,
                        left,
                        trust,
                        minute,
                    };
                    match told.places.iter_mut().find(|p| p.place == place) {
                        Some(p) if p.minute < minute => *p = news,
                        Some(_) => {}
                        None => told.places.push(news),
                    }
                }
                _ => {}
            }
        }
        told
    }

    pub(crate) fn tells_of_water(&self, body_id: i32) -> bool {
        self.waters.iter().any(|w| w.body_id == body_id)
    }

    /// The waters they were told still had fish.
    pub(crate) fn waters(&self) -> impl Iterator<Item = (i32, PointCm)> {
        self.waters
            .iter()
            .filter(|w| w.stock > 0)
            .map(|w| (w.body_id, w.at))
    }

    /// The thickets they were told still had food.
    pub(crate) fn places(&self) -> impl Iterator<Item = usize> {
        self.places.iter().filter(|p| p.left > 0).map(|p| p.place)
    }

    /// The hourly catch they expect of a water where they would count on `own`, and on `full` with
    /// all its fish in it.
    pub(crate) fn catch(&self, body_id: i32, own: i32, full: i32) -> i32 {
        let Some(w) = self.waters.iter().find(|w| w.body_id == body_id) else {
            return own;
        };
        let told = i64::from(full) * i64::from(w.stock) / i64::from(w.capacity.max(1));
        swayed(own, told as i32, w.trust)
    }

    /// Whether they were told of the food at a thicket.
    pub(crate) fn tells_of(&self, place: usize) -> bool {
        self.places.iter().any(|p| p.place == place)
    }

    /// The food they expect at a thicket where they would count on `own`. `then` says what is
    /// there now of what was left there in a given minute.
    pub(crate) fn stock(&self, place: usize, own: i32, then: impl Fn(Minute, i32) -> i32) -> i32 {
        let Some(p) = self.places.iter().find(|p| p.place == place) else {
            return own;
        };
        swayed(own, then(p.minute, p.left), p.trust)
    }
}

/// What does not add up in what people tell.
pub(crate) fn tale_violations(state: &ValleyState) -> Vec<String> {
    let mut errors = Vec::new();
    for p in &state.foragers {
        if p.tales.0.len() > state.config.tales_remembered as usize {
            errors.push(format!("person {} holds too many tales", p.id));
        }
        for h in &p.tales.0 {
            let (tale, who) = (h.tale, &state.foragers[h.tale.who]);
            if h.from.is_none() != (h.mouths == 0) || h.from == Some(p.id) {
                errors.push(format!("person {} has {tale:?} from nowhere", p.id));
            }
            if tale.minute > h.minute || h.minute > state.minute {
                errors.push(format!("person {} knew {tale:?} too early", p.id));
            }
            let happened = match tale.what {
                Happening::Born => who.birth_minute == tale.minute,
                Happening::Died => who.death_minute == Some(tale.minute),
                Happening::Learned { skill } => who.knows(skill),
                _ => true,
            };
            if !happened {
                errors.push(format!(
                    "person {} tells of {tale:?}, which is not so",
                    p.id
                ));
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = MINUTES_PER_DAY;

    fn tale(minute: i64, who: usize, what: Happening) -> Tale {
        Tale {
            minute: Minute(minute),
            who,
            what,
        }
    }

    fn at_first_hand(tale: Tale) -> Held {
        let mut tales = Tales::default();
        tales.live_through(tale, 9);
        tales.0[0]
    }

    fn picked(place: usize, kcal: i64) -> Happening {
        let left = 100;
        Happening::Picked { place, kcal, left }
    }

    #[test]
    fn a_tale_keeps_who_told_it_and_through_how_many_it_came() {
        let config = ValleyConfig::flat_land();
        let born = at_first_hand(tale(5, 1, Happening::Born));
        assert_eq!((born.from, born.mouths), (None, 0));
        assert_eq!(born.trust_per_mille(&config), 1_000);
        let (mut second, mut third) = (Tales::default(), Tales::default());
        second.hear(1, &born, Minute(50), 9);
        third.hear(2, &second.0[0], Minute(90), 9);
        let h = third.0[0];
        assert_eq!((h.from, h.mouths, h.minute), (Some(2), 2, Minute(90)));
        assert_eq!(h.tale, born.tale, "nothing changes on the way");
        assert_eq!(h.trust_per_mille(&config), 490);
    }

    #[test]
    fn hearing_of_what_they_saw_leaves_it_their_own() {
        let mut tales = Tales::default();
        tales.live_through(tale(5, 1, Happening::Born), 9);
        let told = at_first_hand(tale(5, 1, Happening::Born));
        tales.hear(3, &told, Minute(50), 9);
        assert_eq!(tales.0.len(), 1);
        assert_eq!((tales.0[0].from, tales.0[0].told), (None, Some(Minute(50))));
    }

    #[test]
    fn a_day_at_one_place_is_one_tale_and_the_newest_counts() {
        let mut tales = Tales::default();
        tales.live_through(tale(10, 0, picked(4, 300)), 9);
        tales.live_through(tale(90, 0, picked(4, 200)), 9);
        assert_eq!(tales.0.len(), 1);
        assert_eq!(tales.0[0].tale.what, picked(4, 500));
        tales.live_through(tale(DAY + 10, 0, picked(4, 50)), 9);
        assert_eq!(tales.0.len(), 1);
        assert_eq!(tales.0[0].tale.what, picked(4, 50));
        // News that is older than what they know changes nothing.
        let old = at_first_hand(tale(500, 0, picked(4, 900)));
        tales.hear(2, &old, Minute(2 * DAY), 9);
        assert_eq!(tales.0[0].tale.what, picked(4, 50));
    }

    #[test]
    fn the_full_forget_what_is_least_worth_telling() {
        let mut tales = Tales::default();
        tales.live_through(tale(0, 1, Happening::Died), 2);
        tales.live_through(tale(0, 0, picked(4, 300)), 2);
        tales.live_through(tale(30 * DAY, 2, Happening::Born), 2);
        let left: Vec<_> = tales.0.iter().map(|h| h.tale.what).collect();
        assert_eq!(left, [Happening::Died, Happening::Born]);
    }

    #[test]
    fn nobody_tells_the_same_again_at_once_and_old_deaths_outlast_old_catches() {
        let mut died = at_first_hand(tale(0, 1, Happening::Died));
        let catch = at_first_hand(tale(0, 0, picked(4, 300)));
        let later = Minute(100 * DAY);
        assert!(died.urge(later) > 20 * catch.urge(later));
        died.told = Some(later);
        assert_eq!(died.urge(later), 0);
        assert!(died.urge(Minute(later.0 + 10 * DAY)) > 0);
    }

    #[test]
    fn what_they_are_told_of_a_water_moves_what_they_expect_only_so_far() {
        let news = |stock: i32, trust: i64| Hearsay {
            waters: vec![HeardWater {
                body_id: 3,
                at: PointCm::default(),
                stock,
                capacity: 100,
                trust,
                minute: Minute(9),
            }],
            places: Vec::new(),
        };
        // They would count on 400 an hour, and on 1,000 in a full water.
        assert_eq!(news(100, 700).catch(3, 400, 1_000), 820);
        assert_eq!(news(0, 700).catch(3, 400, 1_000), 120);
        assert_eq!(news(100, 490).catch(3, 400, 1_000), 694);
        assert_eq!(news(100, 700).catch(4, 400, 1_000), 400, "another water");
    }

    #[test]
    fn regard_comes_only_from_what_others_say() {
        let config = ValleyConfig::flat_land();
        let mut tales = Tales::default();
        tales.live_through(tale(0, 1, Happening::Gave { to: 0 }), 9);
        assert_eq!(tales.regard(&config, 1), 0, "that is in the tie already");
        let gave = at_first_hand(tale(9, 1, Happening::Gave { to: 5 }));
        tales.hear(5, &gave, Minute(20), 9);
        assert_eq!(tales.regard(&config, 1), config.said_goodwill_minutes.0);
        for asker in [6, 7] {
            let refused = at_first_hand(tale(12, 1, Happening::Refused { to: asker }));
            tales.hear(asker, &refused, Minute(30), 9);
        }
        assert_eq!(tales.regard(&config, 1), -config.said_goodwill_minutes.0);
        assert_eq!(tales.regard(&config, 2), 0);
    }
}
