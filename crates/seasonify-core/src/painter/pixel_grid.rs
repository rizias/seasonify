use crate::traits::{ColorRgba, DrawTarget};
use crate::world::{DecodedAtlas, SpriteDrawParams};

pub(super) struct PixelGridTarget<'a, T: DrawTarget> {
    inner: &'a mut T,
    cell: f32,
    clip_right: f32,
    clip_bottom: f32,
    xs_buf: &'a mut Vec<f32>,
}

impl<'a, T: DrawTarget> PixelGridTarget<'a, T> {
    pub(super) fn new(
        inner: &'a mut T,
        scale: f32,
        origin: (f32, f32),
        xs_buf: &'a mut Vec<f32>,
    ) -> Self {
        Self {
            clip_right: origin.0 + inner.width_px() as f32,
            clip_bottom: origin.1 + inner.height_px() as f32,
            inner,
            cell: (1.85 * scale).round().max(2.0),
            xs_buf,
        }
    }

    fn max_gx(&self) -> i32 {
        ((self.clip_right / self.cell).ceil() as i32).max(1)
    }

    fn max_gy(&self) -> i32 {
        ((self.clip_bottom / self.cell).ceil() as i32).max(1)
    }

    fn pixel_rect(&mut self, gx: i32, gy: i32, gw: i32, gh: i32, color: ColorRgba) {
        if gw <= 0 || gh <= 0 {
            return;
        }
        let c = self.cell;
        self.inner.fill_rounded_rect(
            gx as f32 * c,
            gy as f32 * c,
            gw as f32 * c,
            gh as f32 * c,
            0.0,
            color,
        );
    }
}

impl<T: DrawTarget> DrawTarget for PixelGridTarget<'_, T> {
    fn width_px(&self) -> u32 {
        self.inner.width_px()
    }

    fn height_px(&self) -> u32 {
        self.inner.height_px()
    }

    fn clear_transparent(&mut self) {
        self.inner.clear_transparent();
    }

    fn fill_rounded_rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        _radius: f32,
        color: ColorRgba,
    ) {
        if !x.is_finite()
            || !y.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width <= 0.0
            || height <= 0.0
        {
            return;
        }
        let vp_w = self.clip_right;
        let vp_h = self.clip_bottom;
        let x0 = x.clamp(0.0, vp_w);
        let y0 = y.clamp(0.0, vp_h);
        let x1 = (x + width).clamp(0.0, vp_w);
        let y1 = (y + height).clamp(0.0, vp_h);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let cell = self.cell;
        let gx0 = (x0 / cell).floor() as i32;
        let gy0 = (y0 / cell).floor() as i32;
        let gw = if x1 == vp_w {
            self.max_gx() - gx0
        } else {
            ((x1 - x0) / cell).round().max(1.0) as i32
        };
        let gh = if y1 == vp_h {
            self.max_gy() - gy0
        } else {
            ((y1 - y0) / cell).round().max(1.0) as i32
        };
        self.pixel_rect(gx0, gy0, gw, gh, color);
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: ColorRgba) {
        self.fill_ellipse(cx, cy, radius, radius, color);
    }

    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, color: ColorRgba) {
        if !cx.is_finite()
            || !cy.is_finite()
            || !rx.is_finite()
            || !ry.is_finite()
            || rx <= 0.0
            || ry <= 0.0
        {
            return;
        }
        let c = self.cell;
        let vp_w = self.clip_right;
        let vp_h = self.clip_bottom;
        if cx + rx < 0.0 || cx - rx > vp_w || cy + ry < 0.0 || cy - ry > vp_h {
            return;
        }
        let rx_g = (rx / c).max(0.5);
        let ry_g = (ry / c).max(0.5);
        let max_gx = self.max_gx();
        let max_gy = self.max_gy();
        if rx_g <= 0.75 && ry_g <= 0.75 {
            let gx = (cx / c).floor() as i32;
            let gy = (cy / c).floor() as i32;
            if gx >= 0 && gx < max_gx && gy >= 0 && gy < max_gy {
                self.pixel_rect(gx, gy, 1, 1, color);
            }
            return;
        }
        let gcx = cx / c;
        let gcy = cy / c;
        let y0 = ((cy - ry).clamp(0.0, vp_h) / c).floor() as i32;
        let y1 = (((cy + ry).clamp(0.0, vp_h) / c).ceil() as i32).min(max_gy - 1);
        for gy in y0..=y1 {
            let dy = ((gy as f32 + 0.5) - gcy) / ry_g;
            if dy.abs() <= 1.0 {
                let half_w = (1.0 - dy * dy).sqrt() * rx_g;
                let gx0 = ((gcx - half_w).round() as i32).clamp(0, max_gx);
                let gx1 = ((gcx + half_w).round() as i32).clamp(0, max_gx);
                if gx1 > gx0 {
                    self.pixel_rect(gx0, gy, gx1 - gx0, 1, color);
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
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        for &(x, y) in points {
            if !x.is_finite() || !y.is_finite() {
                return;
            }
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let vp_w = self.clip_right;
        let vp_h = self.clip_bottom;
        if max_x < 0.0 || min_x > vp_w || max_y < 0.0 || min_y > vp_h {
            return;
        }
        let c = self.cell;
        let max_gx = self.max_gx();
        let max_gy = self.max_gy();
        let gy0 = (min_y.clamp(0.0, vp_h) / c).floor() as i32;
        let gy1 = ((max_y.clamp(0.0, vp_h) / c).ceil() as i32).min(max_gy - 1);

        let n = points.len();
        for gy in gy0..=gy1 {
            let sy = (gy as f32 + 0.5) * c;
            self.xs_buf.clear();
            for i in 0..n {
                let (x1, y1) = points[i];
                let (x2, y2) = points[(i + 1) % n];
                if (y1 <= sy && y2 > sy) || (y2 <= sy && y1 > sy) {
                    let t = (sy - y1) / (y2 - y1);
                    self.xs_buf.push(x1 + t * (x2 - x1));
                }
            }
            self.xs_buf.sort_unstable_by(f32::total_cmp);
            let mut k = 0;
            while k + 1 < self.xs_buf.len() {
                let lx = self.xs_buf[k];
                let rx = self.xs_buf[k + 1];
                k += 2;
                if rx - lx <= 1e-4 {
                    continue;
                }
                let clx = lx.clamp(0.0, vp_w);
                let crx = rx.clamp(0.0, vp_w);
                if crx <= clx {
                    continue;
                }
                let gx0 = ((clx / c - 0.5).ceil() as i32).clamp(0, max_gx);
                let gx1 = (((crx / c - 0.5).floor() as i32) + 1).clamp(0, max_gx);
                if gx1 > gx0 {
                    self.pixel_rect(gx0, gy, gx1 - gx0, 1, color);
                }
            }
        }
    }

    fn stroke_polyline(&mut self, points: &[(f32, f32)], width: f32, color: ColorRgba) {
        if points.len() < 2 || !width.is_finite() || width <= 0.0 {
            return;
        }
        let c = self.cell;
        let vp_w = self.clip_right;
        let vp_h = self.clip_bottom;
        let max_gx = self.max_gx();
        let max_gy = self.max_gy();
        let brush = (width / c).round().max(1.0) as i32;
        let mut last = (i32::MIN, i32::MIN);
        for win in points.windows(2) {
            let (x0, y0) = win[0];
            let (x1, y1) = win[1];
            if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
                continue;
            }
            if x0.max(x1) < 0.0 || x0.min(x1) > vp_w || y0.max(y1) < 0.0 || y0.min(y1) > vp_h {
                continue;
            }
            let dx = x1 - x0;
            let dy = y1 - y0;
            let mut t0 = 0.0_f32;
            let mut t1 = 1.0_f32;
            let clip = |p: f32, q: f32, t0: &mut f32, t1: &mut f32| -> bool {
                if p.abs() < 1e-6 {
                    return q >= 0.0;
                }
                let r = q / p;
                if p < 0.0 {
                    if r > *t1 {
                        return false;
                    }
                    if r > *t0 {
                        *t0 = r;
                    }
                } else {
                    if r < *t0 {
                        return false;
                    }
                    if r < *t1 {
                        *t1 = r;
                    }
                }
                true
            };
            if !clip(-dx, x0, &mut t0, &mut t1)
                || !clip(dx, vp_w - x0, &mut t0, &mut t1)
                || !clip(-dy, y0, &mut t0, &mut t1)
                || !clip(dy, vp_h - y0, &mut t0, &mut t1)
            {
                continue;
            }
            let cx0 = x0 + dx * t0;
            let cy0 = y0 + dy * t0;
            let cx1 = x0 + dx * t1;
            let cy1 = y0 + dy * t1;
            let cdx = cx1 - cx0;
            let cdy = cy1 - cy0;
            let max_steps = (max_gx + max_gy).max(64);
            let steps = ((cdx.hypot(cdy) / (c * 0.75)).ceil() as i32).clamp(1, max_steps);
            for s in 0..=steps {
                let t = s as f32 / steps as f32;
                let gx = ((cx0 + cdx * t) / c).floor() as i32;
                let gy = ((cy0 + cdy * t) / c).floor() as i32;
                if gx >= 0 && gx < max_gx && gy >= 0 && gy < max_gy && (gx, gy) != last {
                    self.pixel_rect(gx, gy, brush, brush, color);
                    last = (gx, gy);
                }
            }
        }
    }

    fn draw_sprite(&mut self, atlas: &DecodedAtlas, mut params: SpriteDrawParams) -> bool {
        if !params.dst_px.iter().all(|v| v.is_finite())
            || params.dst_px[2] <= 0.5
            || params.dst_px[3] <= 0.5
        {
            return true;
        }
        params.nearest_neighbor = true;
        params.dst_px = [
            params.dst_px[0].round(),
            params.dst_px[1].round(),
            params.dst_px[2].round().max(1.0),
            params.dst_px[3].round().max(1.0),
        ];
        self.inner.draw_sprite(atlas, params)
    }

    fn draw_frost_field(
        &mut self,
        origin: (f32, f32),
        frost: &crate::render::FrostFieldVisual,
    ) -> bool {
        self.inner.draw_frost_field(origin, frost)
    }
}
