use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use seasonify_core::{
    CaptureStatus, FixedTick, ObservedMonitorInfo, OverlayHost, OverlayWindowPolicy, PausePolicy,
    RuntimeStatus, SimInput, WindowTracker,
};

#[cfg(windows)]
use crate::win32::{
    autostart,
    pipe::NamedPipeServer,
    tracker::Win32WindowTracker,
    tray::{
        HighResWaitTimer, signal_existing_settings_activate, try_acquire_engine_single_instance,
    },
};

use super::web_window::close_settings_ui;
use super::{FramePacer, current_local_day_and_hour};

use super::live_loop::LiveLoopState;

impl LiveLoopState {
    fn poll_desktop_windows(&mut self) {
        self.tracker.refresh_cursor_only(&mut self.last_obs);
        let fg_dirty = Win32WindowTracker::take_foreground_dirty();
        let in_drag = Win32WindowTracker::is_in_move_size();
        if Win32WindowTracker::take_dirty_flag() {
            self.pending_win_dirty = true;
        }
        let poll_elapsed = self.last_poll_at.elapsed();
        let should_poll = fg_dirty
            || (in_drag && self.pending_win_dirty)
            || (self.pending_win_dirty && poll_elapsed >= Duration::from_millis(100))
            || poll_elapsed >= Duration::from_millis(400);
        if should_poll {
            self.pending_win_dirty = false;
            if let Ok(obs) = self.tracker.poll_observation() {
                self.last_obs = obs;
            }
            self.last_poll_at = Instant::now();
        }
    }

    fn reconcile_overlays(&mut self) {
        if self.gpu_needs_recovery
            && self.last_gpu_recovery_attempt.elapsed() >= Duration::from_millis(250)
        {
            self.last_gpu_recovery_attempt = Instant::now();
            self.tracker.set_own_overlay_hwnds(Vec::new());
            self.last_reconciled_epoch = 0;
            self.last_reconciled_exclude = None;
            if self.host.recover_gpu().is_ok() {
                self.gpu_needs_recovery = false;
            }
        }

        let exclude = self.cached_prefs.exclude_from_capture;
        if !self.gpu_needs_recovery
            && (self.last_reconciled_epoch != self.last_obs.topology_epoch
                || self.last_reconciled_exclude != Some(exclude))
        {
            let policy = OverlayWindowPolicy::live_overlay(exclude);
            if let Ok(statuses) = self.host.reconcile(
                self.last_obs.topology_epoch,
                &self.last_obs.monitors,
                policy,
            ) {
                self.tracker
                    .set_own_overlay_hwnds(self.host.overlay_hwnds());
                self.last_reconciled_epoch = self.last_obs.topology_epoch;
                self.last_reconciled_exclude = Some(exclude);
                self.last_capture_ok = !statuses.is_empty()
                    && statuses.iter().all(|(_, st)| *st == CaptureStatus::Applied)
                    && exclude;
            }
        }
    }

    fn build_monitor_infos(&self) -> Vec<ObservedMonitorInfo> {
        self.last_obs
            .monitors
            .iter()
            .map(|m| {
                let paused =
                    PausePolicy::evaluate(m, &self.last_obs, &self.cached_prefs).is_paused();
                ObservedMonitorInfo {
                    display_key: m.display_key.clone(),
                    friendly_name: m.friendly_name.clone(),
                    width_px: m.bounds.width() as u32,
                    height_px: m.bounds.height() as u32,
                    origin_x: m.bounds.left,
                    origin_y: m.bounds.top,
                    dpi_x: m.dpi.x,
                    scale_pct: ((m.dpi.x as f32 / 96.0) * 100.0).round() as u32,
                    is_paused: paused,
                }
            })
            .collect()
    }

    fn refresh_1hz_telemetry(&mut self) {
        if !self.gpu_needs_recovery {
            self.host.refresh_topmost_order();
        }
        let reloaded_packs = if self.reload_requested.swap(false, Ordering::AcqRel) {
            Some(self.pack_reloader.force_reload())
        } else {
            self.pack_reloader.reload_packs_if_changed()
        };
        if let Some((ref arc_reg, _)) = reloaded_packs {
            self.pipe_bridge.swap_content_registry(Arc::clone(arc_reg));
            self.world.set_content_registry(Arc::clone(arc_reg));
            self.world.apply_world_preferences(&self.cached_prefs);
            self.host.clear_atlas_cache();
        }

        let (local_day_of_year, local_hour) = current_local_day_and_hour();
        self.world.set_wall_clock(local_day_of_year, local_hour);
        let cached_autostart = autostart::is_registered();
        self.cached_on_battery = Win32WindowTracker::is_on_battery();
        let monitor_infos = self.build_monitor_infos();

        let telemetry = self.world.telemetry();
        let sim_tick_ms_p95 = self.tick_samples.p95();
        if let Ok(mut g) = self.state.lock() {
            if let Some((arc_reg, new_warnings)) = reloaded_packs {
                g.service.set_content_registry(arc_reg);
                g.pack_warnings = new_warnings;
            }
            let pack_diagnostics = g.pack_warnings.clone();
            let mut warnings: Vec<String> = pack_diagnostics.clone();
            if let Some(pw) = &g.last_persist_warning {
                warnings.push(pw.clone());
            }
            let resolved_region_source = if !g.service.preferences().weather.city.trim().is_empty()
                && g.service.preferences().weather.enabled
            {
                seasonify_core::RegionSource::CityCountry
            } else if !self.detected_country.trim().is_empty() {
                seasonify_core::RegionSource::WindowsGeo
            } else {
                seasonify_core::RegionSource::GlobalFallback
            };
            let cf = self.world.climate_field();
            let scene_status = self.world.scene_status(self.active_scene());
            g.service.set_scene_status(scene_status);
            g.service.set_runtime_status(RuntimeStatus {
                live_entities: telemetry.live_entities,
                entity_capacity: telemetry.entity_capacity,
                live_particles: telemetry.live_particles,
                live_entities_by_pack: telemetry.live_entities_by_pack,
                deferred_commands: telemetry.deferred_commands,
                sim_tick_ms_p95,
                load_level: seasonify_core::config::LoadLevel::from_tick_ms(sim_tick_ms_p95),
                capture_excluded_effective: self.last_capture_ok,
                autostart_registered: cached_autostart,
                warnings,
                monitors: monitor_infos,
                available_locales: self.locales.available_locales(),
                detected_locale: self.detected_locale.clone(),
                detected_country: self.detected_country.clone(),
                live_weather: self.cached_live_weather.clone(),
                resolved_region_source,
                effective_season: cf.effective_season,
                kaleidoscope_progress_pct: cf.kaleidoscope_progress_pct,
                solar_is_night: cf.solar_is_night,
                holiday_active: cf.holiday_active,
                pack_diagnostics,
            });
        }
        self.last_status_at = Instant::now();
    }

    fn render_and_present_frames(&mut self, dt: f32) {
        self.tick_idx = self.tick_idx.saturating_add(1);
        let active_scene = self
            .weather_scene_override
            .as_ref()
            .unwrap_or(&self.base_scene);
        let start = Instant::now();
        self.world.step_into(
            FixedTick {
                tick_index: self.tick_idx,
                dt_sec: dt,
            },
            &SimInput {
                observation: &self.last_obs,
                preferences: &self.cached_prefs,
                active_scene,
            },
            &mut self.frames,
        );
        self.tick_samples.record(start.elapsed());
        let _ = self.active_scene();

        if self.gpu_needs_recovery {
            return;
        }
        let mut gpu_failed = false;
        let mut did_vsync_present = false;
        for frame in &self.frames {
            if frame.clear_surface && self.host.is_cleared_transparent(frame.target) {
                continue;
            }
            if let Some(surface) = self.host.surface_mut(frame.target) {
                surface.begin_draw();
                let origin = surface.origin_offset();
                let _ = self.painter.draw_at_origin(frame, surface, origin);
            }
            let use_vsync = !did_vsync_present && !frame.clear_surface;
            if self
                .host
                .present_monitor_with_vsync(frame.target, use_vsync)
                .is_err()
            {
                gpu_failed = true;
            } else {
                self.host
                    .mark_cleared_state(frame.target, frame.clear_surface);
                if use_vsync {
                    did_vsync_present = true;
                }
            }
        }
        if gpu_failed {
            self.tracker.set_own_overlay_hwnds(Vec::new());
            self.last_reconciled_epoch = 0;
            self.last_reconciled_exclude = None;
            self.last_gpu_recovery_attempt = Instant::now();
            if self.host.recover_gpu().is_err() {
                self.gpu_needs_recovery = true;
            }
        }
    }

    fn can_persist_world(&self) -> bool {
        self.cached_prefs.persist_world && self.tick_idx != 0 && !self.last_obs.monitors.is_empty()
    }

    pub(super) fn shutdown(mut self, mut pipe_server: NamedPipeServer) {
        self.web_ui.shutdown.store(true, Ordering::Release);
        self.host.destroy_all();
        close_settings_ui(&mut self.settings_ui);
        self.web_ui.shutdown();
        pipe_server.shutdown();
        if self.can_persist_world()
            && let Some(worker) = self.world_persistence.take()
        {
            worker.shutdown(&self.world);
        }
        self.weather_worker.shutdown();
    }
}

#[cfg(windows)]
fn print_perf_summary(frame_dts_ms: &mut [f32]) {
    if frame_dts_ms.is_empty() {
        return;
    }
    frame_dts_ms.sort_by(f32::total_cmp);
    let n = frame_dts_ms.len();
    let avg = frame_dts_ms.iter().sum::<f32>() / n as f32;
    let p50 = frame_dts_ms[n / 2];
    let p95 = frame_dts_ms[(n * 95 / 100).min(n - 1)];
    let p99 = frame_dts_ms[(n * 99 / 100).min(n - 1)];
    println!("PERF frames={n} avg_ms={avg:.2} p50_ms={p50:.2} p95_ms={p95:.2} p99_ms={p99:.2}");
}

#[cfg(windows)]
pub fn run_live_overlay(watchdog: Option<Duration>) -> Result<(), String> {
    let _instance_guard = if watchdog.is_none() {
        match try_acquire_engine_single_instance() {
            Ok(Some(g)) => Some(g),
            Ok(None) => {
                let _ = signal_existing_settings_activate(None);
                return Ok(());
            }
            Err(e) => return Err(format!("single-instance mutex failed: {e}")),
        }
    } else {
        None
    };

    let (mut loop_state, pipe_server) = LiveLoopState::new()?;
    let started = Instant::now();
    let wait_timer = HighResWaitTimer::new();
    let print_perf = std::env::var_os("SEASONIFY_PRINT_PERF").is_some();
    let mut frame_dts_ms: Vec<f32> = if print_perf {
        Vec::with_capacity(512)
    } else {
        Vec::new()
    };
    let mut pacer = FramePacer::new(started);

    loop {
        if watchdog.is_some_and(|limit| started.elapsed() >= limit) {
            break;
        }
        if !loop_state.pump_tray_events() {
            break;
        }

        let now = Instant::now();
        let Some(dt) = pacer.try_take_dt(now, loop_state.target_frame_duration()) else {
            wait_timer.wait_or_messages(pacer.remaining_wait(now));
            continue;
        };
        if print_perf && loop_state.tick_idx > 1 {
            frame_dts_ms.push(dt * 1000.0);
        }

        let status_due = loop_state.last_status_at.elapsed() >= Duration::from_secs(1);
        if !loop_state.sync_revised_preferences(status_due) {
            break;
        }
        loop_state.poll_desktop_windows();
        loop_state.reconcile_overlays();
        if status_due {
            loop_state.refresh_1hz_telemetry();
        }
        loop_state.render_and_present_frames(dt);
        if loop_state.can_persist_world()
            && let Some(worker) = &mut loop_state.world_persistence
        {
            if status_due {
                worker.prepare(&loop_state.world);
            }
            worker.periodic(&loop_state.world, now);
        }

        let rem = pacer.remaining_wait(Instant::now());
        if !rem.is_zero() {
            wait_timer.wait_or_messages(rem);
        }
    }

    if print_perf {
        print_perf_summary(&mut frame_dts_ms);
    }
    loop_state.shutdown(pipe_server);
    Ok(())
}
