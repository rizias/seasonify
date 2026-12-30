use super::*;

impl WinterScenePainter {
    pub(crate) fn draw_storm_cloud<T: DrawTarget>(
        cloud: &StormCloudVisual,
        _s: f32,
        target: &mut T,
    ) {
        let cx = cloud.center.x;
        let cy = cloud.center.y;
        let hw = cloud.width_px * 0.5;
        let hh = cloud.height_px * 0.5;

        let flash = cloud.lightning_alpha.clamp(0.0, 0.12);
        if flash > 0.005 {
            target.fill_ellipse(
                cx,
                cy + hh * 0.25,
                hw * 1.15,
                hh * 1.35,
                rgba(cloud.lightning_rgba, flash),
            );
        }

        let dark = rgba(cloud.colors[0], 212.0 / 255.0);
        let mid = rgba(cloud.colors[1], 224.0 / 255.0);
        let top = rgba(cloud.colors[2], 216.0 / 255.0);
        target.fill_ellipse(cx - hw * 0.48, cy + hh * 0.12, hw * 0.44, hh * 0.62, dark);
        target.fill_ellipse(cx + hw * 0.46, cy + hh * 0.15, hw * 0.42, hh * 0.58, dark);
        target.fill_ellipse(cx, cy, hw * 0.62, hh * 0.78, mid);
        target.fill_ellipse(cx - hw * 0.22, cy - hh * 0.22, hw * 0.36, hh * 0.54, top);
        target.fill_ellipse(cx + hw * 0.22, cy - hh * 0.18, hw * 0.34, hh * 0.50, top);

        if flash > 0.02 {
            target.fill_ellipse(
                cx,
                cy + hh * 0.28,
                hw * 0.46,
                hh * 0.28,
                rgba(cloud.lightning_rgba, flash),
            );
        }
    }

    pub(crate) fn draw_wave_arc<T: DrawTarget>(wave: &WaveArcVisual, s: f32, target: &mut T) {
        let p = wave.progress.clamp(0.0, 1.0);
        let dir = if wave.facing_right { 1.0_f32 } else { -1.0_f32 };
        let alpha = ((1.0 - p) * f32::from(wave.color_rgba[3])).clamp(0.0, 240.0) as u8;
        if alpha < 8 {
            return;
        }
        let col = ColorRgba::from_u8(
            wave.color_rgba[0],
            wave.color_rgba[1],
            wave.color_rgba[2],
            alpha,
        );
        let mut pts = [(0.0_f32, 0.0_f32); 7];
        for ring in 0..wave.rings {
            let rad = (5.0 + f32::from(ring) * 4.5 + p * 14.0) * s;
            for (step, slot) in pts.iter_mut().enumerate() {
                let ang = -0.78 + (step as f32 / 6.0) * 1.56;
                *slot = (
                    wave.origin.x + dir * ang.cos() * rad,
                    wave.origin.y + ang.sin() * rad,
                );
            }
            target.stroke_polyline(&pts, (1.4 * s).max(1.0), col);
        }
    }
}
