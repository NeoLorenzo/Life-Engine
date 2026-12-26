//! Whom people follow when camps move: how say is spread against chance, who declines, and how the
//! followers fare afterwards.
//!
//! `cargo run --release -p valley-cli --example influence -- <days> <seed> [seed ...]`

use std::collections::{BTreeMap, BTreeSet};

use valley_core::calendar::day_of;
use valley_core::config::ValleyConfig;
use valley_core::engine::{
    ValleyEvent, ValleyState, ValleyWorkspace, advance_valley_with_cache, create_valley,
};
use valley_core::growth::age_milli;
use valley_core::ties::GiftGood;
use valley_core::units::Minute;

/// Followers are weighed again this many days after the move.
const AFTER_DAYS: i64 = 30;
/// A move back to within 500 m of a place left at most this many days before is to and fro.
const BACK_DAYS: i64 = 60;
const DEALS: usize = 2_000;

struct Move {
    day: i64,
    proposer: usize,
    age: i32,
    /// The households that came along with somebody else.
    followed: Vec<usize>,
    /// The households of the camp that stayed behind.
    stayed: Vec<usize>,
}

fn adult(state: &ValleyState, id: usize) -> bool {
    let p = &state.foragers[id];
    p.alive && age_milli(&state.config, p.birth_minute, state.minute) >= 18_000
}

/// The households of these people that have a grown-up, but for one.
fn homes(state: &ValleyState, people: &[usize], but: usize) -> Vec<usize> {
    let grown = people.iter().filter(|&&id| adult(state, id));
    let homes: BTreeSet<usize> = grown.map(|&id| state.foragers[id].household).collect();
    homes.into_iter().filter(|&h| h != but).collect()
}

/// The mean fat of a household's grown-ups in kcal.
fn fat(state: &ValleyState, home: usize) -> Option<i64> {
    let grown = state
        .foragers
        .iter()
        .filter(|p| p.household == home && adult(state, p.id));
    let fat: Vec<i64> = grown.map(|p| i64::from(p.energy_kcal.0)).collect();
    (!fat.is_empty()).then(|| fat.iter().sum::<i64>() / fat.len() as i64)
}

fn mean(all: &[f64]) -> f64 {
    all.iter().sum::<f64>() / all.len().max(1) as f64
}

fn correlation(pairs: &[(f64, f64)]) -> f64 {
    let x = mean(&pairs.iter().map(|p| p.0).collect::<Vec<_>>());
    let y = mean(&pairs.iter().map(|p| p.1).collect::<Vec<_>>());
    let sum = |f: &dyn Fn(f64, f64) -> f64| pairs.iter().map(|p| f(p.0 - x, p.1 - y)).sum::<f64>();
    sum(&|a, b| a * b) / (sum(&|a, _| a * a) * sum(&|_, b| b * b)).sqrt()
}

/// The largest share that one person has of all the followers.
fn top_share(parties: impl Iterator<Item = (usize, usize)>) -> f64 {
    let mut say: BTreeMap<usize, usize> = BTreeMap::new();
    for (who, size) in parties {
        *say.entry(who).or_default() += size;
    }
    let all: usize = say.values().sum();
    say.values().max().copied().unwrap_or(0) as f64 / all.max(1) as f64
}

/// The mean largest share when these parties are dealt out at random, and how often it is at least
/// `real`.
fn dealt(parties: &[usize], among: &[usize], real: f64) -> (f64, f64) {
    let mut seed = 88_172_645_463_325_252_u64;
    let mut draw = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        among[(seed % among.len() as u64) as usize]
    };
    let tops: Vec<f64> = (0..DEALS)
        .map(|_| top_share(parties.iter().map(|&size| (draw(), size))))
        .collect();
    let as_much = tops.iter().filter(|&&t| t >= real - 1e-9).count();
    (mean(&tops), as_much as f64 / DEALS as f64)
}

fn run(seed: u32, days: i64) -> String {
    let config = ValleyConfig {
        seed,
        ..ValleyConfig::default()
    };
    let mut state = create_valley(config).expect("valley");
    let mut workspace = ValleyWorkspace::for_valley(&state);
    let mut moves: Vec<Move> = Vec::new();
    let [mut whole, mut splits, mut joins, mut back] = [0; 4];
    let mut left: Vec<(i64, usize, valley_core::units::PointCm)> = Vec::new();
    let mut given: BTreeMap<usize, i64> = BTreeMap::new();
    let mut got: BTreeMap<usize, i64> = BTreeMap::new();
    let mut fat_by_day: Vec<BTreeMap<usize, i64>> = Vec::new();
    let mut store_days: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    let mut company: Vec<(f64, f64)> = Vec::new();
    let mut giving: Vec<(f64, f64)> = Vec::new();
    let mut hearths: Vec<valley_core::units::PointCm> = Vec::new();
    // [after
    let mut asked: BTreeMap<usize, [usize; 3]> = BTreeMap::new();
    let mut seen_skill: Vec<(f64, f64)> = Vec::new();
    // How much the proposer's word weighed with those who came and those who did not, in percent.
    let mut weight: [Vec<f64>; 2] = Default::default();
    // after]
    for hour in 1..=days * 24 {
        hearths.clear();
        hearths.extend(state.foragers.iter().map(|p| p.hearth));
        advance_valley_with_cache(&mut state, Minute(hour * 60), &mut workspace);
        for event in &state.last_interval {
            match event {
                ValleyEvent::Moved(e) => {
                    let day = day_of(e.minute);
                    let own = state.foragers[e.proposer].household;
                    let camp: Vec<usize> = match e.from_group {
                        Some(g) => state.groups[g].members.to_vec(),
                        None => Vec::new(),
                    };
                    let stay: Vec<usize> = camp
                        .into_iter()
                        .filter(|id| !e.people.contains(id))
                        .collect();
                    let born = state.foragers[e.proposer].birth_minute;
                    moves.push(Move {
                        day,
                        proposer: e.proposer,
                        age: age_milli(&state.config, born, e.minute) / 1_000,
                        followed: homes(&state, &e.people, own),
                        stayed: homes(&state, &stay, own),
                    });
                    whole += usize::from(e.whole_camp);
                    joins += usize::from(e.joins);
                    splits += usize::from(e.from_group.is_some() && !e.whole_camp && !e.joins);
                    let near = |at: &valley_core::units::PointCm| {
                        let d = (
                            f64::from(at.x.0 - e.flag.x.0),
                            f64::from(at.y.0 - e.flag.y.0),
                        );
                        d.0.hypot(d.1) < 50_000.0
                    };
                    back += usize::from(left.iter().any(|(then, who, at)| {
                        day - then <= BACK_DAYS && e.people.contains(who) && near(at)
                    }));
                    for &id in &e.people {
                        if let Some(&at) = hearths.get(id) {
                            left.push((day, id, at));
                        }
                    }
                }
                ValleyEvent::Gift(e) if e.good == GiftGood::Food => {
                    *given.entry(e.giver_id).or_default() += e.amount;
                    *got.entry(e.receiver_id).or_default() += e.amount;
                }
                // [after
                ValleyEvent::Proposed(e) => {
                    let count = asked.entry(e.proposer).or_default();
                    count[0] += 1;
                    if !e.came.is_empty() {
                        for &who in &e.asked {
                            let me = &state.foragers[who];
                            let seen = me.ties.get(&e.proposer).map_or(0, |t| t.seen);
                            let word = match seen + me.brought {
                                0 => 50.0,
                                all => seen as f64 * 100.0 / all as f64,
                            };
                            weight[usize::from(e.came.contains(&who))].push(word);
                        }
                        count[1] += e.asked.len();
                        count[2] += e.came.len();
                    }
                }
                // after]
                _ => {}
            }
        }
        if hour % 24 != 0 {
            continue;
        }
        let grown: Vec<usize> = (0..state.foragers.len())
            .filter(|&id| adult(&state, id))
            .collect();
        let homes_now: BTreeSet<usize> =
            grown.iter().map(|&i| state.foragers[i].household).collect();
        fat_by_day.push(
            homes_now
                .iter()
                .map(|&h| (h, fat(&state, h).unwrap()))
                .collect(),
        );
        for &id in &grown {
            let home = state.foragers[id].household;
            let kept = state.foragers.iter().filter(|p| p.household == home);
            let kcal: i64 = kept
                .flat_map(|p| &p.store)
                .map(|l| i64::from(l.kcal.0))
                .sum();
            store_days.entry(id).or_default().push(kcal as f64);
        }
        if hour % (24 * 30) == 0 {
            for &id in &grown {
                let me = &state.foragers[id];
                let mates = |o: &&usize| {
                    me.group_id.is_some() && state.foragers[**o].group_id == me.group_id
                };
                let others: BTreeSet<usize> = grown
                    .iter()
                    .filter(mates)
                    .map(|&o| state.foragers[o].household)
                    .collect();
                let others = others.len().saturating_sub(1) as f64;
                company.push((f64::from(me.skills.fish_rate), others));
                giving.push((given.get(&id).copied().unwrap_or(0) as f64, others));
                // [after
                let seen: Vec<f64> = grown
                    .iter()
                    .filter(|o| **o != id && mates(o))
                    .map(|&o| {
                        state.foragers[o]
                            .ties
                            .get(&id)
                            .map_or(0.0, |t| t.seen as f64)
                    })
                    .collect();
                if !seen.is_empty() {
                    seen_skill.push((mean(&seen), f64::from(me.skills.fish_rate)));
                }
                // after]
            }
        }
    }

    let alive = state.foragers.iter().filter(|p| p.alive).count();
    let parties: Vec<(usize, usize)> = (moves.iter())
        .filter(|m| !m.followed.is_empty())
        .map(|m| (m.proposer, m.followed.len()))
        .collect();
    let followers: usize = parties.iter().map(|p| p.1).sum();
    let mut out = format!(
        "seed {seed}: {alive} of {} alive; {} moves: {whole} whole camps, {splits} splits, {joins} joined a camp; {back} to and fro; {followers} households followed, in {} parties\n",
        state.foragers.len(),
        moves.len(),
        parties.len(),
    );
    if parties.is_empty() {
        return out;
    }
    let movers: BTreeSet<usize> = moves.iter().map(|m| m.proposer).collect();
    let among: Vec<usize> = movers.iter().copied().collect();
    let real = top_share(parties.iter().copied());
    let sizes: Vec<usize> = parties.iter().map(|p| p.1).collect();
    let (one, p_one) = dealt(&vec![1; followers], &among, real);
    let (party, p_party) = dealt(&sizes, &among, real);
    let mut say: BTreeMap<usize, usize> = BTreeMap::new();
    for &(who, size) in &parties {
        *say.entry(who).or_default() += size;
    }
    let mut ranked: Vec<(usize, usize)> = say.iter().map(|(&who, &n)| (n, who)).collect();
    ranked.sort_unstable_by_key(|r| std::cmp::Reverse(*r));
    let top = ranked[0].1;
    out += &format!(
        "  say: {} movers, {} followed, the most followed has {:.0}%; one by one by chance {:.0}% (p {p_one:.2}), party by party {:.0}% (p {p_party:.2}); followers of each {:?}\n",
        among.len(),
        say.len(),
        real * 100.0,
        one * 100.0,
        party * 100.0,
        ranked.iter().map(|r| r.0).collect::<Vec<_>>()
    );
    let half = |late: bool| {
        let mut say: BTreeMap<usize, usize> = BTreeMap::new();
        for m in moves.iter().filter(|m| (m.day * 2 >= days) == late) {
            *say.entry(m.proposer).or_default() += m.followed.len();
        }
        say.into_iter().filter(|s| s.1 > 0).max_by_key(|s| s.1)
    };
    out += &format!(
        "  most followed (person, households) in the first half {:?}, in the second {:?}\n",
        half(false),
        half(true)
    );
    let old: usize = moves
        .iter()
        .filter(|m| m.age >= 50)
        .map(|m| m.followed.len())
        .sum();
    let grown: Vec<usize> = (0..state.foragers.len())
        .filter(|&id| adult(&state, id))
        .collect();
    let aged = |id: &&usize| {
        age_milli(
            &state.config,
            state.foragers[**id].birth_minute,
            state.minute,
        ) >= 50_000
    };
    out += &format!(
        "  followed somebody of 50 or more: {old} of {followers}; grown-ups of 50 or more: {} of {}\n",
        grown.iter().filter(aged).count(),
        grown.len()
    );
    let change = |pick: &dyn Fn(&Move) -> Vec<usize>| {
        let mut all = Vec::new();
        for m in moves
            .iter()
            .filter(|m| !m.followed.is_empty() && !m.stayed.is_empty())
        {
            for home in pick(m) {
                let then = fat_by_day.get(m.day as usize).and_then(|d| d.get(&home));
                let after = fat_by_day
                    .get((m.day + AFTER_DAYS) as usize)
                    .and_then(|d| d.get(&home));
                if let (Some(then), Some(after)) = (then, after) {
                    all.push((after - then) as f64);
                }
            }
        }
        (all.len(), mean(&all))
    };
    let (n, went) = change(&|m| m.followed.clone());
    let (k, stayed) = change(&|m| m.stayed.clone());
    out += &format!(
        "  fat {AFTER_DAYS} days after a split camp: followers {went:+.0} kcal ({n}), those who stayed {stayed:+.0} ({k})\n"
    );
    let of = |all: &BTreeMap<usize, i64>, id: usize| all.get(&id).copied().unwrap_or(0) as f64;
    let each = |f: &dyn Fn(usize) -> f64| mean(&grown.iter().map(|&id| f(id)).collect::<Vec<_>>());
    let store = |id: usize| store_days.get(&id).map_or(0.0, |d| mean(d));
    let fatness = |id: usize| f64::from(state.foragers[id].energy_kcal.0);
    out += &format!(
        "  most followed person against the mean grown-up, kcal: given {:.0} / {:.0}, gave {:.0} / {:.0}, household store {:.0} / {:.0}, fat now {:.0} / {:.0}\n",
        of(&got, top),
        each(&|id| of(&got, id)),
        of(&given, top),
        each(&|id| of(&given, id)),
        store(top),
        each(&store),
        fatness(top),
        each(&fatness)
    );
    out += &format!(
        "  households living with someone, correlated with their fishing skill {:.2}, with food they gave {:.2}\n",
        correlation(&company),
        correlation(&giving)
    );
    // [after
    let every: Vec<usize> = asked.keys().copied().collect();
    let (party, p_party) = dealt(&sizes, &every, real);
    let sum = |i: usize| asked.values().map(|a| a[i]).sum::<usize>();
    out += &format!(
        "  after only: {} proposals by {} people; dealt by party among all of them {:.0}% (p {p_party:.2}); where a party formed {} asked, {} came; the most followed asked {}, {} came\n",
        sum(0),
        every.len(),
        party * 100.0,
        sum(1),
        sum(2),
        asked.get(&top).map_or(0, |a| a[1]),
        asked.get(&top).map_or(0, |a| a[2])
    );
    out += &format!(
        "  food seen of someone against their true fishing skill: correlation {:.2} ({})\n",
        correlation(&seen_skill),
        seen_skill.len()
    );
    let early = moves
        .iter()
        .filter(|m| m.day < 15)
        .map(|m| m.followed.len());
    out += &format!(
        "  weight of the proposer's word: {:.0}% with those who came, {:.0}% with those who did not; followed in the first 15 days {}\n",
        mean(&weight[1]),
        mean(&weight[0]),
        early.sum::<usize>(),
    );
    // after]
    out
}

fn main() {
    let args: Vec<i64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("a number"))
        .collect();
    let (&days, seeds) = args.split_first().expect("days and seeds");
    std::thread::scope(|scope| {
        for &seed in seeds {
            scope.spawn(move || print!("{}", run(seed as u32, days)));
        }
    });
}
