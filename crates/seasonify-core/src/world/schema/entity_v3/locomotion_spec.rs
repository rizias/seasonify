use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LocomotionSpec {
    StaticAnchored {
        #[serde(default)]
        anchor: SurfaceAnchorRule,
        #[serde(default)]
        sway_stiffness: f32,
        #[serde(default)]
        sway_damping: f32,
        #[serde(default)]
        stable_window_pin: bool,
    },
    #[serde(alias = "quadrupedWalker")]
    Walker {
        walk_speed_dip_s: f32,
        run_speed_dip_s: f32,
        #[serde(default)]
        max_jump_gap_dip: f32,
        #[serde(default)]
        cross_monitors: bool,
        #[serde(default = "default_true")]
        fall_safe: bool,
    },
    #[serde(alias = "groundHopper")]
    Hopper {
        #[serde(default)]
        cross_monitors: bool,
        #[serde(default)]
        crouch_sec: f32,
        #[serde(default)]
        initial_rest_sec: Option<[f32; 2]>,
        hop_distance_dip: f32,
        hop_height_dip: f32,
        rest_interval_sec: [f32; 2],
        #[serde(default = "default_hopper_gravity")]
        gravity_dip_s2: f32,
    },
    #[serde(alias = "groundCrawler")]
    Crawler {
        crawl_speed_dip_s: f32,
        #[serde(default)]
        can_burrow: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        initial_emerge_frac: Option<f32>,
        #[serde(default)]
        allowed_surfaces: SurfaceAnchorRule,
    },
    #[serde(alias = "flyingPercher")]
    Percher {
        hop_speed_dip_s: f32,
        flight_speed_dip_s: f32,
        #[serde(default)]
        can_cling_vertical: bool,
        #[serde(default)]
        affected_by_wind: f32,
        #[serde(default)]
        ground_gait: PercherGroundGait,
        #[serde(default)]
        flight_style: PercherFlightStyle,
    },
    FreeFlyer {
        max_speed_dip_s: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cruise_speed_dip_s: Option<f32>,
        #[serde(default)]
        turn_rate_deg_s: f32,
        #[serde(default = "default_altitude_band")]
        altitude_band_dip: [f32; 2],
        #[serde(default)]
        altitude_from: AltitudeOrigin,
        #[serde(default)]
        wander: f32,
    },
    #[serde(alias = "wheeledVehicle")]
    Wheeled {
        cruise_speed_dip_s: f32,
        accel_dip_s2: f32,
        wheel_radius_dip: f32,
        #[serde(default = "default_true")]
        cross_monitors: bool,
        #[serde(default = "default_true")]
        enter_exit_offscreen: bool,
        #[serde(default)]
        direction: WheelDirection,
    },
    Ballistic {
        #[serde(default = "default_ballistic_gravity")]
        gravity_dip_s2: f32,
        #[serde(default)]
        drag: f32,
        #[serde(default)]
        bounce: f32,
        #[serde(default)]
        spin: f32,
        #[serde(default = "default_true")]
        rest_on_surface: bool,
    },
    Projectile {
        speed_dip_s: f32,
        #[serde(default)]
        gravity_dip_s2: f32,
        #[serde(default)]
        homing: f32,
        #[serde(default = "default_proj_max_range")]
        max_range_dip: f32,
        #[serde(default)]
        max_lifetime_sec: Option<f32>,
        #[serde(default)]
        on_contact: ProjectileContactDef,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SocketKind {
    #[serde(alias = "topPerch", alias = "groundSpot")]
    Perch,
    #[serde(alias = "verticalTrunk")]
    Cling,
    Seat,
    #[serde(alias = "attachPart")]
    Attach,
    Carry,
    Muzzle,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnchorSocketDef {
    pub id: String,
    pub kind: SocketKind,
    #[serde(default)]
    pub custom_tag: Option<String>,
    #[serde(default)]
    pub offset_dip: [f32; 2],
    #[serde(default)]
    pub bone: Option<String>,
    #[serde(default = "default_true")]
    pub facing_right: bool,
    #[serde(default = "default_one_u8", alias = "maxOccupants")]
    pub capacity: u8,
    #[serde(default)]
    pub accepts_tags: Vec<String>,
}

pub type SocketDef = AnchorSocketDef;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StageCondition {
    Sandbox,
    Timer {
        #[serde(default)]
        sec: Option<f32>,
    },
    Night,
    Day,
    Season {
        #[serde(default)]
        seasons: Vec<SeasonId>,
        #[serde(default)]
        season: Option<SeasonId>,
    },
    Weather {
        #[serde(default)]
        styles: Vec<WeatherFilter>,
    },
    WindAbove {
        dip_s: f32,
    },
    CursorPuff,
    ToggleEnabled {
        toggle: String,
    },
    AssemblyComplete,
    AssemblyBelow {
        count: u16,
    },
    HpBelow {
        fraction: f32,
    },
    Predicate {
        predicate: TriggerPredicate,
    },
    Any {
        items: Vec<StageCondition>,
    },
    All {
        items: Vec<StageCondition>,
    },
    Not {
        inner: Box<StageCondition>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageTransitionDef {
    pub to: String,
    pub when: StageCondition,
    #[serde(default)]
    pub effects: Vec<BehaviorEffect>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageDef {
    pub id: String,
    #[serde(default)]
    pub palette: BTreeMap<String, String>,
    #[serde(default)]
    pub clip: Option<String>,
    #[serde(default)]
    pub anim_map: BTreeMap<AnimSlot, String>,
    #[serde(default)]
    pub min_sec: f32,
    #[serde(default)]
    pub next: Vec<StageTransitionDef>,
    #[serde(default)]
    pub on_enter: Vec<BehaviorEffect>,
    #[serde(default)]
    pub tags_add: Vec<String>,
    #[serde(default)]
    pub tags_remove: Vec<String>,
    #[serde(default)]
    pub behaviors_enabled: Vec<String>,
    #[serde(default)]
    pub despawn: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChargeDef {
    pub max: u8,
    pub regrow_sec: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecycleDef {
    #[serde(default)]
    pub stages: Vec<StageDef>,
    #[serde(default)]
    pub stage_rate_in_medium: Option<StageRateInMedium>,
    #[serde(default)]
    pub growth: Option<GrowthDef>,
    #[serde(default)]
    pub charges: Option<ChargeDef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrowthDef {
    pub initial_scale: f32,
    pub scale_per_sec: f32,
}

impl EntityDef {
    pub(crate) fn growth_at(&self, age_sec: f64) -> Option<f32> {
        self.lifecycle
            .as_ref()?
            .growth
            .as_ref()
            .map(|g| (g.initial_scale + age_sec as f32 * g.scale_per_sec).min(1.0))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClimateMetric {
    Moisture,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StageRateInput {
    Climate(ClimateMetric),
    Cover(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageRateInMedium {
    pub medium: StageRateInput,
    pub min_depth_dip: f32,
    pub rate: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthDef {
    #[serde(alias = "maxHp")]
    pub max: f32,
    #[serde(default)]
    pub regen_per_sec: f32,
    #[serde(default)]
    pub on_death: Vec<BehaviorEffect>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartSocketSpec {
    #[serde(default)]
    pub offset_dip: [f32; 2],
    #[serde(default)]
    pub bone: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartAcquisition {
    Roll,
    SkyDrop,
    Deliver,
}

const fn default_part_strength() -> f32 {
    250.0
}

const fn default_velocity_inheritance() -> f32 {
    0.45
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueprintPartDef {
    #[serde(default)]
    pub acquire: Option<PartAcquisition>,
    #[serde(default)]
    pub fragile: bool,
    #[serde(default = "default_velocity_inheritance")]
    pub velocity_inheritance: f32,
    #[serde(default)]
    pub slide_speed_limit_dip_s: Option<f32>,
    #[serde(default)]
    pub delivery_label: Option<std::sync::Arc<str>>,
    pub id: String,
    #[serde(default)]
    pub accepts_tags: Vec<String>,
    #[serde(default)]
    pub socket: PartSocketSpec,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default = "default_part_strength")]
    pub strength: f32,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub cascade: Option<bool>,
}
