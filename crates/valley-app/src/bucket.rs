//! The bucket of birch bark a household keeps water in, at its hearth and in the hand.

use glam::{Mat4, Vec2, Vec3};
use valley_core::engine::Forager;

use crate::camp::Plot;
use crate::geometry::ModelMeshData;
use crate::goods::{INNER_BARK, TIE};

/// Half its width inside, and its height. A sheet of 40 by 40 cm folds up into that.
const HALF: f32 = 0.10;
const HIGH: f32 = 0.105;
/// The hand holds it by a cord so far above its bottom.
pub const GRIP: f32 = 0.38;
/// Birch bark has its white side out.
const WHITE_BARK: [f32; 3] = [0.80, 0.78, 0.72];
const MARKS: [f32; 3] = [0.25, 0.22, 0.20];
const TINTED: f32 = 3.0;
pub const WATER: [f32; 3] = [0.16, 0.25, 0.29];
pub const ICE: [f32; 3] = [0.74, 0.83, 0.88];

/// What a bucket holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    pub litres: f32,
    pub ice: bool,
}

impl Held {
    /// How high the water stands above the ground it stands on.
    pub fn level(self) -> f32 {
        self.litres * 1e-3 / (4.0 * HALF * HALF)
    }

    pub fn words(self) -> String {
        match (self.litres, self.ice) {
            (l, _) if l < 0.05 => "a bark bucket, empty".to_string(),
            (l, false) => format!("a bark bucket with {l:.1} litres of water"),
            (l, true) => format!("a bark bucket with {l:.1} litres of ice"),
        }
    }

    /// The one standing at the hearth of `p`, who keeps the stock of their household.
    pub fn at_home(p: &Forager) -> Option<Self> {
        let bucket = p.bucket.filter(|b| b.at == p.hearth)?;
        Some(Self {
            litres: bucket.water.0 as f32 * 1e-3,
            ice: bucket.frozen,
        })
    }
}

/// Where it stands beside a store: at the corner nearest the fire, with room to kneel before it.
pub fn place(store: &Plot) -> Vec2 {
    store.at(-0.34, store.half.y + 0.05)
}

/// The spot of someone who drinks from it, their front foot beside it, and the way they face.
pub fn seat(store: &Plot) -> (Vec2, Vec2) {
    (store.at(-0.23, store.half.y + 0.50), -store.way)
}

/// The bucket on the ground with its cord hanging over the side, or `in_hand` by it with the hand
/// at the origin.
pub fn bucket_mesh(in_hand: bool) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let v = Vec3::new;
    let up = if in_hand { -GRIP } else { 0.0 };
    let ring = |half: f32, y: f32| {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, z)| v(x * half, y + up, z * half))
    };
    let (floor, rim) = (ring(HALF, 0.004), ring(HALF, HIGH));
    let (under, edge) = (ring(HALF + 0.004, 0.0), ring(HALF + 0.004, HIGH));
    m.push_quad(floor[3], floor[2], floor[1], floor[0], INNER_BARK, 0.0);
    m.push_quad(under[0], under[1], under[2], under[3], WHITE_BARK, 0.0);
    for i in 0..4 {
        let j = (i + 1) % 4;
        m.push_quad(floor[i], floor[j], rim[j], rim[i], INNER_BARK, 0.0);
        m.push_quad(edge[i], edge[j], under[j], under[i], WHITE_BARK, 0.0);
        m.push_quad(rim[i], rim[j], edge[j], edge[i], INNER_BARK, 0.0);
        // The dark lines across the bark of a birch.
        let (along, out) = (
            edge[j] - edge[i],
            v(edge[i].x + edge[j].x, 0.0, edge[i].z + edge[j].z),
        );
        for (k, &(from, long, y)) in [(0.12, 0.22, 0.03), (0.55, 0.30, 0.055), (0.25, 0.18, 0.08)]
            .iter()
            .enumerate()
        {
            let a = under[i] + along * (from + 0.04 * ((i + k) % 3) as f32) + v(0.0, y, 0.0);
            let a = a + out.normalize_or_zero() * 0.001;
            let (b, thick) = (a + along * long, v(0.0, 0.004, 0.0));
            m.push_quad(a + thick, b + thick, b, a, MARKS, 0.0);
        }
        // Tied where the bark is folded at the corners.
        m.push_blob(
            edge[i] - v(0.0, 0.025, 0.0),
            0.011,
            0.014,
            0.011,
            5,
            3,
            TIE,
            0.0,
        );
    }
    let side = |x: f32| v(x * (HALF + 0.006), HIGH - 0.015 + up, 0.0);
    let cord = if in_hand {
        vec![side(-1.0), Vec3::ZERO, side(1.0)]
    } else {
        let low = |x: f32| v(x * 0.06, 0.012, HALF + 0.05);
        let over = |x: f32| v(x * (HALF + 0.012), HIGH * 0.6, HALF * 0.7);
        vec![
            side(-1.0),
            over(-1.0),
            low(-1.0),
            low(1.0),
            over(1.0),
            side(1.0),
        ]
    };
    for ends in cord.windows(2) {
        m.push_pole(ends[0], ends[1], 0.004, 0.004, 5, TIE, 0.0);
    }
    m
}

/// The top of what is in it, at the origin. Without a colour of its own it is water.
pub fn water_mesh(tinted: bool) -> ModelMeshData {
    let mut m = ModelMeshData::default();
    let r = HALF - 0.001;
    let [a, b, c, d] = [(-r, -r), (-r, r), (r, r), (r, -r)].map(|(x, z)| Vec3::new(x, 0.0, z));
    let (colour, kind) = if tinted {
        ([1.0; 3], TINTED)
    } else {
        (WATER, 0.0)
    };
    m.push_quad(a, b, c, d, colour, kind);
    m
}

/// Where the water of one held at `hand` is.
pub fn water_in_hand(held: Held) -> Option<Mat4> {
    (held.litres > 0.0).then(|| Mat4::from_translation(Vec3::Y * (held.level() - GRIP)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn high(m: &ModelMeshData) -> Vec<f32> {
        m.floats.chunks(10).map(|v| v[1]).collect()
    }

    #[test]
    fn four_litres_fill_it_and_do_not_run_over() {
        let full = |litres| Held { litres, ice: false }.level();
        assert!((0.09..HIGH).contains(&full(4.0)));
        assert!((full(2.0) * 2.0 - full(4.0)).abs() < 1e-6);
        assert_eq!(full(0.0), 0.0);
    }

    #[test]
    fn it_stands_on_the_ground_and_hangs_clear_of_it_in_the_hand() {
        let low = |m: &ModelMeshData| high(m).into_iter().fold(f32::MAX, f32::min);
        assert!(low(&bucket_mesh(false)).abs() < 0.001);
        // The hand of someone of 1.70 m hangs some 0.70 m up.
        assert!(low(&bucket_mesh(true)) > -0.45);
    }

    #[test]
    fn its_water_is_seen_from_above() {
        let m = water_mesh(true);
        assert!(m.floats.chunks(10).all(|v| v[4] > 0.9));
    }
}
