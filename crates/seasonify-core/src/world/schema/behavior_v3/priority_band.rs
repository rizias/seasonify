use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PriorityBand {
    Goal,
    Reactive,
    System,
}

impl PriorityBand {
    pub const fn from_priority(p: u8) -> Self {
        match p {
            0..=99 => Self::Goal,
            100..=199 => Self::Reactive,
            200..=255 => Self::System,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetClaimMode {
    #[default]
    Shared,
    Exclusive,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UndockMode {
    #[default]
    FlyAway,
    HopOff,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FleeMode {
    #[default]
    FlyAway,
    HopAway,
    Burrow,
    RunAway,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HostWindowTrigger {
    Minimized,
    Shaken,
    Dragged,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DayNightPhase {
    Day,
    Night,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WeatherFilter {
    Calm,
    Thaw,
    Blizzard,
    Snow,
    Rain,
    Drizzle,
    Storm,
    Leaves,
    Clear,
    Fog,
}

impl WeatherFilter {
    pub const fn matches_runtime(self, style: WeatherStyle, season: SeasonId) -> bool {
        match self {
            Self::Calm | Self::Clear => matches!(style, WeatherStyle::Calm),
            Self::Thaw | Self::Fog => matches!(style, WeatherStyle::Thaw),
            Self::Blizzard => matches!(style, WeatherStyle::Blizzard),
            Self::Snow => {
                matches!(season, SeasonId::Winter)
                    && matches!(style, WeatherStyle::Calm | WeatherStyle::Blizzard)
            }
            Self::Rain | Self::Drizzle | Self::Storm => {
                matches!(style, WeatherStyle::Thaw)
                    || (!matches!(season, SeasonId::Winter)
                        && matches!(style, WeatherStyle::Blizzard))
            }
            Self::Leaves => matches!(season, SeasonId::Autumn),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TriggerPredicate {
    #[default]
    Always,
    NearEntityWithTag {
        tag: String,
        radius_dip: f32,
        #[serde(default)]
        requires_free_socket: Option<SocketKind>,
    },
    EntityWithTagApproaching {
        tag: String,
        radius_dip: f32,
    },
    CursorWithin {
        radius_dip: f32,
        #[serde(default)]
        max_cursor_speed_dip_s: Option<f32>,
    },
    SurfaceMediumAbove {
        medium: String,
        min_depth_dip: f32,
    },
    WeatherMatches {
        #[serde(default)]
        styles: Vec<WeatherFilter>,
        #[serde(default)]
        seasons: Vec<SeasonId>,
    },
    HostWindowEvent {
        event: HostWindowTrigger,
    },
    IdleFor {
        min_sec: f32,
    },
    TimeOfDay {
        #[serde(alias = "value", alias = "time", alias = "timeOfDay", alias = "window")]
        phase: DayNightPhase,
    },
    StageIs {
        stage: String,
    },
    HasCharge {
        #[serde(default = "default_one_u8")]
        min: u8,
    },
    #[serde(alias = "hp_below")]
    HpBelow {
        fraction: f32,
    },
    #[serde(alias = "hp_above")]
    HpAbove {
        fraction: f32,
    },
    Health {
        #[serde(default)]
        min_fraction: f32,
        #[serde(default = "default_one_f32")]
        max_fraction: f32,
    },
    Carrying {
        #[serde(default)]
        tag: Option<String>,
    },
    AssemblyMissing {
        #[serde(default)]
        blueprint_tag: Option<String>,
    },
    Chance {
        per_sec: f32,
    },
    All {
        items: Vec<TriggerPredicate>,
    },
    Any {
        items: Vec<TriggerPredicate>,
    },
    Not {
        inner: Box<TriggerPredicate>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DropLocation {
    #[default]
    Here,
    Socket {
        target_tag: String,
        socket_kind: SocketKind,
    },
}

impl<'de> Deserialize<'de> for DropLocation {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(
            tag = "kind",
            rename_all = "camelCase",
            rename_all_fields = "camelCase"
        )]
        enum TaggedDrop {
            Here,
            Socket {
                target_tag: String,
                socket_kind: SocketKind,
            },
        }
        let val = serde_json::Value::deserialize(deserializer)?;
        if let Some(s) = val.as_str() {
            if s == "here" {
                return Ok(Self::Here);
            }
            return Err(de::Error::unknown_variant(s, &["here", "socket"]));
        }
        match serde_json::from_value::<TaggedDrop>(val).map_err(de::Error::custom)? {
            TaggedDrop::Here => Ok(Self::Here),
            TaggedDrop::Socket {
                target_tag,
                socket_kind,
            } => Ok(Self::Socket {
                target_tag,
                socket_kind,
            }),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PatrolWaypoints {
    #[default]
    Surface,
    Band {
        #[serde(default)]
        min_fraction: f32,
        #[serde(default = "super::super::default_one_f32")]
        max_fraction: f32,
    },
}

impl<'de> Deserialize<'de> for PatrolWaypoints {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(
            tag = "kind",
            rename_all = "camelCase",
            rename_all_fields = "camelCase"
        )]
        enum TaggedWaypoints {
            Surface,
            Band {
                #[serde(default)]
                min_fraction: f32,
                #[serde(default = "super::super::default_one_f32")]
                max_fraction: f32,
            },
        }
        let val = serde_json::Value::deserialize(deserializer)?;
        if let Some(s) = val.as_str() {
            return match s {
                "surface" => Ok(Self::Surface),
                "band" => Ok(Self::Band {
                    min_fraction: 0.0,
                    max_fraction: 1.0,
                }),
                other => Err(de::Error::unknown_variant(other, &["surface", "band"])),
            };
        }
        match serde_json::from_value::<TaggedWaypoints>(val).map_err(de::Error::custom)? {
            TaggedWaypoints::Surface => Ok(Self::Surface),
            TaggedWaypoints::Band {
                min_fraction,
                max_fraction,
            } => Ok(Self::Band {
                min_fraction,
                max_fraction,
            }),
        }
    }
}

pub(super) const fn default_stop_dist_dip() -> f32 {
    18.0
}

pub(super) const fn default_travel_sec() -> f32 {
    6.0
}

pub(super) const fn default_search_radius_dip() -> f32 {
    320.0
}

pub(super) const fn default_proj_range_dip() -> f32 {
    480.0
}

pub(crate) fn deserialize_target_tags<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Tags {
        One(String),
        Many(Vec<String>),
    }

    Ok(match Tags::deserialize(deserializer)? {
        Tags::One(tag) => vec![tag],
        Tags::Many(tags) => tags,
    })
}

pub(super) const fn default_burst_interval_sec() -> f32 {
    0.15
}

pub(super) const fn default_keep_dist_dip() -> f32 {
    48.0
}
