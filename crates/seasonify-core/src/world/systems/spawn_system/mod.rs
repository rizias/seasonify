use super::persistence_system::persists_with_world;
use super::system_ctx::{
    SystemSideEffects, SystemTickCtx, TopologyState, monitor_dpi_scale, monitor_ground_local_y,
    remove_entity_cleanly,
};
use crate::config::{AmbientCadence, EditablePreset, PopulationRule};
use crate::geometry::{
    DesktopRectPx, LocalPointPx, MonitorInstanceId, MonitorState, WindowInstanceId, WindowSurface,
};
use crate::world::behavior::{MicroEventTriggerCtx, eval_trigger_predicate};
use crate::world::entity::{Anchor, EntityFlags, EntityInstance, SplitMix64, SurfaceRef};
use crate::world::gen_arena::{FlatSpatialGrid, GenArena, SpatialQuery};
use crate::world::registry::CompiledEntityDef;
use crate::world::types::{
    EntityCategory, EntityDef, EntityInstanceId, LocomotionSpec, RareSpawnDef, SpawnSurfaceKind,
    SpawnTransition, TimeOfDayFilter, TriggerPredicate,
};
use std::collections::HashMap;

mod dependent_gate_blocked;
mod gate_eval;
mod manages_as_flock;
mod pick_weighted_surface;
mod rare_clock;
mod surfaces;

pub(crate) use dependent_gate_blocked::*;
pub use gate_eval::*;
pub(crate) use manages_as_flock::*;
use pick_weighted_surface::*;
pub use rare_clock::*;
pub(crate) use surfaces::*;
