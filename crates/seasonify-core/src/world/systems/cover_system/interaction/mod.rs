use super::{CoverField, CoverTick, Strip, Visibility};
use crate::geometry::{
    CursorSample, DesktopRectPx, MonitorState, SurfaceKey, WindowInstanceId, WorldPointPx,
};
use crate::world::systems::particle_system::pool::{
    MAX_SLABS_PER_MONITOR, ParticlePool, ShedImpulse,
};
use crate::world::{EntityDefId, ParticleId, SurfaceMediumDef, WorldCommand, WorldCommandBuffer};

mod cursor_brush_stroke;
mod shed_entity;
mod strip;

use cursor_brush_stroke::*;
use shed_entity::*;
