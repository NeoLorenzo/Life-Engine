//! What happens to the deer from midnight to midnight: they eat down their grounds, grow fat and
//! thin, are born and die, and their groups join and part. All of it goes by the calendar year: when
//! a year has 90 days, each counts for about four days of eating and growing.

use std::sync::Arc;

use crate::calendar::{day_of, day_of_year};
use crate::config::ValleyConfig;
use crate::deer::{BESIDE_MOTHER, Deer, Deers, Herd, Species, Stay, What, year_part};
use crate::engine::ValleyState;
use crate::geometry::{distance, distance_sq, is_far};
use crate::hares::hash;
use crate::layout::ValleyLayout;
use crate::outside::{self, Crossing};
use crate::rng::{RngStream, StreamKind};
use crate::routes::NavMap;
use crate::units::{Cm, MINUTES_PER_DAY, Minute, PointCm};
use crate::year::in_a_day;

const DAY_SECONDS: i64 = MINUTES_PER_DAY * 60;

/// How one kind lives. Times are thousandths of a year, those of the calendar from the spring
/// equinox on. Sources are in `docs/CALIBRATION.md`.
struct Kind {
    /// Grams of dry food a grown female needs in a day, and a grown male.
    eats: [i64; 2],
    /// Age at full size.
    grown: i32,
    /// When young are born.
    births: (i32, i32),
    /// How long a newborn lies hidden.
    hidden: i32,
    /// Newborns that die of cold, illness and foxes in their first month, per mille.
    lost: u64,
    rut: (i32, i32),
    /// Chance that a female with a male conceives on a natural day of the rut, per mille.
    heat: i64,
    /// Youngest female that can conceive, and youngest male that finds females.
    breeds: i32,
    courts: i32,
    /// When a young male, and a young female, leaves its mother.
    leaves: [i32; 2],
    /// When it is settled whether a young one goes far, over the edge of the valley perhaps.
    chooses: i32,
    /// When groups join for the winter, and how large they get.
    company: (i32, i32),
    largest: usize,
    largest_of_males: usize,
    /// Age at which worn teeth begin to tell.
    old: i32,
    /// Grown deer that die in a year of accidents and illness, per mille.
    accidents: u64,
}

const RED: Kind = Kind {
    eats: [2_600, 3_600],
    grown: 3_000,
    births: (170, 245),
    hidden: 27,
    lost: 160,
    rut: (490, 620),
    heat: 60,
    breeds: 2_200,
    courts: 4_000,
    leaves: [2_000, i32::MAX],
    chooses: 2_000,
    company: (520, 1_140),
    largest: 12,
    largest_of_males: 5,
    old: 9_500,
    accidents: 40,
};

const ROE: Kind = Kind {
    eats: [650, 700],
    grown: 1_500,
    births: (170, 240),
    hidden: 60,
    lost: 280,
    rut: (320, 420),
    heat: 200,
    breeds: 1_100,
    courts: 2_000,
    leaves: [900, 900],
    chooses: 900,
    company: (600, 1_050),
    largest: 6,
    largest_of_males: 6,
    old: 7_000,
    accidents: 70,
};

const fn kind_of(species: Species) -> &'static Kind {
    match species {
        Species::Red => &RED,
        Species::Roe => &ROE,
    }
}

impl Species {
    /// The age, in thousandths of a year, at which young deer go to live elsewhere.
    pub const fn leaving_age(self) -> i32 {
        kind_of(self).chooses
    }
}

/// Whether part `now` of the year lies in a window that may run past the equinox.
const fn within(now: i32, window: (i32, i32)) -> bool {
    now >= window.0 && now < window.1 || now + 1_000 < window.1
}

/// Deer settle only where at least this many grounds hang together.
const FEWEST_GROUNDS: usize = 12;

/// The growing season.
const GREEN: (i32, i32) = (40, 600);

/// A chance of `per_mille` over a whole year, for one day.
fn strikes(config: &ValleyConfig, rng: &mut RngStream, per_mille: u64) -> bool {
    rng.chance_in(per_mille, 1_000 * config.days_per_year.max(1) as u64)
}

impl Deer {
    /// The most fat this deer can put on.
    fn full(&self, config: &ValleyConfig, minute: Minute) -> i64 {
        let own = 850 + i64::from(hash(self.id, 0, 31) % 300);
        let age = i64::from(self.age_per_mille(config, minute));
        let grown = i64::from(kind_of(self.species).grown);
        own * (740 + 260 * age.min(grown) / grown) / 1_000
    }

    /// Whether she can conceive in the rut: a thin one does not come into heat, a young one only
    /// when she is fat.
    fn is_receptive(&self, config: &ValleyConfig, minute: Minute) -> bool {
        let breeds = kind_of(self.species).breeds;
        let age = self.age_per_mille(config, minute);
        let needs = if age < breeds + 700 { 650 } else { 500 };
        self.female && self.due.is_none() && age >= breeds && self.reserves >= needs
    }

    fn eats(&self, config: &ValleyConfig, minute: Minute) -> i64 {
        let kind = kind_of(self.species);
        let age = i64::from(self.age_per_mille(config, minute));
        let grown = i64::from(kind.grown);
        kind.eats[usize::from(!self.female)] * (200 + 800 * age.min(grown) / grown) / 1_000
    }
}

impl Deers {
    pub fn new(config: &ValleyConfig, nav: &NavMap, layout: &Arc<ValleyLayout>) -> Self {
        let mut deer = Self::nobody(config, nav, layout);
        let mut rng = RngStream::for_substream(config.seed, StreamKind::Deer { day: 0 });
        for species in Species::ALL {
            let per_km2 = match species {
                Species::Red => config.red_deer_per_km2,
                Species::Roe => config.roe_deer_per_km2,
            };
            let wanted = (deer.land.land_cm2 * i128::from(per_km2) / 10_000_000_000) as usize;
            deer.settle(config, &mut rng, species, wanted);
        }
        for h in 0..deer.herds.len() {
            deer.plan_day(config, h, 0);
        }
        deer
    }

    /// The first deer: females with the young they have at this time of the year, and males.
    fn settle(
        &mut self,
        config: &ValleyConfig,
        rng: &mut RngStream,
        species: Species,
        wanted: usize,
    ) {
        let kind = kind_of(species);
        let used = self.fit_to_live(species);
        if used.is_empty() {
            return;
        }
        let mut homes = vec![0; self.land.nodes.len()];
        let year = i64::from(config.days_per_year) * MINUTES_PER_DAY;
        let born = (kind.births.0 + kind.births.1) / 2;
        // Every deer alive was born about this long after a spring equinox.
        let youngest = (year_part(config, Minute::ZERO) - born).rem_euclid(1_000);
        let mut left = wanted;
        while left > 0 {
            let mut family: Vec<(bool, i32)> = Vec::new();
            let grown = |rng: &mut RngStream| {
                let mut age = 2;
                while age < 13 && rng.int(1_000) < 860 {
                    age += 1;
                }
                age - i32::from(species == Species::Roe && age > 7) * 5
            };
            let of_males = rng.int(100) < 36;
            family.push((!of_males, grown(rng)));
            if !of_males {
                for _ in 0..1 + usize::from(species == Species::Roe) {
                    if rng.int(100) < 58 {
                        family.push((rng.int(2) == 0, 0));
                    }
                }
                if species == Species::Red && rng.int(100) < 45 {
                    family.push((rng.int(2) == 0, 1));
                }
            }
            family.truncate(left);
            left -= family.len();
            let home = (0..6)
                .map(|_| used[rng.int(used.len() as u32) as usize])
                .min_by_key(|&g| homes[usize::from(g)])
                .expect("a ground");
            for g in self.land.ways(species, home).chain([home]) {
                homes[usize::from(g)] += 1;
            }
            let mother = self.next_id;
            let mut members = Vec::new();
            for (i, (female, years)) in family.into_iter().enumerate() {
                let age = i64::from(years) * 1_000 + i64::from(youngest);
                let spread = i64::from(rng.int(40)) - 20;
                let birth = -((age + spread).max(1) * year / 1_000);
                let id = self.next_id;
                self.next_id += 1;
                self.born[species as usize] += 1;
                members.push(id);
                self.list.push(Deer {
                    id,
                    species,
                    female,
                    birth: Minute(birth),
                    mother: (i > 0).then_some(mother),
                    herd: 0,
                    reserves: 550 + rng.int(250) as i32,
                    due: None,
                    hides: None,
                    rutting: false,
                    slot: 0,
                    wound: None,
                    moved: None,
                    chose: age + spread >= i64::from(kind.chooses),
                });
            }
            self.start_herd(config, species, home, home, members, Minute::ZERO);
        }
    }

    /// Grounds that are free of people and have many others within reach.
    fn fit_to_live(&self, species: Species) -> Vec<u16> {
        let parts = self.land.parts(species, &self.shut);
        let reach = |g: u16| {
            let own = parts[usize::from(g)];
            parts[..self.land.grounds]
                .iter()
                .filter(|&&p| p == own)
                .count()
        };
        (0..self.land.grounds as u16)
            .filter(|&g| !self.shut.nodes.contains(&g) && reach(g) >= FEWEST_GROUNDS)
            .collect()
    }

    /// The nearest way out of the valley to `at` that deer can get to from `ground`, and that they
    /// can get to it from.
    fn way_out(&self, species: Species, ground: u16, at: PointCm) -> Option<u16> {
        let parts = self.land.parts(species, &self.shut);
        let own = parts[usize::from(ground)];
        let open = |last: u16, out: u16| {
            parts[usize::from(last)] == own
                && !self.shut.nodes.contains(&last)
                && !self.shut.way(last, out)
        };
        self.land
            .ways_out()
            .filter(|&out| self.land.ways(species, out).any(|last| open(last, out)))
            .min_by_key(|&out| (distance_sq(self.land.node(out), at), out))
    }

    /// Each young deer once settles how far it goes, and in what direction. One that this takes out
    /// of the valley sets off, and the others find a place here as [`Self::part_ways`] says.
    fn wander(&mut self, config: &ValleyConfig, minute: Minute) {
        let mut all = outside::draws(config, minute, Crossing::DeerOut);
        let second = minute.0 * 60;
        let part = year_part(config, minute);
        let young = self
            .list
            .iter()
            .filter(|d| !d.chose && d.age_per_mille(config, minute) >= kind_of(d.species).chooses);
        let young: Vec<u32> = young.map(|d| d.id).collect();
        for id in young {
            let mut rng = outside::one(&mut all);
            let i = self.index(id);
            let (species, female) = (self.list[i].species, self.list[i].female);
            let h = self
                .herds
                .binary_search_by_key(&self.list[i].herd, |h| h.id)
                .expect("its group");
            let herd = &self.herds[h];
            let (home, node) = (herd.home, herd.node_at(second));
            if within(part, kind_of(species).company)
                || self.is_hurt(h, second)
                || !herd.is_settled(&self.land, second)
                || !self.land.is_ground(node)
            {
                continue;
            }
            let at = self.pose(&self.list[i], second).point;
            self.list[i].chose = true;
            let (far, goes) = config.outside.far(species, female);
            if !rng.chance_per_mille(far) {
                continue;
            }
            let to = outside::shifted(at, outside::journey(&mut rng, goes));
            if outside::is_inside(config, to) {
                continue;
            }
            let crosses = outside::edge_crossing(config, at, to);
            let Some(out) = self.way_out(species, node, crosses) else {
                continue;
            };
            let mut stay = self.herds[h].members.clone();
            stay.retain(|&m| m != id);
            let own = if stay.is_empty() {
                h
            } else {
                self.note(&[id], second);
                let own = self.start_herd(config, species, home, node, vec![id], minute);
                self.set_members(config, h, stay, minute);
                own
            };
            self.herds[own].going.clear();
            self.herds[own].leaves = Some(out);
        }
    }

    /// Deer that have got to where they leave the valley are gone.
    pub(crate) fn go_out(&mut self, config: &ValleyConfig, minute: Minute) {
        let second = minute.0 * 60;
        let mut gone: Vec<u32> = Vec::new();
        for (h, herd) in self.herds.iter().enumerate() {
            if herd.leaves == Some(herd.node_at(second))
                && herd.is_settled(&self.land, second)
                && !self.is_hurt(h, second)
            {
                self.left[herd.species as usize] += herd.members.len() as i64;
                gone.extend(&herd.members);
            }
        }
        if !gone.is_empty() {
            self.remove(config, minute, &gone);
        }
    }

    /// Young deer born outside come to live here. The land outside is always as full, and goes on
    /// for ever: so from each place here, as many come as would go if it were outside. How many deer
    /// live here changes nothing.
    fn arrive(&mut self, config: &ValleyConfig, minute: Minute) {
        let mut all = outside::draws(config, minute, Crossing::DeerIn);
        let year = i64::from(config.days_per_year);
        for species in Species::ALL {
            let kind = kind_of(species);
            // They leave their mothers at one age, so on the days of the year on which it is reached.
            let day = |births: i32| i64::from(births + kind.chooses) * year / 1_000;
            let days = (day(kind.births.1) - day(kind.births.0)).max(1);
            let since = (day_of_year(config, minute) - day(kind.births.0)).rem_euclid(year);
            for female in [false, true] {
                let mut rng = outside::one(&mut all);
                if since >= days {
                    continue;
                }
                let (far, goes) = config.outside.far(species, female);
                let young = config.outside.young(species, female);
                // Each of these stands for a tenth of a deer outside, on as much land as the valley's.
                let tenths = self.land.land_cm2
                    * i128::from(config.outside.deer_per_10_km2(species))
                    / 10_000_000_000;
                let goes_far = young.max(0) as u64 * far.0.max(0) as u64;
                for _ in 0..tenths {
                    if rng.chance_in(goes_far, 10 * 1_000 * 1_000 * days as u64) {
                        let mut rng = outside::one(&mut rng);
                        self.come_in(config, minute, (species, female), goes, &mut rng);
                    }
                }
            }
        }
    }

    /// One that goes far ends somewhere here. If it began outside, it comes in where its way crosses
    /// the edge.
    fn come_in(
        &mut self,
        config: &ValleyConfig,
        minute: Minute,
        (species, female): (Species, bool),
        goes: Cm,
        rng: &mut RngStream,
    ) {
        let used = self.fit_to_live(species);
        if used.is_empty() {
            return;
        }
        let end = used[rng.int(used.len() as u32) as usize];
        let at = self.land.node(end);
        let (x, y) = outside::journey(rng, goes);
        let from = outside::shifted(at, (-x, -y));
        if outside::is_inside(config, from) {
            return;
        }
        let crosses = outside::edge_crossing(config, at, from);
        let Some(way_in) = self.way_out(species, end, crosses) else {
            return;
        };
        let home = self.new_home(species, end, false, rng);
        let year = i64::from(config.days_per_year) * MINUTES_PER_DAY;
        let age = i64::from(kind_of(species).chooses) * year / 1_000;
        let id = self.next_id;
        self.next_id += 1;
        self.came[species as usize] += 1;
        self.list.push(Deer {
            id,
            species,
            female,
            birth: Minute(minute.0 - age),
            mother: None,
            herd: 0,
            reserves: 550 + rng.int(250) as i32,
            due: None,
            hides: None,
            rutting: false,
            slot: 0,
            wound: None,
            moved: None,
            chose: true,
        });
        let h = self.start_herd(config, species, home, way_in, vec![id], minute);
        let way = self.land.way_to(species, way_in, home, &self.shut);
        let herd = &mut self.herds[h];
        herd.planned_to = minute.0 * 60 + 60;
        herd.going = way.unwrap_or_default();
    }

    /// Makes a group of deer that stand at `node`.
    fn start_herd(
        &mut self,
        config: &ValleyConfig,
        species: Species,
        home: u16,
        node: u16,
        members: Vec<u32>,
        minute: Minute,
    ) -> usize {
        let second = minute.0 * 60;
        let id = self.next_herd;
        self.next_herd += 1;
        let (members, calves) = self.in_order(config, members, minute);
        let mut slot = 0;
        for &m in &members {
            let i = self.index(m);
            self.list[i].herd = id;
            self.list[i].slot = if calves.contains(&m) {
                BESIDE_MOTHER
            } else {
                slot += 1;
                slot - 1
            };
        }
        let stay = Stay {
            from: second,
            node,
            came: None,
            flight: (0, 0),
            start: self.land.node(node),
            doing: vec![(second, What::Feed)],
        };
        self.herds.push(Herd {
            id,
            species,
            members,
            home,
            roams: stay.around(&self.land),
            plan: vec![stay],
            planned_to: second + 1_800 + i64::from(hash(id, second, 1) % 5_400),
            going: Default::default(),
            waits: false,
            leaves: None,
            nursery: None,
            wary: Vec::new(),
            alarms: Vec::new(),
            drank: second - i64::from(hash(id, second, 6)) % DAY_SECONDS,
        });
        self.herds.len() - 1
    }

    /// Members in the order they walk: old females first, each with her calves behind her, then
    /// males. The calves are those that keep beside a mother in the group.
    fn in_order(
        &self,
        config: &ValleyConfig,
        members: Vec<u32>,
        minute: Minute,
    ) -> (Vec<u32>, Vec<u32>) {
        let deer = |id: u32| self.get(id).expect("a member that lives");
        let is_calf = |id: u32| {
            let d = deer(id);
            d.is_calf(config, minute) && d.mother.is_some_and(|m| members.contains(&m))
        };
        let calves: Vec<u32> = members.iter().copied().filter(|&m| is_calf(m)).collect();
        let mut others: Vec<u32> = members
            .iter()
            .copied()
            .filter(|m| !calves.contains(m))
            .collect();
        others.sort_by_key(|&m| (!deer(m).female, deer(m).birth, m));
        let mut order = Vec::new();
        for m in others {
            order.push(m);
            order.extend(calves.iter().filter(|&&c| deer(c).mother == Some(m)));
        }
        (order, calves)
    }

    fn set_members(&mut self, config: &ValleyConfig, h: usize, members: Vec<u32>, minute: Minute) {
        let (members, calves) = self.in_order(config, members, minute);
        self.regroup(h, members, minute.0 * 60, &calves);
    }

    /// Yesterday's meals: what each group found, per mille of what it needed. One natural day's food
    /// comes from the grounds it fed on. The days that this calendar leaves out, it fed all over its
    /// range.
    fn meals(&mut self, config: &ValleyConfig, minute: Minute) -> Vec<i64> {
        let to = minute.0 * 60;
        let parts = Species::ALL.map(|s| self.land.parts(s, &Default::default()));
        let mut found = Vec::with_capacity(self.herds.len());
        for herd in &self.herds {
            let s = herd.species as usize;
            let room = i64::from(self.land.room[s].max(1));
            let members = herd.members.iter();
            let a_day: i64 = members
                .map(|&m| {
                    self.get(m)
                        .expect("a member that lives")
                        .eats(config, minute)
                })
                .sum();
            let needs = in_a_day(config, a_day).max(1);
            let fed = herd.fed(&self.land, to - DAY_SECONDS, to);
            let seconds: i64 = fed.iter().map(|f| f.1).sum();
            let seen = needs.min(a_day);
            let mut wants: Vec<(u16, i64)> = fed
                .iter()
                .map(|&(ground, part)| (ground, seen * part / seconds.max(1)))
                .collect();
            if seconds > 0 {
                let home = self.land.node(herd.home);
                let part = parts[s][usize::from(herd.home)];
                let range: Vec<u16> = (0..self.land.grounds as u16)
                    .filter(|&g| parts[s][usize::from(g)] == part)
                    .filter(|&g| {
                        let (at, range) = (self.land.node(g), herd.species.range_cm());
                        !is_far(at, home, i64::from(range)) && distance(at, home).0 <= range
                    })
                    .collect();
                let left = |g: u16| i64::from(self.food[s][usize::from(g)]);
                let all = range.iter().map(|&g| left(g)).sum::<i64>().max(1);
                let rest = |g: u16| (g, (needs - seen) * left(g) / all);
                wants.extend(range.iter().map(|&g| rest(g)));
            }
            let mut eaten = 0;
            for (ground, wants) in wants {
                let food = &mut self.food[s][usize::from(ground)];
                // The less there is, the longer a mouthful takes to find.
                let share = i64::from(*food) * 1_000 / room;
                let gets = (wants * share * 5 / 4 / (share + 250)).min(i64::from(*food));
                *food -= gets as i32;
                eaten += gets;
            }
            found.push(eaten * 1_000 / needs);
        }
        found
    }

    /// The plants of each ground grow back in the growing season.
    fn grow_food(&mut self, config: &ValleyConfig, minute: Minute) {
        if !within(year_part(config, minute), GREEN) {
            return;
        }
        let rate = in_a_day(config, 25).min(1_000);
        for (food, room) in self.food.iter_mut().zip(self.land.room) {
            for f in food {
                *f += (i64::from(room - *f) * rate / 1_000) as i32;
            }
        }
    }

    /// Bodies fill and empty; the deer whose reserves are gone, and the unlucky, die.
    fn live_and_die(
        &mut self,
        config: &ValleyConfig,
        minute: Minute,
        found: &[i64],
        rng: &mut RngStream,
    ) {
        let part = year_part(config, minute);
        let mut dead: Vec<u32> = Vec::new();
        let milk_until = 550;
        let nursing: Vec<u32> = self
            .list
            .iter()
            .filter(|d| d.age_per_mille(config, minute) < milk_until)
            .filter_map(|d| d.mother)
            .collect();
        for i in 0..self.list.len() {
            let d = &self.list[i];
            if d.wound.is_some_and(|w| w.dies.is_some()) {
                continue;
            }
            let kind = kind_of(d.species);
            let h = self
                .herds
                .binary_search_by_key(&d.herd, |h| h.id)
                .expect("its group");
            let age = d.age_per_mille(config, minute);
            let teeth = 1_000 - i64::from((age - kind.old).max(0)) * 90 / 1_000;
            let mut gets = found[h] * teeth.clamp(200, 1_000) / 1_000;
            let orphan = d.mother.is_none_or(|m| self.get(m).is_none());
            if age < 300 && orphan && d.birth.0 > 0 {
                gets = 0;
            }
            // Hundredths of a point in a natural day.
            let mut change = if within(part, GREEN) {
                900 * gets / 1_000 - 300
            } else {
                600 * gets / 1_000 - 850
            };
            if nursing.contains(&d.id) {
                change -= 150;
            }
            if d.rutting {
                change -= 500;
            }
            let full = d.full(config, minute);
            let reserves = (i64::from(d.reserves) + in_a_day(config, change) / 100).min(full);
            let lost = if age < 80 {
                strikes(config, rng, kind.lost * 1_000 / 80)
            } else {
                strikes(config, rng, kind.accidents)
            };
            self.list[i].reserves = reserves as i32;
            if reserves <= 0 || lost {
                dead.push(self.list[i].id);
            }
        }
        for &id in &dead {
            let species = self.get(id).expect("it was there").species;
            self.died[species as usize] += 1;
        }
        self.remove(config, minute, &dead);
    }

    /// Takes the dead out of the list and out of their groups.
    pub(crate) fn remove(&mut self, config: &ValleyConfig, minute: Minute, dead: &[u32]) {
        // A calf that loses its mother goes on with the group in a place of its own.
        for h in 0..self.herds.len() {
            let members = &self.herds[h].members;
            let orphaned = members.iter().any(|m| {
                let deer = self.get(*m).expect("a member that lives");
                deer.slot == BESIDE_MOTHER
                    && !dead.contains(m)
                    && deer.mother.is_some_and(|x| dead.contains(&x))
            });
            if orphaned {
                let left = members.iter().copied().filter(|m| !dead.contains(m));
                let left = left.collect();
                self.set_members(config, h, left, minute);
            }
        }
        for &id in dead {
            let i = self.index(id);
            let deer = self.list.remove(i);
            let h = self
                .herds
                .binary_search_by_key(&deer.herd, |h| h.id)
                .expect("its group");
            self.herds[h].members.retain(|&m| m != id);
            if self.herds[h].members.is_empty() {
                self.herds.remove(h);
            }
        }
    }

    /// Females in good enough condition conceive in the rut, if a grown male is with them.
    fn conceive(&mut self, config: &ValleyConfig, minute: Minute, rng: &mut RngStream) {
        let part = year_part(config, minute);
        let days = i64::from(config.days_per_year);
        for h in 0..self.herds.len() {
            let kind = kind_of(self.herds[h].species);
            let members = self.herds[h].members.clone();
            let deer = |id: u32| self.get(id).expect("a member that lives");
            let in_rut = within(part, kind.rut);
            let courted = members
                .iter()
                .any(|&m| !deer(m).female && deer(m).age_per_mille(config, minute) >= kind.courts);
            let has_females = members
                .iter()
                .any(|&m| deer(m).female && deer(m).age_per_mille(config, minute) >= kind.breeds);
            for m in members {
                let i = self.index(m);
                let d = &mut self.list[i];
                let age = d.age_per_mille(config, minute);
                d.rutting = in_rut && !d.female && has_females && age >= kind.courts;
                if !in_rut || !courted || !d.female || d.due.is_some() || age < kind.breeds {
                    continue;
                }
                if !d.is_receptive(config, minute)
                    || !rng.chance_in(in_a_day(config, kind.heat).min(1_000) as u64, 1_000)
                {
                    continue;
                }
                let start = i64::from(kind.births.0) * days / 1_000;
                let last = i64::from(kind.births.1) * days / 1_000;
                let day = start + i64::from(rng.int((last - start).max(1) as u32));
                let wait = (day - i64::from(part) * days / 1_000)
                    .rem_euclid(days)
                    .max(1);
                d.due = Some(Minute(minute.0 + wait * MINUTES_PER_DAY));
            }
        }
    }

    fn give_birth(&mut self, config: &ValleyConfig, minute: Minute, rng: &mut RngStream) {
        let second = minute.0 * 60;
        for i in 0..self.list.len() {
            let d = &self.list[i];
            if d.due.is_none_or(|due| due > minute) {
                continue;
            }
            let h = self
                .herds
                .binary_search_by_key(&d.herd, |h| h.id)
                .expect("its group");
            let herd = &self.herds[h];
            let ground = herd.node_at(second);
            let quiet =
                herd.nursery.is_none_or(|n| n == ground) && !self.shut.nodes.contains(&ground);
            if !self.land.is_ground(ground) || !herd.is_settled(&self.land, second) || !quiet {
                // She waits until she is at a quiet place.
                continue;
            }
            let (mother, species, fat) = (d.id, d.species, d.reserves);
            let kind = kind_of(species);
            self.list[i].due = None;
            let young = match species {
                Species::Red => 1,
                // The fatter she is, the likelier two.
                Species::Roe => 1 + usize::from((rng.int(600) as i32) < fat - 250),
            };
            let days = i64::from(config.days_per_year) * i64::from(kind.hidden) / 1_000;
            for _ in 0..young {
                let id = self.next_id;
                self.next_id += 1;
                self.born[species as usize] += 1;
                let at = self.land.hiding_place(ground, rng.next_raw());
                self.list.push(Deer {
                    id,
                    species,
                    female: rng.int(2) == 0,
                    birth: minute,
                    mother: Some(mother),
                    herd: self.herds[h].id,
                    reserves: if fat < 150 { 150 } else { 320 },
                    due: None,
                    hides: Some((at, Minute(minute.0 + days.max(1) * MINUTES_PER_DAY))),
                    rutting: false,
                    slot: BESIDE_MOTHER,
                    wound: None,
                    moved: None,
                    chose: false,
                });
                self.herds[h].members.push(id);
            }
            self.herds[h].nursery = Some(ground);
            self.herds[h].going.clear();
        }
    }

    /// Young that are old enough get up and go with their mother from now on.
    fn follow_mother(&mut self, config: &ValleyConfig, minute: Minute) {
        let second = minute.0 * 60;
        for h in 0..self.herds.len() {
            let Some(nursery) = self.herds[h].nursery else {
                continue;
            };
            let members = self.herds[h].members.clone();
            let hidden = |s: &Self, m: u32| s.get(m).and_then(|d| d.hides);
            let still = |s: &Self| members.iter().any(|&m| hidden(s, m).is_some());
            let there = self.herds[h].node_at(second) == nursery
                && self.herds[h].is_settled(&self.land, second);
            let up: Vec<u32> = members
                .iter()
                .copied()
                .filter(|&m| hidden(self, m).is_some_and(|(_, until)| until <= minute))
                .collect();
            if there && !up.is_empty() {
                self.set_members(config, h, members.clone(), minute);
                for m in up {
                    let i = self.index(m);
                    self.list[i].hides = None;
                }
            }
            if !still(self) {
                self.herds[h].nursery = None;
            }
        }
    }

    /// Parts of groups that go their own way from today, with where they go to live.
    fn part_ways(&mut self, config: &ValleyConfig, minute: Minute, rng: &mut RngStream) {
        let part = year_part(config, minute);
        let second = minute.0 * 60;
        for h in 0..self.herds.len() {
            let herd = &self.herds[h];
            if herd.members.len() < 2
                || self.is_hurt(h, second)
                || !herd.is_settled(&self.land, second)
                || !self.land.is_ground(herd.node_at(second))
            {
                continue;
            }
            let kind = kind_of(herd.species);
            let deer = |id: u32| self.get(id).expect("a member that lives");
            let age = |id: u32| deer(id).age_per_mille(config, minute);
            let is_mother = |id: u32| deer(id).female && age(id) >= kind.breeds.max(1_900);
            let mothers: Vec<u32> = herd
                .members
                .iter()
                .copied()
                .filter(|&m| is_mother(m))
                .collect();
            let males: Vec<u32> = herd
                .members
                .iter()
                .copied()
                .filter(|&m| !deer(m).female && age(m) >= kind.courts.min(2_000))
                .collect();
            let company = within(part, kind.company);
            let mut leavers: Vec<Vec<u32>> = Vec::new();
            // Families go apart before the young come.
            let calving = part >= kind.company.1 - 1_000 && part < kind.births.1;
            if calving && mothers.len() > 1 {
                for &m in &mothers[1..] {
                    let own = |id: &u32| *id == m || deer(*id).mother == Some(m) && !is_mother(*id);
                    leavers.push(herd.members.iter().copied().filter(own).collect());
                }
            }
            // Males leave when the rut is over, and part from each other when it begins.
            let rut = within(part, kind.rut);
            if !males.is_empty() && !rut && (!mothers.is_empty() && !company) {
                leavers.extend(males.iter().map(|&m| vec![m]));
            } else if herd.species == Species::Red
                && !males.is_empty()
                && !mothers.is_empty()
                && !rut
            {
                leavers.extend(males.iter().map(|&m| vec![m]));
            } else if rut
                && !mothers.is_empty()
                && !herd
                    .members
                    .iter()
                    .any(|&m| deer(m).is_receptive(config, minute))
            {
                // He goes on to look for others.
                leavers.extend(males.iter().map(|&m| vec![m]));
            } else if mothers.is_empty() && (rut || !company) {
                leavers.extend(males.iter().skip(1).map(|&m| vec![m]));
            }
            // The young find a place of their own.
            for &m in &herd.members {
                let d = deer(m);
                let with_mother = d.mother.is_some_and(|x| herd.members.contains(&x));
                if with_mother
                    && age(m) >= kind.leaves[usize::from(d.female)]
                    && !company
                    && !leavers.iter().any(|l| l.contains(&m))
                {
                    leavers.push(vec![m]);
                }
            }
            if leavers.is_empty() {
                continue;
            }
            let (species, home, node) = (herd.species, herd.home, herd.node_at(second));
            let mut stay = herd.members.clone();
            leavers.retain_mut(|l| {
                // Some may have left with their mother already.
                l.retain(|m| stay.contains(m));
                let goes = !l.is_empty() && stay.len() > l.len();
                if goes {
                    stay.retain(|m| !l.contains(m));
                }
                goes
            });
            for group in leavers {
                let young = group.len() == 1
                    && self.get(group[0]).is_some_and(|d| {
                        d.mother.is_some() && d.age_per_mille(config, minute) < 2_400
                    });
                let new_home = if rut {
                    home
                } else {
                    self.new_home(species, home, young, rng)
                };
                self.note(&group, second);
                let n = self.start_herd(config, species, new_home, node, group, minute);
                if let Some(way) = self.land.way_to(species, node, new_home, &self.shut) {
                    self.herds[n].going = way;
                }
            }
            self.set_members(config, h, stay, minute);
        }
    }

    /// A ground to live round: near `home`, or further off for one that leaves its mother, with much
    /// food and few others.
    fn new_home(&self, species: Species, home: u16, young: bool, rng: &mut RngStream) -> u16 {
        let far = match (species, young) {
            (Species::Red, false) => 120_000,
            (Species::Red, true) => 400_000,
            (Species::Roe, false) => 60_000,
            (Species::Roe, true) => 250_000,
        };
        let near: Vec<u16> = (0..self.land.grounds as u16)
            .filter(|&g| distance(self.land.node(g), self.land.node(home)).0 <= far)
            .filter(|&g| self.land.way_to(species, home, g, &self.shut).is_some())
            .collect();
        let crowd = |g: u16| {
            let close = |h: &&Herd| {
                h.species == species
                    && distance(self.land.node(h.home), self.land.node(g)).0 <= 60_000
            };
            self.herds.iter().filter(close).count() as i32
        };
        let room = i64::from(self.land.room[species as usize].max(1));
        (0..6)
            .filter(|_| !near.is_empty())
            .map(|_| near[rng.int(near.len() as u32) as usize])
            .max_by_key(|&g| {
                let food = i64::from(self.food[species as usize][usize::from(g)]);
                (food * 10 / room) as i32 - 2 * crowd(g)
            })
            .unwrap_or(home)
    }

    /// Which group each one wants to join today, by place in the list.
    fn seek_company(&self, config: &ValleyConfig, minute: Minute) -> Vec<Option<usize>> {
        let part = year_part(config, minute);
        let second = minute.0 * 60;
        let deer = |id: u32| self.get(id).expect("a member that lives");
        let grown_male = |h: &Herd, age: i32| {
            h.members
                .iter()
                .any(|&m| !deer(m).female && deer(m).age_per_mille(config, minute) >= age)
        };
        let has_receptive = |h: &Herd| {
            h.members
                .iter()
                .any(|&m| deer(m).is_receptive(config, minute))
        };
        let has_mother = |h: &Herd| {
            h.members.iter().any(|&m| {
                deer(m).female && deer(m).age_per_mille(config, minute) >= kind_of(h.species).breeds
            })
        };
        let traits: Vec<(bool, bool, bool)> = self
            .herds
            .iter()
            .map(|h| {
                let kind = kind_of(h.species);
                (
                    has_mother(h),
                    grown_male(h, kind.courts),
                    grown_male(h, 2_000),
                )
            })
            .collect();
        let parts = Species::ALL.map(|s| self.land.parts(s, &self.shut));
        let part_of = |h: &Herd| parts[h.species as usize][usize::from(h.node_at(second))];
        let hurt: Vec<bool> = (0..self.herds.len())
            .map(|h| self.is_hurt(h, second))
            .collect();
        let mut wants = vec![None; self.herds.len()];
        let mut awaited = vec![false; self.herds.len()];
        for (i, herd) in self.herds.iter().enumerate() {
            let kind = kind_of(herd.species);
            let busy = herd.nursery.is_some() || !herd.going.is_empty() || herd.leaves.is_some();
            if busy || awaited[i] || hurt[i] {
                continue;
            }
            let (mother, suitor, male) = traits[i];
            let courts = within(part, kind.rut) && suitor && !mother;
            let cold = within(part, kind.company);
            let calm = !within(part, kind.rut);
            if !courts && !cold {
                continue;
            }
            let here = herd.centre_node(&self.land, second);
            let reach = match (herd.species, courts) {
                (Species::Red, true) => 400_000,
                (Species::Red, false) => 200_000,
                (Species::Roe, true) => 200_000,
                (Species::Roe, false) => 90_000,
            };
            let fits = |j: usize| {
                let other = &self.herds[j];
                let (their_mother, their_suitor, their_male) = traits[j];
                let near = part_of(other) == part_of(herd);
                let taken = wants[j].is_some() || hurt[j] || other.leaves.is_some();
                if j == i || other.species != herd.species || !near || taken {
                    return false;
                }
                if courts {
                    return !their_suitor && has_receptive(other);
                }
                let size = herd.members.len() + other.members.len();
                match herd.species {
                    Species::Red
                        if male != their_male
                            && (male && !mother || their_male && !their_mother) =>
                    {
                        false
                    }
                    Species::Red if male && !mother => calm && size <= kind.largest_of_males,
                    _ => size <= kind.largest,
                }
            };
            let best = (0..self.herds.len())
                .filter(|&j| fits(j))
                .map(|j| {
                    (
                        distance(self.herds[j].centre_node(&self.land, second), here).0,
                        j,
                    )
                })
                .filter(|&(far, _)| far <= reach)
                .min();
            if let Some((_, j)) = best {
                wants[i] = Some(j);
                awaited[j] = true;
            }
        }
        wants
    }

    /// Groups that mean to join do so where they meet. The others set out for each other.
    fn join(&mut self, config: &ValleyConfig, minute: Minute) {
        let second = minute.0 * 60;
        for herd in &mut self.herds {
            herd.waits = false;
        }
        let wants = self.seek_company(config, minute);
        let mut gone: Vec<usize> = Vec::new();
        let mut later: Vec<(usize, usize)> = Vec::new();
        for (i, j) in wants
            .iter()
            .enumerate()
            .filter_map(|(i, j)| Some((i, (*j)?)))
        {
            let (a, b) = (&self.herds[i], &self.herds[j]);
            let settled = |h: &Herd| h.is_settled(&self.land, second);
            let met = a.node_at(second) == b.node_at(second) && settled(a) && settled(b);
            if met && self.land.is_ground(a.node_at(second)) {
                let newcomers = a.members.clone();
                let mut all = b.members.clone();
                self.note(&newcomers, second);
                for m in &newcomers {
                    let k = self.index(*m);
                    self.list[k].herd = self.herds[j].id;
                }
                all.extend(&newcomers);
                let places: Vec<_> = newcomers
                    .iter()
                    .map(|&m| (m, self.get(m).and_then(|d| d.moved)))
                    .collect();
                self.set_members(config, j, all, minute);
                for (m, moved) in places {
                    let k = self.index(m);
                    self.list[k].moved = moved;
                }
                gone.push(i);
            } else {
                later.push((i, j));
            }
        }
        let is_late = |i: usize| later.iter().any(|l| l.0 == i);
        for h in 0..self.herds.len() {
            if !gone.contains(&h) && !is_late(h) {
                self.plan_day(config, h, second);
            }
        }
        let midnight = second + DAY_SECONDS;
        for &(i, j) in &later {
            let other = &self.herds[j];
            let to = other.node_at(midnight);
            if other.is_settled(&self.land, midnight) && self.land.is_ground(to) {
                let from = self.herds[i].plan.last().expect("a stay").node;
                if let Some(way) = self
                    .land
                    .way_to(self.herds[i].species, from, to, &self.shut)
                {
                    self.herds[i].going = way;
                    self.herds[i].waits = true;
                }
            }
            self.plan_day(config, i, second);
        }
        gone.sort_unstable();
        for i in gone.into_iter().rev() {
            self.herds.remove(i);
        }
    }

    /// Notes where deer are at `second`, before their group changes.
    fn note(&mut self, members: &[u32], second: i64) {
        let points: Vec<_> = members
            .iter()
            .map(|&m| {
                self.pose(self.get(m).expect("a member that lives"), second)
                    .point
            })
            .collect();
        for (&m, p) in members.iter().zip(points) {
            let i = self.index(m);
            self.list[i].moved = Some((second, p));
        }
    }

    /// Drops what lies more than a day back, and what no longer counts.
    fn forget(&mut self, second: i64) {
        for herd in &mut self.herds {
            let old = herd
                .plan
                .iter()
                .rposition(|s| s.from < second - DAY_SECONDS)
                .unwrap_or(0);
            herd.plan.drain(..old.saturating_sub(1));
            herd.roams = herd.around_plan(&self.land).unwrap_or(herd.roams);
            herd.wary.retain(|w| w.1 > second);
            herd.alarms.retain(|a| a.until > second - DAY_SECONDS);
        }
    }
}

/// Midnight in the life of the deer.
pub(crate) fn deer_at_midnight(state: &mut ValleyState, minute: Minute) {
    let ValleyState { deer, config, .. } = state;
    let day = day_of(minute).max(0) as u32;
    let mut rng = RngStream::for_substream(config.seed, StreamKind::Deer { day });
    let found = deer.meals(config, minute);
    deer.grow_food(config, minute);
    deer.live_and_die(config, minute, &found, &mut rng);
    deer.heal(minute);
    deer.forget(minute.0 * 60);
    deer.follow_mother(config, minute);
    deer.give_birth(config, minute, &mut rng);
    deer.conceive(config, minute, &mut rng);
    deer.wander(config, minute);
    deer.part_ways(config, minute, &mut rng);
    deer.arrive(config, minute);
    deer.join(config, minute);
}
