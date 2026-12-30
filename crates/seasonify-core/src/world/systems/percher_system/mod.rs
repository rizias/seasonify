use super::system_ctx::remove_entity_cleanly;
use crate::geometry::{
    CursorSample, MonitorInstanceId, MonitorState, SurfaceKey, VisibleSupport, WindowInstanceId,
    WorldPointPx,
};
use crate::occlusion::ground_baseline_for_monitor;
use crate::world::entity::EntityFlags;
use crate::world::entity::perch::{Delivery, FlightArc, PerchActivity, PerchMotion};
use crate::world::{
    ContentRegistry, EntityDefId, EntityInstance, EventPhase, GenArena, LocomotionSpec,
    LocomotionState, MotionIntent, PercherFlightStyle, PercherGroundGait, VisualAssetRef,
};

mod advance_flight;
mod advance_motion;
mod excavate_part;
mod moving_percher;
mod nearest_on_hovered;
#[cfg(test)]
mod tests;
mod world_position;

use advance_flight::*;
pub(crate) use advance_motion::*;
use excavate_part::*;
pub(crate) use moving_percher::*;
use nearest_on_hovered::*;
use world_position::*;
