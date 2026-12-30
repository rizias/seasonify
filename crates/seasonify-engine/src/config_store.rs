use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use seasonify_core::config::CONFIG_SCHEMA_VERSION;
use seasonify_core::{
    AppPreferences, ConfigStore, PresetDefinition, Revision, traits::CommittedDocument,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
const LOCK_TIMEOUT: Duration = Duration::from_secs(3);
const LOCK_STALE_AFTER: Duration = Duration::from_secs(15);

struct StoreLockGuard {
    path: PathBuf,
}

impl Drop for StoreLockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn acquire_store_lock(data_dir: &Path) -> Result<StoreLockGuard, StoreError> {
    let lock_path = data_dir.join(".state.lock");
    let deadline = Instant::now() + LOCK_TIMEOUT;
    loop {
        match fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&lock_path)
        {
            Ok(mut f) => {
                let _ = writeln!(f, "{}", std::process::id());
                return Ok(StoreLockGuard { path: lock_path });
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::PermissionDenied
                ) =>
            {
                if err.kind() == std::io::ErrorKind::AlreadyExists
                    && let Ok(meta) = fs::metadata(&lock_path)
                    && let Ok(modified) = meta.modified()
                    && SystemTime::now()
                        .duration_since(modified)
                        .is_ok_and(|age| age > LOCK_STALE_AFTER)
                {
                    let _ = fs::remove_file(&lock_path);
                    continue;
                }
                if Instant::now() >= deadline {
                    return Err(StoreError::Io(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        "timed out acquiring state store lock",
                    )));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(err) => return Err(StoreError::Io(err)),
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn atomic_replace_file(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    use windows::core::PCWSTR;
    const ERR_ACCESS_DENIED: i32 = -2_147_024_891;
    const ERR_SHARING_VIOLATION: i32 = -2_147_024_864;

    let src_w: Vec<u16> = src
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dst_w: Vec<u16> = dst
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let deadline = Instant::now() + Duration::from_millis(250);
    loop {
        // SAFETY: Both `src_w` and `dst_w` are valid NUL-terminated UTF-16 paths outliving the call.
        let res = unsafe {
            MoveFileExW(
                PCWSTR(src_w.as_ptr()),
                PCWSTR(dst_w.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        match res {
            Ok(()) => return Ok(()),
            Err(e)
                if (e.code().0 == ERR_ACCESS_DENIED || e.code().0 == ERR_SHARING_VIOLATION)
                    && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) => return Err(std::io::Error::from_raw_os_error(e.code().0)),
        }
    }
}

#[cfg(windows)]
fn read_shared_bytes(path: &Path) -> Result<Option<Vec<u8>>, std::io::Error> {
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
    let deadline = Instant::now() + Duration::from_millis(250);
    loop {
        match fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_ALL)
            .open(path)
        {
            Ok(mut f) => {
                let mut buf = Vec::new();
                f.read_to_end(&mut buf)?;
                return Ok(Some(buf));
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err)
                if err.kind() == std::io::ErrorKind::PermissionDenied
                    && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(err) => return Err(err),
        }
    }
}

#[cfg(not(windows))]
fn read_shared_bytes(path: &Path) -> Result<Option<Vec<u8>>, std::io::Error> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

#[cfg(not(windows))]
fn atomic_replace_file(src: &Path, dst: &Path) -> Result<(), std::io::Error> {
    fs::rename(src, dst)
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("failed to resolve portable data directory: {0}")]
    ResolveDir(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported config schema version {found} (expected {expected})")]
    UnsupportedSchema { found: u32, expected: u32 },
    #[error("revision conflict: expected {expected}, on disk {actual}")]
    RevisionConflict { expected: u64, actual: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedStateFile {
    schema_version: u32,
    revision: Revision,
    preferences: AppPreferences,
    user_presets: Vec<PresetDefinition>,
}

#[derive(Debug, Clone)]
pub struct FileConfigStore {
    data_dir: PathBuf,
}

impl FileConfigStore {
    pub fn portable_next_to_exe() -> Result<Self, StoreError> {
        let exe = std::env::current_exe().map_err(|e| StoreError::ResolveDir(e.to_string()))?;
        let parent = exe
            .parent()
            .ok_or_else(|| StoreError::ResolveDir("executable has no parent directory".into()))?;
        Ok(Self {
            data_dir: parent.join("data"),
        })
    }

    pub fn in_dir(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    pub fn state_path(&self) -> PathBuf {
        self.data_dir.join("state.json")
    }

    fn read_file(&self) -> Result<Option<PersistedStateFile>, StoreError> {
        let path = self.state_path();
        let Some(bytes) = read_shared_bytes(&path)? else {
            return Ok(None);
        };
        let parsed: PersistedStateFile = serde_json::from_slice(&bytes)?;
        if parsed.schema_version != CONFIG_SCHEMA_VERSION {
            return Err(StoreError::UnsupportedSchema {
                found: parsed.schema_version,
                expected: CONFIG_SCHEMA_VERSION,
            });
        }
        Ok(Some(parsed))
    }
}

impl ConfigStore for FileConfigStore {
    type Error = StoreError;

    fn load(&self) -> Result<CommittedDocument, Self::Error> {
        match self.read_file()? {
            Some(file) => Ok(CommittedDocument {
                revision: file.revision,
                preferences: file.preferences,
                user_presets: file
                    .user_presets
                    .into_iter()
                    .filter(|p| !p.built_in)
                    .collect(),
            }),
            None => Ok(CommittedDocument {
                revision: Revision(1),
                preferences: AppPreferences::default(),
                user_presets: Vec::new(),
            }),
        }
    }

    fn commit(
        &self,
        expected: Revision,
        next: &CommittedDocument,
    ) -> Result<Revision, Self::Error> {
        fs::create_dir_all(&self.data_dir)?;
        let _lock = acquire_store_lock(&self.data_dir)?;

        let current_rev = match self.read_file()? {
            Some(existing) => existing.revision,
            None => Revision(1),
        };
        if current_rev != expected {
            return Err(StoreError::RevisionConflict {
                expected: expected.0,
                actual: current_rev.0,
            });
        }

        let new_rev = next.revision;
        let payload = PersistedStateFile {
            schema_version: CONFIG_SCHEMA_VERSION,
            revision: new_rev,
            preferences: next.preferences.clone(),
            user_presets: next
                .user_presets
                .iter()
                .filter(|p| !p.built_in)
                .cloned()
                .collect(),
        };
        let json = serde_json::to_vec_pretty(&payload)?;

        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_path = self
            .data_dir
            .join(format!("state.json.tmp.{}.{}", std::process::id(), seq));
        {
            let mut f = fs::File::create(&tmp_path)?;
            f.write_all(&json)?;
            f.sync_all()?;
        }

        let target = self.state_path();
        if let Err(err) = atomic_replace_file(&tmp_path, &target) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }

        Ok(new_rev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seasonify_core::{EditablePreset, PrecipitationMode, RenderThemeId, SceneLayers};

    #[test]
    fn portable_store_commits_atomically_and_rejects_stale_revisions() {
        let dir = std::env::temp_dir().join(format!("seasonify_store_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = FileConfigStore::in_dir(dir.clone());

        let initial = store.load().unwrap();
        assert_eq!(initial.revision, Revision(1));

        let mut next = initial.clone();
        next.revision = Revision(2);
        next.preferences.user_paused = true;
        next.user_presets.push(PresetDefinition {
            id: "user-1".into(),
            built_in: false,
            spec: EditablePreset {
                name: "Мой тихий снег".into(),
                theme: RenderThemeId::CompactCozy,
                precipitation: PrecipitationMode::Snow,
                weather_style: seasonify_core::WeatherStyle::Calm,
                climate_mode: seasonify_core::ClimateMode::LiveWeather,
                solar_rhythm: seasonify_core::SolarRhythmMode::AutoSolar,
                holiday_policy: seasonify_core::HolidayPolicy::AutoNewYear,
                intensity_pct: 42,
                particle_density_pct: 100,
                entity_counts: std::collections::BTreeMap::new(),
                pack_toggles: std::collections::BTreeMap::new(),
                drift_height_px: 8,
                bird_count: 3,
                creature_scale_pct: 100,
                creature_liveliness_pct: 65,
                pinned_out_of_season: Vec::new(),
                enabled_creatures: Vec::new(),
                category_selections: std::collections::BTreeMap::new(),
                category_caps: std::collections::BTreeMap::new(),
                layers: SceneLayers::default(),
                composition: None,
            },
        });

        let saved_rev = store.commit(Revision(1), &next).unwrap();
        assert_eq!(saved_rev, Revision(2));

        let reloaded = store.load().unwrap();
        assert_eq!(reloaded.revision, Revision(2));
        assert!(reloaded.preferences.user_paused);
        assert_eq!(reloaded.user_presets.len(), 1);
        assert_eq!(reloaded.user_presets[0].spec.name, "Мой тихий снег");

        let err = store.commit(Revision(1), &next).unwrap_err();
        assert!(matches!(err, StoreError::RevisionConflict { .. }));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_commits_and_readers_never_corrupt_state_json() {
        use std::sync::Arc;
        use std::sync::atomic::AtomicBool;

        let dir = std::env::temp_dir().join(format!(
            "seasonify_store_concurrent_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let store = Arc::new(FileConfigStore::in_dir(dir.clone()));
        let done = Arc::new(AtomicBool::new(false));
        let total_committed = Arc::new(AtomicU64::new(0));

        let mut writers = Vec::new();
        for _ in 0..4 {
            let st = Arc::clone(&store);
            let cnt = Arc::clone(&total_committed);
            writers.push(std::thread::spawn(move || {
                let mut local_ok = 0u64;
                for _ in 0..10 {
                    loop {
                        let cur = st.load().unwrap();
                        let mut next = cur.clone();
                        next.revision = Revision(cur.revision.0 + 1);
                        next.preferences.user_paused = next.revision.0.is_multiple_of(2);
                        match st.commit(cur.revision, &next) {
                            Ok(_) => {
                                local_ok += 1;
                                break;
                            }
                            Err(StoreError::RevisionConflict { .. }) => {}
                            Err(err) => panic!("unexpected commit error: {err}"),
                        }
                    }
                }
                cnt.fetch_add(local_ok, Ordering::Relaxed);
            }));
        }

        let mut readers = Vec::new();
        for _ in 0..2 {
            let st = Arc::clone(&store);
            let stop = Arc::clone(&done);
            readers.push(std::thread::spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    let doc = st.load().unwrap();
                    assert!(doc.revision.0 >= 1);
                }
            }));
        }

        for w in writers {
            w.join().unwrap();
        }
        done.store(true, Ordering::Release);
        for r in readers {
            r.join().unwrap();
        }

        let final_doc = store.load().unwrap();
        let expected_rev = 1 + total_committed.load(Ordering::Relaxed);
        assert_eq!(final_doc.revision, Revision(expected_rev));

        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            assert!(!name.contains(".tmp."), "leftover tmp file: {name}");
            assert_ne!(name, ".state.lock", "leftover lock file");
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
