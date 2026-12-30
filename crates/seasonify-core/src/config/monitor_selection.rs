use super::*;

impl PresetDefinition {
    pub fn snow_only() -> Self {
        Self {
            id: "builtin-snow-only".to_string(),
            built_in: true,
            spec: EditablePreset {
                name: "Just Snow".to_string(),
                theme: RenderThemeId::CompactCozy,
                precipitation: PrecipitationMode::Snow,
                weather_style: WeatherStyle::Calm,
                climate_mode: ClimateMode::Fixed {
                    season: SeasonId::Winter,
                },
                solar_rhythm: SolarRhythmMode::AutoSolar,
                holiday_policy: HolidayPolicy::Off,
                intensity_pct: 58,
                particle_density_pct: default_density(),
                entity_counts: BTreeMap::new(),
                pack_toggles: BTreeMap::new(),
                drift_height_px: 9,
                bird_count: 0,
                creature_scale_pct: 100,
                creature_liveliness_pct: 65,
                pinned_out_of_season: Vec::new(),
                enabled_creatures: Vec::new(),
                category_selections: BTreeMap::new(),
                category_caps: BTreeMap::new(),
                layers: SceneLayers {
                    window_accumulation: true,
                    taskbar_accumulation: true,
                    slab_sliding: true,
                    icicles_and_shards: false,
                    titmouse_at_cursor: false,
                    taskbar_cleaner: false,
                    holiday_garlands: false,
                    snowman_builder: false,
                    icicle_drips: false,
                    blizzard_wind: false,
                    spruce_tree: false,
                    cursor_snow_brush: true,
                    corner_frost: false,
                    storm_cloud: false,
                    soft_lightning: false,
                    post_rain_rainbow: false,
                    flora_growth: false,
                    seed_dispersal: false,
                    cursor_wind_wake: true,
                    micro_events: false,
                },
                composition: Some(SceneComposition {
                    content: ContentSelection::Mix { packs: Vec::new() },
                    weather_source: WeatherSource::BuiltIn,
                    style_source: StyleSource::Manual,
                    auto_percher_total: 0,
                    ambient_cadence: AmbientCadence::Always,
                    inactive_frost: InactiveFrostConfig::default(),
                    include_builtin_decor: false,
                }),
            },
        }
    }

    pub fn cozy_winter() -> Self {
        Self {
            id: "builtin-cozy-winter".to_string(),
            built_in: true,
            spec: EditablePreset {
                name: "Cozy Winter".to_string(),
                theme: RenderThemeId::CompactCozy,
                precipitation: PrecipitationMode::Auto,
                weather_style: WeatherStyle::Calm,
                climate_mode: ClimateMode::LiveWeather,
                solar_rhythm: SolarRhythmMode::AutoSolar,
                holiday_policy: HolidayPolicy::AutoNewYear,
                intensity_pct: 58,
                particle_density_pct: default_density(),
                entity_counts: BTreeMap::new(),
                pack_toggles: BTreeMap::new(),
                drift_height_px: 9,
                bird_count: 5,
                creature_scale_pct: 100,
                creature_liveliness_pct: 65,
                pinned_out_of_season: Vec::new(),
                enabled_creatures: Vec::new(),
                category_selections: BTreeMap::new(),
                category_caps: BTreeMap::new(),
                layers: SceneLayers::default(),
                composition: None,
            },
        }
    }

    pub fn quiet_work() -> Self {
        Self {
            id: "builtin-quiet-work".to_string(),
            built_in: true,
            spec: EditablePreset {
                name: "Quiet Work".to_string(),
                theme: RenderThemeId::NeutralFluent,
                precipitation: PrecipitationMode::Auto,
                weather_style: WeatherStyle::Calm,
                climate_mode: ClimateMode::LiveWeather,
                solar_rhythm: SolarRhythmMode::AutoSolar,
                holiday_policy: HolidayPolicy::Off,
                intensity_pct: 30,
                particle_density_pct: default_density(),
                entity_counts: BTreeMap::new(),
                pack_toggles: BTreeMap::new(),
                drift_height_px: 6,
                bird_count: 0,
                creature_scale_pct: 100,
                creature_liveliness_pct: 30,
                pinned_out_of_season: Vec::new(),
                enabled_creatures: Vec::new(),
                category_selections: BTreeMap::new(),
                category_caps: BTreeMap::new(),
                layers: SceneLayers {
                    window_accumulation: true,
                    taskbar_accumulation: true,
                    slab_sliding: true,
                    icicles_and_shards: false,
                    titmouse_at_cursor: false,
                    taskbar_cleaner: false,
                    holiday_garlands: false,
                    snowman_builder: false,
                    icicle_drips: false,
                    blizzard_wind: false,
                    spruce_tree: false,
                    cursor_snow_brush: false,
                    corner_frost: false,
                    storm_cloud: false,
                    soft_lightning: false,
                    post_rain_rainbow: false,
                    flora_growth: false,
                    seed_dispersal: false,
                    cursor_wind_wake: true,
                    micro_events: false,
                },
                composition: None,
            },
        }
    }

    pub fn new_year() -> Self {
        let mut p = Self::cozy_winter();
        p.id = "builtin-new-year".to_string();
        p.spec.name = "New Year".to_string();
        p.spec.bird_count = 6;
        p.spec.holiday_policy = HolidayPolicy::AlwaysOn;
        p.spec.layers.holiday_garlands = true;
        p
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MonitorSelection {
    All,
    Only { keys: BTreeSet<DisplayKey> },
}

fn default_country_code() -> String {
    "RU".to_string()
}

fn default_city() -> String {
    "Moscow".to_string()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WeatherProviderKind {
    #[default]
    OpenMeteo,
    OpenWeatherMap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub provider: WeatherProviderKind,
    #[serde(default = "default_true")]
    pub auto_detect_region: bool,
    #[serde(default = "default_country_code")]
    pub country_code: String,
    #[serde(default = "default_city")]
    pub city: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latitude_micro: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longitude_micro: Option<i32>,
    #[serde(default)]
    pub openweather_api_key: String,
}

impl WeatherConfig {
    pub fn pinned_coords_deg(&self) -> Option<(f64, f64)> {
        let (lat_u, lon_u) = (self.latitude_micro?, self.longitude_micro?);
        if !(-90_000_000..=90_000_000).contains(&lat_u)
            || !(-180_000_000..=180_000_000).contains(&lon_u)
        {
            return None;
        }
        Some((
            f64::from(lat_u) / 1_000_000.0,
            f64::from(lon_u) / 1_000_000.0,
        ))
    }
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: WeatherProviderKind::OpenMeteo,
            auto_detect_region: true,
            country_code: default_country_code(),
            city: default_city(),
            latitude_micro: None,
            longitude_micro: None,
            openweather_api_key: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LiveWeatherState {
    #[default]
    ManualOnly,
    DetectingRegion,
    Fetching,
    LiveActive,
    BackoffCache,
    MissingKey,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveWeatherStatus {
    pub state: LiveWeatherState,
    pub provider: WeatherProviderKind,
    pub resolved_country: String,
    pub resolved_city: String,
    pub temperature_c: Option<i32>,
    pub wind_kmh: Option<u16>,
    pub weather_code: Option<u16>,
    pub condition_label: String,
    pub mapped_style: Option<WeatherStyle>,
    pub error_message: Option<String>,
    pub updated_unix_sec: Option<u64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AmbientCadence {
    #[default]
    Always,
    Occasional,
    Rare,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InactiveFrostMode {
    #[default]
    Off,
    InactiveMonitors,
    InactiveMonitorsAndWindows,
}

pub(super) const fn default_inactive_frost_delay() -> u16 {
    15
}

pub(super) const fn default_inactive_frost_opacity() -> u8 {
    65
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPreferences {
    pub active_preset_id: String,
    pub user_paused: bool,
    pub monitors: MonitorSelection,
    pub pause_on_fullscreen: bool,
    pub exclude_from_capture: bool,
    pub battery_saver: bool,
    pub autostart_hkcu: bool,
    pub region_code: String,
    pub flora_pack_id: String,
    pub active_calendar_ids: Vec<String>,
    #[serde(default = "default_max_entities")]
    pub max_entities: u32,
    #[serde(default)]
    pub disabled_pack_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclusive_world_pack_id: Option<String>,
    #[serde(default)]
    pub ambient_cadence: AmbientCadence,
    #[serde(default)]
    pub inactive_frost_mode: InactiveFrostMode,
    #[serde(default = "default_inactive_frost_delay")]
    pub inactive_frost_delay_sec: u16,
    #[serde(default = "default_inactive_frost_opacity")]
    pub inactive_frost_opacity_pct: u8,
    #[serde(default)]
    pub inactive_frost_doodles: bool,
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub persist_world: bool,
    #[serde(default)]
    pub language: AppLanguage,
    #[serde(default)]
    pub weather: WeatherConfig,
}

impl AppPreferences {
    pub fn validate_world_settings(&self) -> Result<(), String> {
        use crate::world::registry::loader::is_valid_pack_identifier;
        if !(crate::MIN_ARENA_CAPACITY..=crate::MAX_ARENA_CAPACITY)
            .contains(&(self.max_entities as usize))
        {
            return Err("maxEntities must be within 16..=65536".into());
        }
        let mut seen = BTreeSet::new();
        if self.disabled_pack_ids.len() > 128
            || self
                .disabled_pack_ids
                .iter()
                .any(|id| !is_valid_pack_identifier(id) || !seen.insert(id))
        {
            return Err("disabledPackIds must contain at most 128 unique pack IDs".into());
        }
        if let Some(id) = &self.exclusive_world_pack_id
            && (!is_valid_pack_identifier(id) || seen.contains(id))
        {
            return Err("invalid or disabled exclusiveWorldPackId".into());
        }
        if !(3..=300).contains(&self.inactive_frost_delay_sec) {
            return Err("inactiveFrostDelaySec must be within 3..=300".into());
        }
        if !(15..=95).contains(&self.inactive_frost_opacity_pct) {
            return Err("inactiveFrostOpacityPct must be within 15..=95".into());
        }
        Ok(())
    }
}
