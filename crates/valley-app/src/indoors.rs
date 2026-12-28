//! What people have carried under their roof, and the hoops hare skins dry in.
//!
//! It lies on the floor on either side of the beds: firewood in a stack with the dried food on top,
//! nuts in heaps, and skins in their hoops.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

use glam::{Mat4, Vec2, Vec3};
use valley_core::food::FoodKind;

use crate::camp::{Camps, Goods, Piece, Plot};
use crate::goods::{
    DRAW_M, DRY, DRY_SKIN, FIREWOOD_R, NUTS_M, PEELED, SKIN_EDGE, TIE, Thing, damp, draw_nut_heap,
    draw_stack, fish_stack, hash, lie, nut_heap_shape, pole, shade, stack,
};
use crate::ground::Ground;
use crate::snapshot::LiveSnapshot;

/// Half the length and half the width of a hoop.
const HOOP_M: Vec2 = Vec2::new(0.27, 0.19);
/// Nuts in one heap before another is begun.
const HEAP_KG: f32 = 10.0;

/// Everything that lies in one shelter.
#[derive(Debug, Default)]
pub struct Inside {
    pub wood_kg: i32,
    pub nuts_kg: f32,
    pub dried: Vec<Piece>,
    pub skins: usize,
    /// How wet the wood and the food are, those of the wettest.
    wet_wood: f32,
    wet_food: f32,
}

impl Inside {
    pub fn of(snap: &LiveSnapshot, midway: &BTreeMap<usize, Goods>, hut: usize) -> Self {
        let mut all = Self::default();
        for p in snap.persons.iter().filter(|p| p.roof == Some(hut)) {
            let goods = midway.get(&p.id).unwrap_or(&p.goods);
            all.wood_kg += goods.wood_inside;
            all.skins += goods.skins_inside;
            let nuts = goods.food_kg[FoodKind::Nuts.index()]
                + goods.food_kg[FoodKind::SweetAcorns.index()];
            all.nuts_kg += nuts * goods.food_inside;
            all.dried.extend(&goods.dried[goods.dried_outside()..]);
            if goods.wood_inside > 0 {
                all.wet_wood = all.wet_wood.max(goods.wet_wood);
            }
            if goods.food_inside > 0.0 {
                all.wet_food = all.wet_food.max(goods.wet_food);
            }
        }
        all
    }

    pub fn food_kg(&self) -> f32 {
        self.nuts_kg + self.dried.iter().map(|p| p.kg).sum::<f32>()
    }
}

pub fn draw_inside(
    camps: &Camps,
    snap: &LiveSnapshot,
    midway: &BTreeMap<usize, Goods>,
    ground: &mut Ground<'_>,
    eye: Vec3,
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    for hut in 0..snap.huts.len() {
        let Some(([wide, narrow], house)) = camps.free_floor(hut) else {
            continue;
        };
        let away = Vec2::new(eye.x, eye.z).distance(wide.mid);
        if away > DRAW_M {
            continue;
        }
        let all = Inside::of(snap, midway, hut);
        let mut seat = |side: &Plot, z: f32| lie(ground, side.at(0.0, z), side.way, 0.3);

        // The roof is low at the back of all but a house.
        let wood = seat(&wide, if house { -0.6 } else { -0.05 }) * Mat4::from_rotation_y(PI * 0.5);
        // A little room is left between it and the bed.
        let widest = ((wide.half.x * 0.85 / FIREWOOD_R) as usize).clamp(3, 14);
        draw_stack(wood, all.wood_kg, widest, hut, all.wet_wood, put);
        let top = stack(all.wood_kg, widest)
            .last()
            .map_or(0.0, |p| p.y + FIREWOOD_R);
        let sizes: Vec<f32> = all.dried.iter().map(Piece::size).collect();
        for (i, m) in fish_stack(&sizes).into_iter().enumerate() {
            let flesh = all.dried[i].flesh;
            let color = shade(DRY[flesh as usize], 0.80 + 0.38 * hash(hut * 53 + i, 67));
            let on = wood * Mat4::from_translation(Vec3::Y * top);
            put(flesh.thing(), on * m, damp(color, all.wet_food));
        }

        let heaps = (all.nuts_kg / HEAP_KG).ceil().min(3.0);
        let spots = [(&wide, 0.62), (&narrow, -0.45), (&wide, 0.95)];
        for (side, z) in spots.into_iter().take(heaps as usize) {
            let kg = all.nuts_kg / heaps;
            // Heaped higher where there is little room beside the beds.
            let thin = (side.half.x / nut_heap_shape(kg).0.x).min(1.0);
            let thick = 1.0 / thin.sqrt();
            let m = seat(side, z) * Mat4::from_scale(Vec3::new(thin, thick, thick));
            draw_nut_heap(m, kg, true, away < NUTS_M, all.wet_food, put);
        }

        for i in 0..all.skins {
            let pair = i / 2;
            let m = seat(&narrow, 0.02 + 0.42 * (pair % 2) as f32);
            let color = shade(DRY_SKIN, 0.90 + 0.18 * hash(hut * 71 + i, 104));
            draw_hoop(m, i % 2 == 1, pair / 2, 0.16, color, put);
        }
    }
}

/// A skin laced by its edge into a hoop of withy, with its inside out. It stands across `seat` and
/// leans on the other of its pair by `lean`, and those of later pairs on the ones before.
pub fn draw_hoop(
    seat: Mat4,
    second: bool,
    layer: usize,
    lean: f32,
    color: [f32; 3],
    put: &mut impl FnMut(Thing, Mat4, [f32; 3]),
) {
    let side = if second { 1.0 } else { -1.0 };
    let out = HOOP_M.x * lean.sin() + 0.012 + 0.022 * layer as f32;
    let m = seat
        * Mat4::from_translation(Vec3::X * side * out)
        * Mat4::from_rotation_z(side * lean)
        * Mat4::from_translation(Vec3::Y * HOOP_M.x)
        * Mat4::from_rotation_y(if second { PI } else { 0.0 })
        * Mat4::from_rotation_z(PI * 0.5);
    put(Thing::Skin, m, color);
    let on_hoop = |turn: f32| Vec3::new(turn.cos() * HOOP_M.x, 0.0, turn.sin() * HOOP_M.y);
    const PARTS: usize = 14;
    for i in 0..PARTS {
        let [a, b] = [i, i + 1].map(|k| on_hoop(k as f32 / PARTS as f32 * TAU));
        put(Thing::Pole, m * pole(a, b, 0.006), PEELED);
    }
    for &(x, z) in &SKIN_EDGE {
        for z in [z, -z] {
            let to = on_hoop((z / HOOP_M.y).atan2(x / HOOP_M.x));
            put(
                Thing::Pole,
                m * pole(Vec3::new(x, 0.0, z) * 0.97, to, 0.0018),
                TIE,
            );
        }
    }
}
