use super::*;

#[test]
fn v04_window_dragged_past_monitor_edge_clips_quietly_without_spurious_waterfalls() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.layers.snowman_builder = false;
    let win_id = WindowInstanceId {
        token: 1,
        generation: 1,
    };
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(1500, 300, 1920, 620), true)],
        cursor: None,
    };
    let mut world = SimulationWorld::new(407);
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: win_id },
        1500.0,
        300.0,
        420.0,
        9.0,
    );
    let _ = world.step(
        FixedTick {
            tick_index: 1,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        },
    );
    obs.seq += 1;
    obs.windows_front_to_back[0].geometry.visible_frame = DesktopRectPx::new(1924, 300, 2344, 620);
    let f_off = world.step(
        FixedTick {
            tick_index: 2,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &obs,
            preferences: &prefs,
            active_scene: &scene,
        },
    );
    let border_slabs = f_off[0]
        .particles
        .iter()
        .filter(|p| p.appearance.id == "builtin.snow-slab" && p.pos.x >= 1918.0)
        .count();
    assert_eq!(
        border_slabs, 0,
        "dragging a snowy window past the monitor border must clip quietly instead of spawning border waterfalls"
    );
}

fn assert_diagonal_brush_touches_only_crossing(frame: &MonitorFrame, win1_id: WindowInstanceId) {
    let drift = frame
        .cover
        .iter()
        .filter(|d| d.medium_id == "builtin.snow")
        .find(|d| d.surface == SurfaceKey::Window { id: win1_id })
        .expect("window drift present");
    let col_near = ((200.0 - drift.origin_x) / drift.segment_px) as usize;
    let col_far = ((700.0 - drift.origin_x) / drift.segment_px) as usize;
    assert!(
        drift.heights[col_near] < 4.5,
        "diagonal stroke must brush snow near crossing x=200 (got {})",
        drift.heights[col_near]
    );
    assert!(
        drift.heights[col_far] > 7.5,
        "diagonal stroke must NOT clear untouched snow far away at x=700 (got {})",
        drift.heights[col_far]
    );
}

#[test]
fn v04_diagonal_cursor_stroke_only_brushes_touched_columns_and_paused_monitor_freezes_snowman() {
    let mon1 = make_monitor(1, "M1", 0);
    let mon2 = make_monitor(2, "M2", -1920);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.layers.taskbar_cleaner = false;
    scene.layers.cursor_snow_brush = true;

    let win1_id = WindowInstanceId {
        token: 1,
        generation: 1,
    };
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon1.clone(), mon2],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(100, 200, 900, 500), true)],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 100, y: 100 },
            observed_ms: 1,
        }),
    };
    let mut world = SimulationWorld::new(408);
    world.seed_drift_for_test(
        mon1.id,
        SurfaceKey::Window { id: win1_id },
        100.0,
        200.0,
        800.0,
        9.0,
    );
    let _ = step_once(&mut world, 1, &obs, &prefs, &scene);
    assert!(progress(&world).is_some());

    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: 900, y: 900 },
        observed_ms: 2,
    });
    let f2 = step_once(&mut world, 2, &obs, &prefs, &scene);
    assert_diagonal_brush_touches_only_crossing(&f2[0], win1_id);

    let phase_before_pause = progress(&world);
    obs.seq += 1;
    obs.windows_front_to_back
        .insert(0, make_win(99, mon1.bounds, true));
    let _ = step_once(&mut world, 3, &obs, &prefs, &scene);
    assert_eq!(
        progress(&world),
        phase_before_pause,
        "pausing mon1 via fullscreen game must freeze its snowman, not destroy it!"
    );
}

#[test]
fn v04_blizzard_hat_drop_compensates_wind_so_stationary_snowman_catches_hat() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.weather_style = WeatherStyle::Blizzard;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.taskbar_cleaner = false;

    let win_id = WindowInstanceId {
        token: 1,
        generation: 1,
    };
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(360, 560, 860, 860), true)],
        cursor: None,
    };
    let mut world = SimulationWorld::new(409);
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: win_id },
        360.0,
        560.0,
        500.0,
        10.0,
    );

    let mut completed = false;
    for t in 1..=1500u64 {
        let _ = world.step(
            FixedTick {
                tick_index: t,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
        );
        if progress(&world) == Some(Progress::Complete) {
            completed = true;
            break;
        }
    }
    assert!(
        completed,
        "stationary snowman in Blizzard must catch its wind-compensated falling hat (phase={:?})",
        progress(&world)
    );
}

#[test]
fn v04_reversing_intensity_slider_restores_dimmed_snowflakes_to_full_alpha() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 80;
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let mut world = SimulationWorld::new(410);

    for t in 1..=5u64 {
        let _ = world.step(
            FixedTick {
                tick_index: t,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
        );
    }
    scene.intensity_pct = 10;
    for t in 6..=20u64 {
        let _ = world.step(
            FixedTick {
                tick_index: t,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
        );
    }
    scene.intensity_pct = 80;
    let mut min_alpha = 0.0_f32;
    for t in 21..=60u64 {
        let f = world.step(
            FixedTick {
                tick_index: t,
                dt_sec: FixedTick::HZ_60,
            },
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
        );
        min_alpha = f[0]
            .particles
            .iter()
            .filter(|p| p.appearance.id == "builtin.snowflake")
            .map(|p| p.alpha)
            .fold(1.0_f32, f32::min);
    }
    assert!(
        min_alpha >= 0.74,
        "raising intensity slider back up must restore dimmed flakes to full base_alpha (min={min_alpha})"
    );
}
