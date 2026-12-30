use super::*;

impl FrostPatternLut {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let mut entries = Vec::with_capacity((w as usize) * (h as usize));
        for py in 0..h {
            for px in 0..w {
                let (threshold, crystal) = frost_pattern_sample(px as f32, py as f32);
                entries.push([
                    (threshold.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (crystal.clamp(0.0, 1.0) * 255.0).round() as u8,
                ]);
            }
        }
        Self {
            width: w,
            height: h,
            entries,
        }
    }

    pub fn byte_len(&self) -> usize {
        (self.width as usize) * (self.height as usize) * 4
    }

    pub fn render_premultiplied_bgra(
        &self,
        frost: &FrostFieldVisual,
        target_size_px: (f32, f32),
        out_bgra: &mut [u8],
    ) {
        if out_bgra.len() < self.byte_len() {
            return;
        }
        let width = self.width as f32;
        let height = self.height as f32;
        let cols_f = FROST_GRID_COLS as f32;
        let rows_f = FROST_GRID_ROWS as f32;
        let mon_sx = target_size_px.0.max(1.0) / width;
        let mon_sy = target_size_px.1.max(1.0) / height;
        for py in 0..self.height {
            let gy = ((py as f32 + 0.5) / height * rows_f - 0.5).clamp(0.0, rows_f - 1.0);
            let mon_y = (py as f32 + 0.5) * mon_sy;
            let row_off = (py as usize) * (self.width as usize);
            for px in 0..self.width {
                let gx = ((px as f32 + 0.5) / width * cols_f - 0.5).clamp(0.0, cols_f - 1.0);
                let mon_x = (px as f32 + 0.5) * mon_sx;
                let idx = row_off + px as usize;
                let offset = idx * 4;
                let cutout = focus_cutout_factor(mon_x, mon_y, frost);
                if cutout <= 0.001 {
                    out_bgra[offset..offset + 4].fill(0);
                    continue;
                }
                let (doodle_mul, doodle_rim) = frost_doodle_effect(mon_x, mon_y, frost);
                let density =
                    bilinear_frost_cell(&frost.cells.0, FROST_GRID_COLS, FROST_GRID_ROWS, gx, gy)
                        * cutout
                        * doodle_mul;
                if density <= 0.004 && doodle_rim <= 0.004 {
                    out_bgra[offset..offset + 4].fill(0);
                    continue;
                }
                let [th_u8, cr_u8] = self.entries[idx];
                let (red, green, blue, mut alpha) = frost_shade_rgba(
                    density,
                    frost.opacity_scale,
                    f32::from(th_u8) / 255.0,
                    f32::from(cr_u8) / 255.0,
                );
                alpha = (alpha + doodle_rim * frost.opacity_scale).clamp(0.0, 0.92);
                let pa = alpha * 255.0;
                out_bgra[offset] = (blue * pa).round() as u8;
                out_bgra[offset + 1] = (green * pa).round() as u8;
                out_bgra[offset + 2] = (red * pa).round() as u8;
                out_bgra[offset + 3] = pa.round() as u8;
            }
        }
    }
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len2 = abx * abx + aby * aby;
    let t = if len2 > 1e-6 {
        (((px - ax) * abx + (py - ay) * aby) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - (ax + abx * t)).hypot(py - (ay + aby * t))
}

fn snowflake_doodle_sdf(lx: f32, ly: f32, radius: f32, progress: f32) -> f32 {
    let mut best = f32::MAX;
    for arm in 0..6 {
        let arm_t = ((progress * 6.0) - arm as f32).clamp(0.0, 1.0);
        if arm_t <= 0.0 {
            continue;
        }
        let ang = (arm as f32) * std::f32::consts::FRAC_PI_3;
        let (sa, ca) = ang.sin_cos();
        let rx = lx * ca + ly * sa;
        let ry = -lx * sa + ly * ca;
        best = best.min(seg_dist(rx, ry, 0.0, 0.0, radius * arm_t, 0.0));
        if arm_t > 0.55 {
            let b0 = radius * 0.58;
            let bl = radius * 0.24 * ((arm_t - 0.55) / 0.45).clamp(0.0, 1.0);
            best = best.min(seg_dist(rx, ry, b0, 0.0, b0 + bl * 0.72, -bl * 0.72));
            best = best.min(seg_dist(rx, ry, b0, 0.0, b0 + bl * 0.72, bl * 0.72));
        }
    }
    best
}

fn heart_doodle_sdf(lx: f32, ly: f32, radius: f32, progress: f32) -> f32 {
    const SEGS: usize = 20;
    let draw_segs = (progress.clamp(0.0, 1.0) * SEGS as f32).ceil() as usize;
    if draw_segs == 0 {
        return f32::MAX;
    }
    let scale = radius / 18.0;
    let sample = |i: usize| -> (f32, f32) {
        let t = (i as f32 / SEGS as f32) * std::f32::consts::TAU;
        let x = 16.0 * t.sin().powi(3) * scale;
        let y = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos())
            * scale;
        (x, y)
    };
    let mut best = f32::MAX;
    let mut prev = sample(0);
    for i in 1..=draw_segs.min(SEGS) {
        let cur = sample(i);
        best = best.min(seg_dist(lx, ly, prev.0, prev.1, cur.0, cur.1));
        prev = cur;
    }
    best
}

pub(super) fn frost_doodle_effect(px: f32, py: f32, frost: &FrostFieldVisual) -> (f32, f32) {
    let mut density_mul = 1.0_f32;
    let mut rim_boost = 0.0_f32;
    for d in &frost.doodles {
        if d.kind == 0 || d.alpha <= 0.01 || d.radius_px <= 4.0 || d.progress <= 0.01 {
            continue;
        }
        let dx = px - d.center_px[0];
        let dy = py - d.center_px[1];
        let bound = d.radius_px * 1.25 + 6.0;
        if dx.abs() > bound || dy.abs() > bound {
            continue;
        }
        let (sr, cr) = d.rotation_rad.sin_cos();
        let lx = dx * cr + dy * sr;
        let ly = -dx * sr + dy * cr;
        let dist = match d.kind {
            1 => snowflake_doodle_sdf(lx, ly, d.radius_px, d.progress),
            2 => heart_doodle_sdf(lx, ly, d.radius_px, d.progress),
            _ => continue,
        };
        let stroke = (d.radius_px * 0.068).clamp(2.2, 4.4);
        if dist < stroke * 2.2 {
            let carve = 1.0 - smoothstep(0.0, stroke, dist);
            let rim = smoothstep(stroke * 0.75, stroke * 1.15, dist)
                * (1.0 - smoothstep(stroke * 1.25, stroke * 2.1, dist));
            density_mul = density_mul.min(1.0 - carve * 0.82 * d.alpha);
            rim_boost = rim_boost.max(rim * 0.28 * d.alpha);
        }
    }
    (density_mul, rim_boost)
}

pub(super) fn focus_cutout_factor(px: f32, py: f32, frost: &FrostFieldVisual) -> f32 {
    let Some([left, top, right, bottom]) = frost.clear_rect_px else {
        return 1.0;
    };
    let w = (right - left).max(0.0);
    let h = (bottom - top).max(0.0);
    if w <= 1.0 || h <= 1.0 {
        return 1.0;
    }
    let half_w = w * 0.5;
    let half_h = h * 0.5;
    let radius = frost.clear_corner_radius_px.clamp(0.0, half_w.min(half_h));
    let dx = (px - (left + half_w)).abs() - (half_w - radius);
    let dy = (py - (top + half_h)).abs() - (half_h - radius);
    let outside = dx.max(0.0).hypot(dy.max(0.0));
    let inside = dx.max(dy).min(0.0);
    let sdf = outside + inside - radius;
    if sdf <= 0.0 {
        return 0.0;
    }
    let feather = frost.clear_feather_px.max(1.0);
    smoothstep(0.0, feather, sdf)
}

pub(super) fn bilinear_frost_cell(cells: &[u8], cols: usize, rows: usize, gx: f32, gy: f32) -> f32 {
    let x0 = gx.floor() as usize;
    let x1 = (x0 + 1).min(cols - 1);
    let y0 = gy.floor() as usize;
    let y1 = (y0 + 1).min(rows - 1);
    let wx = gx - x0 as f32;
    let wy = gy - y0 as f32;
    let c00 = f32::from(cells[y0 * cols + x0]) / 255.0;
    let c10 = f32::from(cells[y0 * cols + x1]) / 255.0;
    let c01 = f32::from(cells[y1 * cols + x0]) / 255.0;
    let c11 = f32::from(cells[y1 * cols + x1]) / 255.0;
    let top = c00 + (c10 - c00) * wx;
    let bot = c01 + (c11 - c01) * wx;
    top + (bot - top) * wy
}

fn frost_hash_2d(x: i32, y: i32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFF) as f32 / 255.0
}

fn smooth_frost_noise(x: f32, y: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let n00 = frost_hash_2d(ix, iy);
    let n10 = frost_hash_2d(ix + 1, iy);
    let n01 = frost_hash_2d(ix, iy + 1);
    let n11 = frost_hash_2d(ix + 1, iy + 1);
    let top = n00 + (n10 - n00) * ux;
    let bot = n01 + (n11 - n01) * ux;
    top + (bot - top) * uy
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-4)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn frost_pattern_sample(px: f32, py: f32) -> (f32, f32) {
    let coarse = smooth_frost_noise(px / 48.0, py / 48.0);
    let med = smooth_frost_noise(px / 19.0 + 11.3, py / 19.0 - 7.1);
    let fine = smooth_frost_noise(px / 6.5 - 3.7, py / 6.5 + 19.4);
    let micro = smooth_frost_noise(px / 2.6 + 5.1, py / 2.6 - 13.7);
    let threshold = (0.54 * coarse + 0.30 * med + 0.16 * fine).clamp(0.0, 1.0);

    let wx = px + (coarse - 0.5) * 9.0 + (med - 0.5) * 3.5;
    let wy = py + (med - 0.5) * 9.0 - (coarse - 0.5) * 3.5;
    let r0 = 1.0 - (smooth_frost_noise(wx / 16.0, wy / 4.2) * 2.0 - 1.0).abs();
    let ax1 = wx * 0.5 - wy * 0.866;
    let ay1 = wx * 0.866 + wy * 0.5;
    let r1 = 1.0 - (smooth_frost_noise(ax1 / 15.0 + 4.1, ay1 / 4.2) * 2.0 - 1.0).abs();
    let ax2 = wx * 0.5 + wy * 0.866;
    let ay2 = -wx * 0.866 + wy * 0.5;
    let r2 = 1.0 - (smooth_frost_noise(ax2 / 15.0 - 8.3, ay2 / 4.2) * 2.0 - 1.0).abs();
    let fern = r0.max(r1).max(r2).powi(4);

    let glint = smoothstep(0.84, 0.96, micro) * med * 0.32;
    let crystal = (0.24 * micro + 0.28 * fine + 0.16 * med + 0.38 * fern + glint).clamp(0.0, 1.0);
    (threshold, crystal)
}

pub(super) fn frost_shade_rgba(
    density: f32,
    opacity_scale: f32,
    threshold: f32,
    crystal: f32,
) -> (f32, f32, f32, f32) {
    let front_thresh = 0.08 + threshold * 0.72;
    let front = smoothstep(front_thresh - 0.14, front_thresh + 0.14, density * 1.16);
    let mist = (density * 0.34).min(0.34);
    let cover = (front * 0.88 + mist).clamp(0.0, 1.0);
    let rim = front * (1.0 - front) * 4.0 * (0.45 + 0.55 * crystal);
    let alpha = (cover * opacity_scale * (0.58 + 0.40 * crystal) + rim * opacity_scale * 0.28)
        .clamp(0.0, 0.90);
    let whiten = (crystal * 0.65 + rim * 0.55 + density * 0.25).clamp(0.0, 1.0);
    let r = 0.79 + 0.19 * whiten;
    let g = 0.90 + 0.09 * whiten;
    let b = 1.0;
    (r, g, b, alpha)
}

pub(super) struct SpriteClipBounds {
    pub(super) sx: f32,
    pub(super) sy: f32,
    pub(super) sw: f32,
    pub(super) sh: f32,
    pub(super) dw: f32,
    pub(super) dh: f32,
    pub(super) cx: f32,
    pub(super) cy: f32,
    pub(super) cos_r: f32,
    pub(super) sin_r: f32,
    pub(super) alpha: f32,
    pub(super) x0: i32,
    pub(super) x1: i32,
    pub(super) y0: i32,
    pub(super) y1: i32,
    pub(super) src_min_x: i32,
    pub(super) src_max_x: i32,
    pub(super) src_min_y: i32,
    pub(super) src_max_y: i32,
}
