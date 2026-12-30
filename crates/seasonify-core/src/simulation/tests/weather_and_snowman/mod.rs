use super::assembly_fixtures::*;
use super::pose;
use super::{make_monitor, make_win};
use crate::config::{PrecipitationMode, PresetDefinition};
use crate::geometry::DesktopPointPx;
use crate::render::{AtmosphereVisual, EntityVisual, EntityVisualKind};
use crate::simulation::*;
use crate::world::DecorKind;

mod shake_off_edge;
mod snowplow_and_drifts;
mod weather_style_thaw;
mod window_drag_brush;

use weather_style_thaw::*;
