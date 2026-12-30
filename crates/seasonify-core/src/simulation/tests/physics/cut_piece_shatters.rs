use super::*;
use std::collections::BTreeSet;

fn assert_cut_piece_shatter_modes(
    world: SimulationWorld,
    commanded: SimulationWorld,
    expired: SimulationWorld,
    id: crate::world::EntityInstanceId,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    for (mut sim, instant, height) in [
        (world, false, 235.0..240.0),
        (commanded, true, 110.0..124.0),
        (expired, true, 110.0..124.0),
    ] {
        for tick in 3..=60 {
            let frame = step_once(&mut sim, tick, obs, prefs, scene);
            if sim.world_arena().entities().get(id).is_some() {
                assert_eq!(shard_heights(&frame[0]).count(), 0);
                continue;
            }
            assert_eq!(tick == 3, instant);
            assert_eq!(shard_heights(&frame[0]).count(), 8);
            assert!(shard_heights(&frame[0]).all(|y| height.contains(&y)));
            let after = step_once(&mut sim, tick + 1, obs, prefs, scene);
            assert_eq!(shard_heights(&after[0]).count(), 8);
            break;
        }
        assert!(sim.world_arena().entities().get(id).is_none());
    }
}

#[test]
fn cut_piece_shatters_once_on_ledge_or_despawn() -> Result<(), &'static str> {
    let mut world = SimulationWorld::new(718);
    let catalog = world.content_registry().catalog_summaries();
    assert_eq!(catalog.len(), 32);
    assert!(!catalog.iter().any(|item| item.id == "prop.cut-hanger"));
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    let prefs = AppPreferences::default();
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "M1", -1920)],
        windows_front_to_back: vec![
            make_win(6, DesktopRectPx::new(-1820, 240, -1280, 800), true),
            make_win(5, DesktopRectPx::new(-1820, 100, -1420, 400), false),
        ],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: -1482, y: 80 },
            observed_ms: 0,
        }),
    };
    step_once(&mut world, 1, &obs, &prefs, &scene);
    obs.seq = 2;
    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: -1482, y: 145 },
        observed_ms: 16,
    });
    let sliced = step_once(&mut world, 2, &obs, &prefs, &scene);
    let id = sliced[0]
        .entities
        .iter()
        .find(|e| e.entity_id.as_ref() == "prop.cut-hanger")
        .ok_or("missing cut piece")?
        .id;
    assert_eq!(shard_heights(&sliced[0]).count(), 0);
    let mut commanded = world.clone();
    let despawn = crate::world::WorldCommand::Despawn {
        source: None,
        target: id,
    };
    assert!(commanded.world_arena.commands_mut().push(0, despawn));
    let mut expired = world.clone();
    expired
        .world_arena
        .entities_mut()
        .get_mut(id)
        .ok_or("lost cut piece")?
        .life
        .ttl = Some(FixedTick::HZ_60);
    assert_cut_piece_shatter_modes(world, commanded, expired, id, &obs, &prefs, &scene);
    Ok(())
}

#[test]
fn req_core_c_agents_titmouse_pecks_cursor_and_snowplow_clears_taskbar() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;

    let mut world = SimulationWorld::new(55);
    world.seed_drift_for_test(
        MonitorInstanceId(1),
        SurfaceKey::Taskbar {
            monitor: MonitorInstanceId(1),
        },
        0.0,
        1040.0,
        1920.0,
        8.5,
    );

    let win = make_win(1, DesktopRectPx::new(100, 100, 500, 400), true);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 240, y: 100 },
            observed_ms: 0,
        }),
    };

    let mut plow_activated = false;
    let mut bird_pecked = false;
    let mut last = Vec::new();
    for t in 1..=900 {
        last = world.step(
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
        if last.iter().any(|f| {
            f.target == MonitorInstanceId(1)
                && f.entities
                    .iter()
                    .any(|e| e.entity_id.as_ref() == "vehicle.winter-snowplow")
        }) {
            plow_activated = true;
        }
        if last
            .iter()
            .flat_map(|frame| &frame.entities)
            .any(|e| e.category == crate::world::EntityCategory::Bird && pose(e) == "pecking")
        {
            bird_pecked = true;
        }
    }

    assert!(
        bird_pecked,
        "titmouse must hop to cursor on titlebar and peck"
    );
    assert!(
        plow_activated,
        "snowplow must trigger when taskbar snowbank builds up"
    );
    let cleared_peak = last[0]
        .cover
        .iter()
        .filter(|d| d.medium_id == "builtin.snow")
        .find(|d| matches!(d.surface, SurfaceKey::Taskbar { .. }))
        .map_or(0.0, |d| d.heights.iter().copied().fold(0.0_f32, f32::max));
    assert!(
        cleared_peak <= 1.5,
        "snowplow must clear taskbar snowbank (remaining peak={cleared_peak})"
    );
}

#[test]
fn negative_left_monitor_and_fullscreen_pause_isolation() {
    let left_mon = make_monitor(1, "LEFT", -1920);
    let right_mon = make_monitor(2, "RIGHT", 0);
    assert_eq!(
        WorldPointPx {
            x: -1910.0,
            y: 24.0
        }
        .to_monitor_local(left_mon.bounds)
        .x,
        10.0
    );

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![left_mon, right_mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(0, 0, 1920, 1080), true),
            make_win(2, DesktopRectPx::new(-1920, 0, 0, 1080), false),
        ],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let scene = PresetDefinition::cozy_winter().spec;
    let mut world = SimulationWorld::new(42);
    let frames = world.step(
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
        !frames[0].clear_surface,
        "LEFT monitor (non-foreground) stays active"
    );
    assert!(
        frames[1].clear_surface,
        "RIGHT monitor (foreground fullscreen) pauses & clears"
    );
}

#[test]
fn empty_only_monitor_selection_pauses_and_freezes_ticks() {
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![make_monitor(1, "M1", 0)],
        windows_front_to_back: vec![],
        cursor: None,
    };
    let prefs = AppPreferences {
        monitors: MonitorSelection::Only {
            keys: BTreeSet::new(),
        },
        ..AppPreferences::default()
    };
    let scene = PresetDefinition::cozy_winter().spec;
    let mut world = SimulationWorld::new(42);
    let frames = world.step(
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
    assert!(frames[0].clear_surface);
    assert_eq!(world.ticks_simulated(), 0);
}

#[test]
fn fixed_tick_rejects_nan_and_huge_sleep_deltas() {
    assert!(FixedTick::new(1, f32::NAN).is_none());
    assert!(FixedTick::new(1, f32::INFINITY).is_none());
    assert!(FixedTick::new(1, 0.0).is_none());
    assert!(FixedTick::new(1, 12.0).is_none());
    assert!(FixedTick::new(1, FixedTick::HZ_60).is_some());
}

pub(super) fn step_once(
    world: &mut SimulationWorld,
    tick_index: u64,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> Vec<MonitorFrame> {
    world.step(
        FixedTick {
            tick_index,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: obs,
            preferences: prefs,
            active_scene: scene,
        },
    )
}

pub(super) fn frame_surface_peak(frame: &MonitorFrame, pred: impl Fn(SurfaceKey) -> bool) -> f32 {
    frame
        .cover
        .iter()
        .filter(|d| d.medium_id == "builtin.snow")
        .filter(|d| pred(d.surface))
        .flat_map(|d| d.heights.iter().copied())
        .fold(0.0_f32, f32::max)
}

pub(super) fn make_mixed_dpi_4k_and_left_obs() -> DesktopObservation {
    let mon_4k = MonitorState {
        id: MonitorInstanceId(1),
        display_key: DisplayKey("DISPLAY1_3840x2160".into()),
        friendly_name: "4K 125%".into(),
        bounds: DesktopRectPx::new(0, 0, 3840, 2160),
        work_area: DesktopRectPx::new(0, 0, 3840, 2100),
        taskbar_rect: Some(DesktopRectPx::new(0, 2100, 3840, 2160)),
        dpi: Dpi { x: 120, y: 120 },
    };
    let mon_left = MonitorState {
        id: MonitorInstanceId(2),
        display_key: DisplayKey("DISPLAY2_2560x1080".into()),
        friendly_name: "Left 100%".into(),
        bounds: DesktopRectPx::new(-2560, 328, 0, 1408),
        work_area: DesktopRectPx::new(-2560, 328, 0, 1408),
        taskbar_rect: None,
        dpi: Dpi { x: 96, y: 96 },
    };
    DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_4k, mon_left],
        windows_front_to_back: vec![
            make_win(10, DesktopRectPx::new(800, 360, 2200, 1200), true),
            make_win(11, DesktopRectPx::new(0, 0, 3840, 2100), false),
            make_win(12, DesktopRectPx::new(-2000, 520, -600, 1100), false),
            WindowSurface {
                is_maximized_with_chrome: true,
                ..make_win(13, DesktopRectPx::new(-2560, 328, 0, 1408), true)
            },
        ],
        cursor: None,
    }
}
