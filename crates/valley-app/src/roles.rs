//! What people have mostly worked at lately. The simulation gives nobody a role: this is read off
//! the hours they put in.

use std::collections::VecDeque;

use valley_core::engine::ValleyEvent;
use valley_core::skills::{BUILD, FISH, FORAGE, HUNT, TECHNIQUE, TRAP, WOOD};

/// How far back it looks: a season and a half would hide that somebody took up other work.
const DAYS: usize = 20;
/// Work that takes less than this share of somebody's hours is not worth a word.
const LEAST_PERCENT: i64 = 15;
/// The kinds of work, with all axe making as one.
const KINDS: usize = TECHNIQUE + 1;

/// The seconds each person worked at each kind of work, a day at a time.
#[derive(Debug, Clone, Default)]
pub struct Roles(Vec<VecDeque<[i64; KINDS]>>);

impl Roles {
    pub fn note(&mut self, event: &ValleyEvent) {
        let ValleyEvent::Skills(e) = event else {
            return;
        };
        if self.0.len() <= e.forager_id {
            self.0.resize_with(e.forager_id + 1, VecDeque::new);
        }
        let mut day = [0; KINDS];
        for (slot, seconds) in e.worked.iter().enumerate() {
            day[slot.min(TECHNIQUE)] += seconds;
        }
        let days = &mut self.0[e.forager_id];
        days.push_back(day);
        if days.len() > DAYS {
            days.pop_front();
        }
    }

    /// The one or two kinds of work that took most of the hours `id` worked lately.
    pub fn mostly(&self, id: usize) -> Option<String> {
        let mut spent = [0; KINDS];
        for day in self.0.get(id)? {
            for (sum, seconds) in spent.iter_mut().zip(day) {
                *sum += seconds;
            }
        }
        let all: i64 = spent.iter().sum();
        if all == 0 {
            return None;
        }
        let mut shares: Vec<(i64, usize)> = (spent.iter().enumerate())
            .map(|(slot, seconds)| (seconds * 100 / all, slot))
            .filter(|(percent, _)| *percent >= LEAST_PERCENT)
            .collect();
        shares.sort_by_key(|&(percent, slot)| (-percent, slot));
        let words = shares.iter().take(2);
        let words: Vec<String> = words
            .map(|&(percent, slot)| format!("{} {percent}%", name(slot)))
            .collect();
        Some(words.join(", "))
    }
}

const fn name(slot: usize) -> &'static str {
    match slot {
        FORAGE => "picking",
        WOOD => "firewood",
        FISH => "fishing",
        HUNT => "hunting",
        TRAP => "trapping",
        BUILD => "building",
        _ => "making axes",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valley_core::config::ValleyConfig;
    use valley_core::skills::{SkillsEvent, skills_of};
    use valley_core::units::{Minute, PerMille};

    fn day(roles: &mut Roles, worked: &[(usize, i64)]) {
        let mut seconds = vec![0; TECHNIQUE + 3];
        for &(slot, s) in worked {
            seconds[slot] = s;
        }
        let nothing = vec![0; TECHNIQUE + 3];
        let config = ValleyConfig::default();
        roles.note(&ValleyEvent::Skills(SkillsEvent {
            minute: Minute(0),
            forager_id: 1,
            worked: seconds,
            experience_before: nothing.clone(),
            skills: skills_of(&config, &nothing, 0, false, PerMille(1_000)),
            experience: nothing,
        }));
    }

    #[test]
    fn a_role_is_what_the_last_days_were_spent_on() {
        let mut roles = Roles::default();
        assert_eq!(roles.mostly(1), None);
        day(&mut roles, &[]);
        assert_eq!(roles.mostly(1), None);
        assert_eq!(roles.mostly(0), None);
        day(&mut roles, &[(FISH, 6_000), (WOOD, 3_000), (HUNT, 1_000)]);
        assert_eq!(
            roles.mostly(1).as_deref(),
            Some("fishing 60%, firewood 30%")
        );
        for _ in 0..DAYS {
            day(&mut roles, &[(TECHNIQUE, 500), (TECHNIQUE + 2, 500)]);
        }
        assert_eq!(roles.mostly(1).as_deref(), Some("making axes 100%"));
    }
}
