use crate::climate::ClimateField;
use crate::config::{AmbientCadence, EditablePreset};
use crate::geometry::{CursorSample, MonitorInstanceId, MonitorState, WindowSurface, WorldPointPx};
use crate::render::{AtmosphereVisual, CoverVisual, DecorVisual, EntityVisual};
use crate::world::entity::{EntityInstance, WorldCommandBuffer};
use crate::world::gen_arena::{
    DEFAULT_ARENA_CAPACITY, FlatSpatialGrid, GenArena, clamp_arena_capacity,
};
use crate::world::registry::{CompiledEntityDef, ContentRegistry};
use crate::world::systems::atmosphere_system::AtmosphereField;
use crate::world::systems::command_system::release_reloaded_socket;
use crate::world::systems::cover_system::{CoverField, CoverTick};
use crate::world::systems::decor_system::DecorField;
use crate::world::systems::particle_system::ParticleEmission;
use crate::world::systems::percher_system::{DesktopFlock, PerchContext};
use crate::world::systems::system_ctx::{bind_behavior, remove_entity_cleanly, stage_tags};
use crate::world::systems::{
    PersistenceState, SystemSideEffects, SystemTickCtx, TopologyState, anchor_system,
    animation_system, append_arena_entities_to_grid, apply_commands, atmosphere_system,
    brain_system, cover_system, decor_system, lifecycle_system, locomotion_system, particle_system,
    persistence_tick, purge_monitors_not_in, reconcile_topology, spawn_system,
};

mod arena_step_context;
mod new;
mod step_with_emissions;

pub use arena_step_context::*;
use step_with_emissions::*;

#[cfg(test)]
mod tests;
