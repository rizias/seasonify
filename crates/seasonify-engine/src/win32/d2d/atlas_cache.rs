use super::*;

pub struct GpuAtlasCache {
    #[cfg(test)]
    gpu_epoch: u64,
    bitmaps: HashMap<SpriteSheetId, CachedBitmap>,
    total_bytes: usize,
}

impl GpuAtlasCache {
    pub fn new(gpu_epoch: u64) -> Self {
        let _ = gpu_epoch;
        Self {
            #[cfg(test)]
            gpu_epoch,
            bitmaps: HashMap::new(),
            total_bytes: 0,
        }
    }

    #[cfg(test)]
    pub fn gpu_epoch(&self) -> u64 {
        self.gpu_epoch
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.bitmaps.len()
    }

    #[cfg(test)]
    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn clear(&mut self) {
        self.bitmaps.clear();
        self.total_bytes = 0;
    }

    #[allow(unsafe_code)]
    pub(super) fn get_or_upload(
        &mut self,
        ctx: &ID2D1DeviceContext,
        atlas: &DecodedAtlas,
        tint: Option<TintTransform>,
    ) -> Option<ID2D1Bitmap1> {
        let cached = self.bitmaps.get(&atlas.id);
        if let Some(existing) = cached
            && existing.generation == atlas.generation()
            && existing.tint == tint
        {
            return Some(existing.bitmap.clone());
        }
        let byte_len = atlas.byte_len();
        let other_bytes = self.total_bytes - cached.map_or(0, |entry| entry.bytes);
        if !atlas.has_valid_buffer() || other_bytes.saturating_add(byte_len) > MAX_TOTAL_ATLAS_BYTES
        {
            return None;
        }
        let tinted = tint.map(|t| tinted_bytes(atlas, t));
        let pixels = tinted.as_deref().unwrap_or(&atlas.bgra_premul);
        let pitch = atlas.width_px.checked_mul(4)?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        // SAFETY: The validated buffer and its same-length tinted copy cover every row of the checked pitch.
        let bmp = unsafe {
            ctx.CreateBitmap(
                D2D_SIZE_U {
                    width: atlas.width_px,
                    height: atlas.height_px,
                },
                Some(pixels.as_ptr().cast()),
                pitch,
                &raw const props,
            )
            .ok()?
        };
        self.total_bytes = other_bytes + byte_len;
        self.bitmaps.insert(
            atlas.id,
            CachedBitmap {
                bitmap: bmp.clone(),
                generation: atlas.generation(),
                tint,
                bytes: byte_len,
            },
        );
        Some(bmp)
    }
}

impl D2DSurface {
    #[allow(unsafe_code)]
    pub(super) fn ensure_frost_canvas_bitmap(&mut self) -> Option<&ID2D1Bitmap1> {
        if self.frost_canvas_bmp.is_none() {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                ..Default::default()
            };
            // SAFETY: Creates a `FROST_CANVAS_W x FROST_CANVAS_H` premultiplied BGRA8 bitmap on `self.ctx`.
            let bmp = unsafe {
                self.ctx.CreateBitmap(
                    D2D_SIZE_U {
                        width: FROST_CANVAS_W,
                        height: FROST_CANVAS_H,
                    },
                    None,
                    0,
                    &raw const props,
                )
            }
            .ok()?;
            self.frost_canvas_bmp = Some(bmp);
        }
        self.frost_canvas_bmp.as_ref()
    }
}
