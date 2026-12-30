use super::*;

impl WinterScenePainter {
    pub(super) fn draw_corner_frost_rime_and_puffs<T: DrawTarget>(
        (ox, oy, dx, dy): (f32, f32, f32, f32),
        amt: f32,
        reach: f32,
        [r, g, b, _]: [u8; 4],
        target: &mut T,
    ) {
        let layer_specs: [(f32, u8, (u8, u8, u8)); 3] = [
            (1.00, (amt * 16.0) as u8, (r, g, b)),
            (
                0.72,
                (amt * 28.0) as u8,
                (r.saturating_add(26), g.saturating_add(12), b),
            ),
            (
                0.46,
                (amt * 48.0) as u8,
                (r.saturating_add(44), g.saturating_add(19), b),
            ),
        ];
        for (scale_mul, alpha, (cr, cg, cb)) in layer_specs {
            let r = reach * scale_mul;
            let pts = [
                (ox, oy),
                (ox + dx * r * 1.12, oy),
                (ox + dx * r * 1.00, oy + dy * r * 0.10),
                (ox + dx * r * 0.84, oy + dy * r * 0.17),
                (ox + dx * r * 0.68, oy + dy * r * 0.25),
                (ox + dx * r * 0.54, oy + dy * r * 0.34),
                (ox + dx * r * 0.42, oy + dy * r * 0.42),
                (ox + dx * r * 0.34, oy + dy * r * 0.54),
                (ox + dx * r * 0.25, oy + dy * r * 0.68),
                (ox + dx * r * 0.17, oy + dy * r * 0.84),
                (ox + dx * r * 0.10, oy + dy * r * 1.00),
                (ox, oy + dy * r * 1.12),
            ];
            target.fill_polygon(&pts, ColorRgba::from_u8(cr, cg, cb, alpha));
        }

        for &(fx, fy, rad_mul, alpha_mul) in &[
            (0.05_f32, 0.05_f32, 0.16_f32, 46.0_f32),
            (0.22, 0.04, 0.12, 34.0),
            (0.04, 0.22, 0.12, 34.0),
            (0.42, 0.03, 0.09, 24.0),
            (0.03, 0.42, 0.09, 24.0),
            (0.16, 0.15, 0.11, 30.0),
            (0.30, 0.10, 0.08, 22.0),
            (0.10, 0.30, 0.08, 22.0),
        ] {
            target.fill_circle(
                ox + dx * reach * fx,
                oy + dy * reach * fy,
                reach * rad_mul,
                ColorRgba::from_u8(244, 251, 255, (amt * alpha_mul) as u8),
            );
        }
    }

    pub(super) fn draw_corner_frost_crystals_and_glints<T: DrawTarget>(
        (ox, oy, dx, dy): (f32, f32, f32, f32),
        amt: f32,
        reach: f32,
        s: f32,
        target: &mut T,
    ) {
        let star_col = ColorRgba::from_u8(244, 252, 255, (amt * 165.0) as u8);
        let glint_col = ColorRgba::from_u8(255, 255, 255, (amt * 210.0) as u8);
        for &(fx, fy, star_r, rot) in &[
            (0.12_f32, 0.11_f32, 4.2_f32, 0.25_f32),
            (0.35, 0.08, 3.4, 0.55),
            (0.08, 0.34, 3.3, 0.12),
            (0.23, 0.22, 2.9, 0.78),
            (0.56, 0.06, 2.4, 0.35),
            (0.06, 0.56, 2.4, 0.62),
            (0.44, 0.15, 2.1, 0.48),
            (0.15, 0.44, 2.1, 0.85),
        ] {
            let cx = ox + dx * reach * fx;
            let cy = oy + dy * reach * fy;
            let r = star_r * s;
            if !target.draw_snowflake_sprite(cx, cy, r, amt * 0.72) {
                let thick = (0.95 * s).max(0.8);
                for arm in 0..3 {
                    let ang = rot + (arm as f32) * (std::f32::consts::PI / 3.0);
                    let ax = ang.cos() * r;
                    let ay = ang.sin() * r;
                    target.stroke_polyline(
                        &[(cx - ax, cy - ay), (cx + ax, cy + ay)],
                        thick,
                        star_col,
                    );
                }
                target.fill_circle(cx, cy, (1.1 * s).max(0.85), glint_col);
            }
        }
        for &(fx, fy, r_px) in &[
            (0.22_f32, 0.09_f32, 1.3_f32),
            (0.09, 0.22, 1.3),
            (0.31, 0.18, 1.1),
            (0.18, 0.31, 1.1),
            (0.45, 0.14, 1.0),
            (0.14, 0.45, 1.0),
        ] {
            target.fill_circle(
                ox + dx * reach * fx,
                oy + dy * reach * fy,
                r_px * s,
                glint_col,
            );
        }
    }

    pub(crate) fn draw_cover<T: DrawTarget>(
        &mut self,
        med: &CoverVisual,
        scale: f32,
        front_pass: bool,
        target: &mut T,
    ) {
        if let Some(atlas) = med.sprite.as_ref().and_then(|sprite| sprite.atlas.as_ref()) {
            if !front_pass {
                Self::draw_cover_sprite(med, atlas, scale, target);
            }
            return;
        }
        if med.heights.len() < 2 {
            return;
        }
        let color = |[r, g, b, a]: [u8; 4]| ColorRgba::from_u8(r, g, b, a);
        let primary = color(med.primary_rgba);
        let hi = color(med.highlight_rgba);
        let shadow = color(med.shadow_rgba);
        match med.render_style {
            SurfaceRenderStyle::SmoothDrift if !front_pass => {
                self.draw_smooth_cover(med, scale, (primary, hi, shadow), target);
            }
            SurfaceRenderStyle::GrassBlades => {
                if !front_pass {
                    Self::draw_grass_soil_base(med, scale, color(med.base_rgba), target);
                }
                Self::draw_grass_blade_columns(
                    med,
                    scale,
                    front_pass,
                    (primary, hi, shadow),
                    target,
                );
            }
            SurfaceRenderStyle::ScatteredLeaves if !front_pass => {
                Self::draw_scattered_leaves_medium(med, scale, primary, hi, target);
            }
            SurfaceRenderStyle::ShallowPuddle | SurfaceRenderStyle::SlimePool if !front_pass => {
                Self::draw_shallow_puddle_medium(med, scale, primary, target);
            }
            _ => {}
        }
    }

    pub(super) fn draw_cover_sprite<T: DrawTarget>(
        med: &CoverVisual,
        atlas: &crate::world::DecodedAtlas,
        scale: f32,
        target: &mut T,
    ) {
        let columns = (atlas.width_px as f32 * scale / med.segment_px)
            .round()
            .max(1.0) as usize;
        let source_width = atlas.width_px as f32 / columns as f32;
        for (i, &height) in med.heights.iter().enumerate() {
            if height <= 0.5 {
                continue;
            }
            let x = med.origin_x + i as f32 * med.segment_px;
            let u = (i % columns) as f32 * source_width;
            target.draw_sprite(
                atlas,
                crate::world::SpriteDrawParams {
                    src_px: [u, 0.0, source_width, atlas.height_px as f32],
                    dst_px: [x, med.baseline_y - height, med.segment_px, height],
                    alpha: 1.0,
                    tint: None,
                    rotation_rad: 0.0,
                    flip_x: false,
                    nearest_neighbor: false,
                },
            );
        }
    }

    pub(super) fn draw_grass_soil_base<T: DrawTarget>(
        med: &CoverVisual,
        scale: f32,
        base: ColorRgba,
        target: &mut T,
    ) {
        let len = med.heights.len();
        let base_y = med.baseline_y;
        let mut i = 0;
        while i < len {
            while i < len && med.heights[i] <= 0.4 {
                i += 1;
            }
            if i >= len {
                break;
            }
            let start = i;
            while i < len && med.heights[i] > 0.4 {
                i += 1;
            }
            let x0 = med.origin_x + start as f32 * med.segment_px;
            let x1 = med.origin_x + i as f32 * med.segment_px;
            target.fill_rounded_rect(
                x0,
                base_y - 2.6 * scale,
                (x1 - x0).max(2.0),
                3.0 * scale,
                1.4 * scale,
                base,
            );
        }
    }

    pub(super) fn draw_grass_blade_columns<T: DrawTarget>(
        med: &CoverVisual,
        scale: f32,
        front_pass: bool,
        colors: (ColorRgba, ColorRgba, ColorRgba),
        target: &mut T,
    ) {
        let len = med.heights.len();
        let base_y = med.baseline_y;
        let step = if len > 90 { 2 } else { 1 };
        let h_mul = if front_pass { 0.86 } else { 1.08 };
        let w = (if front_pass { 1.45 } else { 1.75 } * scale).max(1.0);
        let mut col = usize::from(!front_pass);
        while col < len {
            let h = med.heights[col];
            if h > 0.6 {
                let x = med.origin_x + (col as f32 + 0.5) * med.segment_px;
                let phase = med.wind_phase + col as f32 * 0.47;
                let sway = phase.sin() * med.sway_amp * (h / 10.0).clamp(0.4, 1.8) * scale;
                let lean = if col.is_multiple_of(3) { -1.3 } else { 1.1 } * scale;
                let blade_h = h * h_mul;
                let mid_x = x + (sway + lean) * 0.45;
                let mid_y = base_y - blade_h * 0.52;
                let tip_x = x + sway + lean;
                let tip_y = base_y - blade_h;
                let blade_col = Self::grass_blade_color(front_pass, col, step, colors);
                target.stroke_polyline(
                    &[(x, base_y), (mid_x, mid_y), (tip_x, tip_y)],
                    w,
                    blade_col,
                );
            }
            col += step.max(1);
        }
    }

    pub(super) fn grass_blade_color(
        front_pass: bool,
        col: usize,
        step: usize,
        (primary, hi, shadow): (ColorRgba, ColorRgba, ColorRgba),
    ) -> ColorRgba {
        if !front_pass {
            return shadow;
        }
        if (col / step.max(1)).is_multiple_of(2) {
            hi
        } else {
            primary
        }
    }

    pub(super) fn draw_scattered_leaves_medium<T: DrawTarget>(
        med: &CoverVisual,
        scale: f32,
        primary: ColorRgba,
        hi: ColorRgba,
        target: &mut T,
    ) {
        let base_y = med.baseline_y;
        for (col, &h) in med.heights.iter().enumerate().step_by(2) {
            if h > 0.5 {
                let x = med.origin_x + (col as f32 + 0.5) * med.segment_px;
                let x = x + (med.wind_phase + col as f32 * 0.47).sin() * med.sway_amp * scale;
                let leaf_col = if col.is_multiple_of(4) { hi } else { primary };
                target.fill_ellipse(x, base_y - h * 0.35, 3.2 * scale, 1.5 * scale, leaf_col);
            }
        }
    }

    pub(super) fn draw_shallow_puddle_medium<T: DrawTarget>(
        med: &CoverVisual,
        scale: f32,
        primary: ColorRgba,
        target: &mut T,
    ) {
        let len = med.heights.len();
        let base_y = med.baseline_y;
        let mut i = 0;
        while i < len {
            while i < len && med.heights[i] <= 0.3 {
                i += 1;
            }
            if i >= len {
                break;
            }
            let start = i;
            while i < len && med.heights[i] > 0.3 {
                i += 1;
            }
            let x0 = med.origin_x + start as f32 * med.segment_px;
            let x1 = med.origin_x + i as f32 * med.segment_px;
            target.fill_rounded_rect(
                x0,
                base_y - 2.0 * scale,
                (x1 - x0).max(4.0),
                2.5 * scale,
                1.2 * scale,
                primary,
            );
        }
    }

    pub(crate) fn draw_rainbow_arc<T: DrawTarget>(arc: &RainbowArcVisual, s: f32, target: &mut T) {
        let a = arc.alpha.clamp(0.0, 0.12);
        if a <= 0.004 {
            return;
        }
        let mut pts = [(0.0_f32, 0.0_f32); 21];
        for (bi, &color) in arc.colors.iter().enumerate() {
            let rad = arc.radius_px - (bi as f32) * 3.8 * s;
            if rad <= 12.0 {
                continue;
            }
            let col = rgba(color, a);
            for (i, slot) in pts.iter_mut().enumerate() {
                let t = std::f32::consts::PI * (i as f32 / 20.0);
                *slot = (
                    arc.center.x - t.cos() * rad,
                    arc.center.y - t.sin() * rad * 0.52,
                );
            }
            target.stroke_polyline(&pts, 3.6 * s, col);
        }
    }
}
