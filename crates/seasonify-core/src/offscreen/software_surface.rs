use super::*;

#[derive(Debug, Clone)]
pub struct SoftwareSurface {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) bgra: Vec<u8>,
}

impl SoftwareSurface {
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        Self {
            width,
            height,
            bgra: vec![0u8; len],
        }
    }

    pub fn pixels_bgra(&self) -> &[u8] {
        &self.bgra
    }

    pub fn pixel_bgra(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        Some([
            self.bgra[idx],
            self.bgra[idx + 1],
            self.bgra[idx + 2],
            self.bgra[idx + 3],
        ])
    }

    pub fn non_transparent_count(&self, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
        let x_end = x1.min(self.width);
        let y_end = y1.min(self.height);
        let mut count = 0usize;
        for y in y0.min(y_end)..y_end {
            for x in x0.min(x_end)..x_end {
                let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
                if self.bgra[idx + 3] > 0 {
                    count += 1;
                }
            }
        }
        count
    }

    fn blend_pixel(&mut self, x: i32, y: i32, color: ColorRgba, cov: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let src_a = (color.a * cov).clamp(0.0, 1.0);
        if src_a <= 0.001 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        let inv_a = 1.0 - src_a;

        let dst_b = f32::from(self.bgra[idx]) / 255.0;
        let dst_g = f32::from(self.bgra[idx + 1]) / 255.0;
        let dst_r = f32::from(self.bgra[idx + 2]) / 255.0;
        let dst_a = f32::from(self.bgra[idx + 3]) / 255.0;

        let out_b = (color.b * src_a + dst_b * inv_a).clamp(0.0, 1.0);
        let out_g = (color.g * src_a + dst_g * inv_a).clamp(0.0, 1.0);
        let out_r = (color.r * src_a + dst_r * inv_a).clamp(0.0, 1.0);
        let out_a = (src_a + dst_a * inv_a).clamp(0.0, 1.0);

        self.bgra[idx] = (out_b * 255.0).round() as u8;
        self.bgra[idx + 1] = (out_g * 255.0).round() as u8;
        self.bgra[idx + 2] = (out_r * 255.0).round() as u8;
        self.bgra[idx + 3] = (out_a * 255.0).round() as u8;
    }

    fn compose_rgba_over_bg(&self, bg_r: u8, bg_g: u8, bg_b: u8) -> Vec<u8> {
        let mut rgba = Vec::with_capacity((self.width as usize) * (self.height as usize) * 4);
        let br = f32::from(bg_r) / 255.0;
        let bg = f32::from(bg_g) / 255.0;
        let bb = f32::from(bg_b) / 255.0;

        for px in self.bgra.chunks_exact(4) {
            let pb = f32::from(px[0]) / 255.0;
            let pg = f32::from(px[1]) / 255.0;
            let pr = f32::from(px[2]) / 255.0;
            let pa = f32::from(px[3]) / 255.0;
            let inv = 1.0 - pa;
            rgba.push(((pr + br * inv).clamp(0.0, 1.0) * 255.0).round() as u8);
            rgba.push(((pg + bg * inv).clamp(0.0, 1.0) * 255.0).round() as u8);
            rgba.push(((pb + bb * inv).clamp(0.0, 1.0) * 255.0).round() as u8);
            rgba.push(255);
        }
        rgba
    }

    pub fn to_png_over_bg(&self, bg_r: u8, bg_g: u8, bg_b: u8) -> Vec<u8> {
        let rgba = self.compose_rgba_over_bg(bg_r, bg_g, bg_b);
        encode_png_rgba(self.width, self.height, &rgba)
    }

    pub fn to_compressed_png_over_bg(&self, bg_r: u8, bg_g: u8, bg_b: u8) -> Vec<u8> {
        let rgba = self.compose_rgba_over_bg(bg_r, bg_g, bg_b);
        let mut out = Vec::new();
        let encoded_ok = {
            let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_compression(png::Compression::Fast);
            encoder
                .write_header()
                .ok()
                .and_then(|mut w| w.write_image_data(&rgba).ok())
                .is_some()
        };
        if encoded_ok {
            out
        } else {
            encode_png_rgba(self.width, self.height, &rgba)
        }
    }
}

impl DrawTarget for SoftwareSurface {
    fn width_px(&self) -> u32 {
        self.width
    }

    fn height_px(&self) -> u32 {
        self.height
    }

    fn clear_transparent(&mut self) {
        self.bgra.fill(0);
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: ColorRgba) {
        self.fill_ellipse(cx, cy, radius, radius, color);
    }

    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, color: ColorRgba) {
        if rx <= 0.1 || ry <= 0.1 {
            return;
        }
        let x0 = ((cx - rx - 1.0).floor() as i32).max(0);
        let x1 = ((cx + rx + 1.0).ceil() as i32).min(self.width as i32 - 1);
        let y0 = ((cy - ry - 1.0).floor() as i32).max(0);
        let y1 = ((cy + ry + 1.0).ceil() as i32).min(self.height as i32 - 1);
        let inv_rx = 1.0 / rx;
        let inv_ry = 1.0 / ry;
        let aa_band = 1.0 / rx.min(ry).max(1.0);

        for y in y0..=y1 {
            let dy = (y as f32 + 0.5 - cy) * inv_ry;
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5 - cx) * inv_rx;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= 1.0 + aa_band {
                    let cov = ((1.0 + aa_band - d) / (aa_band * 1.5)).clamp(0.0, 1.0);
                    self.blend_pixel(x, y, color, cov);
                }
            }
        }
    }

    fn fill_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
        color: ColorRgba,
    ) {
        if width <= 0.1 || height <= 0.1 {
            return;
        }
        let rad = radius.clamp(0.0, (width * 0.5).min(height * 0.5));
        let x0 = (x.floor() as i32).max(0);
        let x1 = ((x + width).ceil() as i32).min(self.width as i32 - 1);
        let y0 = (y.floor() as i32).max(0);
        let y1 = ((y + height).ceil() as i32).min(self.height as i32 - 1);
        let cx = x + width * 0.5;
        let cy = y + height * 0.5;
        let hx = width * 0.5 - rad;
        let hy = height * 0.5 - rad;

        for py in y0..=y1 {
            for px in x0..=x1 {
                let qx = (px as f32 + 0.5 - cx).abs() - hx;
                let qy = (py as f32 + 0.5 - cy).abs() - hy;
                let dist = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - rad;
                if dist <= 0.75 {
                    let cov = (0.75 - dist).clamp(0.0, 1.0);
                    self.blend_pixel(px, py, color, cov);
                }
            }
        }
    }

    fn fill_polygon(&mut self, points: &[(f32, f32)], color: ColorRgba) {
        if points.len() < 3 {
            return;
        }
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &(_, py) in points {
            min_y = min_y.min(py);
            max_y = max_y.max(py);
        }
        let y0 = (min_y.floor() as i32).max(0);
        let y1 = (max_y.ceil() as i32).min(self.height as i32 - 1);
        let mut nodes = Vec::with_capacity(points.len());

        for y in y0..=y1 {
            let sy = y as f32 + 0.5;
            nodes.clear();
            let mut j = points.len() - 1;
            for i in 0..points.len() {
                let (xi, yi) = points[i];
                let (xj, yj) = points[j];
                if (yi < sy && yj >= sy) || (yj < sy && yi >= sy) {
                    let ix = xi + (sy - yi) / (yj - yi) * (xj - xi);
                    nodes.push(ix);
                }
                j = i;
            }
            nodes.sort_by(f32::total_cmp);
            for pair in nodes.chunks_exact(2) {
                let xs = (pair[0].floor() as i32).max(0);
                let xe = (pair[1].ceil() as i32).min(self.width as i32 - 1);
                for x in xs..=xe {
                    self.blend_pixel(x, y, color, 1.0);
                }
            }
        }
    }

    fn stroke_polyline(&mut self, points: &[(f32, f32)], width: f32, color: ColorRgba) {
        if points.len() < 2 {
            return;
        }
        let half_w = (width * 0.5).max(0.5);
        for seg in points.windows(2) {
            let (x0, y0) = seg[0];
            let (x1, y1) = seg[1];
            let min_x = ((x0.min(x1) - half_w - 1.0).floor() as i32).max(0);
            let max_x = ((x0.max(x1) + half_w + 1.0).ceil() as i32).min(self.width as i32 - 1);
            let min_y = ((y0.min(y1) - half_w - 1.0).floor() as i32).max(0);
            let max_y = ((y0.max(y1) + half_w + 1.0).ceil() as i32).min(self.height as i32 - 1);
            let dx = x1 - x0;
            let dy = y1 - y0;
            let len_sq = (dx * dx + dy * dy).max(1e-5);

            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let px = x as f32 + 0.5;
                    let py = y as f32 + 0.5;
                    let t = (((px - x0) * dx + (py - y0) * dy) / len_sq).clamp(0.0, 1.0);
                    let dist = (px - (x0 + t * dx)).hypot(py - (y0 + t * dy));
                    if dist <= half_w + 0.75 {
                        let cov = (half_w + 0.75 - dist).clamp(0.0, 1.0);
                        self.blend_pixel(x, y, color, cov);
                    }
                }
            }
        }
    }

    fn draw_sprite(&mut self, atlas: &DecodedAtlas, params: SpriteDrawParams) -> bool {
        let Some(b) = self.compute_sprite_clip_bounds(atlas, &params) else {
            return true;
        };

        for py in b.y0..=b.y1 {
            let ry = py as f32 + 0.5 - b.cy;
            for px in b.x0..=b.x1 {
                let rx = px as f32 + 0.5 - b.cx;
                let lx = rx * b.cos_r - ry * b.sin_r;
                let ly = rx * b.sin_r + ry * b.cos_r;
                let mut u = (lx + b.dw * 0.5) / b.dw;
                let v = (ly + b.dh * 0.5) / b.dh;
                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                    continue;
                }
                if params.flip_x {
                    u = 1.0 - u;
                }
                let fx = b.sx + u * b.sw;
                let fy = b.sy + v * b.sh;
                let texel = sample_sprite_texel(atlas, &b, fx, fy, params.nearest_neighbor);
                let texel = params.tint.map_or(texel, |t| t.premultiplied_bgra(texel));
                self.blend_premul_sprite_pixel(px, py, texel, b.alpha);
            }
        }
        true
    }

    fn draw_frost_field(&mut self, origin: (f32, f32), frost: &FrostFieldVisual) -> bool {
        let cols = usize::from(frost.cols).max(1);
        let rows = usize::from(frost.rows).max(1);
        if cols != FROST_GRID_COLS || rows != FROST_GRID_ROWS || self.width == 0 || self.height == 0
        {
            return false;
        }
        let width = self.width as f32;
        let height = self.height as f32;
        let sx = FROST_CANVAS_W as f32 / width;
        let sy = FROST_CANVAS_H as f32 / height;
        let ox = origin.0.round() as i32;
        let oy = origin.1.round() as i32;
        for py in 0..self.height {
            let gy = ((py as f32 + 0.5) / height * rows as f32 - 0.5).clamp(0.0, (rows - 1) as f32);
            let fy = py as f32 * sy;
            for px in 0..self.width {
                let gx =
                    ((px as f32 + 0.5) / width * cols as f32 - 0.5).clamp(0.0, (cols - 1) as f32);
                let (doodle_mul, doodle_rim) = frost_doodle_effect(px as f32, py as f32, frost);
                let density = bilinear_frost_cell(&frost.cells.0, cols, rows, gx, gy)
                    * focus_cutout_factor(px as f32, py as f32, frost)
                    * doodle_mul;
                if density <= 0.004 && doodle_rim <= 0.004 {
                    continue;
                }
                let (threshold, crystal) = frost_pattern_sample(px as f32 * sx, fy);
                let (red, green, blue, mut alpha) =
                    frost_shade_rgba(density, frost.opacity_scale, threshold, crystal);
                alpha = (alpha + doodle_rim * frost.opacity_scale).clamp(0.0, 0.92);
                if alpha <= 0.004 {
                    continue;
                }
                self.blend_pixel(
                    px as i32 - ox,
                    py as i32 - oy,
                    ColorRgba::new(red, green, blue, alpha),
                    1.0,
                );
            }
        }
        true
    }
}

pub const FROST_CANVAS_W: u32 = 480;

pub const FROST_CANVAS_H: u32 = 270;

#[derive(Debug, Clone)]
pub struct FrostPatternLut {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) entries: Vec<[u8; 2]>,
}
