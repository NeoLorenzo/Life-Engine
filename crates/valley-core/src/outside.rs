//! The land outside the valley, which goes on as the valley does and always stays full. Young deer
//! that go far, young hares that look for room, and ducks in spring cross the edges both ways. Nothing
//! here looks at how many animals the valley has left. What each kind does is with the rest of its
//! life in [`crate::deer_year`], [`crate::hares`] and [`crate::ducks`].

use crate::calendar::day_of;
use crate::config::ValleyConfig;
use crate::deer::Species;
use crate::hares::between;
use crate::rng::{RngStream, StreamKind, mix_seed};
use crate::units::{Cm, Minute, PerMille, PointCm};

/// Settings of the land outside, each with the number of real life. Sources are in
/// `docs/DELTA_SPEC_ANIMALS_FROM_OUTSIDE.md`, the counts in `docs/CALIBRATION.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideRules {
    /// Animals on it.
    pub red_deer_per_10_km2: i32,
    pub roe_deer_per_10_km2: i32,
    pub hares_per_km2: i32,
    /// Young that go far when they leave their mothers, inside and outside alike.
    pub far_stags: PerMille,
    pub far_hinds: PerMille,
    pub far_roe: PerMille,
    /// How far those go on average.
    pub stags_go_cm: Cm,
    pub hinds_go_cm: Cm,
    pub roe_go_cm: Cm,
    /// Young that reach the age of leaving in a year, for every 1,000 deer of their kind, counted
    /// once in valleys without people. NOT COUNTED YET: while these are 0, no deer come in.
    pub young_stags: i32,
    pub young_hinds: i32,
    pub young_bucks: i32,
    pub young_does: i32,
    /// Ducks that look for a place here each spring, for every 1,000 stretches of shore: as many as
    /// a full valley without people sends away. NOT COUNTED YET: while this is 0, none come in.
    pub ducks: i32,
}

impl Default for OutsideRules {
    fn default() -> Self {
        Self {
            red_deer_per_10_km2: 36,
            roe_deer_per_10_km2: 23,
            hares_per_km2: 16,
            far_stags: PerMille(530),
            far_hinds: PerMille(140),
            far_roe: PerMille(340),
            stags_go_cm: Cm(480_000),
            hinds_go_cm: Cm(180_000),
            roe_go_cm: Cm(1_230_000),
            young_stags: 0,
            young_hinds: 0,
            young_bucks: 0,
            young_does: 0,
            ducks: 0,
        }
    }
}

impl OutsideRules {
    /// Adds what is wrong with these settings to `errors`.
    pub(crate) fn validate(&self, errors: &mut Vec<String>) {
        for (name, value, least, most) in [
            ("red_deer_per_10_km2", self.red_deer_per_10_km2, 0, 100),
            ("roe_deer_per_10_km2", self.roe_deer_per_10_km2, 0, 100),
            ("hares_per_km2", self.hares_per_km2, 0, 50),
            ("far_stags", self.far_stags.0, 0, 1_000),
            ("far_hinds", self.far_hinds.0, 0, 1_000),
            ("far_roe", self.far_roe.0, 0, 1_000),
            ("stags_go_cm", self.stags_go_cm.0, 0, 10_000_000),
            ("hinds_go_cm", self.hinds_go_cm.0, 0, 10_000_000),
            ("roe_go_cm", self.roe_go_cm.0, 0, 10_000_000),
            ("young_stags", self.young_stags, 0, 1_000),
            ("young_hinds", self.young_hinds, 0, 1_000),
            ("young_bucks", self.young_bucks, 0, 1_000),
            ("young_does", self.young_does, 0, 1_000),
            ("ducks", self.ducks, 0, 10_000),
        ] {
            if !(least..=most).contains(&value) {
                errors.push(format!("outside.{name} must be from {least} to {most}"));
            }
        }
    }

    /// Deer of a kind on 10 km².
    pub(crate) const fn deer_per_10_km2(&self, species: Species) -> i32 {
        match species {
            Species::Red => self.red_deer_per_10_km2,
            Species::Roe => self.roe_deer_per_10_km2,
        }
    }

    /// How many of 1,000 young go far, and how far on average.
    pub(crate) const fn far(&self, species: Species, female: bool) -> (PerMille, Cm) {
        match (species, female) {
            (Species::Red, false) => (self.far_stags, self.stags_go_cm),
            (Species::Red, true) => (self.far_hinds, self.hinds_go_cm),
            (Species::Roe, _) => (self.far_roe, self.roe_go_cm),
        }
    }

    /// Young that reach the age of leaving in a year, for 1,000 deer of the kind.
    pub(crate) const fn young(&self, species: Species, female: bool) -> i32 {
        match (species, female) {
            (Species::Red, false) => self.young_stags,
            (Species::Red, true) => self.young_hinds,
            (Species::Roe, false) => self.young_bucks,
            (Species::Roe, true) => self.young_does,
        }
    }
}

/// How far they go, in thousandths of the average, each as likely: many a short way and few a long
/// one, with a spread nearly as large as the average. The means of twenty equal parts of an
/// exponential distribution.
const SPREAD: [i64; 20] = [
    25, 78, 134, 193, 255, 322, 393, 470, 554, 645, 745, 856, 982, 1_125, 1_292, 1_494, 1_746,
    2_086, 2_609, 3_996,
];

/// Whose leaving and coming is drawn. Each has draws of its own, so that how many of one there are
/// changes nothing for the others, and who leaves changes nothing for who comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Crossing {
    DeerOut,
    DeerIn,
    Hares,
    Ducks,
}

/// The draws of a night.
pub(crate) fn draws(config: &ValleyConfig, minute: Minute, who: Crossing) -> RngStream {
    let day = day_of(minute).max(0) as u32;
    let mut all = RngStream::for_substream(config.seed, StreamKind::Outside { day });
    for _ in 0..who as usize {
        all.next_raw();
    }
    one(&mut all)
}

/// The draws of one animal. However many it takes, those of the next stay the same.
pub(crate) fn one(rng: &mut RngStream) -> RngStream {
    RngStream::new(mix_seed(rng.next_raw()))
}

/// How far somebody goes who goes `mean` cm on average, as cm to the east and to the north.
pub(crate) fn journey(rng: &mut RngStream, mean: Cm) -> (i64, i64) {
    let far = i64::from(mean.0) * SPREAD[rng.int(SPREAD.len() as u32) as usize] / 1_000;
    loop {
        // A place in a round field lies in every direction as likely.
        let mut side = || i64::from(rng.int(2_001)) - 1_000;
        let (x, y) = (side(), side());
        let off = (x * x + y * y).isqrt();
        if (100..=1_000).contains(&off) {
            return (x * far / off, y * far / off);
        }
    }
}

pub(crate) fn shifted(p: PointCm, (x, y): (i64, i64)) -> PointCm {
    PointCm::new(
        Cm((i64::from(p.x.0) + x) as i32),
        Cm((i64::from(p.y.0) + y) as i32),
    )
}

pub(crate) fn is_inside(config: &ValleyConfig, p: PointCm) -> bool {
    let size = 0..=config.valley_size_cm.0;
    size.contains(&p.x.0) && size.contains(&p.y.0)
}

/// Where the way from `inside` to `outside` crosses the edge of the valley.
pub(crate) fn edge_crossing(config: &ValleyConfig, inside: PointCm, outside: PointCm) -> PointCm {
    let size = i64::from(config.valley_size_cm.0);
    let mut part = (1, 1);
    for (from, to) in [
        (i64::from(inside.x.0), i64::from(outside.x.0)),
        (i64::from(inside.y.0), i64::from(outside.y.0)),
    ] {
        let whole = (to - from).abs();
        let room = if to > from { size - from } else { from };
        if room * part.1 < whole * part.0 {
            part = (room, whole);
        }
    }
    between(inside, outside, part.0, part.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_go_a_short_way_and_few_a_long_one() {
        let n = SPREAD.len() as i64;
        assert_eq!(SPREAD.iter().sum::<i64>(), 1_000 * n);
        let spread = (SPREAD.iter().map(|s| (s - 1_000).pow(2)).sum::<i64>() / n).isqrt();
        assert!((900..1_000).contains(&spread), "{spread}");
    }

    #[test]
    fn a_way_out_crosses_the_edge_on_its_line() {
        let config = ValleyConfig::default();
        let size = config.valley_size_cm.0;
        let mut rng = RngStream::new(5);
        let mut out = 0;
        for _ in 0..5_000 {
            let mut side = || Cm(rng.int(size as u32 + 1) as i32);
            let from = PointCm::new(side(), side());
            let to = shifted(from, journey(&mut rng, Cm(480_000)));
            if is_inside(&config, to) {
                continue;
            }
            out += 1;
            let at = edge_crossing(&config, from, to);
            assert!(is_inside(&config, at), "{at:?}");
            let off = (at.x.0.min(at.y.0)).min((size - at.x.0).min(size - at.y.0));
            assert!(off <= 2, "{off} cm from the edge");
            let (line, _, _) = crate::hares::away_from_line(at, from, to);
            assert!(line <= 3, "{line} cm off its line");
        }
        assert!(out > 1_000);
    }

    /// With as many inside as outside, as many leave as come: the same journeys, some seen from
    /// where they begin and some from where they end.
    #[test]
    fn leaving_and_coming_are_alike() {
        let config = ValleyConfig::default();
        let size = config.valley_size_cm.0 as u32;
        for mean in [Cm(180_000), Cm(480_000), Cm(1_230_000)] {
            let n = 40_000;
            let mut rng = RngStream::new(11);
            let place = |rng: &mut RngStream| {
                PointCm::new(Cm(rng.int(size) as i32), Cm(rng.int(size) as i32))
            };
            let mut leave = 0_i64;
            let mut come = 0_i64;
            for _ in 0..n {
                let begins = place(&mut rng);
                let to = shifted(begins, journey(&mut rng, mean));
                leave += i64::from(!is_inside(&config, to));
                let ends = place(&mut rng);
                let (x, y) = journey(&mut rng, mean);
                come += i64::from(!is_inside(&config, shifted(ends, (-x, -y))));
            }
            assert!(
                (leave - come).pow(2) <= 16 * (leave + come),
                "{leave} leave and {come} come"
            );
        }
    }
}
