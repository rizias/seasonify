use crate::climate::{ClimateDirector, ClimateField};
use crate::config::{
    AppPreferences, ContentSelection, EditablePreset, EligibilityReason, EntityPopulationStatus,
    InactiveFrostConfig, MonitorSelection, PopulationRule, SceneComposition, SceneStatusResponse,
    WeatherStyle,
};
use crate::geometry::{
    CursorSample, DesktopObservation, DesktopRectPx, DisplayKey, MonitorInstanceId, MonitorState,
    SurfaceKey, VisibleSupport, WindowInstanceId, WorldPointPx,
};
use crate::packs::SeasonId;
use crate::render::{MonitorFrame, ParticleAppearance};
use crate::world::systems::cover_system::CoverTick;
use crate::world::systems::particle_system::{
    collision::ParticleStep,
    pool::{ParticlePool, ShedImpulse},
    weather::WeatherTick,
};
use crate::world::{ContentRegistry, WorldArena};
use std::collections::HashMap;
use std::sync::Arc;

mod fixed_tick;
mod new;
mod step_into;
mod test_seeding;
#[cfg(test)]
mod wind_tests;

pub use fixed_tick::*;

mod frame_builder;

mod perches;

pub mod persistence;

#[cfg(doctest)]
mod steady_state;

#[cfg(test)]
mod tests;
