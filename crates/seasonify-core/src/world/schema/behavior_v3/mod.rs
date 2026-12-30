use super::entity_v3::SocketKind;
use super::{default_one_f32, default_one_u8, default_true};
use crate::config::WeatherStyle;
use crate::packs::SeasonId;
use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};

mod behavior_action;
mod effects_serde;
mod priority_band;

pub use behavior_action::*;
use effects_serde::*;
pub use priority_band::*;
