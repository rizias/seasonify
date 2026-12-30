use super::loader::{
    bounded_error, is_valid_pack_identifier, is_valid_region_code_or_star, preview,
    read_bounded_utf8_pack_file, validate_tag_capacity,
};
use super::{ContentRegistry, MAX_PACK_FILE_BYTES, TagInterner};
use crate::packs::parse_hex_rgb;
use crate::world::atlas::{MAX_ATLAS_DIM_PX, SpriteAtlasStore, validate_relative_sheet_path};
use crate::world::types::{
    AnchorSocketDef, AnimationClip, AtmosphereLayerDef, AtmosphereLayerSpec, BehaviorAction,
    BehaviorEffect, BehaviorRuleDef, BlueprintDef, DecorDef, DecorKind, DropLocation, EmitterDef,
    EntityDef, HealthDef, LifecycleDef, LocomotionSpec, MAX_BLUEPRINT_DEPTH,
    MAX_BLUEPRINT_PARTS_V3, MAX_DURATION_SEC, MAX_PACK_RULE_PRIORITY, MAX_PREDICATE_DEPTH,
    MAX_PREDICATE_NODES, MAX_RADIUS_DIP, MAX_RULE_DURATION_SEC, MAX_SPEED_DIP_S,
    MIN_RULE_COOLDOWN_SEC, PACK_V3_SCHEMA_VERSION, PackFileV3, ParticleDef, ParticleShapeSpec,
    PatrolWaypoints, RigDef, SpawnRule, SpawnTransition, StageCondition, SurfaceMediumDef,
    TargetImpulse, TriggerPredicate, VisualAssetRef, WeatherMappingDef,
};
use crate::world::{MAX_ENTITY_BEHAVIORS, MAX_ENTITY_SOCKETS, MAX_TAG_BITS};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

mod actions;
mod blueprint;
mod decor;
mod health;
mod locomotion;
mod on_disk;
mod palette_sizes;
mod spawn_node;
mod table_limit;
mod unguarded_entity_spawns;

use actions::*;
use blueprint::*;
use decor::*;
pub(crate) use health::*;
use locomotion::*;
pub(crate) use on_disk::*;
use palette_sizes::*;
pub(crate) use spawn_node::*;
pub use table_limit::*;
pub use unguarded_entity_spawns::*;

#[cfg(test)]
mod tests;
