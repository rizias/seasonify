use super::{SystemTickCtx, TopologyState, VisualWaveEvent, monitor_dpi_scale};
use crate::climate::ClimateField;
use crate::config::{EditablePreset, InactiveFrostMode, WeatherStyle};
use crate::geometry::{
    CursorSample, DesktopPointPx, DesktopRectPx, LocalPointPx, MonitorInstanceId, MonitorState,
    WindowSurface,
};
use crate::render::{
    AtmosphereVisual, CornerFrostVisual, FROST_GRID_CELLS, FROST_GRID_COLS, FROST_GRID_ROWS,
    FrostCells, FrostDoodleStamp, FrostFieldVisual, RainbowArcVisual, StormCloudVisual,
    WaveArcVisual,
};
use crate::world::registry::atmosphere::{ClimateFilter, LayerColors, LayerMask};
use crate::world::{
    AtmosphereLayerDef, AtmosphereLayerSpec as Spec, ContentRegistry, TimeOfDayFilter, ToggleId,
};
use std::collections::HashMap;
use std::sync::Arc;
use weather::{CloudCell, Wind};

mod atmosphere_field;
use atmosphere_field::Conditions;
mod inactive_frost_state;
mod layer_state;

pub use atmosphere_field::*;
use layer_state::*;

mod weather;

#[cfg(test)]
mod tests;
