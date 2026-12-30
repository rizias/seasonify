use super::*;

pub struct D2DSurface {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) swap_chain: IDXGISwapChain1,
    pub(super) ctx: ID2D1DeviceContext,
    pub(super) factory: ID2D1Factory1,
    pub(super) _target_bitmap: ID2D1Bitmap1,
    pub(super) brush: ID2D1SolidColorBrush,
    pub(super) round_stroke: ID2D1StrokeStyle,
    pub(super) snowflake_sprite: Option<ID2D1Bitmap1>,
    pub(super) frost_canvas_bmp: Option<ID2D1Bitmap1>,
    pub(super) frost_lut: Option<FrostPatternLut>,
    pub(super) frost_staging_bgra: Vec<u8>,
    pub(super) frost_last_key: Option<FrostCacheKey>,
    pub(super) atlas_cache: Rc<RefCell<GpuAtlasCache>>,
    pub(super) fill_geo_cache: HashMap<u64, CachedPathGeometry>,
    pub(super) stroke_geo_cache: HashMap<u64, CachedPathGeometry>,
    pub(super) frame_seq: u64,
    pub(super) origin_offset: (f32, f32),
    pub(super) _dcomp_target: Option<IDCompositionTarget>,
    pub(super) _dcomp_visual: Option<IDCompositionVisual>,
}

impl D2DSurface {
    pub fn set_origin_offset(&mut self, dx: f32, dy: f32) {
        self.origin_offset = (dx, dy);
    }

    pub fn origin_offset(&self) -> (f32, f32) {
        self.origin_offset
    }

    #[cfg(test)]
    pub fn cached_geometry_counts(&self) -> (usize, usize) {
        (self.fill_geo_cache.len(), self.stroke_geo_cache.len())
    }

    #[allow(unsafe_code)]
    pub fn begin_draw(&mut self) {
        self.frame_seq = self.frame_seq.saturating_add(1);
        if self.frame_seq.is_multiple_of(12) {
            let cutoff = self.frame_seq.saturating_sub(4);
            if !self.fill_geo_cache.is_empty() {
                self.fill_geo_cache.retain(|_, e| e.last_seen >= cutoff);
            }
            if !self.stroke_geo_cache.is_empty() {
                self.stroke_geo_cache.retain(|_, e| e.last_seen >= cutoff);
            }
        }
        let (ox, oy) = self.origin_offset;
        let xform = Matrix3x2 {
            M11: 1.0,
            M12: 0.0,
            M21: 0.0,
            M22: 1.0,
            M31: -ox,
            M32: -oy,
        };
        // SAFETY: `self.ctx` is bound to `self._target_bitmap` on the calling render thread.
        unsafe {
            self.ctx.BeginDraw();
            self.ctx.SetTransform(&raw const xform);
        }
    }

    #[allow(unsafe_code)]
    pub fn end_draw_and_present(&mut self, vsync: bool) -> Result<()> {
        // SAFETY: Completes the active `BeginDraw` batch and presents `self.swap_chain`.
        unsafe {
            self.ctx.EndDraw(None, None)?;
            self.swap_chain
                .Present(u32::from(vsync), DXGI_PRESENT(0))
                .ok()?;
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    pub fn fill_solid_bg(&mut self, color: ColorRgba) {
        // SAFETY: Valid between `BeginDraw` and `EndDraw` on `self.ctx`.
        unsafe {
            self.ctx.Clear(Some(&to_d2d_color(color)));
        }
    }

    #[allow(unsafe_code)]
    fn set_color(&self, color: ColorRgba) {
        // SAFETY: `self.brush` belongs to `self.ctx` on this single-threaded Direct2D factory.
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
        }
    }
}

fn to_d2d_color(c: ColorRgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn has_valid_sprite_params(params: &SpriteDrawParams) -> bool {
    let [sx, sy, sw, sh] = params.src_px;
    let [dx, dy, dw, dh] = params.dst_px;
    sx.is_finite()
        && sy.is_finite()
        && sw.is_finite()
        && sh.is_finite()
        && dx.is_finite()
        && dy.is_finite()
        && dw.is_finite()
        && dh.is_finite()
        && params.rotation_rad.is_finite()
        && params.alpha.is_finite()
        && sw > 0.0
        && sh > 0.0
        && dw > 0.5
        && dh > 0.5
}

fn compute_sprite_transform(
    dst_px: [f32; 4],
    flip_x: bool,
    rotation_rad: f32,
    origin_offset: (f32, f32),
) -> Matrix3x2 {
    let [dx, dy, dw, dh] = dst_px;
    let cx = dx + dw * 0.5;
    let cy = dy + dh * 0.5;
    let fx = if flip_x { -1.0_f32 } else { 1.0_f32 };
    let (sin_r, cos_r) = rotation_rad.sin_cos();
    let m11 = fx * cos_r;
    let m12 = fx * sin_r;
    let m21 = -sin_r;
    let m22 = cos_r;
    let m31 = cx - cx * m11 - cy * m21;
    let m32 = cy - cx * m12 - cy * m22;
    let (ox, oy) = origin_offset;
    Matrix3x2 {
        M11: m11,
        M12: m12,
        M21: m21,
        M22: m22,
        M31: m31 - ox,
        M32: m32 - oy,
    }
}

impl DrawTarget for D2DSurface {
    fn width_px(&self) -> u32 {
        self.width
    }

    fn height_px(&self) -> u32 {
        self.height
    }

    #[allow(unsafe_code)]
    fn clear_transparent(&mut self) {
        // SAFETY: Clears the active Direct2D render target to premultiplied transparent `(0,0,0,0)`.
        unsafe {
            self.ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: ColorRgba) {
        self.fill_ellipse(cx, cy, radius, radius, color);
    }

    #[allow(unsafe_code)]
    fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, color: ColorRgba) {
        if rx <= 0.1 || ry <= 0.1 {
            return;
        }
        self.set_color(color);
        let ellipse = D2D1_ELLIPSE {
            point: D2D_POINT_2F { X: cx, Y: cy },
            radiusX: rx,
            radiusY: ry,
        };
        // SAFETY: `self.brush` was created by `self.ctx`, and `ellipse` lives on stack across `FillEllipse`.
        unsafe {
            self.ctx.FillEllipse(&raw const ellipse, &self.brush);
        }
    }

    #[allow(unsafe_code)]
    fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: ColorRgba) {
        if w <= 0.1 || h <= 0.1 {
            return;
        }
        self.set_color(color);
        let rect = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        if radius <= 0.05 {
            // SAFETY: `rect` and `self.brush` are valid on `self.ctx`.
            unsafe {
                self.ctx.FillRectangle(&raw const rect, &self.brush);
            }
            return;
        }
        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: `rr` and `self.brush` are valid on `self.ctx`.
        unsafe {
            self.ctx.FillRoundedRectangle(&raw const rr, &self.brush);
        }
    }

    #[allow(unsafe_code)]
    fn fill_polygon(&mut self, points: &[(f32, f32)], color: ColorRgba) {
        if points.len() < 3 {
            return;
        }
        let Some(geo) = get_or_build_cached_geometry(
            &mut self.fill_geo_cache,
            &self.factory,
            self.frame_seq,
            points,
            true,
        ) else {
            return;
        };
        self.set_color(color);
        // SAFETY: `geo` was created by `self.factory` (same D2D factory as `self.ctx`) and `self.brush` belongs to `self.ctx`.
        unsafe {
            self.ctx.FillGeometry(&geo, &self.brush, None);
        }
    }

    #[allow(unsafe_code)]
    fn draw_snowflake_sprite(&mut self, cx: f32, cy: f32, radius: f32, alpha: f32) -> bool {
        let Some(ref bmp) = self.snowflake_sprite else {
            return false;
        };
        if !cx.is_finite() || !cy.is_finite() || !radius.is_finite() || radius <= 0.2 {
            return true;
        }
        let half = (radius * 1.35).clamp(2.2, 18.0);
        let dest = D2D_RECT_F {
            left: cx - half,
            top: cy - half,
            right: cx + half,
            bottom: cy + half,
        };
        // SAFETY: `bmp` was created on `self.ctx` and `dest` is a valid stack `D2D_RECT_F`.
        unsafe {
            self.ctx.DrawBitmap(
                bmp,
                Some(&raw const dest),
                alpha.clamp(0.0, 1.0),
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
        true
    }

    #[allow(unsafe_code)]
    fn draw_sprite(&mut self, atlas: &DecodedAtlas, params: SpriteDrawParams) -> bool {
        if !has_valid_sprite_params(&params) {
            return true;
        }
        let alpha = params.alpha.clamp(0.0, 1.0);
        if alpha <= 0.001 {
            return true;
        }
        let Some(bmp) = self
            .atlas_cache
            .borrow_mut()
            .get_or_upload(&self.ctx, atlas, params.tint)
        else {
            return false;
        };
        let [sx, sy, sw, sh] = params.src_px;
        let [dx, dy, dw, dh] = params.dst_px;
        let src_rect = D2D_RECT_F {
            left: sx.clamp(0.0, atlas.width_px as f32),
            top: sy.clamp(0.0, atlas.height_px as f32),
            right: (sx + sw).clamp(0.0, atlas.width_px as f32),
            bottom: (sy + sh).clamp(0.0, atlas.height_px as f32),
        };
        let dst_rect = D2D_RECT_F {
            left: dx,
            top: dy,
            right: dx + dw,
            bottom: dy + dh,
        };
        let interp = if params.nearest_neighbor {
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR
        } else {
            D2D1_INTERPOLATION_MODE_LINEAR
        };

        let needs_xform = params.flip_x || params.rotation_rad.abs() > 1e-4;
        // SAFETY: `bmp` belongs to `self.ctx`'s `ID2D1Device`; saves and restores transform around `DrawBitmap`.
        unsafe {
            let mut prev = Matrix3x2::default();
            if needs_xform {
                self.ctx.GetTransform(&raw mut prev);
                let xform = compute_sprite_transform(
                    params.dst_px,
                    params.flip_x,
                    params.rotation_rad,
                    self.origin_offset,
                );
                self.ctx.SetTransform(&raw const xform);
            }
            self.ctx.DrawBitmap(
                &bmp,
                Some(&raw const dst_rect),
                alpha,
                interp,
                Some(&raw const src_rect),
                None,
            );
            if needs_xform {
                self.ctx.SetTransform(&raw const prev);
            }
        }
        true
    }

    #[allow(unsafe_code)]
    fn stroke_polyline(&mut self, points: &[(f32, f32)], width: f32, color: ColorRgba) {
        if points.len() < 2 {
            return;
        }
        let stroke_w = width.max(0.75);
        if points.len() <= 10 {
            self.set_color(color);
            // SAFETY: `self.brush` and `self.round_stroke` belong to `self.ctx`/`self.factory`.
            unsafe {
                for seg in points.windows(2) {
                    self.ctx.DrawLine(
                        D2D_POINT_2F {
                            X: seg[0].0,
                            Y: seg[0].1,
                        },
                        D2D_POINT_2F {
                            X: seg[1].0,
                            Y: seg[1].1,
                        },
                        &self.brush,
                        stroke_w,
                        &self.round_stroke,
                    );
                }
            }
            return;
        }
        let Some(geo) = get_or_build_cached_geometry(
            &mut self.stroke_geo_cache,
            &self.factory,
            self.frame_seq,
            points,
            false,
        ) else {
            return;
        };
        self.set_color(color);
        // SAFETY: `geo`, `self.brush`, and `self.round_stroke` all share `self.ctx`'s Direct2D factory/device domain.
        unsafe {
            self.ctx
                .DrawGeometry(&geo, &self.brush, stroke_w, &self.round_stroke);
        }
    }

    #[allow(unsafe_code)]
    fn draw_frost_field(&mut self, origin: (f32, f32), frost: &FrostFieldVisual) -> bool {
        if usize::from(frost.cols) != FROST_GRID_COLS
            || usize::from(frost.rows) != FROST_GRID_ROWS
            || self.width == 0
            || self.height == 0
        {
            return false;
        }
        let Some(canvas_bmp) = self.ensure_frost_canvas_bitmap().cloned() else {
            return false;
        };
        let opacity_q = (frost.opacity_scale.clamp(0.0, 1.0) * 255.0).round() as u8;
        let clear_q = frost.clear_rect_px.map(|r| {
            [
                r[0].round() as i32,
                r[1].round() as i32,
                r[2].round() as i32,
                r[3].round() as i32,
            ]
        });
        let feather_q = frost.clear_feather_px.max(0.0).round() as u16;
        let radius_q = frost.clear_corner_radius_px.max(0.0).round() as u16;
        let doodle_q: FrostDoodleKey = frost.doodles.map(|d| {
            (
                d.kind,
                d.center_px[0].round() as i16,
                d.center_px[1].round() as i16,
                (d.progress.clamp(0.0, 1.0) * 64.0).round() as u8,
                (d.alpha.clamp(0.0, 1.0) * 64.0).round() as u8,
            )
        });
        let cache_key = (
            frost.cells.0,
            opacity_q,
            clear_q,
            feather_q,
            radius_q,
            doodle_q,
        );
        if self.frost_last_key.as_ref() != Some(&cache_key) {
            let lut = self
                .frost_lut
                .get_or_insert_with(|| FrostPatternLut::new(FROST_CANVAS_W, FROST_CANVAS_H));
            let needed = lut.byte_len();
            if self.frost_staging_bgra.len() != needed {
                self.frost_staging_bgra.resize(needed, 0);
            }
            lut.render_premultiplied_bgra(
                frost,
                (self.width as f32, self.height as f32),
                &mut self.frost_staging_bgra,
            );
            let pitch = FROST_CANVAS_W * 4;
            // SAFETY: `canvas_bmp` is `FROST_CANVAS_W x FROST_CANVAS_H` BGRA8; `frost_staging_bgra` holds exact `pitch * FROST_CANVAS_H` bytes.
            let uploaded = unsafe {
                canvas_bmp.CopyFromMemory(None, self.frost_staging_bgra.as_ptr().cast(), pitch)
            };
            if uploaded.is_err() {
                return false;
            }
            self.frost_last_key = Some(cache_key);
        }
        let full_rect = D2D_RECT_F {
            left: origin.0,
            top: origin.1,
            right: origin.0 + self.width as f32,
            bottom: origin.1 + self.height as f32,
        };
        // SAFETY: `canvas_bmp` belongs to `self.ctx`; draws inside active `BeginDraw` batch.
        unsafe {
            self.ctx.DrawBitmap(
                &canvas_bmp,
                Some(&raw const full_rect),
                1.0,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
        true
    }
}
