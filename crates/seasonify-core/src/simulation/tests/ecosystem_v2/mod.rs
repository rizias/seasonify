use super::assembly_fixtures::*;
use super::pose;
use super::{make_monitor, make_win};
use crate::config::PresetDefinition;
use crate::geometry::DesktopPointPx;
use crate::render::{AtmosphereVisual, EntityVisual, EntityVisualKind};
use crate::simulation::*;
use crate::world::DecorKind;
use crate::world::entity::ConstructionMotion;
use crate::world::entity::perch::FlightArc;

mod minimize_and_freeze;
mod resting_hat_and_plow;
mod scene_composition;
mod selected_rig_bird;
mod spruce_flora;
mod step_once;

use resting_hat_and_plow::*;
use step_once::*;
