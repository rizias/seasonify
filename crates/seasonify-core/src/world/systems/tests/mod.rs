use crate::config::{
    AppPreferences, ClimateMode, EditablePreset, PrecipitationMode, PresetDefinition,
    SolarRhythmMode,
};
use crate::geometry::{
    DesktopObservation, DesktopRectPx, DisplayKey, Dpi, MonitorInstanceId, MonitorState,
    WindowGeometry, WindowInstanceId, WindowSurface,
};
use crate::packs::SeasonId;
use crate::render::MonitorFrame;
use crate::simulation::{FixedTick, SimInput, SimulationWorld};
use crate::world::entity::{Anchor, EventPhase};
use crate::world::registry::ContentRegistry;
use crate::world::types::{CategorySelection, EntityCategory};
use std::sync::Arc;
use std::time::Instant;

mod built_in_cover;
mod capture_filin_solo;
mod capture_rust_hat;
mod concurrent_flights;
mod hedgehog_tale_addon;
mod hedgehog_tale_tea;
mod icicle_tip_swipe;
mod interact_animation;
mod lifecycle_blueprint_pack;
mod pack_deposition;
mod percher_motion;
mod rng_isolation_pack;
mod sprite_gait_qa;
mod two_hundred_birds;
mod walker_and_locomotion;

use built_in_cover::*;
use capture_filin_solo::*;
use capture_rust_hat::*;
use concurrent_flights::*;
use hedgehog_tale_addon::*;
use pack_deposition::*;
use percher_motion::*;
use sprite_gait_qa::*;
use two_hundred_birds::*;
use walker_and_locomotion::*;
