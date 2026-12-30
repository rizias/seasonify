use super::*;
use crate::config::{ClimateMode, PrecipitationMode, PresetDefinition, SolarRhythmMode};
use crate::geometry::{
    DesktopPointPx, DesktopRectPx, DisplayKey, Dpi, LocalPointPx, WindowGeometry, WindowInstanceId,
};
use crate::offscreen::{SoftwareSurface, encode_png_rgba};
use crate::painter::WinterScenePainter;
use crate::render::{EntityVisualKind, MonitorFrame, RenderThemeId};
use crate::traits::ScenePainter;
use crate::world::{EntityCategory, EntityInstanceId, LocomotionState};
use crate::{CategorySelection, SeasonId};

mod arena_headroom_guard;
mod debris_and_ecosystem;
mod emit_entities_snapshot;
mod flock;
mod interactions;

use debris_and_ecosystem::*;
use emit_entities_snapshot::*;
