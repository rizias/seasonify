use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HangerDecorSpec {
    #[serde(default)]
    pub profile: Vec<HangerProfile>,
    #[serde(default)]
    pub min_width_dip: f32,
    #[serde(default)]
    pub initial_length_dip: Option<f32>,
    #[serde(default)]
    pub growth: Option<HangerGrowthDef>,
    #[serde(default)]
    pub drip: Option<HangerDripDef>,
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default = "default_hanger_spacing")]
    pub spacing_dip: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecorCutDef {
    #[serde(default)]
    pub by_cursor: bool,
    #[serde(default)]
    pub min_cursor_speed_dip_s: f32,
    #[serde(default, alias = "spawnEntity")]
    pub piece: Option<String>,
    #[serde(default)]
    pub emit_particle: Option<String>,
    #[serde(default = "default_one_u8")]
    pub count: u8,
    #[serde(default)]
    pub shatter_on_impact: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecorThawDef {
    #[serde(default)]
    pub gate: Option<String>,
    pub emit_particle: String,
    pub interval_sec: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwayPhysics {
    pub spring: f32,
    pub damping: f32,
    pub cursor_factor: f32,
    pub window_factor: f32,
    pub max_sway_dip: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecorDef {
    #[serde(skip)]
    pub pack_index: super::super::PackIndex,
    pub id: String,
    #[serde(default)]
    pub gate: Option<String>,
    pub kind: DecorKind,
    #[serde(default, alias = "attach")]
    pub attach_to: Vec<SpawnSurfaceKind>,
    #[serde(default)]
    pub calendar_only: bool,
    #[serde(default)]
    pub seasons: Vec<SeasonId>,
    #[serde(default)]
    pub sway_physics: Option<SwayPhysics>,
    #[serde(default)]
    pub cuttable: Option<bool>,
    #[serde(default)]
    pub on_thaw: Option<DecorThawDef>,
    #[serde(default)]
    pub when: DecorWhenDef,
    #[serde(default)]
    pub strand: Option<StrandDecorSpec>,
    #[serde(default)]
    pub hanger: Option<HangerDecorSpec>,
    #[serde(default, alias = "onCut")]
    pub cut: Option<DecorCutDef>,
    #[serde(default)]
    pub palette_by_theme: ThemePaletteMap,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphereWhenDef {
    #[serde(default)]
    pub seasons: Vec<SeasonId>,
    #[serde(default, alias = "weatherStyles")]
    pub weather: Vec<WeatherFilter>,
    #[serde(default)]
    pub time_of_day: TimeOfDayFilter,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TintBlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudLightningDef {
    #[serde(default)]
    pub respect_holiday_policy: bool,
    #[serde(default)]
    pub gate: Option<String>,
    pub mean_interval_sec: f32,
    pub max_alpha: f32,
    pub color_hex: String,
}

const fn default_height_fraction() -> f32 {
    0.35
}

const fn default_noise_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AtmosphereLayerSpec {
    #[serde(alias = "fog")]
    FogBank {
        density: f32,
        colors: Vec<String>,
        #[serde(default = "default_height_fraction")]
        height_fraction: f32,
        #[serde(default)]
        drift_dip_s: f32,
        #[serde(default = "default_noise_scale")]
        noise_scale: f32,
    },
    Tint {
        color_hex: String,
        alpha: f32,
        #[serde(default)]
        blend: TintBlendMode,
    },
    #[serde(alias = "stormCloud")]
    CloudBand {
        coverage: f32,
        #[serde(default = "default_cloud_speed")]
        speed: f32,
        #[serde(default = "default_cloud_height")]
        height_dip: f32,
        #[serde(default)]
        rain_intensity: f32,
        colors: Vec<String>,
        #[serde(default)]
        lightning: Option<CloudLightningDef>,
    },
    Rainbow {
        #[serde(default)]
        colors: Vec<String>,
        duration_sec: f32,
    },
    WindStreaks {
        density: f32,
        color_hex: String,
    },
    CornerFrost {
        growth_rate: f32,
        color_hex: String,
    },
    WaveArc {
        duration_sec: f32,
    },
    #[serde(alias = "nightGlow")]
    Glow {
        color_hex: String,
        radius_dip: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphereLayerDef {
    #[serde(skip)]
    pub pack_index: super::super::PackIndex,
    pub id: String,
    #[serde(default)]
    pub gate: Option<String>,
    #[serde(default)]
    pub when: AtmosphereWhenDef,
    #[serde(default)]
    pub seasons: Vec<SeasonId>,
    #[serde(default)]
    pub weather_styles: Vec<WeatherFilter>,
    #[serde(default)]
    pub time_of_day: TimeOfDayFilter,
    #[serde(default = "default_one_f32")]
    pub opacity: f32,
    #[serde(default)]
    pub palette_by_theme: BTreeMap<String, Vec<String>>,
    #[serde(flatten)]
    pub spec: AtmosphereLayerSpec,
}

const fn default_cloud_speed() -> f32 {
    0.022
}

const fn default_cloud_height() -> f32 {
    54.0
}
