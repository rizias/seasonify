use super::*;

#[test]
fn minimizing_window_drops_snow_as_falling_slabs_and_bullfinch_flies_away() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.layers.taskbar_cleaner = false;

    let mut world = SimulationWorld::new(707);
    let win1_id = WindowInstanceId {
        token: 1,
        generation: 1,
    };
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: win1_id },
        200.0,
        260.0,
        400.0,
        8.0,
    );

    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(200, 260, 600, 520), true),
            make_win(2, DesktopRectPx::new(900, 420, 1400, 700), false),
        ],
        cursor: None,
    };
    let _ = step_once(&mut world, 1, &obs1, &prefs, &scene);

    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![make_win(2, DesktopRectPx::new(900, 420, 1400, 700), true)],
        cursor: None,
    };
    let f2 = step_once(&mut world, 2, &obs2, &prefs, &scene);
    let falling_slabs = f2[0]
        .particles
        .iter()
        .filter(|p| p.appearance.id == "builtin.snow-slab")
        .count();
    assert!(
        falling_slabs > 0,
        "minimizing a snowy window MUST drop its snow into falling SnowSlabs"
    );
    let bird2 = f2[0]
        .entities
        .iter()
        .find(|a| a.category == crate::world::EntityCategory::Bird)
        .expect("bullfinch must remain present and flying");
    assert_eq!(
        pose(bird2),
        "flying",
        "bullfinch must take flight when its window is minimized"
    );

    let mut last = f2;
    for t in 3..=240 {
        last = step_once(&mut world, t, &obs2, &prefs, &scene);
    }
    let tb_peak = frame_surface_peak(&last[0], |s| matches!(s, SurfaceKey::Taskbar { .. }));
    assert!(
        tb_peak > 1.0,
        "fallen snow from minimized window must reach the taskbar (tb_peak={tb_peak})"
    );

    let obs3 = DesktopObservation {
        seq: 3,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let f3 = step_once(&mut world, 241, &obs3, &prefs, &scene);
    assert!(
        f3[0]
            .entities
            .iter()
            .any(|a| a.category == crate::world::EntityCategory::Bird && pose(a) == "flying"),
        "minimizing the last window must make the bullfinch fly down to the taskbar instead of vanishing"
    );
}

#[test]
fn switching_active_foreground_window_makes_bullfinch_fly_to_new_window() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;

    let mut world = SimulationWorld::new(808);
    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(150, 240, 550, 520), true),
            make_win(2, DesktopRectPx::new(850, 320, 1300, 620), false),
        ],
        cursor: None,
    };
    let _ = world.step(
        FixedTick {
            tick_index: 1,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &obs1,
            preferences: &prefs,
            active_scene: &scene,
        },
    );

    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(2, DesktopRectPx::new(850, 320, 1300, 620), true),
            make_win(1, DesktopRectPx::new(150, 240, 550, 520), false),
        ],
        cursor: None,
    };
    let f2 = world.step(
        FixedTick {
            tick_index: 2,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &obs2,
            preferences: &prefs,
            active_scene: &scene,
        },
    );
    let bird = f2[0]
        .entities
        .iter()
        .find(|a| a.category == crate::world::EntityCategory::Bird)
        .expect("bullfinch present");
    assert_eq!(
        pose(bird),
        "flying",
        "switching foreground window must make the bullfinch take flight to the newly focused window"
    );
}

#[test]
fn taskbar_banks_grow_at_both_edges_between_plow_passes() {
    let mon = make_monitor(1, "M1", 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.layers.taskbar_cleaner = true;
    scene.drift_height_px = 4;
    let obs = DesktopObservation {
        monitors: vec![mon.clone()],
        topology_epoch: 1,
        ..Default::default()
    };
    let mut world = SimulationWorld::new(909);
    world.step(
        FixedTick {
            tick_index: 1,
            dt_sec: FixedTick::HZ_60,
        },
        &SimInput {
            observation: &obs,
            preferences: &AppPreferences::default(),
            active_scene: &scene,
        },
    );
    let snow = world
        .content_registry
        .medium_id_for("builtin.snow")
        .expect("snow");
    let cover = &mut world.world_arena.cover;
    for (x, expected) in [(96.0, 6.6), (960.0, 4.0), (1824.0, 6.6)] {
        cover.deposit(
            mon.id,
            SurfaceKey::Taskbar { monitor: mon.id },
            snow,
            x,
            10.0,
        );
        let depth = cover.depth_dip(
            &mon,
            crate::world::SurfaceRef::TaskbarTop(mon.id),
            snow,
            [x, x],
        );
        assert!((depth - expected).abs() < 0.01, "depth at {x} was {depth}");
    }
}

#[test]
fn plow_spray_descends_through_the_taskbar_to_the_monitor_bottom() {
    let mon = make_monitor(1, "M1", 0);
    let top = mon.taskbar_rect.expect("bottom taskbar").top as f32;
    let bottom = mon.bounds.bottom as f32;
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.taskbar_cleaner = true;
    let obs = DesktopObservation {
        monitors: vec![mon.clone()],
        topology_epoch: 1,
        ..Default::default()
    };
    let input = SimInput {
        observation: &obs,
        preferences: &AppPreferences::default(),
        active_scene: &scene,
    };
    let mut world = SimulationWorld::new(909);
    let spray = world
        .content_registry
        .particle_id_for("builtin.snow-spray")
        .expect("spray");
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Taskbar { monitor: mon.id },
        0.0,
        top,
        1920.0,
        9.0,
    );
    for tick_index in 1..=320 {
        world.step(
            FixedTick {
                tick_index,
                dt_sec: FixedTick::HZ_60,
            },
            &input,
        );
        for p in world.particles[&mon.id]
            .instances
            .iter()
            .filter(|p| p.def_id == spray)
        {
            assert!(p.motion.pass_through_taskbar);
            if p.motion.vy > 0.0 && (bottom - 5.0..bottom).contains(&p.motion.pos.y) {
                return;
            }
        }
    }
    panic!("expected plow spray to reach the bottom of the taskbar");
}

#[test]
fn snowplow_clears_drift_deeply_and_sprays_arcing_snow_fountain() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;

    let mut world = SimulationWorld::new(909);
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Taskbar { monitor: mon.id },
        0.0,
        1040.0,
        1920.0,
        9.0,
    );
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };

    let mut saw_spray = false;
    let mut last = Vec::new();
    for t in 1..=700 {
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
        if last[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "builtin.snow-spray" && p.pos.y < 1036.0)
        {
            saw_spray = true;
        }
    }
    assert!(
        saw_spray,
        "snowplow blade MUST fling an arcing fountain of snow spray chunks as it clears the drift"
    );
    let peak_after = last[0]
        .cover
        .iter()
        .filter(|d| d.medium_id == "builtin.snow")
        .filter(|d| matches!(d.surface, SurfaceKey::Taskbar { .. }))
        .flat_map(|d| d.heights.iter().copied())
        .fold(0.0_f32, f32::max);
    assert!(
        peak_after <= 0.35,
        "snowplow must clear the taskbar drift deeply (peak_after={peak_after})"
    );
}

pub(super) fn assert_top_docked_taskbar_ground_bird(
    mut top_tb_mon: MonitorState,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    top_tb_mon.taskbar_rect = Some(DesktopRectPx::new(0, 0, 1920, 40));
    top_tb_mon.work_area = DesktopRectPx::new(0, 40, 1920, 1080);
    let mut top_world = SimulationWorld::new(1111);
    let top_obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![top_tb_mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let tf = step_once(&mut top_world, 1, &top_obs, prefs, scene);
    let ground_bird = tf[0]
        .entities
        .iter()
        .find(|a| a.category == crate::world::EntityCategory::Bird)
        .expect("ground fallback bird present");
    assert!(
        ground_bird.pos.y > 1000.0 && ground_bird.pos.y < 1080.0,
        "top-docked taskbar must place ground bird cleanly at work-area bottom, not off-screen top: {:?}",
        ground_bird.pos
    );
}
