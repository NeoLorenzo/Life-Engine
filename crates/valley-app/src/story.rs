//! Everybody's life in short, for reading back later.
//!
//! The simulation thread hands every event to [`Stories::read`] as it happens, at every speed, so a
//! life is written down in full however fast it goes by. Only what a life is told by is kept: its
//! [`Moment`]s, and what each person has done for another in numbers.
//!
//! To tell a new kind of moment: add it to [`What`], write it down in [`Stories::note`], and say it
//! in [`Stories::tell`]. The compiler asks for the rest.

use std::collections::BTreeMap;

use valley_core::calendar::{season_of, year_of};
use valley_core::deer::Species;
use valley_core::engine::{DeathCause, ValleyEvent, ValleyState};
use valley_core::growth::age_milli;
use valley_core::hunting::HuntNews;
use valley_core::huts::Tier;
use valley_core::lore::{How, Skill, SkillSet};
use valley_core::mesh::mesh_height;
use valley_core::nature::Sex;
use valley_core::shots::Missile;
use valley_core::ties::GiftGood;
use valley_core::traps::TrapNews;
use valley_core::units::{MINUTES_PER_DAY, Minute, PointCm};

use crate::badges::skill_icon;
use crate::camera::Camera;
use crate::feed::{Part, death_icon, follow_homes, say, who};
use crate::following::{Following, Say};
use crate::icons::Icon;
use crate::season::season_name;

/// Moments told of a life until all are asked for.
const TOLD: usize = 12;

/// Something that happened in a life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    /// One of the first people in the valley.
    Came,
    Born,
    Partner(usize),
    Child(usize),
    /// Someone of their family died.
    Lost(usize),
    Skill {
        skill: Skill,
        how: How,
        from: Option<usize>,
        /// Nobody in the valley could do it before.
        first: bool,
    },
    FirstDeer {
        species: Species,
        female: bool,
        missile: Missile,
        with: Option<usize>,
    },
    FirstHare,
    Founded {
        camp: usize,
        with: usize,
    },
    Joined {
        camp: usize,
        met: usize,
    },
    /// Taken along as a child.
    Brought {
        camp: usize,
        by: usize,
    },
    Moved {
        from: Option<usize>,
        to: Option<usize>,
        others: usize,
        whole_camp: bool,
        joins: bool,
    },
    /// The others of their camp died or left.
    LeftAlone(usize),
    Shelter(Tier),
    /// A time of hunger: how little of their reserve they were down to, and who gave them food.
    Hungry {
        low_per_mille: i32,
        fed_by: Option<usize>,
        and_others: usize,
    },
    /// Gave food to somebody in a time of hunger.
    Fed(usize),
    /// Dug or heaped somebody's grave.
    Buried(usize),
    Died(DeathCause),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Moment {
    minute: i64,
    at: PointCm,
    what: What,
}

/// What somebody else has done for a person, or refused them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Dealings {
    food: u32,
    wood: u32,
    /// Food given in a time of hunger.
    saved: u32,
    /// Refused for want of goodwill, which is held against them. Having nothing to spare is not.
    refused_food: u32,
    refused_wood: u32,
    refused_at: i64,
    axes: u32,
    built: u32,
    taught: SkillSet,
}

/// A time of hunger that is not over.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hunger {
    /// Where among their moments it stands.
    moment: usize,
    fed_by: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Life {
    sex: Sex,
    born: i64,
    parents: [Option<usize>; 2],
    children: Vec<usize>,
    /// Everybody they were a couple with, the latest last.
    partners: Vec<usize>,
    died: Option<(i64, DeathCause)>,
    deer: u32,
    /// Where they were last heard of.
    at: PointCm,
    hunger: Option<Hunger>,
    moments: Vec<Moment>,
    others: BTreeMap<usize, Dealings>,
    /// The day they first saw each person. Everybody meets nearly everybody, so this is kept small.
    met: BTreeMap<u32, u32>,
}

impl Life {
    fn add(&mut self, minute: Minute, what: What) {
        self.add_at(minute, self.at, what);
    }

    fn add_at(&mut self, minute: Minute, at: PointCm, what: What) {
        self.moments.push(Moment {
            minute: minute.0,
            at,
            what,
        });
    }
}

/// The lives of everybody who ever lived in the valley.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stories {
    lives: Vec<Life>,
    /// Each person's group as of the event being read.
    homes: Vec<Option<usize>>,
    following: Following,
}

impl Stories {
    pub fn new(state: &ValleyState) -> Self {
        let lives = state.foragers.iter().map(|p| {
            let mut life = Life {
                sex: p.nature.sex,
                born: p.birth_minute.0,
                parents: [p.mother_id, p.father_id],
                children: Vec::new(),
                partners: p.partner_id.into_iter().collect(),
                died: None,
                deer: 0,
                at: p.position,
                hunger: None,
                moments: Vec::new(),
                others: BTreeMap::new(),
                met: BTreeMap::new(),
            };
            life.add(state.minute, What::Came);
            life
        });
        Self {
            lives: lives.collect(),
            homes: state.foragers.iter().map(|f| f.group_id).collect(),
            following: Following::default(),
        }
    }

    /// Writes down what the step that was just taken brought.
    pub fn read(&mut self, state: &ValleyState) {
        for event in &state.last_interval {
            self.note(state, event);
            self.following.note(event, state.config.days_per_year);
            follow_homes(&mut self.homes, event);
        }
    }

    fn from(&mut self, who: usize, other: usize) -> &mut Dealings {
        self.lives[who].others.entry(other).or_default()
    }

    /// Works from the event alone: at high speed the state is already up to a day further on.
    fn note(&mut self, state: &ValleyState, event: &ValleyEvent) {
        match event {
            ValleyEvent::TaskEnd(e) => self.lives[e.forager_id].at = e.position,
            ValleyEvent::TaskStart(e) => {
                self.lives[e.forager_id].at = e.position;
                self.weigh(state, e.forager_id, e.minute, e.reserve_per_mille);
            }
            ValleyEvent::Meet(e) => {
                let day = (e.minute.0 / MINUTES_PER_DAY) as u32;
                let met = &mut self.lives[e.forager_id].met;
                met.entry(e.other_id as u32).or_insert(day);
            }
            ValleyEvent::Born(e) => {
                let parents = [e.mother_id, e.father_id];
                assert_eq!(e.forager_id, self.lives.len(), "born out of turn");
                let mut life = Life {
                    sex: e.sex,
                    born: e.minute.0,
                    parents: parents.map(Some),
                    children: Vec::new(),
                    partners: Vec::new(),
                    died: None,
                    deer: 0,
                    at: e.position,
                    hunger: None,
                    moments: Vec::new(),
                    others: BTreeMap::new(),
                    met: BTreeMap::new(),
                };
                life.add(e.minute, What::Born);
                self.lives.push(life);
                for id in parents {
                    self.lives[id].children.push(e.forager_id);
                    if self.lives[id].died.is_none() {
                        self.lives[id].add_at(e.minute, e.position, What::Child(e.forager_id));
                    }
                }
            }
            ValleyEvent::Paired(e) => {
                for (id, other) in [(e.forager_id, e.other_id), (e.other_id, e.forager_id)] {
                    self.lives[id].partners.push(other);
                    self.lives[id].add(e.minute, What::Partner(other));
                }
            }
            ValleyEvent::Death(e) => {
                let id = e.forager_id;
                for other in self.close_family(id) {
                    if self.lives[other].died.is_none() {
                        self.lives[other].add(e.minute, What::Lost(id));
                    }
                }
                let life = &mut self.lives[id];
                life.died = Some((e.minute.0, e.cause));
                life.hunger = None;
                life.add(e.minute, What::Died(e.cause));
            }
            ValleyEvent::Buried(e) => {
                for &id in &e.by {
                    if self.lives[id].died.is_none() {
                        self.lives[id].add(e.minute, What::Buried(e.person));
                    }
                }
            }
            ValleyEvent::Skill(e) => {
                let (skill, how, from) = (e.skill, e.how, e.from);
                let first = e.first && how == How::Invented;
                let what = What::Skill {
                    skill,
                    how,
                    from,
                    first,
                };
                self.lives[e.forager_id].add(e.minute, what);
                if let Some(other) = from {
                    let taught = &mut self.from(e.forager_id, other).taught;
                    *taught = taught.with(skill);
                }
            }
            ValleyEvent::Hunt(e) => {
                if let HuntNews::Killed {
                    species,
                    female,
                    missile,
                    at,
                    with,
                } = e.news
                {
                    let life = &mut self.lives[e.forager_id];
                    life.deer += 1;
                    if life.deer == 1 {
                        let what = What::FirstDeer {
                            species,
                            female,
                            missile,
                            with,
                        };
                        life.add_at(e.minute, at, what);
                    }
                }
            }
            ValleyEvent::Trap(e) if matches!(e.news, TrapNews::Skinned { .. }) => {
                let life = &mut self.lives[e.forager_id];
                if !life.moments.iter().any(|m| m.what == What::FirstHare) {
                    life.add(e.minute, What::FirstHare);
                }
            }
            ValleyEvent::GroupFounded(e) => {
                let camp = e.group_id;
                let [a, b] = e.founder_ids;
                for (id, with) in [(a, b), (b, a)] {
                    self.lives[id].add_at(e.minute, e.flag, What::Founded { camp, with });
                }
                for &child in &e.children {
                    let by = self.parent_among(child, &e.founder_ids).unwrap_or(a);
                    self.lives[child].add_at(e.minute, e.flag, What::Brought { camp, by });
                }
            }
            ValleyEvent::GroupJoined(e) => {
                let (camp, met, by) = (e.group_id, e.met_id, e.forager_id);
                self.lives[by].add_at(e.minute, e.hearth, What::Joined { camp, met });
                for &child in &e.children {
                    self.lives[child].add_at(e.minute, e.hearth, What::Brought { camp, by });
                }
            }
            ValleyEvent::Moved(e) => {
                let what = What::Moved {
                    from: e.from_group,
                    to: e.to_group,
                    others: e.people.len() - 1,
                    whole_camp: e.whole_camp,
                    joins: e.joins,
                };
                for &id in &e.people {
                    self.lives[id].add_at(e.minute, e.flag, what);
                }
            }
            ValleyEvent::GroupDissolved(e) => {
                if let Some(id) = e.survivor_id {
                    self.lives[id].add(e.minute, What::LeftAlone(e.group_id));
                }
            }
            ValleyEvent::Better(e) => {
                self.lives[e.forager_id].add(e.minute, What::Shelter(e.tier));
            }
            ValleyEvent::Gift(e) => {
                let (giver, id) = (e.giver_id, e.receiver_id);
                match e.good {
                    GiftGood::Wood => self.from(id, giver).wood += 1,
                    GiftGood::Food => {
                        self.from(id, giver).food += 1;
                        if self.lives[id].hunger.is_some() {
                            self.fed_in_hunger(id, giver, e.minute);
                        }
                    }
                }
            }
            ValleyEvent::Refusal(e) if e.grievance > 0 => {
                let held = self.from(e.asker_id, e.forager_id);
                held.refused_at = e.minute.0;
                match e.good {
                    GiftGood::Food => held.refused_food += 1,
                    GiftGood::Wood => held.refused_wood += 1,
                }
            }
            ValleyEvent::Sale(e) => self.from(e.buyer_id, e.seller_id).axes += 1,
            ValleyEvent::Help(e) => self.from(e.builder_id, e.helper_id).built += 1,
            _ => {}
        }
    }

    /// Whether a time of hunger begins, gets worse or ends with this much of their reserve left.
    fn weigh(&mut self, state: &ValleyState, id: usize, minute: Minute, left: i32) {
        let life = &mut self.lives[id];
        match &life.hunger {
            None if left <= state.config.starving_per_mille.0 => {
                life.hunger = Some(Hunger {
                    moment: life.moments.len(),
                    fed_by: Vec::new(),
                });
                let what = What::Hungry {
                    low_per_mille: left,
                    fed_by: None,
                    and_others: 0,
                };
                life.add(minute, what);
            }
            Some(_) if left >= state.config.weak_per_mille.0 => life.hunger = None,
            Some(hunger) => {
                if let What::Hungry { low_per_mille, .. } = &mut life.moments[hunger.moment].what {
                    *low_per_mille = left.min(*low_per_mille);
                }
            }
            None => {}
        }
    }

    fn fed_in_hunger(&mut self, id: usize, giver: usize, minute: Minute) {
        let held = self.from(id, giver);
        held.saved += 1;
        let own_child = self.lives[id].parents.contains(&Some(giver));
        let life = &mut self.lives[id];
        let Some(hunger) = &mut life.hunger else {
            return;
        };
        if hunger.fed_by.contains(&giver) {
            return;
        }
        hunger.fed_by.push(giver);
        if let What::Hungry {
            fed_by, and_others, ..
        } = &mut life.moments[hunger.moment].what
        {
            *fed_by = hunger.fed_by.first().copied();
            *and_others = hunger.fed_by.len() - 1;
        }
        if !own_child {
            self.lives[giver].add(minute, What::Fed(id));
        }
    }

    fn parent_among(&self, child: usize, people: &[usize]) -> Option<usize> {
        let parents = self.lives[child].parents.into_iter().flatten();
        parents.into_iter().find(|p| people.contains(p))
    }

    /// The partner they have, until one of them dies.
    fn partner(&self, id: usize) -> Option<usize> {
        let last = *self.lives[id].partners.last()?;
        (self.lives[id].died.is_none() && self.lives[last].died.is_none()).then_some(last)
    }

    /// Brothers and sisters, also those with one parent in common, the eldest first.
    fn siblings(&self, id: usize) -> Vec<usize> {
        let parents = self.lives[id].parents.into_iter().flatten();
        let mut out: Vec<usize> = parents
            .flat_map(|p| self.lives[p].children.iter().copied())
            .filter(|&s| s != id)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Parents, partner, children, brothers and sisters.
    fn close_family(&self, id: usize) -> Vec<usize> {
        let life = &self.lives[id];
        let mut out: Vec<usize> = life.parents.into_iter().flatten().collect();
        out.extend(self.partner(id));
        out.extend(&life.children);
        out.extend(self.siblings(id));
        out
    }

    /// What `other` is to `id`, if they are family.
    fn relation(&self, id: usize, other: usize) -> Option<&'static str> {
        let female = self.lives[other].sex == Sex::Female;
        let pick = |woman, man| Some(if female { woman } else { man });
        let parents = |p: usize| self.lives[p].parents.into_iter().flatten();
        let siblings =
            |a: usize, b: usize| a != b && parents(a).any(|p| parents(b).any(|q| p == q));
        if parents(id).any(|p| p == other) {
            return pick("mother", "father");
        }
        if parents(other).any(|p| p == id) {
            return pick("daughter", "son");
        }
        if self.lives[id].partners.contains(&other) {
            return Some("partner");
        }
        if siblings(id, other) {
            let both = parents(id).all(|p| parents(other).any(|q| p == q));
            return if both {
                pick("sister", "brother")
            } else {
                pick("half-sister", "half-brother")
            };
        }
        if parents(id).any(|p| parents(p).any(|g| g == other)) {
            return pick("grandmother", "grandfather");
        }
        if parents(other).any(|p| parents(p).any(|g| g == id)) {
            return pick("granddaughter", "grandson");
        }
        if parents(id).any(|p| siblings(p, other)) {
            return pick("aunt", "uncle");
        }
        if parents(other).any(|p| siblings(p, id)) {
            return pick("niece", "nephew");
        }
        if parents(id).any(|p| parents(other).any(|q| siblings(p, q))) {
            return Some("cousin");
        }
        None
    }

    fn person(&self, state: &ValleyState, id: usize) -> Person {
        let life = &self.lives[id];
        let until = life.died.map_or(state.minute, |(m, _)| Minute(m));
        Person {
            id,
            alive: life.died.is_none(),
            sex: life.sex,
            age_milli: age_milli(&state.config, Minute(life.born), until),
            camp: self.homes.get(id).copied().flatten(),
        }
    }

    /// What the viewer asked to read.
    pub fn tell_asked(&self, state: &ValleyState, asked: Asked, half_cm: f32) -> Option<Story> {
        match asked {
            Asked::Nothing => None,
            Asked::Life(id) => Some(Story::Life(Box::new(self.page(state, id, half_cm)?))),
            Asked::Dead => Some(Story::Dead(self.dead(state))),
        }
    }

    /// Everybody who has died, the latest first.
    fn dead(&self, state: &ValleyState) -> Vec<Gone> {
        let mut out: Vec<Gone> = (0..self.lives.len())
            .filter_map(|id| {
                let (minute, cause) = self.lives[id].died?;
                Some(Gone {
                    person: self.person(state, id),
                    minute,
                    season: season(state, minute),
                    cause,
                })
            })
            .collect();
        out.sort_by_key(|g| std::cmp::Reverse((g.minute, g.person.id)));
        out
    }

    /// The story of one life, to be read.
    fn page(&self, state: &ValleyState, id: usize, half_cm: f32) -> Option<Page> {
        let life = self.lives.get(id)?;
        let mut moments: Vec<Told> = life
            .moments
            .iter()
            .map(|m| {
                let h = mesh_height(&state.nav.mesh, m.at.x.0, m.at.y.0);
                let (icon, tone, weight, text) = self.tell(state, id, m);
                Told {
                    minute: m.minute,
                    season: season(state, m.minute),
                    icon,
                    tone,
                    text,
                    place: Camera::cm_to_world(m.at.x.0, h, m.at.y.0, half_cm).to_array(),
                    weight,
                    kind: std::mem::discriminant(&m.what),
                    telling: false,
                }
            })
            .collect();
        pick_the_most_telling(&mut moments);
        let ties = &state.foragers[id].ties;
        let mut friends: Vec<(i64, usize)> = ties
            .iter()
            .filter(|(_, t)| t.familiarity > 0)
            .map(|(&other, t)| (t.familiarity, other))
            .collect();
        let closest = friends.iter().map(|f| f.0).max().unwrap_or(1).max(1);
        friends.retain(|f| f.0 * 20 >= closest);
        let bonds = |mut found: Vec<(i64, usize)>, most: i64, why: &dyn Fn(usize) -> String| {
            found.sort_by_key(|&(much, other)| (std::cmp::Reverse(much), other));
            let bond = |(much, other): (i64, usize)| Bond {
                person: self.person(state, other),
                relation: self.relation(id, other),
                much: (much as f32 / most as f32).min(1.0),
                why: why(other),
            };
            found.into_iter().map(bond).collect::<Vec<_>>()
        };
        let one_refusal = state.config.refusal_grievance_minutes.0.max(1);
        let held = ties.iter().filter(|(_, t)| t.grievance > 0);
        let grudges = held.map(|(&other, t)| (t.grievance, other)).collect();
        let against = state.foragers.iter().filter_map(|p| {
            let tie = p.ties.get(&id)?;
            (p.alive && tie.grievance > 0).then_some((tie.grievance, p.id))
        });
        Some(Page {
            person: self.person(state, id),
            founder: life.parents == [None, None],
            died: life.died.map(|(m, cause)| (m, season(state, m), cause)),
            deer: life.deer,
            say: self.say(state, id),
            family: self.family(state, id),
            friends: bonds(friends, closest, &|other| self.why_close(id, other)),
            grudges: bonds(grudges, one_refusal, &|other| {
                self.refusals(state, id, other)
            }),
            against: bonds(against.collect(), one_refusal, &|other| {
                self.refusals(state, other, id)
            }),
            moments,
        })
    }

    pub fn say(&self, state: &ValleyState, id: usize) -> Option<Say> {
        self.lives[id].died.is_none().then_some(())?;
        let year = state.config.days_per_year;
        self.following.say(id, &self.homes, state.minute.0, year)
    }

    fn why_close(&self, id: usize, other: usize) -> String {
        let none = Dealings::default();
        let done = |to: usize, by: usize| self.lives[to].others.get(&by).copied().unwrap_or(none);
        let (got, given) = (done(id, other), done(other, id));
        let (they, them, _) = words(self.lives[other].sex);
        let (i, me, _) = words(self.lives[id].sex);
        let mut why = Vec::new();
        for (d, by, to) in [(got, they, me), (given, i, them)] {
            let taught: Vec<&str> = d.taught.iter().map(Skill::name).collect();
            // From the most telling to the least.
            if d.saved > 0 {
                why.push((0, format!("{by} fed {to} in hunger")));
            }
            if let Some(list) = listed(&taught) {
                why.push((1, format!("{by} taught {to} {list}")));
            }
            if d.built > 0 {
                why.push((2, format!("{by} helped {to} build a shelter")));
            }
            if d.axes > 0 {
                why.push((3, format!("{by} made {to} an axe")));
            }
            if d.food > 0 && d.saved == 0 {
                why.push((4, format!("{by} gave {to} food {}", times(d.food))));
            }
            if d.wood > 0 {
                why.push((5, format!("{by} gave {to} wood {}", times(d.wood))));
            }
        }
        why.sort_by_key(|w| w.0);
        if why.is_empty() {
            return "Much time together".to_string();
        }
        let said: Vec<String> = why.into_iter().take(3).map(|w| w.1).collect();
        sentence(&said.join("; "))
    }

    /// Why `id` holds something against `other`.
    fn refusals(&self, state: &ValleyState, id: usize, other: usize) -> String {
        let Some(d) = self.lives[id].others.get(&other) else {
            return String::new();
        };
        let (they, ..) = words(self.lives[other].sex);
        let (_, me, _) = words(self.lives[id].sex);
        let what = match (d.refused_food, d.refused_wood) {
            (f, 0) => format!("food {}", times(f)),
            (0, w) => format!("wood {}", times(w)),
            (f, w) => format!("food {} and wood {}", times(f), times(w)),
        };
        let last = when(season(state, d.refused_at));
        let last = if d.refused_food + d.refused_wood > 1 {
            format!("last in {last}")
        } else {
            format!("in {last}")
        };
        sentence(&format!("{they} refused {me} {what}, {last}"))
    }

    fn family(&self, state: &ValleyState, id: usize) -> Family {
        let parents = self.lives[id].parents;
        let person = |p: Option<usize>| p.map(|p| self.person(state, p));
        let of = |p: Option<usize>| p.map_or([None; 2], |p| self.lives[p].parents);
        let mut rows = Vec::new();
        let mut brood = self.siblings(id);
        brood.push(id);
        brood.sort_unstable();
        let known = parents.iter().any(Option::is_some);
        for member in brood {
            let shared = self.lives[member].parents;
            // With a brother or sister by another parent, name that parent.
            let by = (member != id && shared != parents)
                .then(|| {
                    shared
                        .into_iter()
                        .flatten()
                        .find(|p| !parents.contains(&Some(*p)))
                })
                .flatten();
            rows.push(self.row(state, id, member, usize::from(known), by));
            if member == id {
                self.add_children(state, id, id, usize::from(known) + 1, &mut rows);
            }
        }
        Family {
            grandparents: parents.map(|p| of(p).map(person)),
            parents: parents.map(person),
            rows,
        }
    }

    fn add_children(
        &self,
        state: &ValleyState,
        id: usize,
        parent: usize,
        depth: usize,
        rows: &mut Vec<Row>,
    ) {
        let last = self.lives[parent].partners.last().copied();
        for &child in &self.lives[parent].children {
            // Of two who both descend from `id`.
            if rows.iter().any(|r| r.person.id == child) {
                continue;
            }
            let mut both = self.lives[child].parents.into_iter().flatten();
            let by = both.find(|&p| p != parent).filter(|&p| Some(p) != last);
            rows.push(self.row(state, id, child, depth, by));
            self.add_children(state, id, child, depth + 1, rows);
        }
    }

    fn row(
        &self,
        state: &ValleyState,
        id: usize,
        member: usize,
        depth: usize,
        by: Option<usize>,
    ) -> Row {
        let partner = self.lives[member].partners.last();
        Row {
            person: self.person(state, member),
            depth,
            me: member == id,
            partner: partner.map(|&p| self.person(state, p)),
            relation: self.relation(id, member),
            by,
            children: self.lives[member].children.len(),
        }
    }

    /// Somebody named within a life: `his mother, Forager 3`.
    fn name(&self, id: usize, other: usize) -> Vec<Part> {
        let (.., my) = words(self.lives[id].sex);
        match self.relation(id, other) {
            Some(relation) => vec![say(format!("{my} {relation}, ")), who(other)],
            None => vec![who(other)],
        }
    }

    /// A moment in words, with its picture and how much it says about a life.
    fn tell(&self, state: &ValleyState, id: usize, m: &Moment) -> (Icon, Tone, u32, Vec<Part>) {
        let (they, _, my) = words(self.lives[id].sex);
        let subject = sentence(they);
        let start = |rest: &str| vec![say(format!("{subject} {rest}"))];
        let with = |mut text: Vec<Part>, more: Vec<Part>| {
            text.extend(more);
            text
        };
        let company = |others: usize| match others {
            0 => String::new(),
            1 => " with one other".to_string(),
            n => format!(" with {n} others"),
        };
        let plain = Tone::Plain;
        match m.what {
            What::Came => {
                let age = age_milli(&state.config, Minute(self.lives[id].born), Minute(m.minute));
                let text = format!(
                    "was one of the first people here, {} years old",
                    age / 1_000
                );
                (Icon::Walk, plain, 1_000, start(&text))
            }
            What::Born => {
                let [mother, father] = self.lives[id].parents;
                let mut text = start("was born");
                if let (Some(mother), Some(father)) = (mother, father) {
                    text.extend([say(" to "), who(mother), say(" and "), who(father)]);
                }
                (Icon::Baby, Tone::Glad, 1_000, text)
            }
            What::Partner(other) => {
                let text = with(
                    vec![say(format!("{subject} and ")), who(other)],
                    vec![say(format!(
                        " became partners{}",
                        self.known_for(id, other, m)
                    ))],
                );
                (Icon::Heart, Tone::Glad, 95, text)
            }
            What::Child(child) => {
                let kind = match self.lives[child].sex {
                    Sex::Female => "daughter",
                    Sex::Male => "son",
                };
                let first = self.lives[id].children.first() == Some(&child);
                let nth = if first { "first child, a " } else { "" };
                let text = if first {
                    vec![say(format!("{} {nth}{kind}, ", sentence(my)))]
                } else {
                    vec![say(format!("{} {kind} ", sentence(my)))]
                };
                let end = if first { ", was born" } else { " was born" };
                let text = with(text, vec![who(child), say(end)]);
                (Icon::Baby, Tone::Glad, if first { 90 } else { 70 }, text)
            }
            What::Lost(other) => {
                let relation = self.relation(id, other).unwrap_or("friend");
                let (_, cause) = self.lives[other].died.unwrap_or((0, DeathCause::Illness));
                let weight = match relation {
                    "partner" | "daughter" | "son" => 88,
                    "mother" | "father" => 84,
                    _ => 55,
                };
                let text = vec![
                    say(format!("{} {relation}, ", sentence(my))),
                    who(other),
                    say(format!(", {}", death_words(cause))),
                ];
                (death_icon(cause), Tone::Grim, weight, text)
            }
            What::Skill {
                skill,
                how,
                from,
                first,
            } => {
                let icon = skill_icon(skill);
                let name = Part::Name(skill.name().to_string());
                if first {
                    let end = say(", the first in the valley to do so");
                    let text = with(start("found out about "), vec![name, end]);
                    return (icon, Tone::Gold, 92, text);
                }
                let mut text = with(start("learned "), vec![name]);
                let mut weight = 42;
                match (how, from) {
                    (How::Invented, _) => {
                        text = with(start("worked out "), vec![Part::Name(skill.name().into())]);
                        text.push(say(" without being shown"));
                        weight = 60;
                    }
                    (How::Seen, Some(other)) => {
                        text.push(say(" by watching "));
                        text.extend(self.name(id, other));
                    }
                    (How::Shown, Some(other)) => {
                        text.push(say(" by the fire from "));
                        text.extend(self.name(id, other));
                    }
                    (_, Some(other)) => {
                        text.push(say(" from "));
                        text.extend(self.name(id, other));
                    }
                    (_, None) => text.push(say(" from seeing one")),
                }
                (icon, plain, weight, text)
            }
            What::FirstDeer {
                species,
                female,
                missile,
                with: partner,
            } => {
                let deer = match (species, female) {
                    (Species::Red, true) => "a red deer hind",
                    (Species::Red, false) => "a red deer stag",
                    (Species::Roe, true) => "a roe doe",
                    (Species::Roe, false) => "a roebuck",
                };
                let arm = match missile {
                    Missile::Spear => "a spear",
                    Missile::Arrow => "an arrow",
                };
                let mut text = start(&format!("killed {my} first deer, {deer}, with {arm}"));
                if let Some(other) = partner {
                    text.push(say(", hunting with "));
                    text.push(who(other));
                }
                (Icon::Deer, Tone::Gold, 82, text)
            }
            What::FirstHare => {
                let text = start(&format!("trapped {my} first hare"));
                (Icon::Hare, plain, 45, text)
            }
            What::Founded { camp, with: other } => {
                let text = with(
                    vec![say(format!("{subject} and "))],
                    vec![who(other), say(" made camp together as "), Part::Camp(camp)],
                );
                (Icon::Tent, plain, 65, text)
            }
            What::Joined { camp, met } => {
                let text = with(
                    start("met "),
                    vec![who(met), say(" and joined "), Part::Camp(camp)],
                );
                (Icon::Join, plain, 58, text)
            }
            What::Brought { camp, by } => {
                let mut text = start("came along with ");
                text.extend(self.name(id, by));
                text.extend([say(" to live with "), Part::Camp(camp)]);
                (Icon::Join, plain, 40, text)
            }
            What::Moved {
                from,
                to,
                others,
                whole_camp,
                joins,
            } => {
                let company = company(others);
                let (icon, weight, text) = match (from, to) {
                    (Some(from), _) if whole_camp || Some(from) == to => (
                        Icon::TentMoved,
                        22,
                        with(
                            start("moved to a new place with all of "),
                            vec![Part::Camp(from)],
                        ),
                    ),
                    (Some(from), Some(to)) if joins => (
                        Icon::Join,
                        50,
                        with(
                            start("left "),
                            vec![
                                Part::Camp(from),
                                say(format!("{company} to live with ")),
                                Part::Camp(to),
                            ],
                        ),
                    ),
                    (Some(from), Some(to)) => (
                        Icon::Split,
                        52,
                        with(
                            start("left "),
                            vec![
                                Part::Camp(from),
                                say(format!("{company} to camp elsewhere as ")),
                                Part::Camp(to),
                            ],
                        ),
                    ),
                    (None, Some(to)) if joins => (
                        Icon::Join,
                        50,
                        with(
                            start(&format!("went{company} to live with ")),
                            vec![Part::Camp(to)],
                        ),
                    ),
                    (None, Some(to)) => (
                        Icon::Tent,
                        50,
                        with(
                            start(&format!("settled at a new place{company} as ")),
                            vec![Part::Camp(to)],
                        ),
                    ),
                    (Some(from), None) => (
                        Icon::Leave,
                        55,
                        with(
                            start("left "),
                            vec![
                                Part::Camp(from),
                                say(if others == 0 {
                                    " to live alone".to_string()
                                } else {
                                    format!("{company} to live apart")
                                }),
                            ],
                        ),
                    ),
                    (None, None) => (
                        Icon::TentMoved,
                        18,
                        start(&format!("moved to a new place{company}, in no camp")),
                    ),
                };
                (icon, plain, weight, text)
            }
            What::LeftAlone(camp) => {
                let text = with(start("was the only one left of "), vec![Part::Camp(camp)]);
                (Icon::TentGone, Tone::Grim, 66, text)
            }
            What::Shelter(tier) => {
                let (text, weight) = match tier {
                    Tier::LeanTo => ("built a lean-to to sleep under", 48),
                    Tier::BarkHut => ("closed the shelter in with bark", 50),
                    Tier::PostHouse => ("finished a house on posts", 62),
                };
                (Icon::Hut, plain, weight, start(text))
            }
            What::Hungry {
                low_per_mille,
                fed_by,
                and_others,
            } => {
                let (text, weight) = if low_per_mille < 100 {
                    ("nearly starved", 86)
                } else {
                    ("went very hungry", 44)
                };
                let mut text = start(text);
                if let Some(other) = fed_by {
                    text.push(say(". "));
                    let mut name = self.name(id, other);
                    if let Some(Part::Say(first)) = name.first_mut() {
                        *first = sentence(first);
                    }
                    text.extend(name);
                    let (_, them, _) = words(self.lives[id].sex);
                    text.push(say(match and_others {
                        0 => format!(" gave {them} food"),
                        1 => format!(" and one other gave {them} food"),
                        n => format!(" and {n} others gave {them} food"),
                    }));
                }
                (Icon::Starved, Tone::Grim, weight, text)
            }
            What::Fed(other) => {
                let (_, _, their) = words(self.lives[other].sex);
                let mut text = start("gave food to ");
                text.extend(self.name(id, other));
                text.push(say(format!(" in {their} hunger")));
                (Icon::Food, Tone::Glad, 54, text)
            }
            What::Buried(other) => {
                let mut text = start("buried ");
                text.extend(self.name(id, other));
                (Icon::Grave, Tone::Grim, 60, text)
            }
            What::Died(cause) => {
                let died = self.lives[id].died.map_or(m.minute, |d| d.0);
                let age = age_milli(&state.config, Minute(self.lives[id].born), Minute(died));
                let text = format!("{}, {}", death_words(cause), at_age(age));
                (death_icon(cause), Tone::Grim, 1_000, start(&text))
            }
        }
    }

    /// How long two people had known each other, once it is a day or more.
    fn known_for(&self, a: usize, b: usize, m: &Moment) -> String {
        let met = |x: usize, y: usize| self.lives[x].met.get(&(y as u32)).copied();
        let first = met(a, b).into_iter().chain(met(b, a)).min();
        let day = m.minute / MINUTES_PER_DAY;
        match first.map_or(0, |first| day - i64::from(first)) {
            0 => String::new(),
            1 => ", a day after they met".to_string(),
            days => format!(", {days} days after they met"),
        }
    }

    /// About how much memory all this takes.
    #[cfg(test)]
    fn bytes(&self) -> usize {
        let entry = size_of::<usize>() + size_of::<Dealings>();
        let of = |l: &Life| {
            size_of::<Life>()
                + l.moments.capacity() * size_of::<Moment>()
                + (l.children.capacity() + l.partners.capacity()) * size_of::<usize>()
                // A map's leaves are on average some two thirds full.
                + (l.others.len() * entry + l.met.len() * 8) * 3 / 2
        };
        self.lives.iter().map(of).sum::<usize>() + self.homes.capacity() * 16
    }
}

fn season(state: &ValleyState, minute: i64) -> (i64, u8) {
    let (config, minute) = (&state.config, Minute(minute));
    (year_of(config, minute), season_of(config, minute))
}

/// The season and year in the middle of a sentence.
pub fn when((year, season): (i64, u8)) -> String {
    format!(
        "{} of year {}",
        season_name(season).to_lowercase(),
        year + 1
    )
}

/// What to call somebody: as the one who does it, the one it is done to, and the owner of it.
const fn words(sex: Sex) -> (&'static str, &'static str, &'static str) {
    match sex {
        Sex::Female => ("she", "her", "her"),
        Sex::Male => ("he", "him", "his"),
    }
}

fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

fn times(n: u32) -> String {
    match n {
        1 => "once".to_string(),
        2 => "twice".to_string(),
        n => format!("{n} times"),
    }
}

/// The first two of a list, and how many more.
fn listed(names: &[&str]) -> Option<String> {
    Some(match names {
        [] => return None,
        [one] => (*one).to_string(),
        [one, two] => format!("{one} and {two}"),
        [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
    })
}

pub const fn death_words(cause: DeathCause) -> &'static str {
    match cause {
        DeathCause::Starvation => "starved to death",
        DeathCause::Dehydration => "died of thirst",
        DeathCause::StarvationAndDehydration => "died of hunger and thirst",
        DeathCause::Illness => "died of illness",
        DeathCause::Poisoning => "died of poisonous mushrooms",
        DeathCause::Cold => "froze to death",
    }
}

pub fn at_age(milli: i32) -> String {
    match milli {
        ..2_000 => format!("{} months old", milli * 12 / 1_000),
        _ => format!("{} years old", milli / 1_000),
    }
}

/// Marks the moments to tell first. The more often something happened, the less each time tells.
fn pick_the_most_telling(moments: &mut [Told]) {
    let mut order: Vec<usize> = (0..moments.len()).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(moments[i].weight), i));
    let mut seen = Vec::new();
    let mut ranked: Vec<(u32, usize)> = Vec::new();
    for i in order {
        let before = seen.iter().filter(|&&k| k == moments[i].kind).count() as u32;
        seen.push(moments[i].kind);
        ranked.push((moments[i].weight * 6 / (6 + before), i));
    }
    ranked.sort_by_key(|&(weight, i)| (std::cmp::Reverse(weight), i));
    for &(_, i) in ranked.iter().take(TOLD) {
        moments[i].telling = true;
    }
}

/// Which story the viewer has open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Asked {
    #[default]
    Nothing,
    Life(usize),
    /// Everybody who has died.
    Dead,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Story {
    Life(Box<Page>),
    Dead(Vec<Gone>),
}

/// Somebody as a story names them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Person {
    pub id: usize,
    pub alive: bool,
    pub sex: Sex,
    /// Their age now, or when they died.
    pub age_milli: i32,
    /// The group they are in, or were in when they died.
    pub camp: Option<usize>,
}

/// Somebody who has died.
#[derive(Debug, Clone, PartialEq)]
pub struct Gone {
    pub person: Person,
    pub minute: i64,
    pub season: (i64, u8),
    pub cause: DeathCause,
}

/// How a moment is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Glad,
    Grim,
    Gold,
}

/// A moment, ready to be read.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub minute: i64,
    pub season: (i64, u8),
    pub icon: Icon,
    pub tone: Tone,
    pub text: Vec<Part>,
    pub place: [f32; 3],
    /// Among the few to tell first.
    pub telling: bool,
    weight: u32,
    kind: std::mem::Discriminant<What>,
}

/// Somebody they are close to, or who refused them.
#[derive(Debug, Clone, PartialEq)]
pub struct Bond {
    pub person: Person,
    pub relation: Option<&'static str>,
    /// How strong it is, up to 1.
    pub much: f32,
    pub why: String,
}

/// One line of a family tree, under whoever it descends from.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub person: Person,
    pub depth: usize,
    /// The one the story is about.
    pub me: bool,
    pub partner: Option<Person>,
    pub relation: Option<&'static str>,
    /// Their other parent, if not the one who stands beside in the tree.
    pub by: Option<usize>,
    pub children: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Family {
    /// The mother's parents, then the father's.
    pub grandparents: [[Option<Person>; 2]; 2],
    pub parents: [Option<Person>; 2],
    /// Brothers and sisters, the one the story is about, and all who descend from that one.
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub person: Person,
    pub founder: bool,
    pub died: Option<(i64, (i64, u8), DeathCause)>,
    pub deer: u32,
    /// How much they count for in their camp, if anybody followed them there.
    pub say: Option<Say>,
    pub family: Family,
    pub friends: Vec<Bond>,
    pub grudges: Vec<Bond>,
    /// Those who hold something against them.
    pub against: Vec<Bond>,
    pub moments: Vec<Told>,
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::settings::RunSettings;
    use valley_core::engine::{ValleyWorkspace, advance_valley_with_cache, create_valley};

    /// A valley with years of `days_per_year` days, and its stories.
    pub fn valley(days_per_year: i32, world_km: u32, founders: i32) -> (ValleyState, Stories) {
        let settings = RunSettings {
            days_per_year,
            world_km,
            founders,
            ..RunSettings::default()
        };
        let mut state = create_valley(settings.to_valley_config().unwrap()).unwrap();
        state.record_events = true;
        let stories = Stories::new(&state);
        (state, stories)
    }

    /// Takes a valley on by `days`, in steps of `step` minutes.
    pub fn live(
        state: &mut ValleyState,
        stories: &mut Stories,
        days: i64,
        step: i64,
        mut each: impl FnMut(&ValleyEvent),
    ) {
        let mut workspace = ValleyWorkspace::for_valley(state);
        let end = state.minute.0 + days * MINUTES_PER_DAY;
        while state.minute.0 < end {
            let next = Minute((state.minute.0 + step).min(end));
            advance_valley_with_cache(state, next, &mut workspace);
            stories.read(state);
            state.last_interval.iter().for_each(&mut each);
        }
    }

    /// Compares stories written in steps of `slow` minutes with those written at the highest speed,
    /// two hours at a time, and a day at a time, as when several go by in a second or are skipped.
    fn compare_speeds(days: i64, slow: i64) {
        let run = |step| {
            let (mut state, mut stories) = valley(8, 2, 20);
            live(&mut state, &mut stories, days, step, |_| {});
            let pages: Vec<_> = (0..stories.lives.len())
                .map(|id| stories.page(&state, id, 0.0).unwrap())
                .collect();
            (stories, pages)
        };
        let slowly = run(slow);
        let told: usize = slowly.0.lives.iter().map(|l| l.moments.len()).sum();
        println!("{told} moments");
        assert!(told > 50, "only {told} moments to compare");
        for step in [120, MINUTES_PER_DAY] {
            assert!(
                run(step) == slowly,
                "another story in steps of {step} minutes"
            );
        }
    }

    #[test]
    fn a_year_told_minute_by_minute_is_the_same_at_every_speed() {
        compare_speeds(8, 1);
    }

    #[test]
    fn four_years_are_told_the_same_at_every_speed() {
        compare_speeds(32, 11);
    }

    #[test]
    fn stories_hold_what_happened_and_who_belongs_to_whom() {
        // A camp this small dies out in its first winters, so the family trees grow without weather.
        compare_with_the_valley(false, 2, 20, 200, 3);
    }

    #[test]
    fn stories_hold_what_happened_in_hard_winters() {
        compare_with_the_valley(true, 2, 14, 60, 1);
    }

    /// `cargo test --release -p valley-app over_five_generations -- --ignored --nocapture`
    #[test]
    #[ignore = "65 years of a growing valley"]
    fn stories_hold_what_happened_over_five_generations() {
        compare_with_the_valley(false, 4, 40, 520, 5);
    }

    fn compare_with_the_valley(
        weather: bool,
        world_km: u32,
        founders: i32,
        days: i64,
        generations: usize,
    ) {
        let (mut state, mut stories) = valley(8, world_km, founders);
        if !weather {
            // Land so rich that they live to have grandchildren: this is about the books, not the food.
            state.config.berry_kcal_per_year.0 *= 10;
            state.config.hazel_kcal_per_year.0 *= 10;
            state.config.fish_kg_per_hectare *= 10;
            state.config.weather = false;
            state.felt = state.config.clone();
        }
        let mut kills = BTreeMap::new();
        let mut gifts: BTreeMap<(usize, usize), [u32; 2]> = BTreeMap::new();
        let mut shelters = BTreeMap::new();
        live(
            &mut state,
            &mut stories,
            days,
            MINUTES_PER_DAY,
            |event| match event {
                ValleyEvent::Hunt(e) if matches!(e.news, HuntNews::Killed { .. }) => {
                    *kills.entry(e.forager_id).or_insert(0) += 1;
                }
                ValleyEvent::Gift(e) => {
                    let given = gifts.entry((e.receiver_id, e.giver_id)).or_default();
                    given[usize::from(e.good == GiftGood::Wood)] += 1;
                }
                ValleyEvent::Better(e) => *shelters.entry(e.forager_id).or_insert(0) += 1,
                _ => {}
            },
        );
        let people = &state.foragers;
        assert_eq!(stories.lives.len(), people.len());
        let mut generation: Vec<usize> = Vec::new();
        for p in people {
            let life = &stories.lives[p.id];
            let count = |is: fn(&What) -> bool| life.moments.iter().filter(|m| is(&m.what)).count();
            assert_eq!((life.sex, life.born), (p.nature.sex, p.birth_minute.0));
            assert_eq!(life.parents, [p.mother_id, p.father_id]);
            let of = |q: &&valley_core::engine::Forager| {
                q.mother_id == Some(p.id) || q.father_id == Some(p.id)
            };
            let children: Vec<usize> = people.iter().filter(of).map(|q| q.id).collect();
            assert_eq!(life.children, children);
            assert_eq!(stories.partner(p.id), p.partner_id);
            assert_eq!(life.died.map(|d| Minute(d.0)), p.death_minute);
            assert_eq!(life.died.is_none(), p.alive);
            assert_eq!(count(|w| matches!(w, What::Died(_))), usize::from(!p.alive));
            if p.alive {
                assert_eq!(stories.homes[p.id], p.group_id);
            }
            for skill in Skill::ALL {
                let known = p
                    .lore
                    .learned(skill)
                    .filter(|l| l.done && l.how != How::Start);
                let told: Vec<_> = (life.moments.iter())
                    .filter_map(|m| match m.what {
                        What::Skill {
                            skill: s,
                            how,
                            from,
                            ..
                        } if s == skill => Some((Minute(m.minute), how, from)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(
                    told,
                    Vec::from_iter(known.map(|l| (l.minute, l.how, l.from)))
                );
            }
            assert_eq!(life.deer, kills.get(&p.id).copied().unwrap_or(0));
            assert_eq!(
                count(|w| matches!(w, What::FirstDeer { .. })),
                life.deer.min(1) as usize
            );
            let built = shelters.get(&p.id).copied().unwrap_or(0);
            assert_eq!(count(|w| matches!(w, What::Shelter(_))), built);
            for (&giver, d) in &life.others {
                let given = gifts.get(&(p.id, giver)).copied().unwrap_or_default();
                assert_eq!([d.food, d.wood], given);
            }
            let up = life
                .parents
                .into_iter()
                .flatten()
                .map(|q| generation[q] + 1);
            generation.push(up.max().unwrap_or(0));
            assert!(life.moments.is_sorted_by_key(|m| m.minute));
        }
        let deepest = generation.iter().copied().max().unwrap();
        println!("{} people over {} generations", people.len(), deepest + 1);
        assert!(
            deepest + 1 >= generations,
            "too few generations to check a family tree"
        );

        // The tree of everybody, against the parents the valley itself keeps.
        let parents = |id: usize| [people[id].mother_id, people[id].father_id];
        for p in people {
            let family = stories.page(&state, p.id, 0.0).unwrap().family;
            let ids = |found: &[Option<Person>; 2]| found.map(|q| q.map(|q| q.id));
            assert_eq!(ids(&family.parents), parents(p.id));
            for (side, parent) in parents(p.id).into_iter().enumerate() {
                let theirs = parent.map_or([None; 2], parents);
                assert_eq!(ids(&family.grandparents[side]), theirs);
            }
            let descends = |mut from: Vec<usize>| loop {
                if from.contains(&p.id) {
                    return true;
                }
                from = from.iter().flat_map(|&q| parents(q)).flatten().collect();
                if from.is_empty() {
                    return false;
                }
            };
            let sibling = |q: usize| {
                q != p.id
                    && parents(q)
                        .iter()
                        .any(|x| x.is_some() && parents(p.id).contains(x))
            };
            let mut shown: Vec<usize> = family.rows.iter().map(|r| r.person.id).collect();
            shown.sort_unstable();
            let expected: Vec<usize> = (0..people.len())
                .filter(|&q| descends(vec![q]) || sibling(q))
                .collect();
            assert_eq!(shown, expected);
        }
        let bytes = stories.bytes();
        println!("{} KB of stories", bytes / 1_024);
        assert!(bytes / people.len() < 6 * 1_024, "{bytes} bytes of stories");
    }

    fn someone(id: usize, sex: Sex, parents: [Option<usize>; 2]) -> Life {
        let mut life = Life {
            sex,
            born: id as i64,
            parents,
            children: Vec::new(),
            partners: Vec::new(),
            died: None,
            deer: 0,
            at: PointCm::default(),
            hunger: None,
            moments: Vec::new(),
            others: BTreeMap::new(),
            met: BTreeMap::new(),
        };
        life.add(Minute(0), What::Came);
        life
    }

    #[test]
    fn everybody_is_called_what_they_are_to_each_other() {
        use Sex::{Female as F, Male as M};
        let of = |a, b| [Some(a), Some(b)];
        let mut lives = vec![
            someone(0, F, [None; 2]),
            someone(1, M, [None; 2]),
            someone(2, F, of(0, 1)),
            someone(3, M, of(0, 1)),
            someone(4, M, [None; 2]),
            someone(5, F, [None; 2]),
            someone(6, F, of(2, 4)),
            someone(7, M, of(5, 3)),
            // Of the grandmother with another man.
            someone(8, M, of(0, 4)),
        ];
        for id in 0..lives.len() {
            for parent in lives[id].parents.into_iter().flatten() {
                lives[parent].children.push(id);
            }
        }
        lives[2].partners.push(4);
        let homes = vec![None; lives.len()];
        let stories = Stories {
            lives,
            homes,
            following: Following::default(),
        };
        for (id, other, relation) in [
            (6, 2, "mother"),
            (6, 4, "father"),
            (6, 0, "grandmother"),
            (6, 1, "grandfather"),
            (0, 6, "granddaughter"),
            (1, 7, "grandson"),
            (6, 3, "uncle"),
            (7, 2, "aunt"),
            (3, 6, "niece"),
            (2, 7, "nephew"),
            (6, 7, "cousin"),
            (3, 2, "sister"),
            (2, 3, "brother"),
            (2, 8, "half-brother"),
            (2, 4, "partner"),
            (0, 3, "son"),
        ] {
            assert_eq!(
                stories.relation(id, other),
                Some(relation),
                "{other} to {id}"
            );
        }
        assert_eq!(stories.relation(5, 1), None);
        assert_eq!(stories.siblings(2), [3, 8]);
        assert_eq!(stories.close_family(2), [0, 1, 4, 6, 3, 8]);
    }

    /// `cargo test --release -p valley-app ten_years_of_stories -- --ignored --nocapture`
    #[test]
    #[ignore = "ten years of the whole valley"]
    fn ten_years_of_stories_stay_small() {
        let (mut state, mut stories) = valley(90, 7, 40);
        live(&mut state, &mut stories, 900, MINUTES_PER_DAY, |_| {});
        let moments: Vec<usize> = stories.lives.iter().map(|l| l.moments.len()).collect();
        let bytes = stories.bytes();
        println!(
            "{} people, {} moments (at most {} in a life), {} KB",
            moments.len(),
            moments.iter().sum::<usize>(),
            moments.iter().max().unwrap(),
            bytes / 1_024
        );
        for id in [0, 1, moments.len() - 1] {
            let page = stories.page(&state, id, 0.0).unwrap();
            println!("\nForager {}", id + 1);
            for m in page.moments.iter().filter(|m| m.telling) {
                let words = m.text.iter().map(|part| match part {
                    Part::Say(words) | Part::Name(words) => words.clone(),
                    Part::Camp(id) => format!("Group {}", id + 1),
                });
                println!(
                    "  day {}: {}",
                    m.minute / 1_440 + 1,
                    words.collect::<String>()
                );
            }
            for b in &page.friends {
                println!("  close to {}: {}", b.person.id + 1, b.why);
            }
            for b in &page.grudges {
                println!("  against {}: {}", b.person.id + 1, b.why);
            }
        }
        assert!(bytes < 4 * 1_024 * 1_024, "{bytes} bytes");
    }
}
