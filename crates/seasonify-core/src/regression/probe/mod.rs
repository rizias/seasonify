pub(super) mod golden_specs;
mod particle_pack_tests;
mod probe_harness;
mod probe_queries;
mod world;

pub(super) use probe_harness::{
    REGRESSION_SEEDS, TaskbarEdge, dual_4k_125_and_left_1080p_100, mon_1080p_96dpi,
    mon_with_taskbar_edge, render_into_surface, render_to_surface, render_to_work_area_surface,
    seed_ground_snow, seed_window_snow, step_dt, step_n, win_fullscreen, win_maximized,
    win_minimized, win_rect, win_with_gen,
};

use crate::geometry::{Dpi, LocalPointPx, MonitorInstanceId};
use crate::render::{AtmosphereVisual, MonitorFrame, RenderThemeId};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ObservedEntity<'a> {
    pub catalog_id: String,
    pub tags: crate::world::TagMask,
    pub pos: LocalPointPx,
    pub facing_right: bool,
    pub scale: f32,
    pub rotation_rad: f32,
    pub z_layer: i8,
    pub stage: u8,
    pub airborne: bool,
    pub sleeping: bool,
    pub happy: bool,
    pub charging: bool,
    pub sheltered: bool,
    pub emerge_frac: f32,
    pub carrying_kind: Option<&'a str>,
    pub part_count: usize,
    pub pose_tag: &'a str,
}

impl ObservedEntity<'_> {
    pub(super) fn base(catalog_id: String, pos: LocalPointPx, z_layer: i8) -> Self {
        Self {
            catalog_id,
            tags: crate::world::TagMask::EMPTY,
            pos,
            facing_right: true,
            scale: 1.0,
            rotation_rad: 0.0,
            z_layer,
            stage: 0,
            airborne: false,
            sleeping: false,
            happy: false,
            charging: false,
            sheltered: false,
            emerge_frac: 1.0,
            carrying_kind: None,
            part_count: 1,
            pose_tag: "idle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ObservedParticle<'a> {
    pub id: &'a str,
    pub kind: &'a str,
    pub pos: LocalPointPx,
    pub alpha: f32,
    pub size: f32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct FrameProbe<'a> {
    pub(super) frame: &'a MonitorFrame,
}

impl<'a> FrameProbe<'a> {
    pub(super) const fn new(frame: &'a MonitorFrame) -> Self {
        Self { frame }
    }

    pub(super) const fn target(&self) -> MonitorInstanceId {
        self.frame.target
    }

    pub(super) const fn width_px(&self) -> u32 {
        self.frame.width_px
    }

    pub(super) const fn height_px(&self) -> u32 {
        self.frame.height_px
    }

    pub(super) const fn dpi(&self) -> Dpi {
        self.frame.dpi
    }

    pub(super) const fn theme(&self) -> RenderThemeId {
        self.frame.theme
    }

    pub(super) const fn clear_surface(&self) -> bool {
        self.frame.clear_surface
    }

    pub(super) fn night_lights_active(&self) -> bool {
        self.frame
            .atmosphere
            .iter()
            .any(|layer| matches!(layer, AtmosphereVisual::NightGlow { .. }))
    }
}
