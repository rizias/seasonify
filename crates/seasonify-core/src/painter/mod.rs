mod atmosphere;
mod decor;
#[cfg(test)]
mod particle_sprite_tests;
mod pixel_grid;
mod tint;

use std::convert::Infallible;

use self::pixel_grid::PixelGridTarget;
use crate::render::{
    AtmosphereVisual, EntityVisual, EntityVisualKind, MonitorFrame, RenderThemeId,
};
use crate::traits::{DrawTarget, ScenePainter};
use crate::world::{RigDrawContext, SpriteFrameDrawContext, draw_sprite_frame_with_context};

#[derive(Debug, Default, Clone)]
pub struct WinterScenePainter {
    scanline: Vec<f32>,
    ridge: Vec<(f32, f32)>,
    polygon: Vec<(f32, f32)>,
}

impl WinterScenePainter {
    pub const fn new() -> Self {
        Self {
            scanline: Vec::new(),
            ridge: Vec::new(),
            polygon: Vec::new(),
        }
    }

    fn draw_entity<T: DrawTarget>(
        ent: &EntityVisual,
        dpi_scale: f32,
        theme: RenderThemeId,
        target: &mut T,
    ) {
        let rig_scale = (dpi_scale * ent.scale).max(0.35);
        let sprite_scale = (dpi_scale * ent.scale).max(0.05);
        match &ent.visual {
            EntityVisualKind::Rig {
                rig, palette, pose, ..
            } => {
                crate::world::rig_painter::draw_equipped_rig(
                    target,
                    &RigDrawContext {
                        rig,
                        palette_overrides: palette,
                        entity_palette_by_theme: None,
                        theme,
                        pose,
                        origin: ent.pos,
                        scale: rig_scale,
                        flip_x: !ent.facing_right,
                    },
                    ent.attachment.as_deref(),
                    ent.alpha,
                );
            }
            EntityVisualKind::Sprite { atlas: Some(_), .. } => {
                Self::draw_sprite_entity(ent, sprite_scale, dpi_scale, theme, target);
            }
            EntityVisualKind::Sprite { atlas: None, .. } => {}
        }
    }

    fn draw_sprite_entity<T: DrawTarget>(
        ent: &EntityVisual,
        sprite_scale: f32,
        dpi_scale: f32,
        theme: RenderThemeId,
        target: &mut T,
    ) {
        let EntityVisualKind::Sprite {
            atlas: Some(atlas),
            frame_w_px,
            frame_h_px,
            col,
            row,
            pixel_art,
            squash,
            attachment_rig,
            attachment_offset_dip,
            worn_head,
            ..
        } = &ent.visual
        else {
            return;
        };
        let nearest_neighbor = *pixel_art || theme == RenderThemeId::PixelArt;
        draw_sprite_frame_with_context(
            target,
            &SpriteFrameDrawContext {
                atlas,
                frame_w_px: *frame_w_px,
                frame_h_px: *frame_h_px,
                col: *col,
                row: *row,
                anchor: ent.pos,
                scale: sprite_scale,
                squash: *squash,
                flip_x: !ent.facing_right,
                rotation_rad: ent.rotation_rad,
                alpha: ent.alpha,
                nearest_neighbor,
            },
        );
        if let Some(worn) = worn_head {
            Self::draw_worn_head(
                ent,
                worn,
                [*frame_w_px, *frame_h_px],
                sprite_scale,
                *squash,
                nearest_neighbor,
                target,
            );
        }
        Self::draw_sprite_attachment(
            ent,
            attachment_rig.as_deref(),
            *attachment_offset_dip,
            dpi_scale,
            theme,
            target,
        );
    }

    fn draw_sprite_attachment<T: DrawTarget>(
        ent: &EntityVisual,
        attachment_rig: Option<&crate::world::RigDef>,
        attachment_offset_dip: [f32; 2],
        dpi_scale: f32,
        theme: RenderThemeId,
        target: &mut T,
    ) {
        if let (Some(att_name), Some(att_rig)) = (ent.attachment.as_deref(), attachment_rig) {
            let dir = if ent.facing_right { 1.0 } else { -1.0 };
            let (sin_r, cos_r) = ent.rotation_rad.sin_cos();
            let lx = attachment_offset_dip[0] * dir * dpi_scale;
            let ly = attachment_offset_dip[1] * dpi_scale;
            let origin = crate::geometry::LocalPointPx {
                x: ent.pos.x + lx * cos_r - ly * sin_r,
                y: ent.pos.y + lx * sin_r + ly * cos_r,
            };
            crate::world::rig_painter::draw_equipped_rig(
                target,
                &RigDrawContext {
                    rig: att_rig,
                    palette_overrides: &std::collections::BTreeMap::default(),
                    entity_palette_by_theme: None,
                    theme,
                    pose: &crate::world::EvaluatedPose::default(),
                    origin,
                    scale: dpi_scale,
                    flip_x: !ent.facing_right,
                },
                Some(att_name),
                ent.alpha,
            );
        }
    }

    fn draw_worn_head<T: DrawTarget>(
        ent: &EntityVisual,
        worn: &crate::render::WornHeadVisual,
        frame_px: [u16; 2],
        sprite_scale: f32,
        squash: [f32; 2],
        nearest_neighbor: bool,
        target: &mut T,
    ) {
        let Some(hat_atlas) = worn.atlas.as_ref() else {
            return;
        };
        let dir = if ent.facing_right { 1.0 } else { -1.0 };
        let (sin_r, cos_r) = ent.rotation_rad.sin_cos();
        let dw = f32::from(frame_px[0]) * sprite_scale * squash[0];
        let dh = f32::from(frame_px[1]) * sprite_scale * squash[1];
        let eff_u = if ent.facing_right {
            worn.head_uv[0]
        } else {
            1.0 - worn.head_uv[0]
        };
        let lx = (eff_u - 0.5) * dw;
        let ly = (worn.head_uv[1] - 1.0) * dh;
        let head_anchor = crate::geometry::LocalPointPx {
            x: ent.pos.x + lx * cos_r - ly * sin_r,
            y: ent.pos.y + lx * sin_r + ly * cos_r,
        };
        let base_dim = f32::from(frame_px[0].min(frame_px[1])) * sprite_scale;
        let desired_hat_px = base_dim * 0.28 * worn.scale;
        let hat_scale = (desired_hat_px / f32::from(worn.frame_w_px.max(1))).max(0.05);
        let hat_rot = ent.rotation_rad + worn.rot_rad * dir;
        let (sin_h, cos_h) = hat_rot.sin_cos();
        let brim_drop = 0.20 * f32::from(worn.frame_h_px) * hat_scale;
        let draw_anchor = crate::geometry::LocalPointPx {
            x: head_anchor.x - brim_drop * sin_h,
            y: head_anchor.y + brim_drop * cos_h,
        };
        draw_sprite_frame_with_context(
            target,
            &SpriteFrameDrawContext {
                atlas: hat_atlas,
                frame_w_px: worn.frame_w_px,
                frame_h_px: worn.frame_h_px,
                col: 0,
                row: 0,
                anchor: draw_anchor,
                scale: hat_scale,
                squash: [1.0, 1.0],
                flip_x: !ent.facing_right,
                rotation_rad: hat_rot,
                alpha: ent.alpha,
                nearest_neighbor,
            },
        );
    }

    fn draw_all_layers<T: DrawTarget>(
        &mut self,
        frame: &MonitorFrame,
        scale: f32,
        origin: (f32, f32),
        target: &mut T,
    ) {
        if frame
            .atmosphere
            .iter()
            .any(|v| matches!(v, AtmosphereVisual::Tint { .. }))
        {
            let mut tinted = tint::TintTarget::new(target, &frame.atmosphere, origin);
            self.draw_scene(frame, scale, origin, &mut tinted);
        } else {
            self.draw_scene(frame, scale, origin, target);
        }
        for layer in &frame.atmosphere {
            match layer {
                AtmosphereVisual::WaveArc(wave) => Self::draw_wave_arc(wave, scale, target),
                AtmosphereVisual::FrostField(frost) => {
                    target.draw_frost_field(origin, frost);
                }
                _ => {}
            }
        }
    }

    fn draw_scene<T: DrawTarget>(
        &mut self,
        frame: &MonitorFrame,
        scale: f32,
        origin: (f32, f32),
        target: &mut T,
    ) {
        Self::draw_background_atmosphere_pass(frame, scale, origin, target);
        self.draw_back_cover_and_entities(frame, scale, target);
        self.draw_midground_actors_pass(frame, scale, target);
        Self::draw_foreground_pass(frame, scale, target);
        Self::draw_particles_and_overlays_pass(frame, scale, origin, target);
    }

    fn draw_background_atmosphere_pass<T: DrawTarget>(
        frame: &MonitorFrame,
        scale: f32,
        origin: (f32, f32),
        target: &mut T,
    ) {
        for layer in &frame.atmosphere {
            match layer {
                AtmosphereVisual::NightGlow {
                    center,
                    radius_px,
                    color_rgba,
                } => Self::draw_glow(*center, *radius_px, *color_rgba, target),
                AtmosphereVisual::Rainbow(arc) => Self::draw_rainbow_arc(arc, scale, target),
                AtmosphereVisual::CornerFrost(frost) => {
                    Self::draw_corner_frost(frost, origin, scale, target);
                }
                AtmosphereVisual::WindStreaks(streak) => {
                    Self::draw_wind_streak(streak, scale, target);
                }
                _ => {}
            }
        }
        for item in &frame.decor {
            Self::draw_decor(item, scale, frame.theme, target);
        }
    }

    fn draw_back_cover_and_entities<T: DrawTarget>(
        &mut self,
        frame: &MonitorFrame,
        scale: f32,
        target: &mut T,
    ) {
        let theme = frame.theme;
        for med in &frame.cover {
            self.draw_cover(med, scale, false, target);
        }
        for ent in &frame.entities {
            if ent.z_layer < 0 {
                Self::draw_entity(ent, scale, theme, target);
            }
        }
    }

    fn draw_midground_actors_pass<T: DrawTarget>(
        &mut self,
        frame: &MonitorFrame,
        scale: f32,
        target: &mut T,
    ) {
        for ent in &frame.entities {
            if (0..5).contains(&ent.z_layer) {
                Self::draw_entity(ent, scale, frame.theme, target);
            }
        }
        for med in &frame.cover {
            self.draw_cover(med, scale, true, target);
        }
    }

    fn draw_foreground_pass<T: DrawTarget>(frame: &MonitorFrame, scale: f32, target: &mut T) {
        let theme = frame.theme;
        for ent in &frame.entities {
            if (5..20).contains(&ent.z_layer) {
                Self::draw_entity(ent, scale, theme, target);
            }
        }
        for ent in &frame.entities {
            if ent.z_layer >= 20 {
                Self::draw_entity(ent, scale, theme, target);
            }
        }
    }

    fn draw_particles_and_overlays_pass<T: DrawTarget>(
        frame: &MonitorFrame,
        scale: f32,
        origin: (f32, f32),
        target: &mut T,
    ) {
        for particle in &frame.particles {
            Self::draw_particle(particle, scale, frame.theme, target);
        }
        for layer in &frame.atmosphere {
            if let AtmosphereVisual::StormCloud(cloud) = layer {
                Self::draw_storm_cloud(cloud, scale, target);
            }
        }
        for layer in &frame.atmosphere {
            if let AtmosphereVisual::Fog {
                height_px,
                drift_px,
                noise_scale,
                density,
                colors,
            } = layer
            {
                Self::draw_fog(
                    *height_px,
                    *drift_px,
                    *noise_scale,
                    *density,
                    *colors,
                    origin,
                    target,
                );
            }
        }
    }

    pub fn draw_at_origin<T: DrawTarget>(
        &mut self,
        frame: &MonitorFrame,
        target: &mut T,
        origin: (f32, f32),
    ) -> Result<(), Infallible> {
        target.clear_transparent();
        if frame.clear_surface {
            return Ok(());
        }

        let scale = (frame.dpi.x as f32 / 96.0).max(0.5);
        if frame.theme == RenderThemeId::PixelArt {
            let mut scanline = std::mem::take(&mut self.scanline);
            let mut px_target = PixelGridTarget::new(target, scale, origin, &mut scanline);
            self.draw_all_layers(frame, scale, origin, &mut px_target);
            self.scanline = scanline;
        } else {
            self.draw_all_layers(frame, scale, origin, target);
        }

        Ok(())
    }
}

impl<T: DrawTarget> ScenePainter<T> for WinterScenePainter {
    type Error = Infallible;

    fn draw(&mut self, frame: &MonitorFrame, target: &mut T) -> Result<(), Self::Error> {
        self.draw_at_origin(frame, target, (0.0, 0.0))
    }
}
