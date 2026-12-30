use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ParticleShapeSpec {
    Dot,
    Flake,
    Streak,
    Leaf,
    Petal,
    Spark,
    Rig {
        rig_id: String,
    },
    Sprite {
        sheet: String,
        #[serde(default)]
        frame: [u16; 2],
        #[serde(default)]
        frame_w_px: Option<u16>,
        #[serde(default)]
        frame_h_px: Option<u16>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticleLandDef {
    #[serde(default)]
    pub deposit_medium: Option<String>,
    #[serde(default)]
    pub deposit_dip: f32,
    #[serde(default, alias = "emitParticle")]
    pub splash: Option<String>,
    #[serde(default = "default_one_u8")]
    pub emit_count: u8,
}

impl Default for ParticleLandDef {
    fn default() -> Self {
        Self {
            deposit_medium: None,
            deposit_dip: 0.0,
            splash: None,
            emit_count: 1,
        }
    }
}

const fn default_particle_size() -> [f32; 2] {
    [2.0, 4.0]
}

const fn default_particle_alpha() -> [f32; 2] {
    [0.6, 1.0]
}

const fn default_particle_lifetime() -> [f32; 2] {
    [4.0, 8.0]
}

const fn default_fade_out_sec() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParticleDef {
    #[serde(skip)]
    pub pack_index: super::super::PackIndex,
    pub id: String,
    #[serde(default)]
    pub gate: Option<String>,
    pub shape: ParticleShapeSpec,
    #[serde(default = "default_particle_size")]
    pub size_dip: [f32; 2],
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub palette_by_theme: BTreeMap<String, Vec<String>>,
    #[serde(default = "default_particle_alpha")]
    pub alpha: [f32; 2],
    #[serde(default)]
    pub gravity_dip_s2: f32,
    #[serde(default)]
    pub drag: f32,
    #[serde(default = "default_one_f32")]
    pub wind_factor: f32,
    #[serde(default)]
    pub spin_deg_s: [f32; 2],
    #[serde(default)]
    pub flutter: f32,
    #[serde(default = "default_particle_lifetime")]
    pub lifetime_sec: [f32; 2],
    #[serde(default = "default_fade_out_sec")]
    pub fade_out_sec: f32,
    #[serde(default, alias = "onHit")]
    pub on_land: Option<ParticleLandDef>,
    #[serde(default)]
    pub velocity_x_dip_s: [f32; 2],
    #[serde(default)]
    pub velocity_y_dip_s: [f32; 2],
    #[serde(default)]
    pub cursor_wake: bool,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherConditionDef {
    #[serde(default)]
    pub modes: Vec<PrecipitationMode>,
    #[serde(default)]
    pub seasons: Vec<SeasonId>,
    #[serde(default)]
    pub styles: Vec<WeatherFilter>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrecipitationIntensitySource {
    #[default]
    Precipitation,
    Wind,
    Constant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrecipitationEntryDef {
    pub particle: String,
    pub rate_per_sec_per_kpx: f32,
    #[serde(default)]
    pub density_per_kpx: Option<f32>,
    #[serde(default)]
    pub velocity_x_dip_s: Option<[f32; 2]>,
    #[serde(default)]
    pub velocity_y_dip_s: Option<[f32; 2]>,
    #[serde(default)]
    pub cloud_local: bool,
    #[serde(default)]
    pub intensity_from: PrecipitationIntensitySource,
    #[serde(default)]
    pub gate: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherMappingDef {
    #[serde(skip)]
    pub pack_index: super::super::PackIndex,
    #[serde(default)]
    pub gate: Option<String>,
    pub when: WeatherConditionDef,
    #[serde(default)]
    pub precipitation: Vec<PrecipitationEntryDef>,
    #[serde(default)]
    pub atmosphere: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GrowthMode {
    FallingDeposit,
    RootedGrowth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SurfaceRenderStyle {
    SmoothDrift,
    GrassBlades,
    ScatteredLeaves,
    ShallowPuddle,
    SlimePool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorBrushEffectDef {
    #[serde(default)]
    pub emit_particle: Option<String>,
    #[serde(default = "default_one_f32")]
    pub strength: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowDragShedDef {
    #[serde(default, alias = "emitParticle")]
    pub shed_as_particle: Option<String>,
    #[serde(default)]
    pub shed_as_entity: Option<String>,
    #[serde(default)]
    pub min_depth_dip: f32,
}

const fn default_decay_rate() -> f32 {
    1.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceMediumDef {
    #[serde(skip)]
    pub pack_index: super::super::PackIndex,
    pub id: String,
    #[serde(default)]
    pub gate: Option<String>,
    pub seasons: Vec<SeasonId>,
    pub max_height_dip: f32,
    pub growth_mode: GrowthMode,
    #[serde(default)]
    pub initial_height_dip: f32,
    #[serde(default = "default_one_f32")]
    pub growth_rate_dip_s: f32,
    pub render_style: SurfaceRenderStyle,
    #[serde(default)]
    pub sway_wind_factor: f32,
    #[serde(default)]
    pub slides_on_window_drag: bool,
    #[serde(default = "default_true")]
    pub brushable_by_cursor: bool,
    #[serde(default = "default_decay_rate")]
    pub decay_rate_dip_s: f32,
    pub primary_color: String,
    pub highlight_color: String,
    pub shadow_color: String,
    #[serde(default)]
    pub on_cursor_brush: Option<CursorBrushEffectDef>,
    #[serde(default)]
    pub on_window_drag: Option<WindowDragShedDef>,
    #[serde(default)]
    pub melt_below_temp_c: Option<f32>,
    #[serde(default)]
    pub melt_rate_dip_s: f32,
    #[serde(default)]
    pub sprite: Option<String>,
    #[serde(default)]
    pub palette_by_theme: ThemePaletteMap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DecorKind {
    Strand,
    Hanger,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecorWhenDef {
    #[serde(default)]
    pub seasons: Vec<SeasonId>,
    #[serde(default)]
    pub weather: Vec<WeatherFilter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrnamentEmitterDef {
    pub particle: String,
    pub rate_per_sec: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrandOrnamentDef {
    pub every_dip: f32,
    #[serde(default = "default_one_f32")]
    pub radius_dip: f32,
    #[serde(default)]
    pub colors: Vec<String>,
    pub shape: ParticleShapeSpec,
    #[serde(default)]
    pub emitter: Option<OrnamentEmitterDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrandRopeSpec {
    pub width_dip: f32,
    pub colors: Vec<String>,
}

const fn default_sag_fraction() -> f32 {
    0.18
}

const fn default_strand_stiffness() -> f32 {
    0.4
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StrandDecorSpec {
    pub segment_dip: f32,
    #[serde(default)]
    pub span_dip: Option<f32>,
    #[serde(default)]
    pub sag_dip: Option<f32>,
    #[serde(default)]
    pub glow: f32,
    #[serde(default)]
    pub twinkle_hz: f32,
    #[serde(default = "default_sag_fraction")]
    pub sag_fraction: f32,
    #[serde(default = "default_strand_stiffness")]
    pub stiffness: f32,
    #[serde(default)]
    pub wind_factor: f32,
    pub rope: StrandRopeSpec,
    #[serde(default)]
    pub ornaments: Vec<StrandOrnamentDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HangerGrowthDef {
    #[serde(default)]
    pub when: DecorWhenDef,
    pub rate_dip_s: f32,
    pub max_len_dip: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HangerDripDef {
    pub particle: String,
    pub rate_per_sec: f32,
}

pub(super) const fn default_hanger_spacing() -> f32 {
    24.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HangerProfile {
    pub offset_from_right_dip: f32,
    pub length_dip: f32,
    pub width_dip: f32,
}
