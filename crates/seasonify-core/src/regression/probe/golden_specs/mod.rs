use super::{mon_1080p_96dpi, step_n, win_rect};
use crate::config::{
    AppPreferences, ClimateMode, HolidayPolicy, PrecipitationMode, PresetDefinition,
};
use crate::geometry::{DesktopObservation, Dpi, LocalPointPx, MonitorInstanceId, SurfaceKey};
use crate::packs::SeasonId;
use crate::render::{CoverVisual, EntityVisual, EntityVisualKind, MonitorFrame, RenderThemeId};
use crate::simulation::SimulationWorld;
use crate::world::{AnimSlot, ContentRegistry, EntityDef, LocomotionSpec, SurfaceRenderStyle};
use serde::Deserialize;
use std::path::Path;

mod portrait_file;
mod seasonal_scene_frame;

pub(in crate::regression) use portrait_file::*;
pub(in crate::regression) use seasonal_scene_frame::*;
