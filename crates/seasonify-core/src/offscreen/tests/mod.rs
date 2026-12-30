use super::*;
use crate::config::{AppPreferences, PresetDefinition};
use crate::geometry::{
    CursorSample, DesktopObservation, DesktopPointPx, DesktopRectPx, DisplayKey, Dpi,
    MonitorInstanceId, MonitorState, SurfaceKey, WindowGeometry, WindowInstanceId, WindowSurface,
};
use crate::painter::WinterScenePainter;
use crate::simulation::{FixedTick, SimInput, SimulationWorld};
use crate::traits::ScenePainter;
use crate::world::DecorKind;

mod ecosystem_phase2;
mod four_seasons_render;
mod make_win;
mod pose_showcase;

use ecosystem_phase2::*;
use make_win::*;
use pose_showcase::*;
