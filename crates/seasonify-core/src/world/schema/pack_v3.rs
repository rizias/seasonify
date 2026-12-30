use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::packs::SeasonId;

use super::default_true;
use super::entity_v3::{BlueprintDef, EntityCategory, EntityDef};
use super::rig_v3::{AnimationClip, RigDef};
use super::world_layers_v3::{
    AtmosphereLayerDef, DecorDef, ParticleDef, SurfaceMediumDef, WeatherMappingDef,
};

pub const PACK_V3_SCHEMA_VERSION: u32 = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackKind {
    #[default]
    Addon,
    World,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackUiSummary {
    pub pack_id: String,
    pub names: BTreeMap<String, String>,
    pub version: String,
    pub kind: PackKind,
    pub built_in: bool,
    pub toggles: Vec<PackToggleSummary>,
}

pub type PackMetadata = PackUiSummary;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackToggleSummary {
    pub id: String,
    pub names: BTreeMap<String, String>,
    pub default: bool,
    pub legacy_layer_field: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackTagDef {
    pub id: String,
    #[serde(default)]
    pub descriptions: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackToggleDef {
    #[serde(skip)]
    pub pack_index: super::PackIndex,
    pub id: String,
    pub names: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub default: bool,
    #[serde(default)]
    pub legacy_layer_field: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CategorySelection {
    #[default]
    Auto,
    Disabled,
    Only {
        ids: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarOverlayDef {
    pub id: String,
    pub names: BTreeMap<String, String>,
    #[serde(default)]
    pub day_of_year_range: Option<[u16; 2]>,
    #[serde(default)]
    pub seasons: Vec<SeasonId>,
    #[serde(default)]
    pub regions: Vec<String>,
    #[serde(default)]
    pub particle_color_hex: Option<String>,
    #[serde(default)]
    pub entity_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackFileV3 {
    pub schema_version: u32,
    pub pack_id: String,
    #[serde(default)]
    pub kind: PackKind,
    pub names: BTreeMap<String, String>,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub regions: Vec<String>,
    #[serde(default)]
    pub seasons: Vec<SeasonId>,
    #[serde(default)]
    pub tags: Vec<PackTagDef>,
    #[serde(default)]
    pub toggles: Vec<PackToggleDef>,
    #[serde(default)]
    pub particles: Vec<ParticleDef>,
    #[serde(default)]
    pub weather: Vec<WeatherMappingDef>,
    #[serde(default)]
    pub surface_media: Vec<SurfaceMediumDef>,
    #[serde(default)]
    pub decor: Vec<DecorDef>,
    #[serde(default)]
    pub atmosphere: Vec<AtmosphereLayerDef>,
    #[serde(default)]
    pub rigs: Vec<RigDef>,
    #[serde(default)]
    pub animations: Vec<AnimationClip>,
    #[serde(default)]
    pub blueprints: Vec<BlueprintDef>,
    #[serde(default)]
    pub entities: Vec<EntityDef>,
    #[serde(default)]
    pub calendar_overlays: Vec<CalendarOverlayDef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItemSummary {
    pub id: String,
    pub pack_id: String,
    pub category: EntityCategory,
    pub names: BTreeMap<String, String>,
    pub region_labels: BTreeMap<String, String>,
    pub regions: Vec<String>,
    pub seasons: Vec<SeasonId>,
    pub tags: Vec<String>,
    pub built_in: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityPreviewData {
    pub entity_id: String,
    pub width_px: u16,
    pub height_px: u16,
    pub png_base64: String,
}
