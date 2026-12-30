use super::*;

pub(super) fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

pub const CONFIG_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Revision(pub u64);

impl Revision {
    pub fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EngineInstanceId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateToken {
    pub engine_instance_id: EngineInstanceId,
    pub revision: Revision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrecipitationMode {
    Auto,
    Snow,
    Rain,
    Leaves,
    Off,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WeatherStyle {
    #[default]
    Calm,
    Thaw,
    Blizzard,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClimateMode {
    #[default]
    LiveWeather,
    Fixed {
        season: SeasonId,
    },
    Kaleidoscope {
        #[serde(default = "default_kaleidoscope_minutes")]
        cycle_minutes: u16,
    },
    Sandbox,
}

fn default_kaleidoscope_minutes() -> u16 {
    60
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SolarRhythmMode {
    #[default]
    AutoSolar,
    AlwaysDay,
    AlwaysEvening,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HolidayPolicy {
    #[default]
    AutoNewYear,
    Off,
    AlwaysOn,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RegionSource {
    CityCountry,
    #[default]
    WindowsGeo,
    GlobalFallback,
}

pub(super) fn default_true() -> bool {
    true
}

pub(super) fn is_true(value: &bool) -> bool {
    *value
}

pub(super) fn default_max_entities() -> u32 {
    crate::DEFAULT_ARENA_CAPACITY as u32
}

pub(super) fn default_density() -> u16 {
    100
}

pub(super) fn default_bird_count() -> u8 {
    4
}

pub(super) fn default_creature_scale_pct() -> u16 {
    100
}

pub(super) fn default_creature_liveliness_pct() -> u8 {
    65
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneLayers {
    pub window_accumulation: bool,
    pub taskbar_accumulation: bool,
    pub slab_sliding: bool,
    pub icicles_and_shards: bool,
    pub titmouse_at_cursor: bool,
    pub taskbar_cleaner: bool,
    pub holiday_garlands: bool,
    #[serde(default = "default_true")]
    pub snowman_builder: bool,
    #[serde(default = "default_true")]
    pub icicle_drips: bool,
    #[serde(default = "default_true")]
    pub blizzard_wind: bool,
    #[serde(default = "default_true")]
    pub spruce_tree: bool,
    #[serde(default = "default_true")]
    pub cursor_snow_brush: bool,
    #[serde(default = "default_true")]
    pub corner_frost: bool,
    #[serde(default = "default_true")]
    pub storm_cloud: bool,
    #[serde(default = "default_true")]
    pub soft_lightning: bool,
    #[serde(default = "default_true")]
    pub post_rain_rainbow: bool,
    #[serde(default = "default_true")]
    pub flora_growth: bool,
    #[serde(default = "default_true")]
    pub seed_dispersal: bool,
    #[serde(default = "default_true")]
    pub cursor_wind_wake: bool,
    #[serde(default = "default_true")]
    pub micro_events: bool,
}

impl Default for SceneLayers {
    fn default() -> Self {
        Self {
            window_accumulation: true,
            taskbar_accumulation: true,
            slab_sliding: true,
            icicles_and_shards: true,
            titmouse_at_cursor: true,
            taskbar_cleaner: true,
            holiday_garlands: false,
            snowman_builder: true,
            icicle_drips: true,
            blizzard_wind: true,
            spruce_tree: true,
            cursor_snow_brush: true,
            corner_frost: true,
            storm_cloud: true,
            soft_lightning: true,
            post_rain_rainbow: true,
            flora_growth: true,
            seed_dispersal: true,
            cursor_wind_wake: true,
            micro_events: true,
        }
    }
}

pub const MAX_MANUAL_POPULATION_PER_ENTITY: u16 = 256;

pub const MAX_COMPOSITION_PACKS: usize = 64;

pub const MAX_COMPOSITION_AUTO_PERCHER: u16 = 64;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PopulationRule {
    Off,
    #[default]
    Auto,
    Desktop {
        count: u16,
    },
    PerMonitor {
        count: u16,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackSelection {
    pub pack_id: String,
    #[serde(default = "default_desktop_one")]
    pub default_population: PopulationRule,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub entities: BTreeMap<String, PopulationRule>,
    #[serde(default = "default_true")]
    pub ignore_season: bool,
}

const fn default_desktop_one() -> PopulationRule {
    PopulationRule::Desktop { count: 1 }
}

impl PackSelection {
    pub fn resolve_entity(&self, entity_id: &str) -> PopulationRule {
        self.entities
            .get(entity_id)
            .copied()
            .unwrap_or(self.default_population)
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        if !crate::world::registry::loader::is_valid_pack_identifier(&self.pack_id) {
            return Err(format!("invalid composition packId '{}'", self.pack_id));
        }
        if self.entities.len() > 128 {
            return Err(format!(
                "packSelection '{}' exceeds 128 entity overrides",
                self.pack_id
            ));
        }
        validate_population_rule(self.default_population)?;
        for (entity_id, rule) in &self.entities {
            if !crate::world::registry::loader::is_valid_pack_identifier(entity_id) {
                return Err(format!("invalid composition entityId '{entity_id}'"));
            }
            validate_population_rule(*rule)?;
        }
        Ok(())
    }
}

fn validate_population_rule(rule: PopulationRule) -> Result<(), String> {
    match rule {
        PopulationRule::Desktop { count } | PopulationRule::PerMonitor { count }
            if count > MAX_MANUAL_POPULATION_PER_ENTITY =>
        {
            Err(format!(
                "population count {count} exceeds max {MAX_MANUAL_POPULATION_PER_ENTITY}"
            ))
        }
        _ => Ok(()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ContentSelection {
    Mix {
        #[serde(default, deserialize_with = "deserialize_null_default")]
        packs: Vec<PackSelection>,
    },
    Standalone {
        pack_id: String,
        population: PackSelection,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum WeatherSource {
    #[default]
    BuiltIn,
    Pack {
        pack_id: String,
    },
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StyleSource {
    #[default]
    Manual,
    Live,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InactiveFrostConfig {
    #[serde(default)]
    pub mode: InactiveFrostMode,
    #[serde(default = "default_inactive_frost_delay")]
    pub delay_sec: u16,
    #[serde(default = "default_inactive_frost_opacity")]
    pub opacity_pct: u8,
    #[serde(default)]
    pub doodles_enabled: bool,
}
