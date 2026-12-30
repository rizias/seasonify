use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntityCategory {
    Bird,
    GroundCritter,
    Pet,
    Insect,
    Flora,
    Prop,
    Vehicle,
    Structure,
    Projectile,
    Part,
}

impl EntityCategory {
    pub const ALL: [Self; 10] = [
        Self::Bird,
        Self::GroundCritter,
        Self::Pet,
        Self::Insect,
        Self::Flora,
        Self::Prop,
        Self::Vehicle,
        Self::Structure,
        Self::Projectile,
        Self::Part,
    ];

    pub const fn default_cap(self) -> u8 {
        match self {
            Self::Bird | Self::GroundCritter => 4,
            Self::Pet | Self::Prop | Self::Vehicle | Self::Structure => 1,
            Self::Insect => 6,
            Self::Flora => 2,
            Self::Projectile | Self::Part => 8,
        }
    }

    pub const fn max_cap(self) -> u8 {
        match self {
            Self::Bird | Self::GroundCritter => 25,
            Self::Pet => 6,
            Self::Insect => 35,
            Self::Flora | Self::Prop | Self::Structure => 16,
            Self::Vehicle => 4,
            Self::Projectile | Self::Part => 64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpawnSurfaceKind {
    TaskbarTop,
    ScreenBottom,
    ScreenTop,
    WindowTop,
    WindowBottom,
    Air,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TimeOfDayFilter {
    Day,
    Night,
    #[default]
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RareSpawnDef {
    pub mean_interval_sec: f32,
    pub duration_sec: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SpawnTransition {
    #[default]
    InPlace,
    OffscreenEdge,
    FromCover {
        medium: String,
        #[serde(default)]
        min_depth_dip: f32,
    },
    FromParent,
    Dissolve,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpawnPosition {
    pub x_fraction: f32,
    pub facing_right: bool,
    #[serde(default)]
    pub offset_x_dip: f32,
    #[serde(default)]
    pub initial_stage: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpawnRule {
    #[serde(default = "default_one_u16")]
    pub count: u16,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub count_from_category_cap: bool,
    #[serde(default = "default_one_u16")]
    pub category_cap_divisor: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_per_monitor: Option<u16>,
    #[serde(default)]
    pub min_spacing_dip: f32,
    #[serde(default)]
    pub requires_holiday: bool,
    #[serde(default)]
    pub window_layout: Option<WindowLayout>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub explicit_only: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub positions: Vec<SpawnPosition>,
    #[serde(default)]
    pub min_per_monitor: u16,
    #[serde(default)]
    pub respawn_delay_sec: f32,
    #[serde(default)]
    pub surfaces: BTreeMap<SpawnSurfaceKind, f32>,
    #[serde(default)]
    pub seasons: Vec<SeasonId>,
    #[serde(default)]
    pub weather: Vec<WeatherFilter>,
    #[serde(default)]
    pub time_of_day: TimeOfDayFilter,
    #[serde(default)]
    pub calendar: Vec<String>,
    #[serde(default)]
    pub when: TriggerPredicate,
    #[serde(default)]
    pub rare: Option<RareSpawnDef>,
    #[serde(default)]
    pub enter: SpawnTransition,
    #[serde(default)]
    pub exit: SpawnTransition,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowLayout {
    pub min_width_dip: f32,
    pub min_headroom_dip: f32,
    #[serde(default)]
    pub min_visible_span_dip: f32,
    #[serde(default)]
    pub ground_on_empty_desktop: bool,
    pub offset_y_dip: f32,
}

impl Default for SpawnRule {
    fn default() -> Self {
        Self {
            count: 1,
            count_from_category_cap: false,
            category_cap_divisor: 1,
            max_per_monitor: None,
            min_spacing_dip: 0.0,
            requires_holiday: false,
            window_layout: None,
            explicit_only: false,
            positions: Vec::new(),
            min_per_monitor: 0,
            respawn_delay_sec: 0.0,
            surfaces: BTreeMap::new(),
            seasons: Vec::new(),
            weather: Vec::new(),
            time_of_day: TimeOfDayFilter::Any,
            calendar: Vec::new(),
            when: TriggerPredicate::Always,
            rare: None,
            enter: SpawnTransition::InPlace,
            exit: SpawnTransition::InPlace,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SurfaceAnchorRule {
    #[default]
    WindowLedge,
    TaskbarGround,
    AnyLedgeOrGround,
    MonitorCorner,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AltitudeOrigin {
    #[default]
    Surface,
    ScreenBottom,
    ScreenTop,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WheelDirection {
    LeftToRight,
    RightToLeft,
    #[default]
    Either,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectileContactDef {
    #[serde(
        default,
        alias = "targetTag",
        deserialize_with = "super::super::behavior_v3::deserialize_target_tags"
    )]
    pub target_tags: Vec<String>,
    #[serde(default, alias = "pierce")]
    pub piercing: bool,
    #[serde(default)]
    pub effects: Vec<BehaviorEffect>,
}

pub(super) const fn default_hopper_gravity() -> f32 {
    620.0
}

pub(super) const fn default_altitude_band() -> [f32; 2] {
    [24.0, 140.0]
}

pub(super) const fn default_ballistic_gravity() -> f32 {
    520.0
}

pub(super) const fn default_proj_max_range() -> f32 {
    800.0
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PercherGroundGait {
    #[default]
    Hop,
    Walk,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PercherFlightStyle {
    #[default]
    Direct,
    FlapGlide,
}
