//! 52 deg N solar path, seasonal foliage palettes, grass tint, and sky lighting.
//!
//! Direct port of `archive/ts-browser-life19:src/valleyView/seasonLook.ts` plus
//! the sky and sun glow colours from `valleyScene.ts`.

use std::f32::consts::PI;

use glam::Vec3;
use valley_core::bracken::look_of;
use valley_core::calendar::arrival_day;
use valley_core::config::ValleyConfig;
use valley_core::places::CropClass;
use valley_core::units::{MINUTES_PER_DAY, Minute};

/// Mesolithic northern Europe latitude (North Sea plain / Star Carr).
pub const LATITUDE_DEG: f32 = 56.0;
/// Axial tilt of the Earth in degrees.
const TILT_DEG: f32 = 23.44;
const DEG_TO_RAD: f32 = PI / 180.0;

// Sky colours matching `valleyScene.ts`.
pub const NIGHT_SKY: [f32; 3] = rgb_u32(0x07_0a_12);
pub const DAY_SKY: [f32; 3] = rgb_u32(0x7f_a6_b8);
pub const WINTER_SKY: [f32; 3] = rgb_u32(0x9a_aa_b2);
pub const LOW_SUN_GLOW: [f32; 3] = rgb_u32(0xd9_9a_6a);

// Entity base colours matching `valleyScene.ts`.
pub const TRUNK_BROWN: [f32; 3] = rgb_u32(0x5a_3d_26);
pub const BIRCH_TRUNK: [f32; 3] = rgb_u32(0xd8_d2_c8);
pub const BERRY_RED: [f32; 3] = rgb_u32(0xc8_24_3f);
pub const NUT_BROWN: [f32; 3] = rgb_u32(0x9a_6a_35);
pub const ROCK_GREY: [f32; 3] = rgb_u32(0x8c_87_7c);
pub const HUT_LOG: [f32; 3] = rgb_u32(0x74_52_34);
pub const FIREWOOD_BROWN: [f32; 3] = rgb_u32(0x78_56_36);
pub const EMBER_DARK: [f32; 3] = rgb_u32(0x32_2c_29);
pub const EMBER_GLOW: [f32; 3] = rgb_u32(0xe0_58_1c);
pub const FLAME_ORANGE: [f32; 3] = rgb_u32(0xff_96_36);
pub const SKIN_TONE: [f32; 3] = rgb_u32(0xc7_9a_74);
pub const HAIR_DARK: [f32; 3] = rgb_u32(0x3a_2c_22);

/// One colour for each group: clothes, camp rings, map dots, charts and names in the events list.
///
/// Bright enough to read as text on the dark panels, and ordered so that the groups alive at the
/// same time, whose numbers lie close together, look as different as they can. It repeats after 24.
pub const GROUP_PALETTE: [[u8; 3]; 24] = [
    [251, 144, 106], // terracotta
    [215, 121, 186], // raspberry
    [63, 225, 191],  // mint
    [88, 139, 224],  // cobalt
    [140, 123, 218], // violet
    [186, 120, 109], // brick
    [185, 209, 98],  // lime
    [190, 189, 250], // lilac
    [22, 165, 110],  // fern
    [80, 150, 182],  // slate
    [232, 187, 135], // sand
    [252, 137, 157], // rose
    [197, 119, 15],  // rust
    [19, 220, 246],  // cyan
    [236, 165, 252], // orchid
    [121, 154, 45],  // moss
    [160, 124, 176], // plum
    [157, 212, 167], // sage
    [137, 207, 241], // ice
    [152, 141, 78],  // khaki
    [241, 174, 199], // blossom
    [212, 172, 50],  // ochre
    [64, 190, 253],  // sky
    [4, 161, 155],   // teal
];

pub const UNGROUPED_COLOR: [f32; 3] = [0.46, 0.44, 0.40];

#[inline]
pub const fn rgb_u32(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
    ]
}

#[inline]
pub fn group_rgb_u8(group_id: Option<usize>) -> [u8; 3] {
    match group_id {
        Some(id) => GROUP_PALETTE[id % GROUP_PALETTE.len()],
        None => [118, 112, 102],
    }
}

#[inline]
pub fn group_rgb_f32(group_id: Option<usize>) -> [f32; 3] {
    match group_id {
        Some(id) => {
            let [r, g, b] = GROUP_PALETTE[id % GROUP_PALETTE.len()];
            [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
        }
        None => UNGROUPED_COLOR,
    }
}

#[inline]
pub const fn season_name(season: u8) -> &'static str {
    match season {
        0 => "Spring",
        1 => "Summer",
        2 => "Autumn",
        _ => "Winter",
    }
}

#[inline]
pub const fn crop_name(crop: CropClass) -> &'static str {
    match crop {
        CropClass::Poor => "Poor",
        CropClass::Normal => "Normal",
        CropClass::Good => "Good",
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SkyParams {
    pub days_per_year: i32,
    pub arrival_day: i64,
}

impl SkyParams {
    pub fn from_config(config: &ValleyConfig) -> Self {
        Self {
            days_per_year: config.days_per_year.max(1),
            arrival_day: arrival_day(config),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunState {
    /// Unit direction components pointing from ground toward sun.
    pub east: f32,
    pub north: f32,
    pub up: f32,
    /// Smooth daylight weight: 0 at night, 1 in full daylight (easing near +/- 4 deg).
    pub light: f32,
    /// 1 at the summer solstice, 0 at the winter solstice.
    pub summer: f32,
    /// Warm glow near sunrise/sunset.
    pub low_sun: f32,
}

impl SunState {
    /// Sun direction in valley 3D right-handed Y-up space (`+X = East`, `+Y = Up`, `-Z = North`).
    #[inline]
    pub fn direction_world(self) -> Vec3 {
        Vec3::new(self.east, self.up, -self.north).normalize_or(Vec3::Y)
    }
}

#[inline]
fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}

/// Place in the year in `[0, 1)`, counted from spring equinox (1/4 summer, 1/2 autumn, 3/4 winter).
pub fn year_fraction(sky: SkyParams, minute: f64) -> f32 {
    let dpy = sky.days_per_year.max(1) as f64;
    let days = minute / (MINUTES_PER_DAY as f64) + (sky.arrival_day as f64);
    (days.rem_euclid(dpy) / dpy) as f32
}

/// Solar position at `minute` at `LATITUDE_DEG`, the latitude the engine takes day length from.
pub fn sun_at(sky: SkyParams, minute: f64) -> SunState {
    let fraction = year_fraction(sky, minute);
    let declination = TILT_DEG * DEG_TO_RAD * (2.0 * PI * fraction).sin();
    let latitude = LATITUDE_DEG * DEG_TO_RAD;
    let hour = (minute / 60.0).rem_euclid(24.0) as f32;
    let hour_angle = (hour - 12.0) / 12.0 * PI;
    let (sin_lat, cos_lat) = latitude.sin_cos();
    let (sin_dec, cos_dec) = declination.sin_cos();
    let (sin_h, cos_h) = hour_angle.sin_cos();
    let up = sin_lat * sin_dec + cos_lat * cos_dec * cos_h;
    let east = -cos_dec * sin_h;
    let north = cos_lat * sin_dec - sin_lat * cos_dec * cos_h;
    let summer = 0.5 * ((2.0 * PI * fraction).sin() + 1.0);
    let light = smoothstep(-0.07, 0.07, up);
    // Warm glow peaks right as the sun crosses the horizon.
    let low_sun = (1.0 - smoothstep(0.02, 0.34, up.abs())) * smoothstep(-0.18, 0.02, up);
    SunState {
        east,
        north,
        up,
        light,
        summer,
        low_sun,
    }
}

/// Hours of daylight on a day at `fraction` of the year.
#[cfg(test)]
fn day_length_hours(fraction: f32) -> f32 {
    let declination = TILT_DEG * DEG_TO_RAD * (2.0 * PI * fraction).sin();
    let cos_half = (-(LATITUDE_DEG * DEG_TO_RAD).tan() * declination.tan()).clamp(-1.0, 1.0);
    24.0 * cos_half.acos() / PI
}

#[derive(Debug, Clone, Copy)]
pub struct LeafPalette {
    pub fresh: [f32; 3],
    pub summer: [f32; 3],
    pub turning: [f32; 3],
    pub brown: [f32; 3],
    pub bare: [f32; 3],
    pub bare_scale: f32,
}

pub const BILBERRY: LeafPalette = LeafPalette {
    fresh: rgb_u32(0x5f_9a_45),
    summer: rgb_u32(0x4b_6e_36),
    turning: rgb_u32(0xa8_40_2e),
    brown: rgb_u32(0x7a_4a_30),
    bare: rgb_u32(0x55_60_3e),
    bare_scale: 0.70,
};

pub const HAZEL: LeafPalette = LeafPalette {
    fresh: rgb_u32(0x86_b8_4d),
    summer: rgb_u32(0x4c_8a_35),
    turning: rgb_u32(0xc9_a8_3a),
    brown: rgb_u32(0x9a_6a_2e),
    bare: rgb_u32(0x6b_5a_48),
    bare_scale: 0.45,
};

pub const BIRCH: LeafPalette = LeafPalette {
    fresh: rgb_u32(0x8c_bf_55),
    summer: rgb_u32(0x4f_8a_3a),
    turning: rgb_u32(0xb8_98_40),
    brown: rgb_u32(0x9a_7a_40),
    bare: rgb_u32(0x6a_5e_56),
    bare_scale: 0.45,
};

#[derive(Debug, Clone, Copy)]
enum LeafStage {
    Fresh,
    Summer,
    Turning,
    Brown,
    Bare,
}

impl LeafPalette {
    fn stage(self, s: LeafStage) -> [f32; 3] {
        match s {
            LeafStage::Fresh => self.fresh,
            LeafStage::Summer => self.summer,
            LeafStage::Turning => self.turning,
            LeafStage::Brown => self.brown,
            LeafStage::Bare => self.bare,
        }
    }
}

const LEAF_YEAR: [(f32, LeafStage, f32); 8] = [
    (0.04, LeafStage::Bare, 0.0),
    (0.10, LeafStage::Fresh, 0.6),
    (0.16, LeafStage::Fresh, 1.0),
    (0.27, LeafStage::Summer, 1.0),
    (0.46, LeafStage::Summer, 1.0),
    (0.56, LeafStage::Turning, 1.0),
    (0.64, LeafStage::Brown, 0.55),
    (0.72, LeafStage::Bare, 0.0),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoliageState {
    pub color: [f32; 3],
    pub cover: f32,
    pub scale: f32,
}

/// Deciduous foliage colour and crown scale at `fraction` of the year.
pub fn foliage_at(palette: LeafPalette, fraction: f32) -> FoliageState {
    let f = fraction.rem_euclid(1.0);
    let next = LEAF_YEAR.iter().position(|(at, _, _)| *at > f).unwrap_or(0);
    let prev = (next + LEAF_YEAR.len() - 1) % LEAF_YEAR.len();
    let (from_at, from_stage, from_cover) = LEAF_YEAR[prev];
    let (to_at, to_stage, to_cover) = LEAF_YEAR[next];
    let raw_span = (to_at - from_at).rem_euclid(1.0);
    let span = if raw_span == 0.0 { 1.0 } else { raw_span };
    let t = smoothstep(0.0, 1.0, (f - from_at).rem_euclid(1.0) / span);
    let color = lerp3(palette.stage(from_stage), palette.stage(to_stage), t);
    let cover = lerp(from_cover, to_cover, t);
    let scale = palette.bare_scale + (1.0 - palette.bare_scale) * cover;
    FoliageState {
        color,
        cover,
        scale,
    }
}

/// What the shader needs to know of bracken: its colour, then how far its fronds have grown, from 0
/// to 1, and once they are dead 1 and how far they have fallen, up to 2.
pub fn bracken_at(config: &ValleyConfig, minute: i64) -> [f32; 4] {
    const YOUNG: [f32; 3] = rgb_u32(0x86_b0_48);
    const GREEN: [f32; 3] = rgb_u32(0x55_80_34);
    const TURNED: [f32; 3] = rgb_u32(0x8c_5a_2c);
    const OLD: [f32; 3] = rgb_u32(0x70_4c_30);
    let (grown, brown) = look_of(config, Minute(minute));
    let (grown, brown) = (grown.0 as f32 / 1_000.0, brown.0 as f32);
    let green = lerp3(YOUNG, GREEN, smoothstep(0.2, 1.0, grown));
    // The first ones turn before the frosts, and all lie flat by the middle of winter.
    let turned = lerp3(green, TURNED, smoothstep(-60.0, 10.0, brown));
    let fallen = smoothstep(10.0, 110.0, brown);
    let [r, g, b] = lerp3(turned, OLD, smoothstep(40.0, 300.0, brown));
    [r, g, b, grown + fallen]
}

/// RGB multiplier for grass across the year (fresh spring flush, muted autumn/winter).
pub fn grass_tint(fraction: f32) -> [f32; 3] {
    let leaf = foliage_at(HAZEL, fraction).cover;
    let f = fraction.rem_euclid(1.0);
    let flush = smoothstep(0.04, 0.14, f) * (1.0 - smoothstep(0.20, 0.32, f));
    let dull = 1.0 - leaf;
    [
        1.0 - 0.06 * flush + 0.06 * dull,
        1.0 + 0.10 * flush - 0.12 * dull,
        1.0 - 0.08 * flush - 0.12 * dull,
    ]
}

/// Blended lighting state for the 3D scene at `minute`.
#[derive(Debug, Clone, Copy)]
pub struct AtmosphereState {
    pub sun: SunState,
    pub sky_color: [f32; 3],
    pub sun_color: [f32; 3],
    pub ambient_sky: [f32; 3],
    pub ambient_ground: [f32; 3],
    pub sun_intensity: f32,
    pub grass_tint: [f32; 3],
    pub bilberry: FoliageState,
    pub hazel: FoliageState,
    pub birch: FoliageState,
}

pub fn atmosphere_at(sky: SkyParams, minute: f64) -> AtmosphereState {
    let fraction = year_fraction(sky, minute);
    let sun = sun_at(sky, minute);
    let day_sky = lerp3(WINTER_SKY, DAY_SKY, sun.summer);
    let base_sky = lerp3(NIGHT_SKY, day_sky, sun.light);
    let sky_color = lerp3(base_sky, LOW_SUN_GLOW, sun.low_sun * 0.58);

    // Sun colour warms near horizon, crisp pale gold at high noon.
    let noon_sun = lerp3([0.96, 0.93, 0.88], [1.0, 0.96, 0.88], sun.summer);
    let sun_color = lerp3(noon_sun, [1.0, 0.62, 0.34], sun.low_sun * 0.85);
    let sun_intensity = 0.06 + 1.50 * sun.light * (0.45 + 0.55 * sun.up.clamp(0.0, 1.0));

    let ambient_sky = lerp3(
        [0.12, 0.16, 0.26],
        lerp3([0.52, 0.56, 0.64], [0.58, 0.66, 0.74], sun.summer),
        sun.light,
    );
    let ambient_ground = lerp3(
        [0.06, 0.07, 0.09],
        lerp3([0.28, 0.25, 0.21], [0.34, 0.32, 0.25], sun.summer),
        sun.light,
    );

    AtmosphereState {
        sun,
        sky_color,
        sun_color,
        ambient_sky,
        ambient_ground,
        sun_intensity,
        grass_tint: grass_tint(fraction),
        bilberry: foliage_at(BILBERRY, fraction),
        hazel: foliage_at(HAZEL, fraction),
        birch: foliage_at(BIRCH, fraction),
    }
}

/// Deterministic pseudo-random float in `[0, 1)` keyed by integer (never touches sim RNG).
#[inline]
pub fn visual_hash01(value: u32) -> f32 {
    let mut w = (value ^ (value >> 16)).wrapping_mul(0x045d_9f3b);
    w = (w ^ (w >> 16)).wrapping_mul(0x045d_9f3b);
    w ^= w >> 16;
    (w as f32) / (u32::MAX as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use valley_core::calendar::run_day_of;

    #[test]
    fn the_sun_drawn_rises_and_sets_when_the_engine_says() {
        use valley_core::calendar::{dawn_minute, dusk_minute};
        use valley_core::units::Minute;
        let config = ValleyConfig::default();
        let sky = SkyParams::from_config(&config);
        for day in 0..i64::from(config.days_per_year) {
            let at = Minute(day * MINUTES_PER_DAY);
            let engine = (dusk_minute(&config, at) - dawn_minute(&config, at)) as f32 / 60.0;
            let drawn = day_length_hours(year_fraction(sky, at.0 as f64));
            assert!((engine - drawn).abs() < 0.1, "day {day}: {engine} {drawn}");
        }
        assert!((17.0..17.6).contains(&day_length_hours(0.25)));
        assert!((6.4..7.0).contains(&day_length_hours(0.75)));
    }

    #[test]
    fn bracken_is_green_in_summer_brown_in_late_autumn_flat_in_winter_and_new_in_spring() {
        let config = ValleyConfig::default();
        let days = f64::from(config.days_per_year);
        let at = |share: f64| {
            let day = run_day_of(&config, 1, (share * days) as i64);
            bracken_at(&config, day * MINUTES_PER_DAY)
        };
        let is_green = |c: [f32; 4]| c[1] > c[0];
        let (may, august, november, february) = (at(0.15), at(0.40), at(0.66), at(0.90));
        assert!(is_green(may) && may[3] > 0.05 && may[3] < 0.5, "{may:?}");
        assert!(is_green(august) && august[3] == 1.0, "{august:?}");
        assert!(!is_green(november) && november[3] < 1.3, "{november:?}");
        assert!(!is_green(february) && february[3] == 2.0, "{february:?}");
        assert_eq!(
            at(0.02)[3],
            2.0,
            "last year's still lies there at the equinox"
        );
    }

    #[test]
    fn equinox_sun_peaks_in_south_at_noon_and_drops_at_night() {
        let sky = SkyParams {
            days_per_year: 90,
            arrival_day: 0,
        };
        let noon = sun_at(sky, 12.0 * 60.0);
        assert!(noon.up > 0.5 && noon.up < 0.6, "56N equinox noon alt=34deg");
        assert!(noon.north < 0.0, "sun must sit south of zenith");
        assert!(noon.light > 0.99);

        let midnight = sun_at(sky, 0.0);
        assert!(midnight.up < -0.5);
        assert!(midnight.light < 0.01);
    }

    #[test]
    fn every_group_colour_reads_on_the_dark_panels_and_differs_from_the_others() {
        let brightness = |c: [u8; 3]| {
            let [r, g, b] = c.map(|v| (f32::from(v) / 255.0).powf(2.2));
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let panel = brightness([33, 39, 49]);
        for (i, &a) in GROUP_PALETTE.iter().enumerate() {
            let contrast = (brightness(a) + 0.05) / (panel + 0.05);
            assert!(contrast > 4.0, "{a:?}: {contrast}");
            for &b in &GROUP_PALETTE[i + 1..] {
                let apart: i32 = (0..3)
                    .map(|k| (i32::from(a[k]) - i32::from(b[k])).abs())
                    .sum();
                assert!(apart > 50, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn rendered_videos_give_every_group_the_same_colour() {
        assert_eq!(GROUP_PALETTE, valley_video::renderer::GROUP_PALETTE);
    }

    #[test]
    fn deciduous_foliage_is_bare_in_winter_and_full_in_summer() {
        let summer = foliage_at(HAZEL, 0.35);
        let winter = foliage_at(HAZEL, 0.85);
        assert!((summer.cover - 1.0).abs() < 0.001);
        assert!((summer.scale - 1.0).abs() < 0.001);
        assert!(winter.cover < 0.01);
        assert!((winter.scale - HAZEL.bare_scale).abs() < 0.01);
    }
}
