//! Whom people go along with when they move, over the last year. The simulation gives nobody a rank:
//! what a camp's most followed person is called is worked out here.

use std::collections::{BTreeMap, BTreeSet};

use valley_core::engine::ValleyEvent;
use valley_core::units::MINUTES_PER_DAY;

/// A household that moved because somebody else proposed it, by its first head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Followed {
    minute: i64,
    who: usize,
    whom: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Following {
    /// When each person last proposed to move, and who meant to come along.
    proposed: BTreeMap<usize, (i64, Vec<usize>)>,
    followed: Vec<Followed>,
}

/// How much one person counts for in the moves of their camp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Say {
    /// Households of the camp that followed them in the last year.
    pub households: usize,
    /// Those that followed anybody.
    pub of: usize,
    /// The people they could have followed: everybody who proposed a move.
    pub proposers: usize,
    pub title: Option<Title>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Title {
    /// More households followed them than everybody else together.
    Chief,
    MostListenedTo,
}

impl Following {
    pub fn note(&mut self, event: &ValleyEvent, days_per_year: i32) {
        let year = i64::from(days_per_year) * MINUTES_PER_DAY;
        match event {
            ValleyEvent::Proposed(e) => {
                let came = (e.minute.0, e.came.clone());
                self.proposed.insert(e.proposer, came);
                self.proposed.retain(|_, p| p.0 > e.minute.0 - year);
            }
            // They set off the morning after. Only then has anybody followed.
            ValleyEvent::Moved(e) => {
                self.followed.retain(|f| f.minute > e.minute.0 - year);
                let Some((when, came)) = self.proposed.get_mut(&e.proposer) else {
                    return;
                };
                if e.minute.0 - *when > MINUTES_PER_DAY {
                    return;
                }
                for who in std::mem::take(came) {
                    if e.people.contains(&who) {
                        self.followed.push(Followed {
                            minute: e.minute.0,
                            who,
                            whom: e.proposer,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    /// How much `id` counts for in their camp, if anybody who lives there followed them. `homes` is
    /// where everybody lives.
    pub fn say(
        &self,
        id: usize,
        homes: &[Option<usize>],
        now: i64,
        days_per_year: i32,
    ) -> Option<Say> {
        let since = now - i64::from(days_per_year) * MINUTES_PER_DAY;
        let camp = homes[id]?;
        let mut each: BTreeMap<usize, usize> = BTreeMap::new();
        let here = |f: &&Followed| f.minute > since && homes[f.who] == Some(camp);
        for f in self.followed.iter().filter(here) {
            *each.entry(f.whom).or_default() += 1;
        }
        let households = *each.get(&id)?;
        let of = each.values().sum();
        let others = each.iter().filter(|e| *e.0 != id).map(|e| *e.1).max();
        let asked = self.proposed.iter().filter(|p| p.1.0 > since);
        let mut proposers: BTreeSet<usize> = asked
            .map(|p| *p.0)
            .filter(|&p| homes[p] == Some(camp))
            .collect();
        proposers.extend(each.keys());
        let title = if households * 2 > of {
            Some(Title::Chief)
        } else if others.is_none_or(|most| households > most) {
            Some(Title::MostListenedTo)
        } else {
            None
        };
        Some(Say {
            households,
            of,
            proposers: proposers.len(),
            title,
        })
    }
}

impl Say {
    pub fn title(&self) -> &'static str {
        match self.title {
            Some(Title::Chief) => "Chief",
            Some(Title::MostListenedTo) => "Most listened to",
            None => "Followed by some",
        }
    }

    /// What it rests on, and what it would be by chance.
    pub fn told(&self) -> String {
        let share = |n: usize, of: usize| (n * 100 + of / 2) / of;
        format!(
            "{} of the {} households here that followed somebody's move in the last year followed them: {}%, against {}% by chance",
            self.households,
            self.of,
            share(self.households, self.of),
            share(1, self.proposers),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valley_core::homes::MovedEvent;
    use valley_core::influence::ProposedEvent;
    use valley_core::units::{Minute, PointCm};

    const YEAR: i32 = 90;

    /// `whom` proposes on the evening of `day`, and those of `came` who are in `go` set off with them.
    fn moves(f: &mut Following, day: i64, whom: usize, came: &[usize], go: &[usize]) {
        let evening = day * MINUTES_PER_DAY + 1_200;
        let proposed = ProposedEvent {
            minute: Minute(evening),
            proposer: whom,
            group_id: 0,
            to_group: None,
            to: PointCm::default(),
            asked: came.to_vec(),
            came: came.to_vec(),
        };
        f.note(&ValleyEvent::Proposed(proposed), YEAR);
        let moved = MovedEvent {
            minute: Minute(evening + 720),
            proposer: whom,
            from_group: Some(0),
            to_group: Some(0),
            flag: PointCm::default(),
            people: std::iter::once(whom).chain(go.iter().copied()).collect(),
            whole_camp: false,
            joins: false,
        };
        f.note(&ValleyEvent::Moved(moved), YEAR);
    }

    fn say(
        f: &Following,
        id: usize,
        homes: &[Option<usize>],
        day: i64,
    ) -> Option<(usize, usize, usize, Option<Title>)> {
        let say = f.say(id, homes, day * MINUTES_PER_DAY, YEAR)?;
        Some((say.households, say.of, say.proposers, say.title))
    }

    #[test]
    fn a_chief_is_followed_by_more_than_half() {
        let homes = [Some(0); 8];
        let mut f = Following::default();
        moves(&mut f, 1, 0, &[2, 3], &[2, 3]);
        moves(&mut f, 2, 1, &[4, 5], &[4, 5]);
        assert_eq!(say(&f, 0, &homes, 3), Some((2, 4, 2, None)));
        moves(&mut f, 3, 2, &[4], &[4]);
        moves(&mut f, 4, 0, &[5], &[5]);
        // Three of six is half, not more.
        assert_eq!(
            say(&f, 0, &homes, 5),
            Some((3, 6, 3, Some(Title::MostListenedTo)))
        );
        moves(&mut f, 5, 0, &[6], &[6]);
        assert_eq!(say(&f, 0, &homes, 6), Some((4, 7, 3, Some(Title::Chief))));
        assert_eq!(say(&f, 1, &homes, 6), Some((2, 7, 3, None)));
        assert_eq!(say(&f, 7, &homes, 6), None);
    }

    #[test]
    fn only_who_really_went_counts_and_for_a_year() {
        let homes = [Some(0); 4];
        let mut f = Following::default();
        moves(&mut f, 1, 0, &[1, 2], &[2]);
        assert_eq!(say(&f, 0, &homes, 3), Some((1, 1, 1, Some(Title::Chief))));
        assert_eq!(say(&f, 0, &homes, 80), Some((1, 1, 1, Some(Title::Chief))));
        assert_eq!(say(&f, 0, &homes, 93), None);
    }

    #[test]
    fn a_camp_counts_those_who_live_there_now() {
        let mut f = Following::default();
        moves(&mut f, 1, 0, &[1, 2], &[1, 2]);
        moves(&mut f, 2, 3, &[1], &[1]);
        let homes = [Some(0), Some(1), Some(0), Some(1)];
        assert_eq!(say(&f, 0, &homes, 3), Some((1, 1, 1, Some(Title::Chief))));
        assert_eq!(say(&f, 3, &homes, 3), Some((1, 2, 2, None)));
        assert_eq!(say(&f, 0, &[None; 4], 3), None);
    }
}
