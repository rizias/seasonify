use super::*;

pub fn parse_and_validate_png_ihdr(raw: &[u8]) -> Result<(u32, u32), String> {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if raw.len() < 33 || raw[..8] != SIG {
        return Err("invalid PNG signature".into());
    }
    let ihdr_len = u32::from_be_bytes([raw[8], raw[9], raw[10], raw[11]]);
    if ihdr_len != 13 || &raw[12..16] != b"IHDR" {
        return Err("missing or malformed PNG IHDR chunk".into());
    }
    let w = u32::from_be_bytes([raw[16], raw[17], raw[18], raw[19]]);
    let h = u32::from_be_bytes([raw[20], raw[21], raw[22], raw[23]]);
    if w == 0 || h == 0 || w > MAX_ATLAS_DIM_PX || h > MAX_ATLAS_DIM_PX {
        return Err(format!(
            "PNG dimensions {w}x{h} exceed safe atlas limit 1..={MAX_ATLAS_DIM_PX}"
        ));
    }
    Ok((w, h))
}

pub(super) fn convert_to_premul_bgra(
    src: &[u8],
    color_type: png::ColorType,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "pixel count overflow".to_string())?;
    let mut out = vec![0u8; pixels * 4];

    match color_type {
        png::ColorType::Rgba => {
            if src.len() < pixels * 4 {
                return Err("truncated RGBA PNG buffer".into());
            }
            for idx in 0..pixels {
                let red = u16::from(src[idx * 4]);
                let green = u16::from(src[idx * 4 + 1]);
                let blue = u16::from(src[idx * 4 + 2]);
                let alpha = u16::from(src[idx * 4 + 3]);
                out[idx * 4] = ((blue * alpha + 127) / 255) as u8;
                out[idx * 4 + 1] = ((green * alpha + 127) / 255) as u8;
                out[idx * 4 + 2] = ((red * alpha + 127) / 255) as u8;
                out[idx * 4 + 3] = alpha as u8;
            }
        }
        png::ColorType::Rgb => {
            if src.len() < pixels * 3 {
                return Err("truncated RGB PNG buffer".into());
            }
            for idx in 0..pixels {
                out[idx * 4] = src[idx * 3 + 2];
                out[idx * 4 + 1] = src[idx * 3 + 1];
                out[idx * 4 + 2] = src[idx * 3];
                out[idx * 4 + 3] = 255;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            if src.len() < pixels * 2 {
                return Err("truncated GrayAlpha PNG buffer".into());
            }
            for idx in 0..pixels {
                let luma = u16::from(src[idx * 2]);
                let alpha = u16::from(src[idx * 2 + 1]);
                let premul = ((luma * alpha + 127) / 255) as u8;
                out[idx * 4] = premul;
                out[idx * 4 + 1] = premul;
                out[idx * 4 + 2] = premul;
                out[idx * 4 + 3] = alpha as u8;
            }
        }
        png::ColorType::Grayscale => {
            if src.len() < pixels {
                return Err("truncated Grayscale PNG buffer".into());
            }
            for idx in 0..pixels {
                let luma = src[idx];
                out[idx * 4] = luma;
                out[idx * 4 + 1] = luma;
                out[idx * 4 + 2] = luma;
                out[idx * 4 + 3] = 255;
            }
        }
        png::ColorType::Indexed => {
            return Err("unexpanded indexed PNG unsupported".into());
        }
    }
    Ok(out)
}
