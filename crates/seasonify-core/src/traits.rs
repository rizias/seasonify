use thiserror::Error;

use crate::config::{AppPreferences, PresetDefinition, Revision};
use crate::geometry::{DesktopObservation, MonitorInstanceId, MonitorState};
use crate::render::{FrostFieldVisual, MonitorFrame};
use crate::world::{DecodedAtlas, SpriteDrawParams};

#[derive(Debug, Error)]
pub enum TrackError {
    #[error("desktop input/enumeration temporarily unavailable")]
    DesktopUnavailable,
    #[error("platform error: {0}")]
    Platform(String),
}

pub trait WindowTracker {
    fn poll_observation(&mut self) -> Result<DesktopObservation, TrackError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayWindowPolicy {
    pub topmost: bool,
    pub no_activate: bool,
    pub input_passthrough: bool,
    pub tool_window: bool,
    pub exclude_from_capture: bool,
}

impl OverlayWindowPolicy {
    pub const fn live_overlay(exclude_from_capture: bool) -> Self {
        Self {
            topmost: true,
            no_activate: true,
            input_passthrough: true,
            tool_window: true,
            exclude_from_capture,
        }
    }

    pub const fn sandbox_window() -> Self {
        Self {
            topmost: false,
            no_activate: false,
            input_passthrough: false,
            tool_window: false,
            exclude_from_capture: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureStatus {
    Applied,
    UnsupportedOs,
    Failed,
}

pub trait OverlayHost {
    type Error;

    fn reconcile(
        &mut self,
        topology_epoch: u64,
        monitors: &[MonitorState],
        policy: OverlayWindowPolicy,
    ) -> Result<Vec<(MonitorInstanceId, CaptureStatus)>, Self::Error>;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorRgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorRgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn from_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    #[must_use]
    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }
}

pub trait DrawTarget {
    fn width_px(&self) -> u32;
    fn height_px(&self) -> u32;
    fn clear_transparent(&mut self);
    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: ColorRgba);
    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, color: ColorRgba);
    fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: ColorRgba);
    fn fill_polygon(&mut self, points: &[(f32, f32)], color: ColorRgba);
    fn stroke_polyline(&mut self, points: &[(f32, f32)], width: f32, color: ColorRgba);

    fn draw_snowflake_sprite(&mut self, _cx: f32, _cy: f32, _radius: f32, _alpha: f32) -> bool {
        false
    }

    fn draw_sprite(&mut self, _atlas: &DecodedAtlas, _params: SpriteDrawParams) -> bool {
        false
    }

    fn draw_frost_field(&mut self, _origin: (f32, f32), _frost: &FrostFieldVisual) -> bool {
        false
    }
}

pub trait ScenePainter<T: DrawTarget> {
    type Error;

    fn draw(&mut self, frame: &MonitorFrame, target: &mut T) -> Result<(), Self::Error>;
}

pub trait Presenter {
    type Error;

    fn present(&mut self, monitor: MonitorInstanceId) -> Result<(), Self::Error>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedDocument {
    pub revision: Revision,
    pub preferences: AppPreferences,
    pub user_presets: Vec<PresetDefinition>,
}

pub trait ConfigStore {
    type Error;

    fn load(&self) -> Result<CommittedDocument, Self::Error>;
    fn commit(&self, expected: Revision, next: &CommittedDocument)
    -> Result<Revision, Self::Error>;
}
