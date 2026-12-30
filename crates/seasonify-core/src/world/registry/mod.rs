use crate::config::{ContentSelection, SceneComposition, WeatherSource};
use crate::packs::{FaunaPackSummary, SeasonId};
use crate::world::atlas::{DecodedAtlas, SpriteAtlasStore};
use crate::world::entity::{EntityFlags, TagMask};
use crate::world::types::{
    AnimSlot, AnimationClip, AtmosphereId, AtmosphereLayerDef, BlueprintDef, BlueprintId,
    CatalogItemSummary, ClipId, DecorDef, DecorId, EntityCategory, EntityDef, EntityDefId,
    EntityPreviewData, GenomeRanges, LocomotionSpec, MediumId, PackFileV3, PackIndex, PackKind,
    PackMetadata, PackToggleDef, ParticleDef, ParticleId, RigDef, RigId, SocketKind, SpriteSheetId,
    SurfaceMediumDef, TagId, ToggleId, WeatherMappingDef,
};
pub use loader::read_bounded_utf8_pack_file as read_bounded_utf8_file;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
pub use validator::{KnownContentIndex, PackValidationReport, validate_pack_file};

mod content_registry;
mod queries;
mod tag_interner;

pub use content_registry::*;
pub use tag_interner::*;

pub(crate) mod atmosphere;

pub(crate) mod loader;

mod thumbnails;

pub(crate) mod validator;

#[cfg(test)]
mod limits_tests;

#[cfg(test)]
mod tests;
