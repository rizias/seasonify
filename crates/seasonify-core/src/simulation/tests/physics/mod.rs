use super::pose;
use super::{make_monitor, make_win};
use crate::config::PresetDefinition;
use crate::geometry::{DesktopPointPx, DisplayKey, Dpi, WindowSurface};
use crate::simulation::*;
use crate::world::DecorKind;

mod active_window_sweeping;
mod cut_piece_shatters;
mod minimizing_window_drops;
mod occlusion_and_taskbar;
mod pending_foreground;
mod real_4k_125pct;

use cut_piece_shatters::*;
use minimizing_window_drops::*;
use occlusion_and_taskbar::*;
