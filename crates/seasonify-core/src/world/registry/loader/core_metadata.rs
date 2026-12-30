use super::*;

pub(super) const CORE_BUILTIN_PACK_JSON: &str =
    include_str!("../../../../../../packs/builtin/core.pack.json");

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CoreMetadata {
    pub(super) preference_defaults: PackSelection,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PackSelection {
    pub(super) flora_pack_id: String,
    pub(super) active_calendar_ids: Vec<String>,
}

pub(super) fn core_metadata() -> Result<&'static CoreMetadata, String> {
    static METADATA: std::sync::OnceLock<Result<CoreMetadata, String>> = std::sync::OnceLock::new();
    METADATA
        .get_or_init(|| {
            serde_json::from_str(CORE_BUILTIN_PACK_JSON)
                .map_err(|e| format!("core.pack.json metadata: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub(super) const EMBEDDED_SPRITE_ROOT: &str = "embedded";

pub(super) const EMBEDDED_SPRITES: [(&str, &[u8]); 15] = [
    (
        "sprites/meadow_hare.png",
        include_bytes!("../../../../../../packs/builtin/sprites/meadow_hare.png"),
    ),
    (
        "sprites/seasonal_tree.png",
        include_bytes!("../../../../../../packs/builtin/sprites/seasonal_tree.png"),
    ),
    (
        "sprites/berry_bush.png",
        include_bytes!("../../../../../../packs/builtin/sprites/berry_bush.png"),
    ),
    (
        "sprites/bird_bullfinch.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_bullfinch.png"),
    ),
    (
        "sprites/bird_titmouse.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_titmouse.png"),
    ),
    (
        "sprites/bird_waxwing.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_waxwing.png"),
    ),
    (
        "sprites/bird_sparrow.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_sparrow.png"),
    ),
    (
        "sprites/bird_robin.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_robin.png"),
    ),
    (
        "sprites/bird_shima_enaga.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_shima_enaga.png"),
    ),
    (
        "sprites/bird_cardinal.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_cardinal.png"),
    ),
    (
        "sprites/bird_blue_jay.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_blue_jay.png"),
    ),
    (
        "sprites/bird_barn_swallow.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_barn_swallow.png"),
    ),
    (
        "sprites/bird_pygmy_owl.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_pygmy_owl.png"),
    ),
    (
        "sprites/bird_woodpecker.png",
        include_bytes!("../../../../../../packs/builtin/sprites/bird_woodpecker.png"),
    ),
    (
        "sprites/festive_santa_hat.png",
        include_bytes!("../../../../../../packs/builtin/sprites/festive_santa_hat.png"),
    ),
];

pub(crate) const REGIONAL_PACKS: [&str; 4] = [
    include_str!("../../../../../../packs/builtin/eurasia.pack.json"),
    include_str!("../../../../../../packs/builtin/europe.pack.json"),
    include_str!("../../../../../../packs/builtin/north-america.pack.json"),
    include_str!("../../../../../../packs/builtin/japan.pack.json"),
];

pub(crate) fn embedded_source(raw: &str) -> bool {
    std::iter::once(CORE_BUILTIN_PACK_JSON)
        .chain(REGIONAL_PACKS)
        .any(|embedded| embedded.lines().eq(raw.lines()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackOrigin {
    Embedded,
    ExternalDisk,
}

pub(crate) fn is_valid_pack_identifier(id: &str) -> bool {
    let len = id.len();
    (1..=64).contains(&len)
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
        })
}

pub(crate) fn is_valid_region_code_or_star(code: &str) -> bool {
    code == "*" || (code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic()))
}

pub(crate) fn open_regular_file_no_symlink(path: &Path) -> Result<std::fs::File, String> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        opts.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW);
    }
    let file = opts
        .open(path)
        .map_err(|e| format!("cannot open '{}': {e}", preview(&path.to_string_lossy())))?;
    let meta = file.metadata().map_err(|e| {
        format!(
            "cannot stat opened '{}': {e}",
            preview(&path.to_string_lossy())
        )
    })?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err("symlink or reparse point rejected".into());
        }
    }
    if meta.file_type().is_symlink() {
        return Err(format!(
            "'{}' is a symlink (rejected)",
            preview(&path.to_string_lossy())
        ));
    }
    if !meta.file_type().is_file() {
        return Err(format!(
            "'{}' is not a regular file",
            preview(&path.to_string_lossy())
        ));
    }
    Ok(file)
}

pub fn read_bounded_utf8_pack_file(path: &Path, max_bytes: usize) -> Result<String, String> {
    let file = open_regular_file_no_symlink(path)?;
    let mut raw_bytes = Vec::new();
    file.take(max_bytes.saturating_add(1) as u64)
        .read_to_end(&mut raw_bytes)
        .map_err(|e| format!("read error ({e})"))?;
    if raw_bytes.len() > max_bytes {
        return Err(format!("exceeds {} KiB limit", max_bytes / 1024));
    }
    let mut decoded = String::from_utf8(raw_bytes).map_err(|_| "invalid UTF-8".to_string())?;
    if decoded.starts_with('\u{feff}') {
        decoded.drain(..'\u{feff}'.len_utf8());
    }
    Ok(decoded)
}

fn is_matching_regular_pack_file(path: &Path, suffix_lower: &str) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().ends_with(suffix_lower))
        && std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

fn is_reserved_pack_subdir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("builtin") || n.eq_ignore_ascii_case("examples"))
}

pub(crate) fn collect_sorted_pack_files(packs_dir: &Path, suffix_lower: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(packs_dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_file() && is_matching_regular_pack_file(&path, suffix_lower) {
            files.push(path);
        } else if meta.file_type().is_dir()
            && !is_reserved_pack_subdir(&path)
            && let Ok(sub_entries) = std::fs::read_dir(&path)
        {
            for sub in sub_entries.flatten() {
                let sub_path = sub.path();
                if is_matching_regular_pack_file(&sub_path, suffix_lower) {
                    files.push(sub_path);
                }
            }
        }
    }
    files.sort();
    files
}

pub(crate) fn preview(value: &str) -> &str {
    byte_prefix(value, 64)
}

fn byte_prefix(value: &str, limit: usize) -> &str {
    let mut end = limit.min(value.len());
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

pub(crate) fn bounded_error(message: String) -> String {
    if message.len() <= 256 {
        message
    } else {
        byte_prefix(&message, 256).to_owned()
    }
}

pub(crate) fn cap_pack_warnings(warnings: &mut Vec<String>) {
    if warnings.len() > MAX_PACK_WARNINGS {
        let extra = warnings.len() - (MAX_PACK_WARNINGS - 1);
        warnings.truncate(MAX_PACK_WARNINGS - 1);
        warnings.push(format!("packs/: +{extra} more pack warning(s)"));
    }
    for warning in warnings {
        if warning.len() > 256 {
            *warning = byte_prefix(warning, 256).to_owned();
        }
    }
}
