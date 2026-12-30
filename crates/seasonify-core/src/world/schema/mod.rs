use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub mod behavior_v3;
pub mod entity_v3;
pub mod pack_v3;
pub mod rig_v3;
pub mod world_layers_v3;

pub const MAX_ACTIVE_ENTITIES: usize = 128;
pub const MAX_EXTERNAL_PACK_ENTITIES: usize = 2048;
pub const MAX_PREDICATE_DEPTH: usize = 4;
pub const MAX_PREDICATE_NODES: usize = 32;
pub const MAX_BLUEPRINT_PARTS_V3: usize = 256;
pub const MAX_BLUEPRINT_DEPTH: usize = 4;
pub const MAX_SPEED_DIP_S: f32 = 20_000.0;
pub const MAX_RADIUS_DIP: f32 = 10_000.0;
pub const MAX_DURATION_SEC: f32 = 86_400.0;
pub const MIN_RULE_COOLDOWN_SEC: f32 = 0.1;
pub const MAX_RULE_DURATION_SEC: f32 = 600.0;
pub const MAX_PACK_RULE_PRIORITY: u8 = 199;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TagId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EntityDefId(pub u16);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PackIndex(pub(crate) u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ClipId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RigId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SpriteSheetId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MediumId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BlueprintId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ParticleId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ToggleId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DecorId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AtmosphereId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityInstanceId {
    pub slot: u32,
    pub generation: u32,
}

pub(crate) const fn default_true() -> bool {
    true
}

pub(crate) const fn default_one_u8() -> u8 {
    1
}

pub(crate) const fn default_one_u16() -> u16 {
    1
}

pub(crate) const fn default_one_f32() -> f32 {
    1.0
}

pub type ThemePaletteMap = BTreeMap<String, BTreeMap<String, String>>;

pub use self::behavior_v3::*;
pub use self::entity_v3::*;
pub use self::pack_v3::*;
pub use self::rig_v3::*;
pub use self::world_layers_v3::*;
