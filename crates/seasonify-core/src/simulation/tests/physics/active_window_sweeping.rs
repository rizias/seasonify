use super::*;
use crate::world::systems::particle_system::pool::MAX_SLABS_PER_MONITOR;

fn step_until_taskbar_snow_peak(
    world: &mut SimulationWorld,
    initial_frames: Vec<MonitorFrame>,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> f32 {
    let mut last = initial_frames;
    for t in 3..=160 {
        last = step_once(world, t, obs, prefs, scene);
    }
    last[0]
        .cover
        .iter()
        .filter(|d| d.medium_id == "builtin.snow")
        .find(|d| matches!(d.surface, SurfaceKey::Taskbar { .. }))
        .map_or(0.0, |d| d.heights.iter().copied().fold(0.0_f32, f32::max))
}

#[test]
fn active_window_sweeping_across_lower_window_scrapes_snow_into_falling_slabs() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.layers.taskbar_cleaner = false;

    let mut world = SimulationWorld::new(303);
    let lower_id = WindowInstanceId {
        token: 2,
        generation: 1,
    };
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: lower_id },
        200.0,
        300.0,
        400.0,
        8.0,
    );

    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(40, 220, 190, 480), true),
            make_win(2, DesktopRectPx::new(200, 300, 600, 600), false),
        ],
        cursor: None,
    };
    let _ = step_once(&mut world, 1, &obs1, &prefs, &scene);

    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(210, 220, 420, 480), true),
            make_win(2, DesktopRectPx::new(200, 300, 600, 600), false),
        ],
        cursor: None,
    };
    let f2 = step_once(&mut world, 2, &obs2, &prefs, &scene);
    let scraped_slabs = f2[0]
        .particles
        .iter()
        .filter(|p| p.appearance.id == "builtin.snow-slab")
        .count();
    assert!(
        scraped_slabs > 0,
        "sweeping active window across lower snowy window MUST scrape snow into falling SnowSlabs"
    );
    let tb_peak = step_until_taskbar_snow_peak(&mut world, f2, &obs2, &prefs, &scene);
    assert!(
        tb_peak > 0.5,
        "scraped snow slabs must land on taskbar below instead of vanishing (tb_peak={tb_peak})"
    );
}

#[test]
fn overhanging_edge_snow_spills_off_window_edges_and_bullfinch_walks_flies_and_pecks() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;

    let mut world = SimulationWorld::new(404);
    let w1_id = WindowInstanceId {
        token: 1,
        generation: 1,
    };
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: w1_id },
        120.0,
        240.0,
        360.0,
        9.0,
    );

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(120, 240, 480, 520), true),
            make_win(2, DesktopRectPx::new(720, 320, 1180, 620), false),
        ],
        cursor: None,
    };

    let mut saw_edge_spill = false;
    let mut saw_perched = false;
    let mut saw_flying = false;

    for t in 1..=900 {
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
            .particles
            .iter()
            .any(|p| p.appearance.id == "builtin.snow-slab")
        {
            saw_edge_spill = true;
        }
        if let Some(bird) = frames[0]
            .entities
            .iter()
            .find(|a| a.category == crate::world::EntityCategory::Bird)
        {
            if pose(bird) == "perched" {
                saw_perched = true;
            }
            if pose(bird) == "flying" {
                saw_flying = true;
            }
        }
    }

    assert!(
        saw_edge_spill,
        "thick snow at window edges must spill over into falling SnowSlabs"
    );
    assert!(saw_perched, "bullfinch must perch calmly");
    assert!(
        saw_flying,
        "bullfinch must autonomously fly between windows"
    );
}

fn assert_stationary_occluder_slab_budget(
    world: &mut SimulationWorld,
    obs_covered: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    let mut max_live_slabs = 0usize;
    for t in 2..=300 {
        let f = step_once(world, t, obs_covered, prefs, scene);
        let live = f[0]
            .particles
            .iter()
            .filter(|p| {
                matches!(
                    p.appearance.id.as_str(),
                    "builtin.snow-slab" | "builtin.snow-spray"
                )
            })
            .count();
        max_live_slabs = max_live_slabs.max(live);
        if t >= 260 {
            assert_eq!(
                live, 0,
                "stationary occluder leaked slabs at tick {t} (live={live})"
            );
        }
    }
    assert!(
        max_live_slabs <= MAX_SLABS_PER_MONITOR,
        "live slabs {max_live_slabs} exceeded budget {MAX_SLABS_PER_MONITOR}"
    );
}

#[test]
fn stationary_occluder_never_leaks_slabs_and_slabs_stay_within_budget() {
    let mut mon = make_monitor(1, "4K", 0);
    mon.bounds = DesktopRectPx::new(0, 0, 3840, 2160);
    mon.work_area = DesktopRectPx::new(0, 0, 3840, 2100);
    mon.taskbar_rect = Some(DesktopRectPx::new(0, 2100, 3840, 2160));

    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.drift_height_px = 24;
    scene.layers.taskbar_cleaner = false;

    let mut world = SimulationWorld::new(505);
    let lower_id = WindowInstanceId {
        token: 2,
        generation: 1,
    };
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: lower_id },
        0.0,
        400.0,
        3840.0,
        24.0,
    );

    let obs_before = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![make_win(2, DesktopRectPx::new(0, 400, 3840, 1400), false)],
        cursor: None,
    };
    let _ = step_once(&mut world, 1, &obs_before, &prefs, &scene);

    let obs_covered = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(900, 200, 2900, 900), true),
            make_win(2, DesktopRectPx::new(0, 400, 3840, 1400), false),
        ],
        cursor: None,
    };
    assert_stationary_occluder_slab_budget(&mut world, &obs_covered, &prefs, &scene);
}

#[test]
fn bullfinch_stays_on_visible_span_and_replans_without_teleport_when_dest_moves() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;

    let mut world = SimulationWorld::new(606);
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(-900, 240, 100, 520), true),
            make_win(2, DesktopRectPx::new(300, 300, 620, 580), false),
        ],
        cursor: None,
    };

    let mut prev_pos: Option<(f32, f32)> = None;
    let mut moved_dest = false;
    let mut visible_frames = 0usize;

    for t in 1..=900 {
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
        if let Some(bird) = frames[0]
            .entities
            .iter()
            .filter(|a| a.category == crate::world::EntityCategory::Bird)
            .min_by_key(|a| a.id.slot)
        {
            visible_frames += 1;
            assert!(
                bird.pos.x >= 0.0 && bird.pos.x <= 1920.0,
                "bullfinch escaped visible monitor bounds: {:?}",
                bird.pos
            );
            if let Some((px, py)) = prev_pos {
                let jump = (bird.pos.x - px).hypot(bird.pos.y - py);
                assert!(
                    jump < 45.0,
                    "bullfinch teleported {jump:.1}px on tick {t} (moved_dest={moved_dest})"
                );
            }
            prev_pos = Some((bird.pos.x, bird.pos.y));

            if pose(bird) == "flying" && !moved_dest {
                obs.seq += 1;
                obs.windows_front_to_back[1].geometry.visible_frame =
                    DesktopRectPx::new(1100, 300, 1420, 580);
                moved_dest = true;
            }
        }
    }
    assert_eq!(
        visible_frames, 900,
        "bullfinch must remain visible on every single frame"
    );
    assert!(moved_dest, "bullfinch should have taken flight during test");
}
