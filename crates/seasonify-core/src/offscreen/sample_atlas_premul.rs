use super::*;

impl SoftwareSurface {
    pub(super) fn compute_sprite_clip_bounds(
        &self,
        atlas: &DecodedAtlas,
        params: &SpriteDrawParams,
    ) -> Option<SpriteClipBounds> {
        let [sx, sy, sw, sh] = params.src_px;
        let [dx, dy, dw, dh] = params.dst_px;
        if !params.src_px.iter().all(|v| v.is_finite())
            || !params.dst_px.iter().all(|v| v.is_finite())
            || !params.rotation_rad.is_finite()
            || !params.alpha.is_finite()
            || sw <= 0.0
            || sh <= 0.0
            || dw <= 0.5
            || dh <= 0.5
        {
            return None;
        }
        let alpha = params.alpha.clamp(0.0, 1.0);
        if alpha <= 0.001 || !atlas.has_valid_buffer() {
            return None;
        }

        let cx = dx + dw * 0.5;
        let cy = dy + dh * 0.5;
        let cos_r = (-params.rotation_rad).cos();
        let sin_r = (-params.rotation_rad).sin();
        let half_diag = (dw * 0.5).hypot(dh * 0.5);
        let aw = atlas.width_px as i32;
        let ah = atlas.height_px as i32;
        let src_min_x = (sx.floor() as i32).clamp(0, aw - 1);
        let src_max_x = ((sx + sw).ceil() as i32 - 1).clamp(src_min_x, aw - 1);
        let src_min_y = (sy.floor() as i32).clamp(0, ah - 1);
        let src_max_y = ((sy + sh).ceil() as i32 - 1).clamp(src_min_y, ah - 1);

        Some(SpriteClipBounds {
            sx,
            sy,
            sw,
            sh,
            dw,
            dh,
            cx,
            cy,
            cos_r,
            sin_r,
            alpha,
            x0: ((cx - half_diag - 1.0).floor() as i32).max(0),
            x1: ((cx + half_diag + 1.0).ceil() as i32).min(self.width as i32 - 1),
            y0: ((cy - half_diag - 1.0).floor() as i32).max(0),
            y1: ((cy + half_diag + 1.0).ceil() as i32).min(self.height as i32 - 1),
            src_min_x,
            src_max_x,
            src_min_y,
            src_max_y,
        })
    }

    pub(super) fn blend_premul_sprite_pixel(
        &mut self,
        px: i32,
        py: i32,
        [pb, pg, pr, pa]: [f32; 4],
        alpha: f32,
    ) {
        let src_a = (pa * alpha).clamp(0.0, 1.0);
        if src_a <= 0.001 {
            return;
        }
        let dst_idx = ((py as usize) * (self.width as usize) + (px as usize)) * 4;
        let inv_a = 1.0 - src_a;
        let dst_b = f32::from(self.bgra[dst_idx]) / 255.0;
        let dst_g = f32::from(self.bgra[dst_idx + 1]) / 255.0;
        let dst_r = f32::from(self.bgra[dst_idx + 2]) / 255.0;
        let dst_a = f32::from(self.bgra[dst_idx + 3]) / 255.0;

        self.bgra[dst_idx] = ((pb * alpha + dst_b * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
        self.bgra[dst_idx + 1] =
            ((pg * alpha + dst_g * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
        self.bgra[dst_idx + 2] =
            ((pr * alpha + dst_r * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
        self.bgra[dst_idx + 3] = ((src_a + dst_a * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

fn sample_atlas_premul(atlas: &DecodedAtlas, b: &SpriteClipBounds, ix: i32, iy: i32) -> [f32; 4] {
    let cx_i = ix.clamp(b.src_min_x, b.src_max_x) as usize;
    let cy_i = iy.clamp(b.src_min_y, b.src_max_y) as usize;
    let off = (cy_i * (atlas.width_px as usize) + cx_i) * 4;
    [
        f32::from(atlas.bgra_premul[off]) / 255.0,
        f32::from(atlas.bgra_premul[off + 1]) / 255.0,
        f32::from(atlas.bgra_premul[off + 2]) / 255.0,
        f32::from(atlas.bgra_premul[off + 3]) / 255.0,
    ]
}

pub(super) fn sample_sprite_texel(
    atlas: &DecodedAtlas,
    b: &SpriteClipBounds,
    fx: f32,
    fy: f32,
    nearest_neighbor: bool,
) -> [f32; 4] {
    if nearest_neighbor {
        return sample_atlas_premul(atlas, b, fx.floor() as i32, fy.floor() as i32);
    }
    let gx = (fx - 0.5).clamp(b.src_min_x as f32, b.src_max_x as f32);
    let gy = (fy - 0.5).clamp(b.src_min_y as f32, b.src_max_y as f32);
    let x_lo = gx.floor() as i32;
    let y_lo = gy.floor() as i32;
    let tx = (gx - x_lo as f32).clamp(0.0, 1.0);
    let ty = (gy - y_lo as f32).clamp(0.0, 1.0);
    let c00 = sample_atlas_premul(atlas, b, x_lo, y_lo);
    let c10 = sample_atlas_premul(atlas, b, x_lo + 1, y_lo);
    let c01 = sample_atlas_premul(atlas, b, x_lo, y_lo + 1);
    let c11 = sample_atlas_premul(atlas, b, x_lo + 1, y_lo + 1);
    let mut out = [0.0_f32; 4];
    for k in 0..4 {
        let top = c00[k] + (c10[k] - c00[k]) * tx;
        let bot = c01[k] + (c11[k] - c01[k]) * tx;
        out[k] = top + (bot - top) * ty;
    }
    out
}

pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    write_png_chunk(&mut out, b"IHDR", &ihdr);

    let stride = (width as usize) * 4;
    let mut raw = Vec::with_capacity((stride + 1) * (height as usize));
    for row in 0..(height as usize) {
        raw.push(0);
        let start = row * stride;
        raw.extend_from_slice(&rgba[start..start + stride]);
    }

    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut offset = 0usize;
    while offset < raw.len() {
        let chunk_len = (raw.len() - offset).min(65535);
        let is_final = u8::from(offset + chunk_len >= raw.len());
        zlib.push(is_final);
        let len_u16 = chunk_len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + chunk_len]);
        offset += chunk_len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}
