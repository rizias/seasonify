use super::particle_system::ParticleEmission;
use super::{
    DecorCutEvent, ParticleBurstEvent, SystemSideEffects, SystemTickCtx, TopologyState,
    monitor_dpi_scale, remove_entity_cleanly,
};
use crate::config::WeatherStyle;
use crate::geometry::{
    LocalPointPx as Point, MonitorInstanceId, MonitorState, SurfaceKey, WindowInstanceId,
};
use crate::world::entity::components::CutPiece;
use crate::world::{
    DecorDef, DecorId, DecorKind, DecorWhenDef, EntityInstance, GenArena, HangerDecorSpec,
    LocomotionState, ParticleId, SpawnSurfaceKind, StrandDecorSpec,
};
use geometry::{Edge, Spring, Wire, contact};
use std::collections::HashMap;

mod decor_field;
mod key;

pub use key::*;

mod geometry;

mod visuals;
