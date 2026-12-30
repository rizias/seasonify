use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use seasonify_core::{
    DesktopObservation, FixedTick, LocaleCatalog, ObservedMonitorInfo, RuntimeStatus, SimInput,
    SimulationWorld,
};

use crate::config_store::FileConfigStore;
use crate::pack_reloader::{PackHotReloader, resolve_default_packs_dir};

use super::state::{EnginePipeBridge, SharedEngineState};
use super::web_server::WebUiServer;

#[cfg(windows)]
fn build_e2e_desktop_observation() -> DesktopObservation {
    use seasonify_core::{
        DesktopRectPx, DisplayKey, Dpi, MonitorInstanceId, MonitorState, WindowGeometry,
        WindowInstanceId, WindowSurface,
    };
    let mon1 = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("E2E-M1".into()),
        friendly_name: "Primary".into(),
        bounds: DesktopRectPx::new(0, 0, 1920, 1080),
        work_area: DesktopRectPx::new(0, 0, 1920, 1040),
        taskbar_rect: Some(DesktopRectPx::new(0, 1040, 1920, 1080)),
        dpi: Dpi { x: 96, y: 96 },
    };
    let mon2 = MonitorState {
        id: MonitorInstanceId(2),
        display_key: DisplayKey("E2E-M2".into()),
        friendly_name: "Secondary".into(),
        bounds: DesktopRectPx::new(1920, 0, 3840, 1080),
        work_area: DesktopRectPx::new(1920, 0, 3840, 1040),
        taskbar_rect: Some(DesktopRectPx::new(1920, 1040, 3840, 1080)),
        dpi: Dpi { x: 96, y: 96 },
    };
    let fg = WindowSurface {
        id: WindowInstanceId {
            token: 1,
            generation: 1,
        },
        geometry: WindowGeometry {
            visible_frame: DesktopRectPx::new(200, 180, 1200, 820),
            client_rect: None,
        },
        is_own_overlay: false,
        is_shell_desktop: false,
        is_cloaked: false,
        is_minimized: false,
        is_foreground: true,
        is_maximized_with_chrome: false,
    };
    DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon1, mon2],
        windows_front_to_back: vec![fg],
        cursor: None,
    }
}

#[cfg(windows)]
fn refresh_test_server_status(
    state: &Arc<Mutex<SharedEngineState>>,
    world: &SimulationWorld,
    obs: &DesktopObservation,
    locales: &LocaleCatalog,
    warnings: &[String],
) {
    let tel = world.telemetry();
    let cf = world.climate_field();
    let monitors: Vec<ObservedMonitorInfo> = obs
        .monitors
        .iter()
        .map(|m| ObservedMonitorInfo {
            display_key: m.display_key.clone(),
            friendly_name: m.friendly_name.clone(),
            width_px: m.bounds.width() as u32,
            height_px: m.bounds.height() as u32,
            origin_x: m.bounds.left,
            origin_y: m.bounds.top,
            dpi_x: m.dpi.x,
            scale_pct: ((m.dpi.x as f32 / 96.0) * 100.0).round() as u32,
            is_paused: false,
        })
        .collect();
    if let Ok(mut g) = state.lock() {
        let scene = g.service.effective_scene();
        let scene_status = world.scene_status(&scene);
        g.service.set_scene_status(scene_status);
        g.service.set_runtime_status(RuntimeStatus {
            live_entities: tel.live_entities,
            entity_capacity: tel.entity_capacity,
            live_particles: tel.live_particles,
            live_entities_by_pack: tel.live_entities_by_pack,
            deferred_commands: tel.deferred_commands,
            monitors,
            available_locales: locales.available_locales(),
            detected_locale: "ru-RU".into(),
            detected_country: "RU".into(),
            effective_season: cf.effective_season,
            kaleidoscope_progress_pct: cf.kaleidoscope_progress_pct,
            solar_is_night: cf.solar_is_night,
            holiday_active: cf.holiday_active,
            warnings: warnings.to_vec(),
            pack_diagnostics: warnings.to_vec(),
            ..RuntimeStatus::default()
        });
    }
}

#[cfg(windows)]
fn reload_test_server_packs(
    pack_reloader: &mut PackHotReloader,
    bridge: &EnginePipeBridge,
    world: &mut SimulationWorld,
    state: &Mutex<SharedEngineState>,
    pack_warnings: &mut Vec<String>,
) {
    let (next_reg, next_warn) = pack_reloader.force_reload();
    pack_warnings.clone_from(&next_warn);
    bridge.swap_content_registry(Arc::clone(&next_reg));
    world.set_content_registry(Arc::clone(&next_reg));
    if let Ok(mut g) = state.lock() {
        g.service.set_content_registry(next_reg);
        g.pack_warnings = next_warn;
    }
}

#[cfg(windows)]
struct TestServerCtx<'a> {
    watchdog: Duration,
    pack_reloader: &'a mut PackHotReloader,
    bridge: &'a EnginePipeBridge,
    state: &'a Arc<Mutex<SharedEngineState>>,
    reload_requested: &'a AtomicBool,
    locales: &'a LocaleCatalog,
    pack_warnings: &'a mut Vec<String>,
    content_registry: Arc<seasonify_core::world::ContentRegistry>,
}

#[cfg(windows)]
fn run_test_server_loop(ctx: TestServerCtx<'_>, ui_url: &str) {
    let mut world = SimulationWorld::new(2026);
    world.set_content_registry(ctx.content_registry);
    let obs = build_e2e_desktop_observation();
    let mut frames = Vec::new();
    refresh_test_server_status(ctx.state, &world, &obs, ctx.locales, ctx.pack_warnings);
    println!("READY {ui_url}");
    let _ = std::io::stdout().flush();

    let started = Instant::now();
    let mut last_status = Instant::now();
    let mut tick_idx = 0u64;
    while started.elapsed() < ctx.watchdog {
        if ctx.reload_requested.swap(false, Ordering::AcqRel) {
            reload_test_server_packs(
                ctx.pack_reloader,
                ctx.bridge,
                &mut world,
                ctx.state,
                ctx.pack_warnings,
            );
        }
        let Ok((prefs, scene)) = ctx
            .state
            .lock()
            .map(|g| (g.service.preferences().clone(), g.service.effective_scene()))
        else {
            break;
        };
        world.apply_world_preferences(&prefs);
        tick_idx += 1;
        let tick = FixedTick {
            tick_index: tick_idx,
            dt_sec: 0.05,
        };
        let input = SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        };
        world.step_into(tick, &input, &mut frames);
        if last_status.elapsed() >= Duration::from_millis(250) {
            refresh_test_server_status(ctx.state, &world, &obs, ctx.locales, ctx.pack_warnings);
            last_status = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(windows)]
pub fn run_web_ui_test_server(data_dir: PathBuf, watchdog: Duration) {
    let store = FileConfigStore::in_dir(data_dir);
    let (mut pack_reloader, content_registry, mut pack_warnings) =
        PackHotReloader::load_initial(resolve_default_packs_dir());
    let locales = LocaleCatalog::load(&crate::pack_reloader::resolve_resource_dir("locales"));
    let shared = SharedEngineState::new(
        format!("eng-web-e2e-{}", std::process::id()),
        Some(store),
        Arc::clone(&content_registry),
        pack_warnings.clone(),
        &locales,
    );
    let state = Arc::new(Mutex::new(shared));
    let bridge = Arc::new(EnginePipeBridge::new(
        Arc::clone(&state),
        Arc::clone(&content_registry),
    ));
    let reload_requested = Arc::new(AtomicBool::new(false));
    let shutdown = Arc::new(AtomicBool::new(false));
    let Ok(mut web_ui) = WebUiServer::try_start(
        Arc::clone(&state),
        Arc::clone(&bridge),
        pack_reloader.packs_dir().to_path_buf(),
        Arc::clone(&reload_requested),
        shutdown,
    ) else {
        eprintln!("Seasonify web UI test server bind failed");
        std::process::exit(1);
    };
    let ui_url = web_ui.ui_url();
    run_test_server_loop(
        TestServerCtx {
            watchdog,
            pack_reloader: &mut pack_reloader,
            bridge: &bridge,
            state: &state,
            reload_requested: &reload_requested,
            locales: &locales,
            pack_warnings: &mut pack_warnings,
            content_registry,
        },
        &ui_url,
    );
    web_ui.shutdown();
}
