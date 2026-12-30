use super::*;
use crate::{AppPreferences, DesktopObservation, FixedTick, SimInput, SimulationWorld};
use serde_json::{Value, json};
use std::sync::Arc;

mod duel_pack;
mod fast_shot_hits;
mod lethal_damage_detaches;

use duel_pack::*;
use fast_shot_hits::*;
