use super::*;

#[test]
fn v04_snowplow_flings_snow_and_resting_hat_over_taskbar_past_screen_bottom() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let mut world = SimulationWorld::new(403);
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Taskbar { monitor: mon.id },
        0.0,
        1040.0,
        1920.0,
        8.5,
    );
    let id = seed_part(
        &mut world,
        "prop.falling-hat",
        [260.0, 1037.0],
        [0.0; 2],
        true,
    );
    world
        .world_arena
        .entities_mut()
        .get_mut(id)
        .unwrap_or_else(|| panic!("missing seeded hat"))
        .kin
        .rotation_rad = 0.1;

    let mut snow_below_taskbar_top = false;
    let mut hat_knocked_below_taskbar_top = false;
    for t in 1..=320u64 {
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
        if f[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "builtin.snow-spray" && p.pos.y > 1044.0)
        {
            snow_below_taskbar_top = true;
        }
        if visuals(&f[0], "prop.falling-hat").any(|h| pose(h) == "falling" && h.pos.y > 1044.0) {
            hat_knocked_below_taskbar_top = true;
        }
    }
    assert!(
        snow_below_taskbar_top,
        "snowplow-flung snow must visibly tumble over the taskbar (y > 1044)"
    );
    assert!(
        hat_knocked_below_taskbar_top,
        "snowplow must knock a resting hat off the taskbar so it tumbles past y > 1044 off screen!"
    );
}

fn observe_snowman_wave_and_gentle_roll(
    world: &mut SimulationWorld,
    tick: &mut u64,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    let mut saw_wave = false;
    let mut saw_roll = false;
    for _ in 0..1250 {
        *tick += 1;
        let f = step_once(world, *tick, obs, prefs, scene);
        if let Some(sm) = visuals(&f[0], "prop.snowman").next() {
            if pose(sm) == "waving"
                && instances(world, "prop.snowman").any(|e| e.assembly_wave() > 0.05)
            {
                saw_wave = true;
            }
            if sm.rotation_rad.abs() > 0.05 {
                saw_roll = true;
            }
        }
        if saw_wave && saw_roll {
            break;
        }
    }
    assert!(
        saw_wave,
        "completed snowman must occasionally wave its branch arm every 10-20s"
    );
    assert!(
        saw_roll,
        "completed snowman must gently roll slightly on its round bottom sphere"
    );
}

#[test]
fn v04_snowman_waves_branch_rolls_slowly_breaks_apart_on_minimize_and_enforces_cooldown() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 3;
    scene.layers.taskbar_cleaner = false;

    let win1_id = WindowInstanceId {
        token: 1,
        generation: 1,
    };
    let win2_id = WindowInstanceId {
        token: 2,
        generation: 1,
    };
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(260, 260, 720, 560), true),
            make_win(2, DesktopRectPx::new(900, 320, 1400, 620), false),
        ],
        cursor: None,
    };
    let mut world = SimulationWorld::new(404);
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: win1_id },
        260.0,
        260.0,
        460.0,
        10.0,
    );
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: win2_id },
        900.0,
        320.0,
        500.0,
        10.0,
    );

    let mut tick = 0u64;
    let mut completed_at = 0u64;
    for _ in 0..1400 {
        tick += 1;
        let _ = step_once(&mut world, tick, &obs, &prefs, &scene);
        if progress(&world) == Some(Progress::Complete) {
            completed_at = tick;
            break;
        }
    }
    assert!(
        completed_at >= 240,
        "snowman must assemble unhurriedly (>= 4s), completed too fast at tick {completed_at}"
    );

    observe_snowman_wave_and_gentle_roll(&mut world, &mut tick, &obs, &prefs, &scene);

    obs.seq += 1;
    obs.windows_front_to_back.remove(0);
    tick += 1;
    let f_drop = step_once(&mut world, tick, &obs, &prefs, &scene);
    let falling_balls: usize = visuals(&f_drop[0], "prop.snowball-").count();
    assert_eq!(
        falling_balls, 3,
        "minimizing snowman's window must drop 3 falling balls mid-air!"
    );
    assert!(
        visuals(&f_drop[0], "prop.falling-hat").next().is_some(),
        "minimizing snowman's window must also drop its hat!"
    );

    for _ in 0..300 {
        tick += 1;
        let _ = step_once(&mut world, tick, &obs, &prefs, &scene);
    }
    assert_eq!(
        progress(&world),
        None,
        "snowman must wait out its post-destruction cooldown instead of snapping back in 2s"
    );
}

fn frost_corners(frame: &MonitorFrame) -> [f32; 4] {
    for layer in &frame.atmosphere {
        if let AtmosphereVisual::CornerFrost(frost) = layer {
            return frost.corners;
        }
    }
    panic!("Blizzard must emit corner frost")
}

#[test]
fn v04_cursor_brushes_snowdrifts_melts_corner_frost_and_builds_corner_snowbanks_without_plow() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.weather_style = WeatherStyle::Blizzard;
    scene.layers.taskbar_cleaner = false;
    scene.layers.corner_frost = true;
    scene.layers.cursor_snow_brush = true;
    scene.intensity_pct = 0;

    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(300, 300, 700, 600), true)],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 960, y: 540 },
            observed_ms: 1,
        }),
    };
    let mut world = SimulationWorld::new(405);
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window {
            id: WindowInstanceId {
                token: 1,
                generation: 1,
            },
        },
        300.0,
        300.0,
        400.0,
        9.0,
    );

    let mut frost_before = [0.0; 4];
    for t in 1..=180u64 {
        frost_before = frost_corners(&step_once(&mut world, t, &obs, &prefs, &scene)[0]);
    }
    assert!(
        frost_before.iter().all(|&c| c > 0.4),
        "all 4 corners must accumulate frost in Blizzard, got {frost_before:?}"
    );

    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: 24, y: 24 },
        observed_ms: 2,
    });
    let mut frost_after = frost_before;
    for t in 181..=250u64 {
        frost_after = frost_corners(&step_once(&mut world, t, &obs, &prefs, &scene)[0]);
    }
    assert!(
        frost_after[0] < 0.05 && frost_after[3] > 0.5,
        "cursor at top-left must melt corner[0] while keeping corner[3] frosted: {frost_after:?}"
    );

    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: 420, y: 298 },
        observed_ms: 3,
    });
    let _ = step_once(&mut world, 251, &obs, &prefs, &scene);
    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: 520, y: 296 },
        observed_ms: 4,
    });
    let f_brush = step_once(&mut world, 252, &obs, &prefs, &scene);
    assert!(
        f_brush[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "builtin.snow-spray"),
        "sweeping cursor through window snowdrift must scatter SnowSlab clumps!"
    );
}

#[test]
fn v04_spruce_tree_toggles_independently_and_waxwing_appears_in_winter_flock() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.bird_count = 4;
    scene.layers.spruce_tree = true;
    scene.layers.holiday_garlands = false;

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(220, 260, 820, 620), true)],
        cursor: None,
    };
    let mut world = SimulationWorld::new(406);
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
        f1[0]
            .entities
            .iter()
            .any(|entity| entity.entity_id.as_ref() == "flora.spruce-tree"),
        "spruce tree must render when spruce_tree=true even with holiday_garlands=false"
    );
    assert!(
        !f1[0]
            .decor
            .iter()
            .any(|item| item.kind == DecorKind::Strand),
        "garlands must remain off when holiday_garlands=false"
    );
    assert!(
        f1[0]
            .entities
            .iter()
            .any(|a| a.category == crate::world::EntityCategory::Bird
                && a.entity_id.as_ref() == "eurasia.waxwing"),
        "winter flock of 4 birds must include Waxwing (Свиристель)!"
    );

    scene.layers.spruce_tree = false;
    scene.layers.holiday_garlands = true;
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
        !f2[0]
            .entities
            .iter()
            .any(|entity| entity.entity_id.as_ref() == "flora.spruce-tree"),
        "spruce tree must disappear when spruce_tree=false even with holiday_garlands=true"
    );
    assert!(
        f2[0]
            .decor
            .iter()
            .any(|item| item.kind == DecorKind::Strand),
        "garlands must render independently when holiday_garlands=true"
    );
}
