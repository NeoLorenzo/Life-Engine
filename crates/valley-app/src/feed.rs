//! News from all over the valley: what the engine's events say happened, in words.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use glam::Vec3;
use valley_core::engine::{ValleyEvent, ValleyState};
use valley_core::mesh::mesh_height;
use valley_core::nature::Sex;
use valley_core::tasks::ActionReason;
use valley_core::ties::GiftGood;
use valley_core::units::{MINUTES_PER_DAY, PointCm};

use crate::camera::Camera;
use crate::season::crop_name;
use crate::snapshot::{death_cause_label, reason_label};

/// Everyday events kept from one snapshot to the next; at high speed most go by unseen.
const MINOR_PER_STEP: usize = 60;
const KEPT: usize = 250;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewsKind {
    Camp,
    Family,
    Birth,
    Death,
    Land,
    Everyday,
}

#[derive(Debug, Clone)]
pub struct News {
    pub minute: i64,
    pub kind: NewsKind,
    pub text: String,
    pub forager_id: Option<usize>,
    pub pos: Option<[f32; 3]>,
}

/// Turns the events of each simulation step into [`News`].
#[derive(Debug, Default)]
pub struct Reporter {
    whole_huts: BTreeSet<usize>,
    /// What each person was last reported doing.
    doing: BTreeMap<usize, ActionReason>,
    news: Vec<News>,
}

fn who(id: usize) -> String {
    format!("Forager {}", id + 1)
}

fn both(a: usize, b: usize) -> String {
    format!("Foragers {} and {}", a + 1, b + 1)
}

fn with_children(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => ", with a child".to_string(),
        n => format!(", with {n} children"),
    }
}

/// Kind, text, the person to go to and, if not where that person is, the place.
type Told = (NewsKind, String, Option<usize>, Option<PointCm>);

fn big_news(state: &ValleyState, event: &ValleyEvent) -> Option<Told> {
    Some(match event {
        ValleyEvent::GroupFounded(e) => {
            let [a, b] = e.founder_ids;
            let text = format!(
                "{} formed Group {} and set up camp{}",
                both(a, b),
                e.group_id + 1,
                with_children(e.children.len())
            );
            (NewsKind::Camp, text, Some(a), Some(e.flag))
        }
        ValleyEvent::GroupJoined(e) => {
            let text = format!(
                "{} joined Group {}{}",
                who(e.forager_id),
                e.group_id + 1,
                with_children(e.children.len())
            );
            (NewsKind::Camp, text, Some(e.forager_id), Some(e.hearth))
        }
        ValleyEvent::GroupDissolved(e) => {
            let left = e.survivor_id.map_or("nobody is left".to_string(), |id| {
                format!("only {} is left", who(id))
            });
            let text = format!("Group {} broke up: {left}", e.group_id + 1);
            let flag = state.groups.get(e.group_id).map(|g| g.flag);
            (NewsKind::Camp, text, e.survivor_id, flag)
        }
        ValleyEvent::Paired(e) => (
            NewsKind::Family,
            format!("{} became partners", both(e.forager_id, e.other_id)),
            Some(e.forager_id),
            None,
        ),
        ValleyEvent::Conceived(e) => (
            NewsKind::Family,
            format!("{} is pregnant", who(e.forager_id)),
            Some(e.forager_id),
            None,
        ),
        ValleyEvent::Born(e) => {
            let child = match e.sex {
                Sex::Female => "girl",
                Sex::Male => "boy",
            };
            let text = format!(
                "A {child}, {}, was born to {}",
                who(e.forager_id),
                both(e.mother_id, e.father_id)
            );
            (NewsKind::Birth, text, Some(e.forager_id), Some(e.position))
        }
        ValleyEvent::Death(e) => {
            let text = format!(
                "{} died at {}: {}",
                who(e.forager_id),
                age(e.age_milli),
                death_cause_label(e.cause).to_lowercase()
            );
            (NewsKind::Death, text, Some(e.forager_id), None)
        }
        ValleyEvent::Harvest(e) => {
            let text = format!(
                "A new year. Hazelnuts: {}, berries: {}",
                crop_name(e.harvest.hazel).to_lowercase(),
                crop_name(e.harvest.berries).to_lowercase()
            );
            (NewsKind::Land, text, None, None)
        }
        _ => return None,
    })
}

fn age(milli: i32) -> String {
    if milli < 2_000 {
        format!("{} months", milli * 12 / 1_000)
    } else {
        (milli / 1_000).to_string()
    }
}

fn small_news(event: &ValleyEvent) -> Option<(usize, String)> {
    Some(match event {
        ValleyEvent::TaskStart(e) => {
            let doing = reason_label(Some(e.task.reason)).to_lowercase();
            (e.forager_id, format!("{}: {doing}", who(e.forager_id)))
        }
        ValleyEvent::Fed(e) => (
            e.mother_id,
            format!("{} nursed {}", who(e.mother_id), who(e.forager_id)),
        ),
        ValleyEvent::Gift(e) => {
            let what = match e.good {
                GiftGood::Food => format!("{} kcal of food", e.amount),
                GiftGood::Wood => format!("{} kg of wood", e.amount),
            };
            let text = format!("{} gave {} {what}", who(e.giver_id), who(e.receiver_id));
            (e.giver_id, text)
        }
        ValleyEvent::Refusal(e) => {
            let what = match e.good {
                GiftGood::Food => "food",
                GiftGood::Wood => "wood",
            };
            let text = format!("{} refused {} {what}", who(e.forager_id), who(e.asker_id));
            (e.forager_id, text)
        }
        ValleyEvent::Stored(e) => (
            e.forager_id,
            format!("{} put food in the store", who(e.forager_id)),
        ),
        ValleyEvent::Made(e) => (e.forager_id, format!("{} made an axe", who(e.forager_id))),
        ValleyEvent::Sale(e) => (
            e.buyer_id,
            format!("{} got an axe from {}", who(e.buyer_id), who(e.seller_id)),
        ),
        ValleyEvent::Learnt(e) => (
            e.forager_id,
            format!("{} learnt a new way to make axes", who(e.forager_id)),
        ),
        _ => return None,
    })
}

impl Reporter {
    pub fn new(state: &ValleyState) -> Self {
        Self {
            whole_huts: whole_huts(state).collect(),
            doing: BTreeMap::new(),
            news: Vec::new(),
        }
    }

    /// Reads the events of the step that was just taken.
    pub fn read(&mut self, state: &ValleyState, half_cm: f32) {
        let start = self.news.len();
        let world = |p: PointCm| {
            let h = mesh_height(&state.nav.mesh, p.x.0, p.y.0);
            Camera::cm_to_world(p.x.0, h, p.y.0, half_cm).to_array()
        };
        let place = |id: usize| state.foragers.get(id).map(|f| f.position);
        let mut small = Vec::new();
        for event in &state.last_interval {
            // People take up the same task again whenever something stirs them: tell only changes.
            let again = matches!(event, ValleyEvent::TaskStart(e)
                if self.doing.insert(e.forager_id, e.task.reason) == Some(e.task.reason));
            if !again {
                small.push(event);
            }
            if let Some((kind, text, forager_id, at)) = big_news(state, event) {
                self.news.push(News {
                    minute: event_minute(event, state),
                    kind,
                    text,
                    forager_id,
                    pos: at.or(forager_id.and_then(place)).map(world),
                });
            }
        }
        let small = small.into_iter().rev().filter_map(|event| {
            let (id, text) = small_news(event)?;
            Some(News {
                minute: event_minute(event, state),
                kind: NewsKind::Everyday,
                text,
                forager_id: Some(id),
                pos: None,
            })
        });
        self.news.extend(small.take(MINOR_PER_STEP));
        for hut in state.huts.iter().filter(|h| is_whole(state, h.logs)) {
            if self.whole_huts.insert(hut.id) {
                self.news.push(News {
                    minute: state.minute.0,
                    kind: NewsKind::Camp,
                    text: format!("{} finished a hut", who(hut.builder_id)),
                    forager_id: Some(hut.builder_id),
                    pos: Some(world(hut.position)),
                });
            }
        }
        self.news[start..].sort_by_key(|n| n.minute);
    }

    pub fn take(&mut self) -> Vec<News> {
        std::mem::take(&mut self.news)
    }
}

fn is_whole(state: &ValleyState, logs: i32) -> bool {
    logs >= state.config.hut_logs
}

fn whole_huts(state: &ValleyState) -> impl Iterator<Item = usize> {
    state
        .huts
        .iter()
        .filter(|h| is_whole(state, h.logs))
        .map(|h| h.id)
}

fn event_minute(event: &ValleyEvent, state: &ValleyState) -> i64 {
    match event {
        ValleyEvent::GroupFounded(e) => e.minute,
        ValleyEvent::GroupJoined(e) => e.minute,
        ValleyEvent::GroupDissolved(e) => e.minute,
        ValleyEvent::Paired(e) => e.minute,
        ValleyEvent::Conceived(e) => e.minute,
        ValleyEvent::Born(e) => e.minute,
        ValleyEvent::Death(e) => e.minute,
        ValleyEvent::Harvest(e) => e.minute,
        ValleyEvent::TaskStart(e) => e.minute,
        ValleyEvent::Fed(e) => e.minute,
        ValleyEvent::Gift(e) => e.minute,
        ValleyEvent::Refusal(e) => e.minute,
        ValleyEvent::Stored(e) => e.minute,
        ValleyEvent::Made(e) => e.minute,
        ValleyEvent::Sale(e) => e.minute,
        ValleyEvent::Learnt(e) => e.minute,
        _ => state.minute,
    }
    .0
}

/// The latest news. Big events are kept apart so that everyday ones never push them out.
#[derive(Debug, Default)]
pub struct Feed {
    big: VecDeque<News>,
    small: VecDeque<News>,
}

impl Feed {
    pub fn add(&mut self, news: Vec<News>) {
        for n in news {
            let list = if n.kind == NewsKind::Everyday {
                &mut self.small
            } else {
                &mut self.big
            };
            list.push_front(n);
            list.truncate(KEPT);
        }
    }

    pub fn clear(&mut self) {
        self.big.clear();
        self.small.clear();
    }

    /// Newest first.
    pub fn latest(&self, with_everyday: bool) -> Vec<&News> {
        let mut out: Vec<&News> = self.big.iter().collect();
        if with_everyday {
            out.extend(&self.small);
            out.sort_by_key(|n| std::cmp::Reverse(n.minute));
            out.truncate(KEPT);
        }
        out
    }
}

impl News {
    pub fn time_label(&self) -> String {
        let m = self.minute.rem_euclid(MINUTES_PER_DAY);
        let day = self.minute.div_euclid(MINUTES_PER_DAY) + 1;
        format!("Day {day} · {:02}:{:02}", m / 60, m % 60)
    }

    pub fn place(&self) -> Option<Vec3> {
        self.pos.map(Vec3::from_array)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::RunSettings;
    use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, create_valley};
    use valley_core::units::Minute;

    #[test]
    fn big_events_survive_a_flood_of_small_ones_and_match_the_engine() {
        let settings = RunSettings {
            seed: 42,
            days_per_year: 8,
            world_km: 1,
            founders: 12,
            scattered: true,
        };
        let mut state = create_valley(settings.to_valley_config().unwrap()).unwrap();
        state.record_events = true;
        let mut ws = ValleyWorkspace::for_valley(&state);
        let mut reporter = Reporter::new(&state);
        let mut feed = Feed::default();
        let mut groups = 0;
        for hour in 1..=24 * 20 {
            advance_valley_with_cache(&mut state, Minute(hour * 60), &mut ws);
            groups += state
                .last_interval
                .iter()
                .filter(|e| matches!(e, ValleyEvent::GroupFounded(_)))
                .count();
            reporter.read(&state, 50_000.0);
            feed.add(reporter.take());
        }
        let told = |part: &str| {
            let big = feed.latest(false);
            big.iter().filter(|n| n.text.contains(part)).count()
        };
        assert!(groups > 0);
        assert_eq!(told("set up camp"), groups);
        assert_eq!(
            told(" died at "),
            state.foragers.iter().filter(|p| !p.alive).count()
        );
        assert_eq!(feed.small.len(), KEPT);
        let doing: Vec<&News> = feed
            .small
            .iter()
            .filter(|n| n.text.contains(": "))
            .collect();
        for (i, n) in doing.iter().enumerate() {
            let before = doing[i + 1..].iter().find(|o| o.forager_id == n.forager_id);
            assert!(before.is_none_or(|o| o.text != n.text), "{n:?}");
        }
        assert!(
            feed.latest(false)
                .iter()
                .all(|n| n.kind != NewsKind::Everyday)
        );
        assert!(feed.latest(true).len() <= KEPT);
        let minutes: Vec<i64> = feed.latest(true).iter().map(|n| n.minute).collect();
        assert!(minutes.is_sorted_by(|a, b| a >= b));
    }
}
