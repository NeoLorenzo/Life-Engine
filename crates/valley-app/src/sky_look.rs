//! How the weather looks: what of it the picture shows, and what cloud does to the light.

use valley_core::engine::ValleyState;
use valley_core::units::Minute;
use valley_core::weather::weather_of_hour;

use crate::season::{AtmosphereState, lerp, lerp3};

/// Lakes that can show ice, four to a vector. The shader knows this number too.
pub const LAKES: usize = 64;
/// Floats this takes in the uniforms: weather, snow, air, and the ice of every lake.
pub const SKY_FLOATS: usize = 12 + LAKES;
/// Seconds over which the picture follows a change, so that hours racing by do not flicker.
const EASES_S: f32 = 1.2;
/// Hours a shower can be seen on the ground.
const WET_HOURS: i64 = 6;

/// The weather over the valley, as drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyLook {
    /// Temperature in the valley bottom, in degrees, and wind in metres a second.
    pub air: f32,
    pub wind: f32,
    /// Share of the sky.
    pub cloud: f32,
    /// In mm of water an hour.
    pub rain: f32,
    pub snowfall: f32,
    /// How wet the ground is, from 0 to 1.
    pub wet: f32,
    /// Snow at the foot of the valley and on its highest ground, and the heights of those, in metres.
    pub snow_m: [f32; 2],
    pub heights_m: [f32; 2],
    /// Ice on each lake in mm, in the order of [`lake_ids`].
    pub ice_mm: [f32; LAKES],
}

/// Mesh body indices of the lakes whose ice is drawn, in the order of [`SkyLook::ice_mm`].
/// `mesh.body[t]` indexes `terrain.water.bodies` (the same order as `state.fish`), whereas
/// `Lake::body_id` holds `WaterBody::id`.
pub fn lake_ids(state: &ValleyState) -> Vec<i32> {
    let lakes = state.sky.lakes.iter().take(LAKES);
    lakes
        .map(|lake| {
            state
                .fish
                .iter()
                .position(|water| water.body_id == lake.body_id)
                .map_or(-1, |idx| idx as i32)
        })
        .collect()
}

impl SkyLook {
    pub fn of(state: &ValleyState) -> Self {
        let sky = &state.sky;
        let now = &sky.now;
        // Showers dry off the ground within hours, faster when it is warm.
        let dries = (0.12 + f64::from(now.air) / 100.0 * 0.02).clamp(0.08, 0.5);
        let hours = if state.config.weather { WET_HOURS } else { 0 };
        let wet = (0..hours).map(|ago| {
            let then = Minute(state.minute.0 - ago * 60);
            let past = weather_of_hour(&state.config, state.config.seed, then);
            let rain = f64::from(past.rain(past.air)) / 1e3;
            (rain * 2.0).min(1.0) * (1.0 - dries * ago as f64).max(0.0)
        });
        let mut ice_mm = [0.0; LAKES];
        for (ice, lake) in ice_mm.iter_mut().zip(&sky.lakes) {
            *ice = lake.ice_mm() as f32;
        }
        Self {
            air: now.air as f32 / 100.0,
            wind: now.wind as f32 / 100.0,
            cloud: now.cloud as f32 / 1e3,
            rain: now.rain(now.air) as f32 / 1e3,
            snowfall: now.snowfall(now.air) as f32 / 1e3,
            wet: wet.fold(0.0, f64::max) as f32,
            snow_m: sky.snow.map(|snow| snow.mm() as f32 / 1e3),
            heights_m: sky.heights.map(|cm| cm as f32 / 100.0),
            ice_mm,
        }
    }

    /// The weather in a word or two.
    pub fn words(&self) -> &'static str {
        match self {
            s if s.snowfall >= 1.0 => "Heavy snow",
            s if s.snowfall >= 0.1 && s.rain >= 0.1 => "Sleet",
            s if s.snowfall >= 0.1 => "Snow",
            s if s.rain >= 4.0 => "Heavy rain",
            s if s.rain >= 0.5 => "Rain",
            s if s.rain >= 0.1 => "Drizzle",
            s if s.wind >= 14.0 => "Stormy",
            s if s.cloud >= 0.8 => "Overcast",
            s if s.cloud >= 0.35 => "Some cloud",
            _ => "Clear",
        }
    }

    /// Metres of snow on open ground at a height, the same as in the shader.
    pub fn snow_at(&self, y: f32) -> f32 {
        let [foot, top] = self.heights_m;
        let up = ((y - foot) / (top - foot).max(1.0)).clamp(0.0, 1.0);
        lerp(self.snow_m[0], self.snow_m[1], up)
    }

    /// Snow lying in the valley bottom and the ice, for the line at the top of the window.
    pub fn on_the_ground(&self) -> Option<String> {
        let cm = (self.snow_m[0] * 100.0).round();
        let frozen = self.ice_mm.iter().filter(|&&mm| mm >= 1.0).count();
        match (cm >= 1.0, frozen > 0) {
            (true, true) => Some(format!("snow {cm:.0} cm, lakes frozen")),
            (true, false) => Some(format!("snow {cm:.0} cm")),
            (false, true) => Some("lakes frozen".to_string()),
            (false, false) => None,
        }
    }

    /// This, moved towards `to` by `dt` seconds of watching.
    pub fn eased(&self, to: &Self, dt: f32) -> Self {
        let t = 1.0 - (-dt / EASES_S).exp();
        let mix = |a: f32, b: f32| lerp(a, b, t);
        Self {
            air: mix(self.air, to.air),
            wind: mix(self.wind, to.wind),
            cloud: mix(self.cloud, to.cloud),
            rain: mix(self.rain, to.rain),
            snowfall: mix(self.snowfall, to.snowfall),
            wet: mix(self.wet, to.wet),
            snow_m: std::array::from_fn(|i| mix(self.snow_m[i], to.snow_m[i])),
            heights_m: to.heights_m,
            ice_mm: std::array::from_fn(|i| mix(self.ice_mm[i], to.ice_mm[i])),
        }
    }

    /// Cloud hides the sun, spreads its light and turns the sky grey.
    pub fn dim(&self, light: &mut AtmosphereState) {
        let day = light.sun.light;
        let murk = (self.rain / 5.0 + self.snowfall / 3.0).min(1.0);
        light.sun_intensity *= 1.0 - 0.95 * self.cloud.powf(1.6);
        let veil = self.cloud * self.cloud;
        let grey = lerp3([0.70, 0.73, 0.76], [0.46, 0.49, 0.53], murk);
        light.sky_color = lerp3(light.sky_color, grey, veil * day * 0.9);
        let spread = 1.0 + (0.16 - 0.40 * murk) * veil * day;
        let even = lerp3([0.62, 0.65, 0.68], [0.52, 0.55, 0.59], murk);
        light.ambient_sky = lerp3(light.ambient_sky, even, veil * day * 0.7).map(|c| c * spread);
        light.ambient_ground = light.ambient_ground.map(|c| c * spread);
    }

    /// How much light the air takes away in a metre, beyond what clear air does. Heavy rain leaves
    /// some 4 km of sight, snow of 1 mm an hour about 1 km.
    pub fn haze(&self) -> f32 {
        0.00012 * self.rain + 0.0009 * self.snowfall
    }

    /// For the shader, in the order of `SceneUniforms`.
    pub fn uniforms(&self) -> [f32; SKY_FLOATS] {
        let mut out = [0.0; SKY_FLOATS];
        let [low, high] = self.snow_m;
        let [foot, top] = self.heights_m;
        out[..10].copy_from_slice(&[
            self.cloud,
            self.rain,
            self.snowfall,
            self.wet,
            low,
            high,
            foot,
            top,
            self.air,
            self.wind,
        ]);
        out[12..].copy_from_slice(&self.ice_mm);
        out
    }

    /// Drops and flakes to draw round the eye.
    pub fn falling(&self) -> [u32; 2] {
        let of = |rate: f32, first: f32, more: f32, most: f32| {
            if rate < 0.03 {
                0
            } else {
                (first * (rate / 0.1).min(1.0) + more * rate).min(most) as u32
            }
        };
        [
            of(self.rain, 1_200.0, 1_300.0, 9_000.0),
            of(self.snowfall, 3_000.0, 9_000.0, 18_000.0),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::season::{SkyParams, atmosphere_at};

    fn fair() -> SkyLook {
        SkyLook {
            air: 15.0,
            wind: 4.0,
            cloud: 0.1,
            rain: 0.0,
            snowfall: 0.0,
            wet: 0.0,
            snow_m: [0.0; 2],
            heights_m: [20.0, 160.0],
            ice_mm: [0.0; LAKES],
        }
    }

    #[test]
    fn hours_that_race_by_change_the_picture_little_by_little() {
        let rain = SkyLook {
            cloud: 1.0,
            rain: 6.0,
            ..fair()
        };
        let mut shown = fair();
        // A wet hour and a dry one by turns, sixty times a second.
        let mut last = shown.cloud;
        for frame in 0..600 {
            let to = if frame % 2 == 0 { rain } else { fair() };
            shown = shown.eased(&to, 1.0 / 60.0);
            assert!((shown.cloud - last).abs() < 0.02);
            last = shown.cloud;
        }
        assert!((0.4..0.7).contains(&shown.cloud));
        for _ in 0..600 {
            shown = shown.eased(&rain, 1.0 / 60.0);
        }
        assert!((shown.rain - 6.0).abs() < 0.01);
    }

    #[test]
    fn cloud_takes_the_sun_away_and_the_night_stays_dark() {
        let sky = SkyParams {
            days_per_year: 90,
            arrival_day: 20,
        };
        let covered = SkyLook {
            cloud: 1.0,
            ..fair()
        };
        for (minute, day) in [(720.0, true), (0.0, false)] {
            let clear = atmosphere_at(sky, minute);
            let mut dull = clear;
            covered.dim(&mut dull);
            assert!(dull.sun_intensity < clear.sun_intensity * 0.1);
            let brighter = dull.sky_color[0] > clear.sky_color[0] + 0.02;
            assert_eq!(brighter, day, "{:?} {:?}", dull.sky_color, clear.sky_color);
        }
    }

    #[test]
    fn lake_ids_match_lake_triangles_in_the_mesh() {
        let cfg = valley_core::config::ValleyConfig {
            founders: 4,
            ..valley_core::config::ValleyConfig::default()
        }
        .sized(valley_core::units::Cm(280_000));
        let state = valley_core::engine::create_valley(cfg).expect("valley");
        let ids = lake_ids(&state);
        let mesh = &state.nav.mesh;
        assert!(!ids.is_empty(), "expected at least one lake");
        for &id in &ids {
            assert!(id >= 0, "lake body_id not found in state.fish");
            let has_tri = (0..mesh.triangles)
                .any(|t| mesh.area[t] == valley_core::mesh::LAKE_AREA && mesh.body[t] == id);
            assert!(has_tri, "mesh has no lake triangles for body index {id}");
        }
    }
}
