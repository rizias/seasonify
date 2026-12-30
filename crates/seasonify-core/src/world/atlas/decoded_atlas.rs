use super::*;

pub const MAX_ATLAS_DIM_PX: u32 = 4096;

pub const MAX_SINGLE_ATLAS_BYTES: usize = 64 * 1024 * 1024;

pub const MAX_SPRITE_PNG_FILE_BYTES: usize = 64 * 1024 * 1024;

pub const MAX_TOTAL_ATLAS_BYTES: usize = 512 * 1024 * 1024;

pub(super) const MAX_SPRITE_SHEETS: usize = u16::MAX as usize - 1;

#[derive(Debug, Clone)]
pub struct DecodedAtlas {
    pub id: SpriteSheetId,
    pub(super) generation: u64,
    pub width_px: u32,
    pub height_px: u32,
    pub bgra_premul: Arc<[u8]>,
}

impl DecodedAtlas {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn try_new(
        id: SpriteSheetId,
        width_px: u32,
        height_px: u32,
        bgra_premul: Arc<[u8]>,
    ) -> Result<Self, String> {
        static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);
        if width_px == 0
            || height_px == 0
            || width_px > MAX_ATLAS_DIM_PX
            || height_px > MAX_ATLAS_DIM_PX
        {
            return Err(format!(
                "invalid atlas dimensions {width_px}x{height_px} (must be 1..={MAX_ATLAS_DIM_PX})"
            ));
        }
        let expected = (width_px as usize)
            .checked_mul(height_px as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "atlas byte size overflow".to_string())?;
        if expected > MAX_SINGLE_ATLAS_BYTES {
            return Err(format!(
                "atlas buffer {expected} bytes exceeds {} MiB single-atlas limit",
                MAX_SINGLE_ATLAS_BYTES / (1024 * 1024)
            ));
        }
        if bgra_premul.len() < expected {
            return Err(format!(
                "atlas buffer truncated: got {}, expected {expected}",
                bgra_premul.len()
            ));
        }
        Ok(Self {
            id,
            generation: NEXT_GENERATION.fetch_add(1, Ordering::Relaxed),
            width_px,
            height_px,
            bgra_premul,
        })
    }

    pub fn has_valid_buffer(&self) -> bool {
        self.width_px > 0
            && self.height_px > 0
            && (self.width_px as usize)
                .checked_mul(self.height_px as usize)
                .and_then(|px| px.checked_mul(4))
                .is_some_and(|expected| self.bgra_premul.len() >= expected)
    }

    pub fn byte_len(&self) -> usize {
        self.bgra_premul.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpriteDrawParams {
    pub tint: Option<crate::render::TintTransform>,
    pub src_px: [f32; 4],
    pub dst_px: [f32; 4],
    pub rotation_rad: f32,
    pub flip_x: bool,
    pub alpha: f32,
    pub nearest_neighbor: bool,
}

#[derive(Debug, Default, Clone)]
pub struct SpriteAtlasStore {
    pub(super) atlases: Vec<DecodedAtlas>,
    pub(super) by_key: HashMap<String, SpriteSheetId>,
    pub(super) total_bytes: usize,
}
