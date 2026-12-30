use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BehaviorAction {
    RoamSurface,
    ApproachAndInteract {
        target_tag: String,
        stop_dist_dip: f32,
        clip: String,
        #[serde(default)]
        claim_mode: TargetClaimMode,
        #[serde(default)]
        approach_clip: Option<String>,
        #[serde(default = "default_true")]
        run: bool,
        #[serde(default)]
        grounded_target: bool,
    },
    ApproachCursorAndReact {
        clip: String,
        #[serde(default)]
        react_within_dip: Option<f32>,
    },
    EvadeCursor {
        exit_radius_dip: f32,
    },
    EvadeTags {
        threat_tags: Vec<String>,
        trigger_radius_dip: f32,
        exit_radius_dip: f32,
        #[serde(default)]
        flee_mode: FleeMode,
    },
    #[serde(alias = "socketInteraction")]
    UseSocket {
        target_tag: String,
        socket_kind: SocketKind,
        max_travel_sec: f32,
        dwell_sec: f32,
        perform_clip: String,
        #[serde(default)]
        undock_mode: UndockMode,
    },
    TraverseAndClearMedium {
        target_media: Vec<String>,
        #[serde(default)]
        target_residual_dip: f32,
        #[serde(default)]
        blade_offset_dip: f32,
        #[serde(default)]
        sweep_debris_tags: Vec<String>,
        spray_particle: String,
    },
    PlayClipInPlace {
        clip: String,
    },
    EmergeFromSurface {
        clip: String,
        #[serde(default)]
        windup_sec: f32,
    },
    BurrowIntoSurface {
        clip: String,
        #[serde(default)]
        windup_sec: f32,
    },
    LeapToNearbyLedge,
    RestInPlace {
        clip: String,
        min_sec: f32,
        max_sec: f32,
        #[serde(default)]
        wake_on: Vec<TriggerPredicate>,
    },
    Carry {
        target_tags: Vec<String>,
        #[serde(default = "default_stop_dist_dip")]
        stop_dist_dip: f32,
        #[serde(default)]
        clip: String,
    },
    DropCarried {
        #[serde(default, rename = "where")]
        location: DropLocation,
    },
    DeliverPart {
        part_tags: Vec<String>,
        to_blueprint_tag: String,
        #[serde(default = "default_travel_sec")]
        max_travel_sec: f32,
    },
    SelfAssemble {
        part_tags: Vec<String>,
        #[serde(default = "default_search_radius_dip")]
        search_radius_dip: f32,
    },
    FireProjectile {
        projectile: String,
        #[serde(
            default,
            alias = "targetTag",
            deserialize_with = "deserialize_target_tags"
        )]
        target_tags: Vec<String>,
        #[serde(default)]
        speed_dip_s: Option<f32>,
        #[serde(default = "default_proj_range_dip")]
        range_dip: f32,
        #[serde(default)]
        spread_deg: f32,
        #[serde(default)]
        muzzle_socket: Option<String>,
        #[serde(default)]
        muzzle_offset_dip: [f32; 2],
        #[serde(default = "default_one_u8", alias = "count")]
        burst: u8,
        #[serde(default = "default_burst_interval_sec")]
        burst_interval_sec: f32,
    },
    FollowTarget {
        target_tags: Vec<String>,
        #[serde(default = "default_keep_dist_dip")]
        keep_dist_dip: f32,
    },
    Patrol {
        #[serde(default)]
        waypoints: PatrolWaypoints,
        #[serde(default)]
        pause_sec: f32,
    },
}

const fn default_shake_intensity() -> f32 {
    6.0
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TargetImpulse {
    Shake {
        #[serde(default = "default_shake_intensity")]
        intensity: f32,
    },
    DespawnConsumed,
    Startle,
    Push {
        dip_s: f32,
    },
}

impl<'de> Deserialize<'de> for TargetImpulse {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(
            tag = "kind",
            rename_all = "camelCase",
            rename_all_fields = "camelCase"
        )]
        enum TaggedImpulse {
            Shake {
                #[serde(default = "default_shake_intensity")]
                intensity: f32,
            },
            DespawnConsumed,
            Startle,
            Push {
                dip_s: f32,
            },
        }
        let val = serde_json::Value::deserialize(deserializer)?;
        if let Some(s) = val.as_str() {
            return match s {
                "shake" => Ok(Self::Shake {
                    intensity: default_shake_intensity(),
                }),
                "despawnConsumed" => Ok(Self::DespawnConsumed),
                "startle" => Ok(Self::Startle),
                other => Err(de::Error::unknown_variant(
                    other,
                    &["shake", "despawnConsumed", "startle", "push"],
                )),
            };
        }
        match serde_json::from_value::<TaggedImpulse>(val).map_err(de::Error::custom)? {
            TaggedImpulse::Shake { intensity } => Ok(Self::Shake { intensity }),
            TaggedImpulse::DespawnConsumed => Ok(Self::DespawnConsumed),
            TaggedImpulse::Startle => Ok(Self::Startle),
            TaggedImpulse::Push { dip_s } => Ok(Self::Push { dip_s }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetachPartsSpec {
    #[serde(default)]
    pub part_ids: Vec<String>,
    #[serde(default)]
    pub all: bool,
}

fn default_wave_color() -> String {
    "#FFF4D0".to_string()
}

const fn default_wave_rings() -> u8 {
    3
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BehaviorEffect {
    EmitParticles {
        #[serde(alias = "particleKind")]
        particle: String,
        count: u8,
        speed_dip_s: f32,
        #[serde(default)]
        color_hex: Option<String>,
    },
    ImpulseTarget {
        impulse: TargetImpulse,
    },
    ModifySurfaceMedium {
        medium: String,
        delta_dip: f32,
        radius_dip: f32,
    },
    VisualWaveArc {
        #[serde(default = "default_wave_color")]
        color_hex: String,
        #[serde(default = "default_wave_rings")]
        rings: u8,
    },
    SpawnChild {
        entity: String,
        #[serde(default)]
        offset_dip: [f32; 2],
        #[serde(default)]
        velocity_dip_s: [f32; 2],
        #[serde(default = "default_one_u8")]
        count: u8,
    },
    DropPhysicalProp {
        prop_tag: String,
    },
    Damage {
        amount: f32,
        #[serde(default)]
        radius_dip: f32,
        #[serde(default)]
        target_tags: Vec<String>,
    },
    Heal {
        amount: f32,
        #[serde(default)]
        radius_dip: f32,
        #[serde(default)]
        target_tags: Vec<String>,
    },
    DetachParts {
        #[serde(default)]
        part_ids: Vec<String>,
        #[serde(default)]
        all: bool,
        #[serde(default)]
        impulse_dip_s: f32,
    },
    SetStage {
        stage: String,
    },
    AddTags {
        tags: Vec<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
    },
    RemoveTags {
        tags: Vec<String>,
        #[serde(default)]
        duration_sec: Option<f32>,
    },
    CutDecor {
        radius_dip: f32,
    },
}

const fn default_cooldown_sec() -> f32 {
    1.0
}

const fn default_max_duration() -> f32 {
    8.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorRuleDef {
    pub id: String,
    pub priority: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<String>,
    #[serde(default)]
    pub initial_delay_sec: f32,
    #[serde(default = "default_cooldown_sec")]
    pub cooldown_sec: f32,
    #[serde(default = "default_max_duration")]
    pub max_duration_sec: f32,
    #[serde(default = "default_true")]
    pub interruptible: bool,
    pub when: TriggerPredicate,
    pub action: BehaviorAction,
    #[serde(
        default,
        alias = "onTickEffect",
        deserialize_with = "deserialize_effects_one_or_many"
    )]
    pub on_tick: Vec<BehaviorEffect>,
    #[serde(
        default,
        alias = "onCompleteEffect",
        deserialize_with = "deserialize_effects_one_or_many"
    )]
    pub on_complete: Vec<BehaviorEffect>,
    #[serde(
        default,
        alias = "onFailEffect",
        deserialize_with = "deserialize_effects_one_or_many"
    )]
    pub on_fail: Vec<BehaviorEffect>,
}
