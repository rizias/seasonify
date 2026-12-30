use crate::geometry::LocalPointPx;
use crate::packs::parse_hex_rgb;
use crate::render::RenderThemeId;
use crate::traits::{ColorRgba, DrawTarget};
use crate::world::animation::{EvaluatedBone, EvaluatedPose};
use crate::world::atlas::{DecodedAtlas, SpriteDrawParams};
use crate::world::types::{
    BoneShape, GradientStop, LightLayer, MAX_RIG_BONES, PathSegment, RigDef, ShapeFill,
    ThemePaletteMap,
};
use std::collections::BTreeMap;

mod arc_shape;
mod bone_shape;
#[cfg(test)]
mod tests;
mod world_bone_transform;

pub use arc_shape::*;
use bone_shape::*;
pub use world_bone_transform::*;
