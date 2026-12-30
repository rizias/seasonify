use super::*;

#[test]
fn real_4k_125pct_plus_left_offset_100pct_natural_snowfall_reaches_windows_taskbar_and_places_tree_on_window()
 {
    let obs = make_mixed_dpi_4k_and_left_obs();
    let prefs = AppPreferences::default();
    let scene = PresetDefinition::new_year().spec;
    let mut world = SimulationWorld::new(2026);

    let f1 = step_once(&mut world, 1, &obs, &prefs, &scene);
    let deep_flakes_4k = f1[0]
        .particles
        .iter()
        .filter(|p| p.appearance.id == "builtin.snowflake" && p.pos.y > 600.0)
        .count();
    assert!(
        deep_flakes_4k > 40,
        "4K monitor must immediately show falling snowflakes across full screen height (got {deep_flakes_4k})"
    );

    let tree = f1[0]
        .entities
        .iter()
        .find(|entity| entity.entity_id.as_ref() == "flora.spruce-tree")
        .expect("SpruceTree must appear on floating window in New Year scene");
    assert!(
        (tree.pos.y - 360.0).abs() < 2.0,
        "SpruceTree must sit on window top edge y=360 (got y={})",
        tree.pos.y
    );

    let mut last = f1;
    for t in 2..=900 {
        last = step_once(&mut world, t, &obs, &prefs, &scene);
    }

    let win_4k_peak = frame_surface_peak(
        &last[0],
        |s| matches!(s, SurfaceKey::Window { id } if id.token == 10),
    );
    let tb_4k_peak = frame_surface_peak(&last[0], |s| matches!(s, SurfaceKey::Taskbar { .. }));
    let win_left_peak = frame_surface_peak(
        &last[1],
        |s| matches!(s, SurfaceKey::Window { id } if id.token == 12),
    );
    let bottom_left_peak = frame_surface_peak(&last[1], |s| {
        matches!(
            s,
            SurfaceKey::Taskbar { .. } | SurfaceKey::MonitorBottomEdge { .. }
        )
    });

    assert!(
        !last[1].clear_surface,
        "normal maximized browser on taskbar-less Monitor 2 must NOT pause Monitor 2"
    );
    assert!(
        win_4k_peak >= 3.0,
        "natural snowfall must accumulate visible snow on floating 4K window (peak={win_4k_peak})"
    );
    assert!(
        tb_4k_peak >= 2.0,
        "natural snowfall must reach 4K taskbar at y=2100 even with maximized browser behind (peak={tb_4k_peak})"
    );
    assert!(
        win_left_peak >= 2.5,
        "natural snowfall must accumulate on left-offset monitor window (peak={win_left_peak})"
    );
    assert!(
        bottom_left_peak >= 1.5,
        "natural snowfall must accumulate at bottom of taskbar-less Monitor 2 so snowplow triggers there too (peak={bottom_left_peak})"
    );
}

#[test]
fn plow_triggers_and_clears_on_both_monitors_even_at_4px_and_5px_96dpi() {
    for drift_px in [4u8, 5u8, 9u8] {
        let mon1 = MonitorState {
            id: MonitorInstanceId(1),
            display_key: DisplayKey("M1".into()),
            friendly_name: "M1 125%".into(),
            bounds: DesktopRectPx::new(0, 0, 1280, 720),
            work_area: DesktopRectPx::new(0, 0, 1280, 680),
            taskbar_rect: Some(DesktopRectPx::new(0, 680, 1280, 720)),
            dpi: Dpi { x: 120, y: 120 },
        };
        let mon2 = MonitorState {
            id: MonitorInstanceId(2),
            display_key: DisplayKey("M2".into()),
            friendly_name: "M2 100%".into(),
            bounds: DesktopRectPx::new(-1280, 120, 0, 840),
            work_area: DesktopRectPx::new(-1280, 120, 0, 840),
            taskbar_rect: None,
            dpi: Dpi { x: 96, y: 96 },
        };
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon1.clone(), mon2.clone()],
            windows_front_to_back: vec![],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.drift_height_px = drift_px;
        scene.intensity_pct = 90;

        let mut world = SimulationWorld::new(77);
        let mut saw_plow_m1 = false;
        let mut saw_plow_m2 = false;
        let mut saw_bottom_surface_m2 = false;

        for t in 1..=1400 {
            let frames = world.step(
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
            if frames[0]
                .entities
                .iter()
                .any(|a| a.entity_id.as_ref() == "vehicle.winter-snowplow")
            {
                saw_plow_m1 = true;
            }
            if frames[1]
                .entities
                .iter()
                .any(|a| a.entity_id.as_ref() == "vehicle.winter-snowplow")
            {
                saw_plow_m2 = true;
            }
            if frames[1]
                .cover
                .iter()
                .filter(|d| d.medium_id == "builtin.snow")
                .any(|d| matches!(d.surface, SurfaceKey::MonitorBottomEdge { .. }))
            {
                saw_bottom_surface_m2 = true;
            }
        }

        assert!(saw_plow_m1, "plow must run on M1 at drift_px={drift_px}");
        assert!(
            saw_plow_m2,
            "plow must run on taskbar-less 96-DPI M2 at drift_px={drift_px}"
        );
        assert!(
            saw_bottom_surface_m2,
            "M2 must emit exact SurfaceKey::MonitorBottomEdge (not relabeled Taskbar)"
        );
    }
}

#[test]
fn generation_replacement_never_inherits_old_drift_and_layer_toggles_are_independent() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::new_year().spec;
    scene.intensity_pct = 0;

    let mut world = SimulationWorld::new(11);
    let old_id = WindowInstanceId {
        token: 7,
        generation: 1,
    };
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: old_id },
        100.0,
        200.0,
        400.0,
        8.0,
    );

    let new_win = WindowSurface {
        id: WindowInstanceId {
            token: 7,
            generation: 2,
        },
        ..make_win(7, DesktopRectPx::new(600, 300, 1000, 600), true)
    };
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![new_win.clone()],
        cursor: None,
    };
    let f1 = world.step(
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
    assert!(
        f1[0].cover.is_empty(),
        "new window generation (7,2) must NOT inherit snow from old (7,1)"
    );

    scene.layers.window_accumulation = false;
    let f2 = world.step(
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
    assert!(
        f2[0]
            .decor
            .iter()
            .any(|item| item.kind == DecorKind::Hanger),
        "icicles must survive with window_accumulation=false"
    );
    assert!(
        f2[0]
            .decor
            .iter()
            .any(|item| item.kind == DecorKind::Strand),
        "garlands must survive with window_accumulation=false"
    );
    assert!(
        f2[0]
            .entities
            .iter()
            .any(|entity| entity.entity_id.as_ref() == "flora.spruce-tree"),
        "SpruceTree must survive with window_accumulation=false"
    );
}

fn bird_x_after_steps(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    ticks: u64,
) -> f32 {
    let mut bird_x = 0.0;
    for t in 1..=ticks {
        let frames = step_once(world, t, obs, prefs, scene);
        bird_x = frames[0]
            .entities
            .iter()
            .find(|a| a.category == crate::world::EntityCategory::Bird)
            .map_or(0.0, |a| a.pos.x);
    }
    bird_x
}

#[test]
fn two_active_monitors_do_not_double_titmouse_speed_and_borderless_game_pauses_monitor2() {
    let mon1 = make_monitor(1, "M1", 0);
    let mon2 = MonitorState {
        id: MonitorInstanceId(2),
        display_key: DisplayKey("M2".into()),
        friendly_name: "M2".into(),
        bounds: DesktopRectPx::new(-1920, 0, 0, 1080),
        work_area: DesktopRectPx::new(-1920, 0, 0, 1080),
        taskbar_rect: None,
        dpi: Dpi::default(),
    };
    let win = make_win(1, DesktopRectPx::new(100, 200, 600, 500), true);
    let cursor = Some(CursorSample {
        pos: DesktopPointPx { x: 480, y: 200 },
        observed_ms: 16,
    });
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;

    let mut w_one = SimulationWorld::new(5);
    let mut w_two = SimulationWorld::new(5);
    let obs_one = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon1.clone()],
        windows_front_to_back: vec![win.clone()],
        cursor,
    };
    let obs_two = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon1.clone(), mon2.clone()],
        windows_front_to_back: vec![win],
        cursor,
    };

    let x_one = bird_x_after_steps(&mut w_one, &obs_one, &prefs, &scene, 20);
    let x_two = bird_x_after_steps(&mut w_two, &obs_two, &prefs, &scene, 20);
    assert!(
        (x_one - x_two).abs() < 0.01,
        "two active monitors must NOT double titmouse speed (1-mon x={x_one}, 2-mon x={x_two})"
    );

    let game = make_win(99, mon2.bounds, true);
    let obs_game = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon1, mon2],
        windows_front_to_back: vec![game],
        cursor: None,
    };
    let fg = step_once(&mut w_two, 21, &obs_game, &prefs, &scene);
    assert!(!fg[0].clear_surface, "Monitor 1 must stay active");
    assert!(
        fg[1].clear_surface,
        "Monitor 2 with borderless fullscreen game must pause & clear"
    );
}
