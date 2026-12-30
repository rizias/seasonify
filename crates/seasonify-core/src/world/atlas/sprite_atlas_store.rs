use super::*;

impl SpriteAtlasStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.atlases.len()
    }

    pub fn is_empty(&self) -> bool {
        self.atlases.is_empty()
    }

    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn get(&self, id: SpriteSheetId) -> Option<&DecodedAtlas> {
        self.atlases.get(usize::from(id.0))
    }

    pub(crate) fn pack_sprite(&self, dir: &Path, sheet: &str) -> Option<&DecodedAtlas> {
        self.get_by_key(&Self::pack_key(dir, sheet))
    }

    pub(crate) fn pack_key(dir: &Path, sheet: &str) -> String {
        format!("{}::{}", dir.display(), sheet)
    }

    pub fn get_by_key(&self, key: &str) -> Option<&DecodedAtlas> {
        self.by_key.get(key).and_then(|&id| self.get(id))
    }

    pub(super) fn next_id(&self) -> Result<SpriteSheetId, String> {
        if self.len() >= MAX_SPRITE_SHEETS {
            return Err(format!(
                "sprite sheets: exceeds {MAX_SPRITE_SHEETS} entries"
            ));
        }
        Ok(SpriteSheetId(self.len() as u16))
    }

    pub(crate) fn merge_pack(&mut self, pack: &mut Self) -> Result<(), String> {
        if pack.is_empty() {
            return Ok(());
        }
        let mut keys: Vec<_> = pack.by_key.iter().collect();
        keys.sort_unstable_by_key(|(_, id)| id.0);
        let mut staged = self.clone();
        for (key, local_id) in keys {
            let atlas = &mut pack.atlases[usize::from(local_id.0)];
            if let Some(shared) = staged.get_by_key(key)
                && shared.width_px == atlas.width_px
                && shared.height_px == atlas.height_px
                && shared.bgra_premul == atlas.bgra_premul
            {
                *atlas = DecodedAtlas {
                    id: *local_id,
                    ..shared.clone()
                };
                continue;
            }
            staged.total_bytes += atlas.byte_len();
            if staged.total_bytes > MAX_TOTAL_ATLAS_BYTES {
                return Err(format!(
                    "sprite '{key}' exceeds global decoded atlas budget"
                ));
            }
            let id = staged.next_id()?;
            staged.atlases.push(DecodedAtlas {
                id,
                ..atlas.clone()
            });
            staged.by_key.insert(key.clone(), id);
        }
        *self = staged;
        Ok(())
    }

    pub fn insert_premul_bgra(
        &mut self,
        key: impl Into<String>,
        width_px: u32,
        height_px: u32,
        bgra_premul: Vec<u8>,
    ) -> Result<SpriteSheetId, String> {
        let key = key.into();
        if let Some(&existing) = self.by_key.get(&key) {
            return Ok(existing);
        }
        if width_px == 0
            || height_px == 0
            || width_px > MAX_ATLAS_DIM_PX
            || height_px > MAX_ATLAS_DIM_PX
        {
            return Err(format!(
                "atlas '{key}' dimensions {width_px}x{height_px} outside 1..={MAX_ATLAS_DIM_PX}"
            ));
        }
        let expected = (width_px as usize)
            .checked_mul(height_px as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "atlas byte size overflow".to_string())?;
        if expected > MAX_SINGLE_ATLAS_BYTES {
            return Err(format!(
                "atlas '{key}' exceeds {} MiB single-atlas RGBA limit",
                MAX_SINGLE_ATLAS_BYTES / (1024 * 1024)
            ));
        }
        if bgra_premul.len() != expected {
            return Err(format!(
                "atlas '{key}' buffer size mismatch: got {}, expected {expected}",
                bgra_premul.len()
            ));
        }
        if self.total_bytes.saturating_add(expected) > MAX_TOTAL_ATLAS_BYTES {
            return Err(format!(
                "atlas '{key}' exceeds global {} MiB decoded atlas budget",
                MAX_TOTAL_ATLAS_BYTES / (1024 * 1024)
            ));
        }
        let id = self.next_id()?;
        self.atlases.push(DecodedAtlas::try_new(
            id,
            width_px,
            height_px,
            Arc::from(bgra_premul),
        )?);
        self.total_bytes += expected;
        self.by_key.insert(key, id);
        Ok(id)
    }

    pub(crate) fn load_particle_sprite(
        &mut self,
        dir: &Path,
        shape: &crate::world::ParticleShapeSpec,
    ) -> Result<Option<SpriteSheetId>, String> {
        let crate::world::ParticleShapeSpec::Sprite {
            sheet,
            frame,
            frame_w_px,
            frame_h_px,
        } = shape
        else {
            return Ok(None);
        };
        let extent = |size: Option<u16>, index: u16| {
            if size == Some(0) || (size.is_none() && index != 0) {
                return Err("particle sprite frame needs a positive size");
            }
            index
                .checked_add(1)
                .and_then(|n| n.checked_mul(size.unwrap_or(1)))
                .ok_or("particle sprite frame exceeds atlas bounds")
        };
        self.load_png_from_pack_dir_checked(
            dir,
            sheet,
            extent(*frame_w_px, frame[0])?,
            extent(*frame_h_px, frame[1])?,
        )
        .map(Some)
    }

    pub fn load_png_from_pack_dir(
        &mut self,
        pack_dir: &Path,
        sheet_rel_path: &str,
    ) -> Result<SpriteSheetId, String> {
        self.load_png_from_pack_dir_checked(pack_dir, sheet_rel_path, 1, 1)
    }

    pub fn load_png_from_pack_dir_checked(
        &mut self,
        pack_dir: &Path,
        sheet_rel_path: &str,
        min_frame_w: u16,
        min_frame_h: u16,
    ) -> Result<SpriteSheetId, String> {
        let rel = validate_relative_sheet_path(sheet_rel_path)?;
        let cache_key = Self::pack_key(pack_dir, sheet_rel_path);
        if let Some(&existing) = self.by_key.get(&cache_key) {
            if let Some(a) = self.get(existing)
                && u32::from(min_frame_w) <= a.width_px
                && u32::from(min_frame_h) <= a.height_px
            {
                return Ok(existing);
            }
            return Err(format!(
                "sprite '{sheet_rel_path}' frame {min_frame_w}x{min_frame_h} exceeds atlas dimensions"
            ));
        }

        let raw = read_pack_sprite_bytes(pack_dir, sheet_rel_path, &rel)?;

        let (ihdr_w, ihdr_h) = parse_and_validate_png_ihdr(&raw)?;
        if u32::from(min_frame_w) > ihdr_w || u32::from(min_frame_h) > ihdr_h {
            return Err(format!(
                "sprite '{sheet_rel_path}' frame {min_frame_w}x{min_frame_h} exceeds atlas dimensions {ihdr_w}x{ihdr_h}"
            ));
        }

        self.decode_png_bytes(cache_key, &raw)
    }

    pub fn decode_png_bytes(
        &mut self,
        key: impl Into<String>,
        raw_png: &[u8],
    ) -> Result<SpriteSheetId, String> {
        let key = key.into();
        if let Some(&existing) = self.by_key.get(&key) {
            return Ok(existing);
        }
        if raw_png.len() > MAX_SPRITE_PNG_FILE_BYTES {
            return Err(format!(
                "sprite '{key}' exceeds {} KiB byte limit",
                MAX_SPRITE_PNG_FILE_BYTES / 1024
            ));
        }
        let (ihdr_w, ihdr_h) = parse_and_validate_png_ihdr(raw_png)?;
        let expected_rgba = (ihdr_w as usize)
            .checked_mul(ihdr_h as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "PNG pixel size overflow".to_string())?;
        if expected_rgba > MAX_SINGLE_ATLAS_BYTES {
            return Err(format!(
                "sprite '{key}' RGBA buffer exceeds {} MiB single-atlas limit",
                MAX_SINGLE_ATLAS_BYTES / (1024 * 1024)
            ));
        }
        if self.total_bytes.saturating_add(expected_rgba) > MAX_TOTAL_ATLAS_BYTES {
            return Err(format!(
                "sprite '{key}' exceeds global {} MiB decoded atlas budget",
                MAX_TOTAL_ATLAS_BYTES / (1024 * 1024)
            ));
        }

        let mut decoder = png::Decoder::new(Cursor::new(raw_png));
        decoder.set_transformations(
            png::Transformations::EXPAND
                | png::Transformations::STRIP_16
                | png::Transformations::ALPHA,
        );
        let limits = png::Limits {
            bytes: expected_rgba
                .saturating_add(ihdr_h as usize * 8)
                .saturating_add(64 * 1024),
        };
        decoder.set_limits(limits);

        let mut reader = decoder
            .read_info()
            .map_err(|e| format!("sprite '{key}' PNG header decode failed: {e}"))?;
        let info = reader.info();
        if info.width != ihdr_w || info.height != ihdr_h {
            return Err(format!("sprite '{key}' PNG dimension mismatch"));
        }
        let out_size = reader.output_buffer_size();
        if out_size > expected_rgba.saturating_add(4096) {
            return Err(format!(
                "sprite '{key}' decoded buffer {out_size} exceeds safe bound {expected_rgba}"
            ));
        }

        let mut raw_buf = vec![0u8; out_size];
        let frame_info = reader
            .next_frame(&mut raw_buf)
            .map_err(|e| format!("sprite '{key}' PNG frame decode failed: {e}"))?;
        let src = &raw_buf[..frame_info.buffer_size()];
        let bgra = convert_to_premul_bgra(src, frame_info.color_type, ihdr_w, ihdr_h)?;
        self.insert_premul_bgra(key, ihdr_w, ihdr_h, bgra)
    }
}

fn read_pack_sprite_bytes(
    pack_dir: &Path,
    sheet_rel_path: &str,
    rel: &Path,
) -> Result<Vec<u8>, String> {
    let canon_root = std::fs::canonicalize(pack_dir)
        .map_err(|e| format!("failed to canonicalize pack dir: {e}"))?;
    let mut cursor_path = pack_dir.to_path_buf();
    for comp in rel.components() {
        cursor_path.push(comp);
        let meta = std::fs::symlink_metadata(&cursor_path)
            .map_err(|e| format!("sprite path '{sheet_rel_path}' not accessible: {e}"))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "sprite path '{sheet_rel_path}' traverses a symlink (rejected)"
            ));
        }
    }
    let meta = std::fs::symlink_metadata(&cursor_path)
        .map_err(|e| format!("sprite '{sheet_rel_path}' stat failed: {e}"))?;
    if !meta.file_type().is_file() {
        return Err(format!("sprite '{sheet_rel_path}' is not a regular file"));
    }
    let canon_file = std::fs::canonicalize(&cursor_path)
        .map_err(|e| format!("sprite '{sheet_rel_path}' canonicalize failed: {e}"))?;
    if !canon_file.starts_with(&canon_root) {
        return Err(format!(
            "sprite '{sheet_rel_path}' escapes pack directory (rejected)"
        ));
    }

    let file = open_regular_file_no_reparse(&canon_file, sheet_rel_path)?;
    let mut raw = Vec::new();
    file.take((MAX_SPRITE_PNG_FILE_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|e| format!("sprite '{sheet_rel_path}' read failed: {e}"))?;
    if raw.len() > MAX_SPRITE_PNG_FILE_BYTES {
        return Err(format!(
            "sprite '{sheet_rel_path}' exceeds {} KiB file limit",
            MAX_SPRITE_PNG_FILE_BYTES / 1024
        ));
    }
    Ok(raw)
}

fn open_regular_file_no_reparse(path: &Path, label: &str) -> Result<std::fs::File, String> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        opts.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = opts
        .open(path)
        .map_err(|e| format!("sprite '{label}' open failed: {e}"))?;
    let opened_meta = file
        .metadata()
        .map_err(|e| format!("sprite '{label}' fstat failed: {e}"))?;
    if !opened_meta.file_type().is_file() || opened_meta.file_type().is_symlink() {
        return Err(format!(
            "sprite '{label}' is a reparse point or non-regular file (rejected)"
        ));
    }
    Ok(file)
}

pub fn validate_relative_sheet_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty()
        || raw.len() > 128
        || raw.contains('\0')
        || raw.contains('\\')
        || raw.contains(':')
    {
        return Err(format!("unsafe sprite sheetPath '{raw}'"));
    }
    let p = Path::new(raw);
    let mut out = PathBuf::new();
    let mut count = 0usize;
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                out.push(seg);
                count += 1;
            }
            _ => {
                return Err(format!(
                    "sprite sheetPath '{raw}' must contain only normal relative path segments"
                ));
            }
        }
    }
    if count == 0 || count > 6 {
        return Err(format!("sprite sheetPath '{raw}' has invalid path depth"));
    }
    Ok(out)
}
