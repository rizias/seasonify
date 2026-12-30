use super::*;

pub(super) fn rgba([r, g, b, a]: [u8; 4], alpha: f32) -> ColorRgba {
    ColorRgba::from_u8(r, g, b, (f32::from(a) * alpha.clamp(0.0, 1.0)) as u8)
}

impl WinterScenePainter {
    pub(super) fn draw_smooth_cover<T: DrawTarget>(
        &mut self,
        drift: &CoverVisual,
        scale: f32,
        (fill_col, crest_col, rim_col): (ColorRgba, ColorRgba, ColorRgba),
        target: &mut T,
    ) {
        let len = drift.heights.len();
        if len < 2 {
            return;
        }

        let mut i = 0;
        while i < len {
            while i < len && drift.heights[i] <= 0.08 {
                i += 1;
            }
            if i >= len {
                break;
            }
            let start = i;
            while i < len && drift.heights[i] > 0.08 {
                i += 1;
            }
            let end = i;

            let x0 = drift.origin_x + start as f32 * drift.segment_px;
            let x1 = drift.origin_x + end as f32 * drift.segment_px;
            let base_y = drift.baseline_y;
            let run_len = end - start;
            let taper_cols = (run_len as f32 * 0.25).clamp(2.0, 6.0);

            let step = if run_len > 48 { 2 } else { 1 };
            let ridge = &mut self.ridge;
            ridge.clear();
            ridge.reserve((run_len / step) + 5);
            ridge.push((x0, base_y));
            let mut col = start;
            while col < end {
                let d_left = (col - start) as f32 + 0.5;
                let d_right = (end - 1 - col) as f32 + 0.5;
                let edge = (d_left.min(d_right) / taper_cols).clamp(0.0, 1.0);
                let envelope = (edge * std::f32::consts::FRAC_PI_2).sin();
                let h = drift.heights[col] * envelope;
                let cx = drift.origin_x + (col as f32 + 0.5) * drift.segment_px;
                ridge.push((cx, base_y - h));
                if col + step >= end && col != end - 1 {
                    col = end - 1;
                } else {
                    col += step;
                }
            }
            ridge.push((x1, base_y));

            let rim = &mut self.polygon;
            rim.clear();
            rim.reserve(ridge.len() + 2);
            rim.push((x0, base_y));
            for (idx, &(rx, ry)) in ridge.iter().enumerate() {
                let rim_lift = if idx == 0 || idx + 1 == ridge.len() {
                    0.0
                } else {
                    0.9 * scale
                };
                rim.push((rx, ry - rim_lift));
            }
            rim.push((x1, base_y));
            target.fill_polygon(rim, rim_col);

            let top_poly = &mut self.polygon;
            top_poly.clear();
            top_poly.push((x0, base_y));
            top_poly.extend_from_slice(ridge);
            top_poly.push((x1, base_y));
            target.fill_polygon(top_poly, fill_col);

            if ridge.len() >= 4 {
                target.stroke_polyline(
                    &ridge[1..ridge.len() - 1],
                    (1.15 * scale).max(1.0),
                    crest_col,
                );
            }
        }
    }

    pub(crate) fn draw_particle<T: DrawTarget, Id>(
        particle: &ParticleVisual<Id>,
        scale: f32,
        theme: RenderThemeId,
        target: &mut T,
    ) {
        use crate::world::ParticleShapeSpec as Shape;
        let [red, green, blue, opacity] = particle.color_rgba;
        let color = ColorRgba::from_u8(red, green, blue, opacity);
        let color = color.with_alpha(color.a * particle.alpha.clamp(0.0, 1.0));
        match &particle.appearance.shape {
            Shape::Dot => {
                target.fill_circle(particle.pos.x, particle.pos.y, particle.radius, color);
            }
            Shape::Flake => Self::draw_flake(particle, scale, theme, color, target),
            Shape::Spark => {
                target.fill_circle(
                    particle.pos.x,
                    particle.pos.y,
                    particle.radius * 1.5,
                    color.with_alpha(color.a * 0.22),
                );
                target.fill_circle(particle.pos.x, particle.pos.y, particle.radius, color);
            }
            Shape::Streak => Self::draw_streak_particle(particle, scale, color, target),
            Shape::Petal | Shape::Leaf => {
                let is_petal = matches!(particle.appearance.shape, Shape::Petal);
                Self::draw_petal_or_leaf(particle, is_petal, color, target);
            }
            Shape::Rig { .. } => Self::draw_rig_particle(particle, theme, color.a, target),
            Shape::Sprite {
                frame,
                frame_w_px,
                frame_h_px,
                ..
            } => Self::draw_sprite_particle(
                particle,
                *frame,
                *frame_w_px,
                *frame_h_px,
                theme,
                color.a,
                target,
            ),
        }
    }

    fn draw_streak_particle<T: DrawTarget, Id>(
        particle: &ParticleVisual<Id>,
        scale: f32,
        color: ColorRgba,
        target: &mut T,
    ) {
        let [vx, vy] = particle.velocity;
        let norm = vx.hypot(vy);
        let (dx, dy) = if norm > 0.0 {
            (vx / norm, vy / norm)
        } else {
            (0.0, 1.0)
        };
        let len = (norm / 90.0).clamp(2.0, 6.0) * particle.radius;
        target.stroke_polyline(
            &[
                (particle.pos.x - dx * len, particle.pos.y - dy * len),
                (particle.pos.x, particle.pos.y),
            ],
            (particle.radius * 1.3).max(scale),
            color,
        );
    }

    fn draw_petal_or_leaf<T: DrawTarget, Id>(
        particle: &ParticleVisual<Id>,
        is_petal: bool,
        color: ColorRgba,
        target: &mut T,
    ) {
        let (sin, cos) = particle.rotation_rad.sin_cos();
        let rx = particle.radius * 1.65;
        let ry = particle.radius * 0.95;
        let points = [(rx, 0.0), (0.0, ry), (-rx, 0.0), (0.0, -ry)].map(|(px, py)| {
            (
                particle.pos.x + px * cos - py * sin,
                particle.pos.y + px * sin + py * cos,
            )
        });
        target.fill_polygon(&points, color);
        if is_petal {
            target.fill_circle(
                particle.pos.x,
                particle.pos.y,
                particle.radius * 0.45,
                Self::highlight(color),
            );
        }
    }

    fn draw_rig_particle<T: DrawTarget, Id>(
        particle: &ParticleVisual<Id>,
        theme: RenderThemeId,
        alpha: f32,
        target: &mut T,
    ) {
        if let Some(rig) = &particle.appearance.rig {
            crate::world::rig_painter::draw_particle_rig(
                target,
                &crate::world::RigDrawContext {
                    rig,
                    palette_overrides: &std::collections::BTreeMap::default(),
                    entity_palette_by_theme: None,
                    theme,
                    pose: &crate::world::EvaluatedPose::default(),
                    origin: particle.pos,
                    scale: particle.radius,
                    flip_x: false,
                },
                particle.rotation_rad,
                alpha,
            );
        }
    }

    fn draw_sprite_particle<T: DrawTarget, Id>(
        particle: &ParticleVisual<Id>,
        frame: [u16; 2],
        frame_w_px: Option<u16>,
        frame_h_px: Option<u16>,
        theme: RenderThemeId,
        alpha: f32,
        target: &mut T,
    ) {
        if let Some(atlas) = &particle.appearance.atlas {
            let width = f32::from(frame_w_px.unwrap_or(atlas.width_px as u16));
            let height = f32::from(frame_h_px.unwrap_or(atlas.height_px as u16));
            let sprite_scale = 2.0 * particle.radius / width.max(height).max(1.0);
            target.draw_sprite(
                atlas,
                crate::world::SpriteDrawParams {
                    tint: None,
                    src_px: [
                        f32::from(frame[0]) * width,
                        f32::from(frame[1]) * height,
                        width,
                        height,
                    ],
                    dst_px: [
                        particle.pos.x - width * sprite_scale * 0.5,
                        particle.pos.y - height * sprite_scale * 0.5,
                        width * sprite_scale,
                        height * sprite_scale,
                    ],
                    rotation_rad: particle.rotation_rad,
                    flip_x: false,
                    alpha,
                    nearest_neighbor: theme == RenderThemeId::PixelArt,
                },
            );
        }
    }

    pub(super) fn highlight(c: ColorRgba) -> ColorRgba {
        ColorRgba::new((1.0 + c.r) * 0.5, (1.0 + c.g) * 0.5, (1.0 + c.b) * 0.5, c.a)
    }

    pub(super) fn draw_flake<T: DrawTarget, Id>(
        p: &ParticleVisual<Id>,
        scale: f32,
        theme: RenderThemeId,
        color: ColorRgba,
        target: &mut T,
    ) {
        let (arms, radius, width, angle, alpha) = match theme {
            RenderThemeId::PixelArt => (2, 1.35, 2.4, 0.0, color.a),
            RenderThemeId::CompactCozy => (3, 1.4, 1.45, p.rotation_rad, color.a),
            RenderThemeId::NeutralFluent => (3, 1.15, 1.15, p.rotation_rad, color.a * 0.72),
        };
        let r = (p.radius * radius).max(scale);
        let c = color.with_alpha(alpha);
        if theme != RenderThemeId::PixelArt && r < 3.2 * scale {
            target.fill_circle(p.pos.x, p.pos.y, r, c.with_alpha(c.a * 0.55));
            target.fill_circle(p.pos.x, p.pos.y, r * 0.6, Self::highlight(c));
            return;
        }
        for arm in 0..arms {
            let (sin, cos) = (angle + arm as f32 * std::f32::consts::PI / arms as f32).sin_cos();
            target.stroke_polyline(
                &[
                    (p.pos.x - cos * r, p.pos.y - sin * r),
                    (p.pos.x + cos * r, p.pos.y + sin * r),
                ],
                (width * scale).max(1.0),
                c,
            );
        }
        target.fill_circle(
            p.pos.x,
            p.pos.y,
            scale.max(p.radius * 0.35),
            Self::highlight(c),
        );
    }

    pub(crate) fn draw_glow<T: DrawTarget>(
        center: LocalPointPx,
        radius: f32,
        color: [u8; 4],
        target: &mut T,
    ) {
        let [red, green, blue, alpha] = color;
        let base = ColorRgba::from_u8(red, green, blue, alpha);
        for i in (1..=16).rev() {
            let ratio = i as f32 / 16.0;
            target.fill_circle(
                center.x,
                center.y,
                radius * ratio,
                base.with_alpha(base.a * (1.0 - ratio) / 7.5),
            );
        }
    }

    pub(crate) fn draw_fog<T: DrawTarget>(
        height: f32,
        drift: f32,
        noise_scale: f32,
        density: f32,
        colors: [[u8; 4]; 2],
        (left, top_y): (f32, f32),
        target: &mut T,
    ) {
        if height <= 0.0 || density <= 0.0 {
            return;
        }
        let width = target.width_px() as f32;
        let bottom = top_y + target.height_px() as f32;
        let [top, base] = colors.map(|col| rgba(col, 1.0));
        let mut band = [(0.0, bottom); 66];
        let mut depths = [0.0; 33];
        for (i, depth) in depths.iter_mut().enumerate() {
            let pos_x = width * i as f32 / 32.0;
            let phase = (pos_x - drift) * noise_scale;
            *depth = height * (0.9 + 0.07 * phase.sin() + 0.03 * (phase * 2.7).cos());
            band[i].0 = left + pos_x;
            band[65 - i] = (left + pos_x, bottom);
        }
        let layers = (height / 6.0).ceil().clamp(6.0, 22.0) as usize;
        let clamped = density.clamp(0.0, 0.98);
        let layer_alpha = 1.0 - (1.0 - clamped).powf(1.0 / layers as f32);
        for row in 1..=layers {
            let frac = row as f32 / layers as f32;
            for (i, depth) in depths.iter().enumerate() {
                band[i].1 = bottom - depth * frac;
            }
            let mix = |from: f32, to: f32| from + (to - from) * frac;
            let color = ColorRgba::new(
                mix(base.r, top.r),
                mix(base.g, top.g),
                mix(base.b, top.b),
                mix(base.a, top.a) * layer_alpha,
            );
            target.fill_polygon(&band, color);
        }
    }

    pub(crate) fn draw_wind_streak<T: DrawTarget>(w: &WindStreakVisual, s: f32, target: &mut T) {
        let ex = w.start.x + w.angle_rad.cos() * w.length;
        let ey = w.start.y + w.angle_rad.sin() * w.length;
        let mid_x = (w.start.x + ex) * 0.5;
        let mid_y = (w.start.y + ey) * 0.5 - 3.5 * s;
        target.stroke_polyline(
            &[(w.start.x, w.start.y), (mid_x, mid_y), (ex, ey)],
            (1.6 * s).max(1.0),
            rgba(w.color_rgba, w.alpha),
        );
    }

    pub(crate) fn draw_corner_frost<T: DrawTarget>(
        frost: &CornerFrostVisual,
        (left, top): (f32, f32),
        s: f32,
        target: &mut T,
    ) {
        let width_px = target.width_px() as f32;
        let height_px = target.height_px() as f32;
        if !s.is_finite() || width_px <= 0.0 || height_px <= 0.0 || s <= 0.0 {
            return;
        }
        let max_reach = (width_px.min(height_px) * 0.32).max(1.0);
        let right = left + width_px;
        let bottom = top + height_px;
        let corners = [
            (left, top, 1.0, 1.0),
            (right, top, -1.0, 1.0),
            (left, bottom, 1.0, -1.0),
            (right, bottom, -1.0, -1.0),
        ];

        for (idx, &corner) in corners.iter().enumerate() {
            let raw_amt = frost.corners[idx];
            if !raw_amt.is_finite() || raw_amt <= 0.02 {
                continue;
            }
            let amt = raw_amt.clamp(0.0, 1.0) * (f32::from(frost.color_rgba[3]) / 255.0);
            let reach = ((34.0 + 44.0 * amt) * s).min(max_reach);
            Self::draw_corner_frost_rime_and_puffs(corner, amt, reach, frost.color_rgba, target);
            Self::draw_corner_frost_crystals_and_glints(corner, amt, reach, s, target);
        }
    }
}
