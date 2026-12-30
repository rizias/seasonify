use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use seasonify_core::ContentRegistry;
use seasonify_core::world::registry::CachedPack;

type PackFileStamp = (OsString, u64, Option<SystemTime>);
const MAX_WATCH_DEPTH: usize = 6;

pub fn resolve_default_packs_dir() -> PathBuf {
    resolve_resource_dir("packs")
}

pub fn resolve_resource_dir(name: &str) -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let candidate = dir.join(name);
        if candidate.exists() {
            return candidate;
        }
    }
    PathBuf::from(name)
}

fn is_watched_pack_asset(path: &Path) -> bool {
    path.file_name()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            let name = ext.to_ascii_lowercase();
            name.ends_with(".pack.json")
                || std::path::Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        })
}

fn collect_dir_stamps_recursive(
    base: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<PackFileStamp>,
) {
    if depth > MAX_WATCH_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_dir() {
            collect_dir_stamps_recursive(base, &path, depth + 1, out);
        } else if meta.file_type().is_file() && is_watched_pack_asset(&path) {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(path.as_path())
                .as_os_str()
                .to_os_string();
            out.push((rel, meta.len(), meta.modified().ok()));
        }
    }
}

fn compute_pack_fingerprint(packs_dir: &Path) -> Vec<PackFileStamp> {
    let mut stamps = Vec::new();
    collect_dir_stamps_recursive(packs_dir, packs_dir, 0, &mut stamps);
    stamps.sort();
    stamps
}

pub struct PackHotReloader {
    packs_dir: PathBuf,
    last_fingerprint: Vec<PackFileStamp>,
    last_good: HashMap<PathBuf, CachedPack>,
}

impl PackHotReloader {
    pub fn load_initial(packs_dir: PathBuf) -> (Self, Arc<ContentRegistry>, Vec<String>) {
        let last_fingerprint = compute_pack_fingerprint(&packs_dir);
        let mut last_good = HashMap::new();
        let (reg, warnings) = ContentRegistry::load_with_dir_atomic(&packs_dir, &mut last_good);
        (
            Self {
                packs_dir,
                last_fingerprint,
                last_good,
            },
            Arc::new(reg),
            warnings,
        )
    }

    pub fn packs_dir(&self) -> &Path {
        &self.packs_dir
    }

    pub fn reload_packs_if_changed(&mut self) -> Option<(Arc<ContentRegistry>, Vec<String>)> {
        let current = compute_pack_fingerprint(&self.packs_dir);
        if current == self.last_fingerprint {
            return None;
        }
        self.last_fingerprint = current;
        let (reg, warnings) =
            ContentRegistry::load_with_dir_atomic(&self.packs_dir, &mut self.last_good);
        Some((Arc::new(reg), warnings))
    }

    pub fn force_reload(&mut self) -> (Arc<ContentRegistry>, Vec<String>) {
        self.last_fingerprint = compute_pack_fingerprint(&self.packs_dir);
        let (reg, warnings) =
            ContentRegistry::load_with_dir_atomic(&self.packs_dir, &mut self.last_good);
        (Arc::new(reg), warnings)
    }
}

#[cfg(test)]
mod rollback_tests;
#[cfg(test)]
mod tests;
