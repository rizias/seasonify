use super::*;

pub(super) fn frost_mon(id: u32, x0: i32, w: i32, h: i32) -> MonitorState {
    MonitorState {
        id: MonitorInstanceId(id),
        display_key: DisplayKey(format!("MON-{id}")),
        friendly_name: format!("Monitor {id}"),
        bounds: DesktopRectPx::new(x0, 0, x0 + w, h),
        work_area: DesktopRectPx::new(x0, 0, x0 + w, h - 40),
        taskbar_rect: Some(DesktopRectPx::new(x0, h - 40, x0 + w, h)),
        dpi: Dpi { x: 96, y: 96 },
    }
}

pub(super) fn frost_win(token: u64, rect: DesktopRectPx, is_foreground: bool) -> WindowSurface {
    WindowSurface {
        id: WindowInstanceId {
            token,
            generation: 1,
        },
        geometry: WindowGeometry {
            visible_frame: rect,
            client_rect: None,
        },
        is_own_overlay: false,
        is_shell_desktop: false,
        is_cloaked: false,
        is_minimized: false,
        is_foreground,
        is_maximized_with_chrome: false,
    }
}

#[test]
fn inactive_monitors_freeze_inward_after_delay_while_active_stays_clear() {
    let m1 = frost_mon(1, 0, 1920, 1080);
    let m2 = frost_mon(2, 1920, 1920, 1080);
    let mons = [&m1, &m2];
    let wins = [frost_win(1, DesktopRectPx::new(120, 120, 1100, 820), true)];
    let prefs = AppPreferences {
        inactive_frost_mode: InactiveFrostMode::InactiveMonitors,
        inactive_frost_delay_sec: 5,
        inactive_frost_opacity_pct: 70,
        ..AppPreferences::default()
    };
    let mut field = AtmosphereField::default();

    for _ in 0..80 {
        field.step_inactive_frost(&mons, &wins, None, None, &prefs, 0.05);
    }
    assert!(field.emit_frost_field(m1.id).is_none());
    assert!(field.emit_frost_field(m2.id).is_none());

    for _ in 0..400 {
        field.step_inactive_frost(&mons, &wins, None, None, &prefs, 0.05);
    }
    assert!(field.emit_frost_field(m1.id).is_none());
    let Some(vis) = field.emit_frost_field(m2.id) else {
        panic!("inactive monitor 2 must frost over after delay");
    };
    let corner = f32::from(vis.cells.0[0]);
    let center =
        f32::from(vis.cells.0[(FROST_GRID_ROWS / 2) * FROST_GRID_COLS + (FROST_GRID_COLS / 2)]);
    assert!(
        corner > center && center > 10.0,
        "expected corner ({corner}) > center ({center}) > 10"
    );
}

#[test]
fn inactive_monitors_and_windows_keeps_fg_window_clear_and_freezes_surrounding_area() {
    let m1 = frost_mon(1, 0, 1920, 1080);
    let mons = [&m1];
    let fg_rect = DesktopRectPx::new(40, 60, 920, 980);
    let wins = [
        frost_win(1, fg_rect, true),
        frost_win(2, DesktopRectPx::new(980, 60, 1880, 980), false),
    ];
    let prefs = AppPreferences {
        inactive_frost_mode: InactiveFrostMode::InactiveMonitorsAndWindows,
        inactive_frost_delay_sec: 4,
        inactive_frost_opacity_pct: 75,
        ..AppPreferences::default()
    };
    let mut field = AtmosphereField::default();
    for _ in 0..400 {
        field.step_inactive_frost(&mons, &wins, None, None, &prefs, 0.05);
    }
    let Some(vis) = field.emit_frost_field(m1.id) else {
        panic!("inactive right half of active monitor must freeze");
    };
    let inside_fg =
        vis.cells.0[(FROST_GRID_ROWS * 8 / 18) * FROST_GRID_COLS + (FROST_GRID_COLS * 7 / 32)];
    let outside_fg =
        vis.cells.0[(FROST_GRID_ROWS * 8 / 18) * FROST_GRID_COLS + (FROST_GRID_COLS * 26 / 32)];
    assert_eq!(inside_fg, 0, "foreground window area must stay clear");
    assert!(
        vis.clear_rect_px.is_some(),
        "focus mode must publish exact pixel cutout rect for active window"
    );
    assert!(
        outside_fg > 40,
        "background window area must freeze: {outside_fg}"
    );
}

#[test]
fn rapid_cursor_sweep_wipes_continuous_corridor_and_focus_switch_thaws_in_4s() {
    let m1 = frost_mon(1, 0, 1920, 1080);
    let m2 = frost_mon(2, 1920, 1920, 1080);
    let mons = [&m1, &m2];
    let wins_m1 = [frost_win(1, DesktopRectPx::new(100, 100, 900, 800), true)];
    let prefs = AppPreferences {
        inactive_frost_mode: InactiveFrostMode::InactiveMonitors,
        inactive_frost_delay_sec: 3,
        inactive_frost_opacity_pct: 75,
        ..AppPreferences::default()
    };
    let mut field = AtmosphereField::default();
    for _ in 0..500 {
        field.step_inactive_frost(&mons, &wins_m1, None, None, &prefs, 0.05);
    }

    let points = [
        DesktopPointPx { x: 2040, y: 140 },
        DesktopPointPx { x: 2360, y: 310 },
        DesktopPointPx { x: 2680, y: 480 },
        DesktopPointPx { x: 3000, y: 650 },
        DesktopPointPx { x: 3320, y: 820 },
        DesktopPointPx { x: 3640, y: 980 },
    ];
    let mut prev = Some(CursorSample {
        pos: points[0],
        observed_ms: 0,
    });
    for (step, &pt) in points.iter().enumerate() {
        let cur = Some(CursorSample {
            pos: pt,
            observed_ms: (step as u64 + 1) * 16,
        });
        field.step_inactive_frost(&mons, &wins_m1, prev, cur, &prefs, 0.016);
        prev = cur;
    }
    let Some(after_wipe) = field.emit_frost_field(m2.id) else {
        panic!("monitor 2 should retain frost outside the wiped diagonal trail");
    };
    let mid_col = ((2840 - 1920) * FROST_GRID_COLS as i32 / 1920) as usize;
    let mid_row = (565 * FROST_GRID_ROWS as i32 / 1080) as usize;
    assert!(
        after_wipe.cells.0[mid_row * FROST_GRID_COLS + mid_col] < 45,
        "capsule wipe must clear between cursor samples without dotted gaps"
    );
    assert!(after_wipe.cells.0[FROST_GRID_COLS - 1] > 120);

    let wins_m2 = [frost_win(2, DesktopRectPx::new(2020, 100, 3200, 900), true)];
    for _ in 0..90 {
        field.step_inactive_frost(&mons, &wins_m2, None, None, &prefs, 0.05);
    }
    assert!(
        field.emit_frost_field(m2.id).is_none(),
        "active monitor 2 must finish thawing within ~4.5s"
    );
}

#[test]
fn parked_cursor_on_inactive_monitor_still_freezes_and_wipe_stays_local() {
    let m1 = frost_mon(1, 0, 1920, 1080);
    let m2 = frost_mon(2, 1920, 1920, 1080);
    let mons = [&m1, &m2];
    let wins = [frost_win(1, DesktopRectPx::new(100, 100, 1100, 820), true)];
    let prefs = AppPreferences {
        inactive_frost_mode: InactiveFrostMode::InactiveMonitors,
        inactive_frost_delay_sec: 3,
        inactive_frost_opacity_pct: 75,
        ..AppPreferences::default()
    };
    let mut field = AtmosphereField::default();
    let parked = Some(CursorSample {
        pos: DesktopPointPx { x: 2400, y: 500 },
        observed_ms: 0,
    });
    for _ in 0..300 {
        field.step_inactive_frost(&mons, &wins, parked, parked, &prefs, 0.05);
    }
    assert!(field.emit_frost_field(m1.id).is_none());
    let Some(vis) = field.emit_frost_field(m2.id) else {
        panic!("inactive monitor 2 must freeze even when cursor is parked on it");
    };
    assert!(
        vis.cells.0[0] > 180,
        "corner of monitor 2 should be thickly frosted: {}",
        vis.cells.0[0]
    );
    let mut prev = parked;
    for step in 1..=20 {
        let cur = Some(CursorSample {
            pos: DesktopPointPx {
                x: 2100 + step * 35,
                y: 520,
            },
            observed_ms: (step as u64) * 50,
        });
        field.step_inactive_frost(&mons, &wins, prev, cur, &prefs, 0.05);
        prev = cur;
    }
    let Some(after) = field.emit_frost_field(m2.id) else {
        panic!("sweeping cursor must not thaw the entire unfocused monitor");
    };
    assert!(
        after.cells.0[FROST_GRID_COLS - 1] > 180,
        "untouched top-right corner must stay frosted after local wipe"
    );
}

#[test]
fn empty_desktop_without_foreground_window_stays_unfrozen_in_focus_mode() {
    let m1 = frost_mon(1, 0, 1920, 1080);
    let mons = [&m1];
    let prefs = AppPreferences {
        inactive_frost_mode: InactiveFrostMode::InactiveMonitorsAndWindows,
        inactive_frost_delay_sec: 3,
        inactive_frost_opacity_pct: 70,
        ..AppPreferences::default()
    };
    let mut field = AtmosphereField::default();
    let stationary = Some(CursorSample {
        pos: DesktopPointPx { x: 960, y: 540 },
        observed_ms: 0,
    });
    for _ in 0..240 {
        field.step_inactive_frost(&mons, &[], stationary, stationary, &prefs, 0.05);
    }
    assert!(
        field.emit_frost_field(m1.id).is_none(),
        "focus mode must not freeze the entire screen when no app window is focused"
    );
}

#[test]
fn frost_doodles_spawn_outside_active_window_and_respect_toggle() {
    let mon = frost_mon(1, 0, 1920, 1080);
    let mons = [&mon];
    let fg_rect = DesktopRectPx::new(560, 240, 1360, 840);
    let wins = [frost_win(1, fg_rect, true)];
    let mut cfg = crate::config::InactiveFrostConfig {
        mode: InactiveFrostMode::InactiveMonitorsAndWindows,
        delay_sec: 3,
        opacity_pct: 70,
        doodles_enabled: false,
    };
    let mut field = AtmosphereField::default();
    for _ in 0..300 {
        field.step_inactive_frost_with_config(&mons, &wins, None, None, cfg, 0.05);
    }
    let Some(off_vis) = field.emit_frost_field(mon.id) else {
        panic!("monitor must be frosted when disabled doodles test runs");
    };
    assert!(off_vis.doodles.iter().all(|d| d.kind == 0));

    cfg.doodles_enabled = true;
    for _ in 0..240 {
        field.step_inactive_frost_with_config(&mons, &wins, None, None, cfg, 0.05);
    }
    let Some(on_vis) = field.emit_frost_field(mon.id) else {
        panic!("monitor must remain frosted when doodles are enabled");
    };
    let active: Vec<_> = on_vis.doodles.iter().filter(|d| d.kind != 0).collect();
    assert!(
        !active.is_empty(),
        "expected at least one frost doodle when enabled"
    );
    for d in active {
        assert!(
            d.center_px[0] < fg_rect.left as f32 - d.radius_px
                || d.center_px[0] > fg_rect.right as f32 + d.radius_px
                || d.center_px[1] < fg_rect.top as f32 - d.radius_px
                || d.center_px[1] > fg_rect.bottom as f32 + d.radius_px,
            "doodle must stay outside active window cutout"
        );
    }
}

#[test]
fn solo_hedgehog_tale_coexists_with_inactive_frost_and_optional_showcase_dump() {
    let mut world = SimulationWorld::new(2026);
    let packs_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let (reg, warnings) = ContentRegistry::load_with_dir(&packs_dir);
    assert!(warnings.is_empty(), "{warnings:?}");
    world.set_content_registry(std::sync::Arc::new(reg));

    let m1 = frost_mon(1, 0, 960, 540);
    let m2 = frost_mon(2, 960, 960, 540);
    let prefs = AppPreferences {
        exclusive_world_pack_id: Some("hedgehog-tale".into()),
        inactive_frost_mode: InactiveFrostMode::InactiveMonitorsAndWindows,
        inactive_frost_delay_sec: 3,
        inactive_frost_opacity_pct: 75,
        ..AppPreferences::default()
    };
    let scene = PresetDefinition::cozy_winter().spec;
    let fg_left = DesktopRectPx::new(36, 42, 470, 460);
    let bg_left = DesktopRectPx::new(500, 56, 920, 450);
    let bg_right = DesktopRectPx::new(1020, 54, 1860, 460);
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![m1, m2],
        windows_front_to_back: vec![
            frost_win(1, fg_left, true),
            frost_win(2, bg_left, false),
            frost_win(3, bg_right, false),
        ],
        cursor: None,
    };
    let mut frames = Vec::new();
    for t in 1..=260u64 {
        obs.seq = t;
        world.step_into(
            FixedTick {
                tick_index: t,
                dt_sec: 0.05,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
            &mut frames,
        );
    }
    assert_eq!(frames.len(), 2);
    assert!(
        frames[1]
            .atmosphere
            .iter()
            .any(|layer| matches!(layer, AtmosphereVisual::FrostField(_))),
        "inactive monitor 2 must frost in solo pack mode"
    );
    assert!(
        frames[0]
            .entities
            .iter()
            .all(|e| e.entity_id.starts_with("tale.")),
        "solo hedgehog-tale mode must only emit tale.* entities"
    );

    if let Some(out_dir) = std::env::var_os("SEASONIFY_V40_FROST_OUT_DIR") {
        dump_v40_frost_showcase(
            &mut world,
            &mut obs,
            &prefs,
            &scene,
            std::path::Path::new(&out_dir),
        );
    }
    if let Some(out_dir) = std::env::var_os("SEASONIFY_V41_TALE_OUT_DIR") {
        dump_v41_tale_showcase(&scene, std::path::Path::new(&out_dir));
    }
}
