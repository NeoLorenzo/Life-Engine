//! Run configuration parameters for launching or restarting a valley simulation.

use valley_core::config::ValleyConfig;
use valley_core::units::Cm;

pub const DEFAULT_SEED: u32 = 20_260_813;
pub const DEFAULT_DAYS_PER_YEAR: i32 = 90;
pub const DEFAULT_WORLD_KM: u32 = 7;
pub const DEFAULT_FOUNDERS: i32 = 40;
pub const DEFAULT_SCATTERED: bool = true;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunSettings {
    pub seed: u32,
    pub days_per_year: i32,
    pub world_km: u32,
    pub founders: i32,
    pub scattered: bool,
}

impl Default for RunSettings {
    fn default() -> Self {
        Self {
            seed: DEFAULT_SEED,
            days_per_year: DEFAULT_DAYS_PER_YEAR,
            world_km: DEFAULT_WORLD_KM,
            founders: DEFAULT_FOUNDERS,
            scattered: DEFAULT_SCATTERED,
        }
    }
}

impl RunSettings {
    pub fn clamped(mut self) -> Self {
        self.days_per_year = self.days_per_year.clamp(8, 365);
        self.world_km = self.world_km.clamp(1, 10);
        self.founders = self.founders.clamp(1, 100);
        self
    }

    pub fn to_valley_config(self) -> Result<ValleyConfig, String> {
        let s = self.clamped();
        let size_cm = s
            .world_km
            .checked_mul(100_000)
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| "world_km overflows coordinate range".to_string())?;
        let cfg = ValleyConfig {
            seed: s.seed,
            days_per_year: s.days_per_year,
            founders: s.founders,
            scattered: s.scattered,
            ..ValleyConfig::default()
        }
        .sized(Cm(size_cm));
        cfg.validate().map_err(|errs| errs.join("; "))?;
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_settings_produce_valid_valley_config() {
        let cfg = RunSettings::default().to_valley_config().expect("valid");
        assert_eq!(cfg.seed, 20_260_813);
        assert_eq!(cfg.days_per_year, 90);
        assert_eq!(cfg.founders, 40);
        assert_eq!(cfg.valley_size_cm, Cm(700_000));
        assert!(cfg.scattered);
    }

    #[test]
    fn small_world_clamps_start_area() {
        let cfg = RunSettings {
            world_km: 1,
            founders: 6,
            days_per_year: 8,
            ..RunSettings::default()
        }
        .to_valley_config()
        .expect("valid");
        assert!(cfg.start_area_cm <= cfg.valley_size_cm);
        assert_eq!(cfg.valley_size_cm, Cm(100_000));
    }
}
