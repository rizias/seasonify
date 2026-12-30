use super::*;

impl Default for AppPreferences {
    fn default() -> Self {
        let (flora_pack_id, active_calendar_ids) =
            crate::world::ContentRegistry::default_pack_selection();
        Self {
            active_preset_id: "builtin-snow-only".to_string(),
            user_paused: false,
            monitors: MonitorSelection::All,
            pause_on_fullscreen: true,
            exclude_from_capture: true,
            battery_saver: true,
            autostart_hkcu: false,
            region_code: "RU".to_string(),
            flora_pack_id,
            active_calendar_ids,
            max_entities: default_max_entities(),
            disabled_pack_ids: Vec::new(),
            exclusive_world_pack_id: None,
            ambient_cadence: AmbientCadence::default(),
            inactive_frost_mode: InactiveFrostMode::default(),
            inactive_frost_delay_sec: default_inactive_frost_delay(),
            inactive_frost_opacity_pct: default_inactive_frost_opacity(),
            inactive_frost_doodles: false,
            persist_world: true,
            language: AppLanguage::System,
            weather: WeatherConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservedMonitorInfo {
    pub display_key: DisplayKey,
    pub friendly_name: String,
    pub width_px: u32,
    pub height_px: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub dpi_x: u32,
    pub scale_pct: u32,
    pub is_paused: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadLevel {
    #[default]
    Ok,
    High,
    Overload,
}

impl LoadLevel {
    pub fn from_tick_ms(p95: f32) -> Self {
        if p95 <= 8.0 {
            Self::Ok
        } else if p95 <= 14.0 {
            Self::High
        } else {
            Self::Overload
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    #[serde(default)]
    pub available_locales: Vec<LocaleOption>,
    #[serde(default)]
    pub live_entities: u32,
    #[serde(default)]
    pub entity_capacity: u32,
    #[serde(default)]
    pub live_entities_by_pack: BTreeMap<String, u32>,
    #[serde(default)]
    pub live_particles: u32,
    #[serde(default)]
    pub sim_tick_ms_p95: f32,
    #[serde(default)]
    pub load_level: LoadLevel,
    #[serde(default)]
    pub deferred_commands: u32,
    pub capture_excluded_effective: bool,
    pub autostart_registered: bool,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub monitors: Vec<ObservedMonitorInfo>,
    #[serde(default)]
    pub detected_locale: String,
    #[serde(default)]
    pub detected_country: String,
    #[serde(default)]
    pub live_weather: LiveWeatherStatus,
    #[serde(default)]
    pub resolved_region_source: RegionSource,
    #[serde(default = "default_winter_season")]
    pub effective_season: SeasonId,
    #[serde(default)]
    pub kaleidoscope_progress_pct: u8,
    #[serde(default)]
    pub solar_is_night: bool,
    #[serde(default)]
    pub holiday_active: bool,
    #[serde(default)]
    pub pack_diagnostics: Vec<String>,
}

fn default_winter_season() -> SeasonId {
    SeasonId::Winter
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateSnapshot {
    pub token: StateToken,
    pub preferences: AppPreferences,
    pub runtime_status: RuntimeStatus,
    pub presets: Vec<PresetDefinition>,
    pub active_preview: Option<EditablePreset>,
    #[serde(default)]
    pub entity_catalog: Vec<CatalogItemSummary>,
    #[serde(default)]
    pub fauna_packs: Vec<FaunaPackSummary>,
    #[serde(default)]
    pub pack_details: Vec<crate::world::PackUiSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EligibilityReason {
    PackInactive,
    EntityOff,
    ToggleDisabled,
    SeasonFiltered,
    NoActiveMonitors,
    ArenaCapacityReached,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityPopulationStatus {
    pub entity_id: String,
    pub pack_id: String,
    pub requested_total: u32,
    pub effective_target: u32,
    pub live_total: u32,
    #[serde(default)]
    pub reasons: Vec<EligibilityReason>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneStatusResponse {
    #[serde(default)]
    pub entities: Vec<EntityPopulationStatus>,
    pub live_particles: u32,
    pub live_entities: u32,
    pub entity_capacity: u32,
    pub active_monitor_count: u32,
}
