use super::behavior_v3::BehaviorEffect;
use super::{MAX_DURATION_SEC, MAX_RADIUS_DIP, ThemePaletteMap, default_one_f32, default_true};
use crate::packs::parse_hex_rgb;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

mod anim_slot;
mod loop_mode;
mod sprite_frame_key;

pub use anim_slot::*;
pub use loop_mode::*;
pub use sprite_frame_key::*;
