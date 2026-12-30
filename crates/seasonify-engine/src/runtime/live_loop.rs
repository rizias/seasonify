use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seasonify_core::{
    AppPreferences, DesktopObservation, EditablePreset, LiveWeatherStatus, LocaleCatalog,
    SimulationWorld, WeatherStyle, WindowTracker, WinterScenePainter,
};
use seasonify_ipc::Mutation;

use crate::config_store::FileConfigStore;
pub use crate::pack_reloader::{PackHotReloader, resolve_default_packs_dir};
#[cfg(windows)]
use crate::persistence_io::{WorldPersistenceWorker, WorldSnapshotStore};
use crate::weather::{BackgroundWeatherWorker, detect_windows_locale_and_country};

#[cfg(windows)]
use crate::win32::{
    overlay::DirectCompOverlayHost,
    pipe::{NamedPipeServer, default_pipe_name},
    tracker::Win32WindowTracker,
    tray::{
        TrayAction, TrayController, TrayMenuModel, TrayPumpResult, TrayVisualState, pump_messages,
    },
};

use super::TickSamples;
use super::state::{EnginePipeBridge, SharedEngineState};
use super::web_server::WebUiServer;
use super::web_window::{SettingsUiProcess, spawn_settings_ui};

#[cfg(windows)]
pub(super) struct LiveLoopState {
    pub(super) state: Arc<Mutex<SharedEngineState>>,
    pub(super) pipe_bridge: Arc<EnginePipeBridge>,
    pub(super) web_ui: WebUiServer,
    pub(super) reload_requested: Arc<AtomicBool>,
    pub(super) weather_worker: BackgroundWeatherWorker,
    pub(super) pack_reloader: PackHotReloader,
    pub(super) tracker: Win32WindowTracker,
    pub(super) tray: TrayController,
    pub(super) host: DirectCompOverlayHost,
    pub(super) world: SimulationWorld,
    pub(super) world_persistence: Option<WorldPersistenceWorker>,
    pub(super) pending_store: Option<WorldSnapshotStore>,
    pub(super) tick_samples: TickSamples,
    pub(super) frames: Vec<seasonify_core::MonitorFrame>,
    pub(super) painter: WinterScenePainter,
    pub(super) locales: LocaleCatalog,
    pub(super) detected_locale: String,
    pub(super) detected_country: String,
    pub(super) tick_idx: u64,
    pub(super) last_poll_at: Instant,
    pub(super) last_status_at: Instant,
    pub(super) pending_win_dirty: bool,
    pub(super) cached_on_battery: bool,
    pub(super) cached_rev: u64,
    pub(super) cached_prefs: AppPreferences,
    pub(super) base_scene: EditablePreset,
    pub(super) applied_weather_style: Option<WeatherStyle>,
    pub(super) weather_scene_override: Option<EditablePreset>,
    pub(super) cached_live_weather: LiveWeatherStatus,
    pub(super) last_reconciled_epoch: u64,
    pub(super) last_reconciled_exclude: Option<bool>,
    pub(super) last_capture_ok: bool,
    pub(super) gpu_needs_recovery: bool,
    pub(super) last_gpu_recovery_attempt: Instant,
    pub(super) settings_ui: SettingsUiProcess,
    pub(super) last_obs: DesktopObservation,
}

#[cfg(windows)]
impl LiveLoopState {
    fn init_world_and_persistence(
        mut snapshot_store: Option<WorldSnapshotStore>,
        content_registry: Arc<seasonify_core::world::ContentRegistry>,
        cached_prefs: &AppPreferences,
    ) -> (
        SimulationWorld,
        Option<WorldPersistenceWorker>,
        Option<WorldSnapshotStore>,
    ) {
        let mut world = SimulationWorld::new(2026);
        world.set_content_registry(content_registry);
        world.apply_world_preferences(cached_prefs);
        let world_persistence = snapshot_store
            .take_if(|_| cached_prefs.persist_world)
            .and_then(|snap_store| {
                WorldPersistenceWorker::start(snap_store, &mut world)
                    .inspect_err(|error| {
                        eprintln!("Seasonify warning: cannot start world snapshot writer: {error}");
                    })
                    .ok()
            });
        (world, world_persistence, snapshot_store)
    }

    fn start_transports(
        state: &Arc<Mutex<SharedEngineState>>,
        content_registry: &Arc<seasonify_core::world::ContentRegistry>,
        packs_dir: std::path::PathBuf,
        reload_requested: &Arc<AtomicBool>,
    ) -> Result<(Arc<EnginePipeBridge>, WebUiServer, NamedPipeServer), String> {
        let pipe_bridge = Arc::new(EnginePipeBridge::new(
            Arc::clone(state),
            Arc::clone(content_registry),
        ));
        let web_shutdown = Arc::new(AtomicBool::new(false));
        let web_ui = WebUiServer::try_start(
            Arc::clone(state),
            Arc::clone(&pipe_bridge),
            packs_dir,
            Arc::clone(reload_requested),
            web_shutdown,
        )?;
        let pipe_server = NamedPipeServer::try_start(default_pipe_name(), Arc::clone(&pipe_bridge))
            .map_err(|e| format!("IPC named pipe init failed: {e}"))?;
        Ok((pipe_bridge, web_ui, pipe_server))
    }

    fn init_win32_host() -> Result<
        (
            Win32WindowTracker,
            TrayController,
            DirectCompOverlayHost,
            DesktopObservation,
        ),
        String,
    > {
        let mut tracker = Win32WindowTracker::new();
        let tray = TrayController::new().map_err(|e| format!("tray init failed: {e}"))?;
        let host = DirectCompOverlayHost::new()
            .map_err(|e| format!("DirectComposition overlay init failed: {e}"))?;
        let last_obs = tracker
            .poll_observation()
            .map_err(|e| format!("initial desktop poll failed: {e}"))?;
        Ok((tracker, tray, host, last_obs))
    }

    fn load_initial_state() -> (
        PackHotReloader,
        Arc<seasonify_core::world::ContentRegistry>,
        LocaleCatalog,
        String,
        String,
        Option<WorldSnapshotStore>,
        SharedEngineState,
    ) {
        let store = FileConfigStore::portable_next_to_exe().ok();
        let snapshot_store = store.as_ref().map(WorldSnapshotStore::new);
        let (pack_reloader, content_registry, pack_warnings) =
            PackHotReloader::load_initial(resolve_default_packs_dir());
        let instance_id = format!("eng-{}", std::process::id());
        let locales = LocaleCatalog::load(&crate::pack_reloader::resolve_resource_dir("locales"));
        let (detected_locale, detected_country) = detect_windows_locale_and_country();
        let shared = SharedEngineState::new(
            instance_id,
            store,
            Arc::clone(&content_registry),
            pack_warnings,
            &locales,
        );
        (
            pack_reloader,
            content_registry,
            locales,
            detected_locale,
            detected_country,
            snapshot_store,
            shared,
        )
    }

    pub(super) fn new() -> Result<(Self, NamedPipeServer), String> {
        let (
            pack_reloader,
            content_registry,
            locales,
            detected_locale,
            detected_country,
            snapshot_store,
            shared,
        ) = Self::load_initial_state();
        let cached_prefs = shared.service.preferences().clone();
        let base_scene = shared.service.effective_scene();
        let (world, world_persistence, snapshot_store) = Self::init_world_and_persistence(
            snapshot_store,
            Arc::clone(&content_registry),
            &cached_prefs,
        );
        let state = Arc::new(Mutex::new(shared));
        let init_lang = locales.resolve(&cached_prefs.language, &detected_locale);
        let weather_worker = BackgroundWeatherWorker::start(
            cached_prefs.weather.clone(),
            init_lang,
            detected_country.clone(),
            locales.clone(),
        );
        let reload_requested = Arc::new(AtomicBool::new(false));
        let (pipe_bridge, web_ui, pipe_server) = Self::start_transports(
            &state,
            &content_registry,
            pack_reloader.packs_dir().to_path_buf(),
            &reload_requested,
        )?;
        let (tracker, tray, host, last_obs) = Self::init_win32_host()?;
        let now = Instant::now();
        let prev_sec = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
        let cached_live_weather = weather_worker.status();
        Ok((
            Self {
                state,
                pipe_bridge,
                web_ui,
                reload_requested,
                weather_worker,
                pack_reloader,
                tracker,
                tray,
                host,
                world,
                world_persistence,
                pending_store: snapshot_store,
                tick_samples: TickSamples::new(),
                frames: Vec::new(),
                painter: WinterScenePainter::new(),
                locales,
                detected_locale,
                detected_country,
                tick_idx: 0,
                last_poll_at: prev_sec,
                last_status_at: now.checked_sub(Duration::from_secs(5)).unwrap_or(now),
                pending_win_dirty: false,
                cached_on_battery: Win32WindowTracker::is_on_battery(),
                cached_rev: u64::MAX,
                cached_prefs,
                base_scene,
                applied_weather_style: None,
                weather_scene_override: None,
                cached_live_weather,
                last_reconciled_epoch: 0,
                last_reconciled_exclude: None,
                last_capture_ok: false,
                gpu_needs_recovery: false,
                last_gpu_recovery_attempt: prev_sec,
                settings_ui: SettingsUiProcess::default(),
                last_obs,
            },
            pipe_server,
        ))
    }

    pub(super) fn target_frame_duration(&self) -> Duration {
        if self.cached_prefs.battery_saver && self.cached_on_battery {
            Duration::from_micros(33_333)
        } else {
            Duration::from_micros(15_500)
        }
    }

    pub(super) fn active_scene(&self) -> &EditablePreset {
        self.weather_scene_override
            .as_ref()
            .unwrap_or(&self.base_scene)
    }

    pub(super) fn pump_tray_events(&mut self) -> bool {
        match pump_messages() {
            TrayPumpResult::ExitRequested => false,
            TrayPumpResult::LeftClick => {
                spawn_settings_ui(&self.web_ui.ui_url(), &mut self.settings_ui);
                true
            }
            TrayPumpResult::RightClick => self.handle_tray_context_menu(),
            TrayPumpResult::Continue => true,
        }
    }

    fn handle_tray_context_menu(&mut self) -> bool {
        let guard = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => {
                crate::log_runtime_event(
                    "STATE_LOCK_POISONED",
                    "recovered poisoned state mutex in handle_tray_context_menu",
                );
                poisoned.into_inner()
            }
        };
        let (paused, active_id, presets, resolved_lang) = {
            let s = guard.service.snapshot();
            let lang = self
                .locales
                .resolve(&s.preferences.language, &self.detected_locale);
            (
                s.preferences.user_paused,
                s.preferences.active_preset_id,
                s.presets,
                lang,
            )
        };
        drop(guard);

        let model = TrayMenuModel {
            paused,
            active_preset_id: &active_id,
            presets: &presets,
            locales: &self.locales,
            lang: resolved_lang,
        };
        let Some(action) = self.tray.show_context_menu(&model) else {
            return true;
        };
        match action {
            TrayAction::OpenSettings => {
                spawn_settings_ui(&self.web_ui.ui_url(), &mut self.settings_ui);
            }
            TrayAction::Exit => return false,
            TrayAction::TogglePause => {
                self.pipe_bridge
                    .apply_local_mutation("tray-pause", Mutation::SetPaused { paused: !paused });
            }
            TrayAction::SwitchPreset(preset_id) => {
                self.pipe_bridge
                    .apply_local_mutation("tray-preset", Mutation::SwitchPreset { preset_id });
            }
        }
        true
    }

    fn refresh_tray_status(&mut self) {
        self.cached_live_weather = self.weather_worker.status();
        let resolved_lang = self
            .locales
            .resolve(&self.cached_prefs.language, &self.detected_locale);
        let tr = self.locales.tray_strings(resolved_lang);
        let (tray_state, tooltip) = if self.cached_prefs.user_paused {
            (TrayVisualState::Paused, tr.tip_paused)
        } else if self.base_scene.layers.holiday_garlands || self.base_scene.layers.spruce_tree {
            (TrayVisualState::NewYear, tr.tip_new_year)
        } else {
            (TrayVisualState::Snow, tr.tip_winter)
        };
        self.tray.re_add_if_explorer_restarted();
        self.tray.update_visual(tray_state, tooltip);
    }

    pub(super) fn sync_revised_preferences(&mut self, status_due: bool) -> bool {
        let mut state_changed = false;
        let g = match self.state.lock() {
            Ok(g) => g,
            Err(poisoned) => {
                crate::log_runtime_event(
                    "STATE_LOCK_POISONED",
                    "recovered poisoned state mutex in sync_revised_preferences",
                );
                poisoned.into_inner()
            }
        };
        let cur_rev = g.service.revision().0;
        if cur_rev == self.cached_rev {
            drop(g);
        } else {
            self.cached_rev = cur_rev;
            self.cached_prefs = g.service.preferences().clone();
            self.base_scene = g.service.effective_scene();
            drop(g);
            self.world.apply_world_preferences(&self.cached_prefs);
            if self.cached_prefs.persist_world
                && let Some(store) = self.pending_store.take()
            {
                self.world_persistence = WorldPersistenceWorker::start_writer(store, &self.world)
                    .inspect_err(|err| eprintln!("Cannot start world snapshot writer: {err}"))
                    .ok();
            }
            if self.cached_prefs.weather.auto_detect_region && self.detected_country.len() == 2 {
                self.cached_prefs.region_code = self.detected_country.clone();
            } else if !self.cached_prefs.weather.auto_detect_region
                && self.cached_prefs.weather.country_code.len() == 2
            {
                self.cached_prefs.region_code = self.cached_prefs.weather.country_code.clone();
            }
            let resolved_lang = self
                .locales
                .resolve(&self.cached_prefs.language, &self.detected_locale);
            self.weather_worker
                .update_config(&self.cached_prefs.weather, resolved_lang);
            state_changed = true;
        }

        if status_due || state_changed {
            self.refresh_tray_status();
        }

        let allow_live_style = self
            .base_scene
            .composition
            .as_ref()
            .is_none_or(|comp| comp.style_source == seasonify_core::StyleSource::Live);
        let desired_style = if self.cached_prefs.weather.enabled && allow_live_style {
            self.cached_live_weather
                .mapped_style
                .filter(|&st| st != self.base_scene.weather_style)
        } else {
            None
        };
        if state_changed || desired_style != self.applied_weather_style {
            self.applied_weather_style = desired_style;
            self.weather_scene_override = desired_style.map(|style| {
                let mut s = self.base_scene.clone();
                s.weather_style = style;
                s
            });
        }
        true
    }
}
