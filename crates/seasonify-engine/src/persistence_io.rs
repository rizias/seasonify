use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use seasonify_core::simulation::persistence::{WorldSnapshot, WorldSnapshotMirror};
use seasonify_core::world::registry::read_bounded_utf8_file;
use seasonify_core::world::systems::SNAPSHOT_INTERVAL_SEC;
use seasonify_core::{ContentRegistry, SimulationWorld};

use crate::config_store::FileConfigStore;

const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;

pub(crate) struct WorldSnapshotStore {
    path: PathBuf,
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

fn regular_file_exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !is_link(&meta) => Ok(true),
        Ok(_) => Err(io::Error::other("expected a regular snapshot file")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

impl WorldSnapshotStore {
    pub(crate) fn new(config: &FileConfigStore) -> Self {
        Self {
            path: config.state_path().with_file_name("world.snapshot.json"),
        }
    }

    fn open_directory(&self, create: bool) -> io::Result<fs::File> {
        let dir = self
            .path
            .parent()
            .ok_or_else(|| io::Error::other("missing data directory"))?;
        if create {
            fs::create_dir_all(dir)?;
        }
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows::Win32::Storage::FileSystem::{
                FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
                FILE_SHARE_WRITE,
            };
            options
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
                .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);
        }
        #[cfg(not(windows))]
        if fs::symlink_metadata(dir)?.is_symlink() {
            return Err(io::Error::other("expected a regular data directory"));
        }
        let directory = options.open(dir)?;
        let meta = directory.metadata()?;
        if !meta.is_dir() || is_link(&meta) {
            return Err(io::Error::other("expected a regular data directory"));
        }
        Ok(directory)
    }

    fn read(&self) -> io::Result<Option<WorldSnapshot>> {
        let _directory = self.open_directory(false)?;
        if !regular_file_exists(&self.path)? {
            return Ok(None);
        }
        let json =
            read_bounded_utf8_file(&self.path, MAX_SNAPSHOT_BYTES).map_err(io::Error::other)?;
        let snapshot: WorldSnapshot = serde_json::from_str(&json)?;
        snapshot.validate().map_err(io::Error::other)?;
        Ok(Some(snapshot))
    }

    fn load(&self) -> Option<WorldSnapshot> {
        match self.read() {
            Ok(snapshot) => snapshot,
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => {
                eprintln!(
                    "Seasonify warning: ignoring {}: {error}",
                    self.path.display()
                );
                None
            }
        }
    }

    fn save(&self, snapshot: &WorldSnapshot) -> io::Result<()> {
        snapshot.validate().map_err(io::Error::other)?;
        let bytes = serde_json::to_vec(snapshot)?;
        if bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(io::Error::other("world snapshot exceeds 16 MiB"));
        }
        let _directory = self.open_directory(true)?;
        regular_file_exists(&self.path)?;
        let tmp = self.path.with_extension("json.tmp");
        if regular_file_exists(&tmp)? {
            fs::remove_file(&tmp)?;
        }
        let mut file = fs::File::create_new(&tmp)?;
        let written = file.write_all(&bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = written.and_then(|()| fs::rename(&tmp, &self.path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}

type Capture = (Box<WorldSnapshotMirror>, Arc<ContentRegistry>);

pub(crate) struct WorldPersistenceWorker {
    writer: Option<(SyncSender<Capture>, JoinHandle<()>)>,
    returned: Receiver<Box<WorldSnapshotMirror>>,
    available: Option<Box<WorldSnapshotMirror>>,
    next_save: Instant,
}

impl WorldPersistenceWorker {
    pub(crate) fn start(
        store: WorldSnapshotStore,
        world: &mut SimulationWorld,
    ) -> io::Result<Self> {
        if let Some(snapshot) = store.load() {
            world.queue_world_snapshot(snapshot);
        }
        Self::start_writer(store, world)
    }

    pub(crate) fn start_writer(
        store: WorldSnapshotStore,
        world: &SimulationWorld,
    ) -> io::Result<Self> {
        Self::spawn(world, move |snapshot| store.save(snapshot))
    }

    fn spawn(
        world: &SimulationWorld,
        save: impl Fn(&WorldSnapshot) -> io::Result<()> + Send + 'static,
    ) -> io::Result<Self> {
        let (submit, requests) = sync_channel::<Capture>(1);
        let (recycle, returned) = sync_channel(1);
        let handle = thread::Builder::new()
            .name("world-persistence".into())
            .spawn(move || {
                while let Ok((mirror, registry)) = requests.recv() {
                    if let Err(error) = save(&WorldSnapshot::from_mirror(&mirror, &registry)) {
                        eprintln!("Seasonify warning: world snapshot save failed: {error}");
                    }
                    if recycle.send(mirror).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            writer: Some((submit, handle)),
            returned,
            available: Some(Box::new(WorldSnapshotMirror::new(world))),
            next_save: Instant::now() + Duration::from_secs_f32(SNAPSHOT_INTERVAL_SEC),
        })
    }

    pub(crate) fn prepare(&mut self, world: &SimulationWorld) {
        if self.available.is_none() {
            self.available = self.returned.try_recv().ok();
        }
        if let Some(mirror) = &mut self.available {
            mirror.prepare(world);
        }
    }

    pub(crate) fn periodic(&mut self, world: &SimulationWorld, now: Instant) {
        if now >= self.next_save {
            self.next_save = now + Duration::from_secs_f32(SNAPSHOT_INTERVAL_SEC);
            self.try_submit(world);
        }
    }

    fn try_submit(&mut self, world: &SimulationWorld) -> bool {
        let Some((submit, _)) = &self.writer else {
            return false;
        };
        let Some(mut mirror) = self
            .available
            .take()
            .or_else(|| self.returned.try_recv().ok())
        else {
            return false;
        };
        if !world.capture_world_mirror(&mut mirror) {
            self.available = Some(mirror);
            return false;
        }
        match submit.try_send((mirror, world.registry_arc())) {
            Ok(()) => true,
            Err(TrySendError::Full((mirror, _)) | TrySendError::Disconnected((mirror, _))) => {
                self.available = Some(mirror);
                false
            }
        }
    }

    pub(crate) fn shutdown(mut self, world: &SimulationWorld) {
        if self.available.is_none() {
            self.available = self.returned.recv().ok();
        }
        self.prepare(world);
        if !self.try_submit(world) {
            eprintln!("Seasonify warning: world snapshot unavailable at shutdown");
        }
    }
}

impl Drop for WorldPersistenceWorker {
    fn drop(&mut self) {
        if let Some((submit, handle)) = self.writer.take() {
            drop(submit);
            if handle.join().is_err() {
                eprintln!("Seasonify warning: world snapshot writer stopped unexpectedly");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seasonify_core::{
        AppPreferences, FixedTick, MonitorInstanceId, PresetDefinition, SimInput, SurfaceKey,
    };
    use std::sync::mpsc::{TryRecvError, channel};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(case: &str) -> io::Result<Self> {
            let dir = std::env::temp_dir()
                .join(format!("seasonify-snapshot-{}-{case}", std::process::id()));
            fs::create_dir(&dir)?;
            Ok(Self(dir))
        }

        fn store(&self) -> WorldSnapshotStore {
            WorldSnapshotStore::new(&FileConfigStore::in_dir(self.0.clone()))
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn observe(world: &mut SimulationWorld, paused: bool) {
        let (_, _, obs) = crate::bench::build_perf_bench_observation();
        world.step(
            FixedTick {
                tick_index: 1,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs,
                preferences: &AppPreferences {
                    user_paused: paused,
                    ..AppPreferences::default()
                },
                active_scene: &PresetDefinition::cozy_winter().spec,
            },
        );
    }

    fn observed_world() -> SimulationWorld {
        let mut world = SimulationWorld::new(42);
        observe(&mut world, false);
        world
    }

    fn capture(world: &SimulationWorld) -> WorldSnapshot {
        let mut mirror = WorldSnapshotMirror::new(world);
        assert!(world.capture_world_mirror(&mut mirror));
        WorldSnapshot::from_mirror(&mirror, world.content_registry())
    }

    #[test]
    fn atomic_save_replaces_existing_snapshot_and_recovers_stale_temp() -> TestResult {
        let dir = TempDir::new("atomic")?;
        let store = dir.store();
        assert!(store.load().is_none());
        let mut snapshot = capture(&observed_world());
        store.save(&snapshot)?;
        assert_eq!(store.load().as_ref(), Some(&snapshot));
        fs::write(dir.0.join("world.snapshot.json.tmp"), b"unfinished")?;
        snapshot.cover.clear();
        store.save(&snapshot)?;
        assert_eq!(store.load(), Some(snapshot));
        assert_eq!(fs::read_dir(&dir.0)?.count(), 1);
        assert!(dir.0.join("world.snapshot.json").is_file());
        Ok(())
    }

    #[test]
    fn corrupt_unsupported_and_oversize_snapshots_are_ignored() -> TestResult {
        let dir = TempDir::new("invalid")?;
        let store = dir.store();
        fs::write(&store.path, b"{broken")?;
        assert!(store.load().is_none());
        let mut snapshot = capture(&observed_world());
        snapshot.schema_version += 1;
        fs::write(&store.path, serde_json::to_vec(&snapshot)?)?;
        assert!(store.load().is_none());
        snapshot.schema_version -= 1;
        let mut json = serde_json::to_vec(&snapshot)?;
        json.resize(MAX_SNAPSHOT_BYTES + 1, b' ');
        fs::write(&store.path, &json[..MAX_SNAPSHOT_BYTES])?;
        assert_eq!(store.load(), Some(snapshot));
        fs::write(&store.path, json)?;
        assert!(store.load().is_none());
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn failed_replacement_preserves_old_snapshot_and_removes_temp() -> TestResult {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let dir = TempDir::new("locked")?;
        let store = dir.store();
        let snapshot = capture(&observed_world());
        store.save(&snapshot)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ.0)
            .open(&store.path)?;
        let mut next = snapshot.clone();
        next.cover.clear();
        assert!(store.save(&next).is_err());
        drop(lock);
        assert_eq!(store.load(), Some(snapshot));
        assert!(!dir.0.join("world.snapshot.json.tmp").exists());
        Ok(())
    }

    #[test]
    fn worker_skips_busy_capture_and_recycles_for_final_flush() -> TestResult {
        let dir = TempDir::new("busy")?;
        let store = dir.store();
        let mut world = observed_world();
        let initial = capture(&world);
        let (started, writes) = channel();
        let (release, wait) = channel();
        let timeout = Duration::from_secs(5);
        let mut worker = WorldPersistenceWorker::spawn(&world, move |snapshot| {
            started
                .send(thread::current().id())
                .map_err(io::Error::other)?;
            wait.recv_timeout(timeout).map_err(io::Error::other)?;
            store.save(snapshot)
        })?;
        let due = worker.next_save;
        worker.periodic(&world, due.checked_sub(Duration::from_millis(1)).unwrap());
        assert_eq!(writes.try_recv(), Err(TryRecvError::Empty));
        worker.periodic(&world, due);
        let writer = writes.recv_timeout(timeout)?;
        assert_ne!(writer, thread::current().id());
        assert!(!worker.try_submit(&world));
        let monitor = MonitorInstanceId(1);
        world.seed_drift_for_test(
            monitor,
            SurfaceKey::Taskbar { monitor },
            0.,
            1040.,
            1920.,
            4.,
        );
        let expected = capture(&world);
        assert_ne!(initial, expected);
        release.send(())?;
        release.send(())?;
        worker.shutdown(&world);
        assert_eq!(writes.try_recv()?, writer);
        assert_eq!(writes.try_recv(), Err(TryRecvError::Disconnected));
        assert_eq!(dir.store().load(), Some(expected));
        Ok(())
    }

    #[test]
    fn dropping_worker_joins_pending_write() -> TestResult {
        let dir = TempDir::new("drop")?;
        let mut world = observed_world();
        let mut worker = WorldPersistenceWorker::start(dir.store(), &mut world)?;
        assert!(worker.try_submit(&world));
        drop(worker);
        assert_eq!(dir.store().load(), Some(capture(&world)));
        Ok(())
    }

    #[test]
    fn startup_defers_restore_until_displays_are_known_even_when_paused() -> TestResult {
        let dir = TempDir::new("startup")?;
        let mut snapshot = capture(&observed_world());
        let strip = snapshot.cover.first_mut().ok_or("no ground samples")?;
        strip.heights.fill(1.0);
        dir.store().save(&snapshot)?;
        let mut world = SimulationWorld::new(100);
        let mut worker = WorldPersistenceWorker::start(dir.store(), &mut world)?;
        assert!(!worker.try_submit(&world));
        observe(&mut world, true);
        assert_eq!(capture(&world).cover, snapshot.cover);
        worker.shutdown(&world);
        assert_eq!(
            dir.store().load().ok_or("missing snapshot")?.cover,
            snapshot.cover
        );
        Ok(())
    }
}
