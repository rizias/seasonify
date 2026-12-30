use super::thumbnails::render_entity_thumbnail;
use super::validator::{KnownContentIndex, parse_and_validate_pack_v3, parse_external_pack_json};
use super::{
    CachedPack, CompiledEmitterSummary, CompiledEntityDef, CompiledRuleSummary, CompiledSocketDef,
    CompiledStageSummary, ContentRegistry, MAX_PACK_FILE_BYTES, TagInterner,
};
use crate::packs::{
    FaunaPackSummary, MAX_EXTERNAL_PACKS, MAX_PACK_WARNINGS, MAX_SCANNED_PACK_FILES,
};
use crate::painter::WinterScenePainter;
use crate::world::atlas::SpriteAtlasStore;
use crate::world::entity::{EntityFlags, TagMask};
use crate::world::types::{
    AnimationClip, AtmosphereId, BlueprintId, ClipId, DecorId, EntityDef, EntityDefId, MediumId,
    PackFileV3, PackIndex, ParticleId, RigId, ToggleId, VisualAssetRef,
};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

mod compile;
mod content_registry;
mod core_metadata;
mod spawn_tags;

pub use core_metadata::*;
pub(crate) use spawn_tags::*;
