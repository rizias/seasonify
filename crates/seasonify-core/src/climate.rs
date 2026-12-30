use crate::config::{
    AppPreferences, ClimateMode, EditablePreset, HolidayPolicy, PrecipitationMode, SolarRhythmMode,
    StyleSource, WeatherStyle,
};
use crate::packs::SeasonId;

#[derive(Debug, Clone)]
pub struct ClimateField {
    pub effective_season: SeasonId,
    pub year_phase: f32,
    pub kaleidoscope_progress_pct: u8,
    pub is_sandbox: bool,
    pub in_handover: bool,
    pub temperature_c: f32,
    pub wind_vx_dip_s: f32,
    pub solar_is_night: bool,
    pub holiday_active: bool,
    pub moisture_gain_rate: f32,
}

#[derive(Debug, Clone)]
pub struct ClimateDirector {
    year_phase: f32,
    last_mode: ClimateMode,
    last_season: SeasonId,
    handover_timer: f32,
    clock_sec: f32,
}

impl Default for ClimateDirector {
    fn default() -> Self {
        Self::new()
    }
}

impl ClimateDirector {
    pub fn new() -> Self {
        Self {
            year_phase: 0.08,
            last_mode: ClimateMode::LiveWeather,
            last_season: SeasonId::Winter,
            handover_timer: 0.0,
            clock_sec: 0.0,
        }
    }

    pub fn year_phase(&self) -> f32 {
        self.year_phase
    }

    pub fn is_new_year_calendar_window(day_of_year: u16) -> bool {
        !(15..354).contains(&day_of_year)
    }

    pub fn resolve_holiday_active(policy: HolidayPolicy, day_of_year: u16) -> bool {
        match policy {
            HolidayPolicy::AlwaysOn => true,
            HolidayPolicy::Off => false,
            HolidayPolicy::AutoNewYear => Self::is_new_year_calendar_window(day_of_year),
        }
    }

    pub fn resolve_solar_night(mode: SolarRhythmMode, hour_of_day: u8) -> bool {
        match mode {
            SolarRhythmMode::AlwaysDay => false,
            SolarRhythmMode::AlwaysEvening => true,
            SolarRhythmMode::AutoSolar => !(6..21).contains(&hour_of_day),
        }
    }

    pub fn season_from_year_phase(phase: f32) -> SeasonId {
        let p = phase.rem_euclid(1.0);
        if p < 0.25 {
            SeasonId::Winter
        } else if p < 0.50 {
            SeasonId::Spring
        } else if p < 0.75 {
            SeasonId::Summer
        } else {
            SeasonId::Autumn
        }
    }

    fn season_from_legacy_precip(
        precip: PrecipitationMode,
        day_of_year: u16,
        south_hemi: bool,
    ) -> SeasonId {
        match precip {
            PrecipitationMode::Snow => SeasonId::Winter,
            PrecipitationMode::Rain => SeasonId::Summer,
            PrecipitationMode::Leaves => SeasonId::Autumn,
            PrecipitationMode::Auto | PrecipitationMode::Off => {
                let mut phase = (f32::from(day_of_year.saturating_sub(1)) / 365.0).rem_euclid(1.0);
                phase = (phase + 0.082).rem_euclid(1.0);
                if south_hemi {
                    phase = (phase + 0.5).rem_euclid(1.0);
                }
                Self::season_from_year_phase(phase)
            }
        }
    }

    fn resolve_effective_season(
        &mut self,
        dt: f32,
        scene: &EditablePreset,
        day_of_year: u16,
        south_hemi: bool,
    ) -> SeasonId {
        match scene.climate_mode {
            ClimateMode::Fixed { season } => {
                self.year_phase = match season {
                    SeasonId::Winter => 0.12,
                    SeasonId::Spring => 0.37,
                    SeasonId::Summer => 0.62,
                    SeasonId::Autumn => 0.87,
                };
                season
            }
            ClimateMode::Kaleidoscope { cycle_minutes } => {
                let cycle_sec = (f32::from(cycle_minutes.max(5)) * 60.0).max(300.0);
                self.year_phase = (self.year_phase + dt / cycle_sec).rem_euclid(1.0);
                Self::season_from_year_phase(self.year_phase)
            }
            ClimateMode::Sandbox => match scene.precipitation {
                PrecipitationMode::Leaves => SeasonId::Autumn,
                PrecipitationMode::Rain => SeasonId::Summer,
                _ => SeasonId::Winter,
            },
            ClimateMode::LiveWeather => {
                let effective_precip = if scene
                    .composition
                    .as_ref()
                    .is_some_and(|c| c.style_source == StyleSource::Live)
                {
                    PrecipitationMode::Auto
                } else {
                    scene.precipitation
                };
                Self::season_from_legacy_precip(effective_precip, day_of_year, south_hemi)
            }
        }
    }

    fn compute_temperature_and_wind(&self, season: SeasonId, scene: &EditablePreset) -> (f32, f32) {
        let temperature_c = match (season, scene.weather_style) {
            (SeasonId::Winter, WeatherStyle::Blizzard) => -12.0,
            (SeasonId::Winter, WeatherStyle::Thaw) => 1.5,
            (SeasonId::Winter, WeatherStyle::Calm) => -4.5,
            (SeasonId::Spring, _) => 13.0,
            (SeasonId::Summer, _) => 23.0,
            (SeasonId::Autumn, WeatherStyle::Blizzard) => 3.0,
            (SeasonId::Autumn, _) => 9.5,
        };
        let base_wind = match scene.weather_style {
            WeatherStyle::Blizzard if scene.layers.blizzard_wind => 145.0,
            WeatherStyle::Thaw => 22.0,
            _ => 34.0,
        };
        let gust = (self.clock_sec * 0.45).sin() * 18.0;
        (temperature_c, base_wind + gust)
    }

    pub fn step(
        &mut self,
        dt_sec: f32,
        scene: &EditablePreset,
        prefs: &AppPreferences,
        day_of_year: u16,
        hour_of_day: u8,
    ) -> ClimateField {
        let dt = dt_sec.clamp(0.0, 0.05);
        self.clock_sec += dt;

        let south_hemi = prefs
            .weather
            .pinned_coords_deg()
            .is_some_and(|(lat, _)| lat < -10.0);

        let is_sandbox = matches!(scene.climate_mode, ClimateMode::Sandbox);
        let prev_was_sandbox = matches!(self.last_mode, ClimateMode::Sandbox);
        let effective_season = self.resolve_effective_season(dt, scene, day_of_year, south_hemi);

        if effective_season != self.last_season || (prev_was_sandbox && !is_sandbox) {
            self.handover_timer = 2.4;
        }
        self.last_mode = scene.climate_mode;
        self.last_season = effective_season;
        self.handover_timer = (self.handover_timer - dt).max(0.0);

        let solar_is_night = Self::resolve_solar_night(scene.solar_rhythm, hour_of_day);
        let holiday_active = Self::resolve_holiday_active(scene.holiday_policy, day_of_year);
        let (temperature_c, wind_vx_dip_s) =
            self.compute_temperature_and_wind(effective_season, scene);

        let moisture_gain_rate = if scene.precipitation == PrecipitationMode::Rain
            || matches!(effective_season, SeasonId::Spring | SeasonId::Summer)
        {
            0.12
        } else {
            0.0
        };

        ClimateField {
            effective_season,
            year_phase: self.year_phase,
            kaleidoscope_progress_pct: ((self.year_phase * 100.0).round() as u8).min(100),
            is_sandbox,
            in_handover: self.handover_timer > 0.0,
            temperature_c,
            wind_vx_dip_s,
            solar_is_night,
            holiday_active,
            moisture_gain_rate,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PresetDefinition;
    use crate::geometry::{DesktopRectPx, DisplayKey, Dpi, MonitorInstanceId, MonitorState};

    fn test_mon() -> MonitorState {
        MonitorState {
            id: MonitorInstanceId(1),
            display_key: DisplayKey("M1".into()),
            friendly_name: "Monitor 1".into(),
            bounds: DesktopRectPx::new(0, 0, 1920, 1080),
            work_area: DesktopRectPx::new(0, 0, 1920, 1040),
            taskbar_rect: Some(DesktopRectPx::new(0, 1040, 1920, 1080)),
            dpi: Dpi { x: 96, y: 96 },
        }
    }

    #[test]
    fn kaleidoscope_advances_through_all_four_seasons_and_triggers_handover() {
        let mut dir = ClimateDirector::new();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.climate_mode = ClimateMode::Kaleidoscope { cycle_minutes: 5 };
        let prefs = AppPreferences::default();

        let mut seen = std::collections::HashSet::new();
        let mut saw_handover = false;
        for _ in 0..6200 {
            let f = dir.step(0.05, &scene, &prefs, 10, 12);
            seen.insert(f.effective_season);
            if f.in_handover {
                saw_handover = true;
            }
        }
        assert_eq!(seen.len(), 4, "Kaleidoscope must visit all 4 seasons");
        assert!(saw_handover, "Season transitions must trigger Handover");
    }

    #[test]
    fn exiting_sandbox_to_same_season_always_runs_handover_bug14() {
        let mut dir = ClimateDirector::new();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.climate_mode = ClimateMode::Sandbox;
        let prefs = AppPreferences::default();

        let f1 = dir.step(0.016, &scene, &prefs, 45, 14);
        assert!(f1.is_sandbox);
        assert_eq!(f1.effective_season, SeasonId::Winter);

        scene.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Winter,
        };
        let f2 = dir.step(0.016, &scene, &prefs, 45, 14);
        assert!(!f2.is_sandbox);
        assert!(
            f2.in_handover,
            "Exiting Sandbox into same season must enter Handover!"
        );
    }

    #[test]
    fn holiday_policy_blocks_garlands_outside_new_year_and_lightning_respects_toggle() {
        assert!(!ClimateDirector::resolve_holiday_active(
            HolidayPolicy::AutoNewYear,
            180
        ));
        assert!(ClimateDirector::resolve_holiday_active(
            HolidayPolicy::AutoNewYear,
            360
        ));
        assert!(ClimateDirector::resolve_holiday_active(
            HolidayPolicy::AutoNewYear,
            5
        ));
        assert!(!ClimateDirector::resolve_holiday_active(
            HolidayPolicy::Off,
            360
        ));

        let mut world = crate::SimulationWorld::new(1);
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Summer,
        };
        scene.layers.storm_cloud = true;
        scene.layers.soft_lightning = false;
        scene.holiday_policy = HolidayPolicy::AlwaysOn;
        world.set_wall_clock(180, 14);
        let obs = crate::DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![test_mon()],
            windows_front_to_back: Vec::new(),
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut saw_cloud = false;
        for tick_index in 0..800 {
            let frames = world.step(
                crate::FixedTick {
                    tick_index,
                    dt_sec: 0.05,
                },
                &crate::SimInput {
                    observation: &obs,
                    preferences: &prefs,
                    active_scene: &scene,
                },
            );
            for layer in &frames[0].atmosphere {
                if let crate::AtmosphereVisual::StormCloud(c) = layer {
                    saw_cloud = true;
                    assert_eq!(
                        c.lightning_alpha, 0.0,
                        "Lightning toggle OFF must keep alpha 0"
                    );
                }
            }
        }
        assert!(saw_cloud);
    }
}
