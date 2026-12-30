use super::*;

fn shake_off_edge_ball_and_verify_snow_wait_and_reassembly(
    world: &mut SimulationWorld,
    tick: &mut u64,
    obs: &mut DesktopObservation,
    win1_id: WindowInstanceId,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    obs.seq += 1;
    obs.windows_front_to_back[0].geometry.visible_frame = DesktopRectPx::new(560, 320, 740, 620);
    *tick += 1;
    let _ = step_once(world, *tick, obs, prefs, scene);
    assert_eq!(
        progress(world),
        Some(Progress::Scattered),
        "sharp window shake must scatter snowman into rolling balls"
    );

    for _ in 0..4 {
        obs.seq += 1;
        obs.windows_front_to_back[0].geometry.visible_frame.left += 24;
        obs.windows_front_to_back[0].geometry.visible_frame.right += 24;
        *tick += 1;
        let _ = step_once(world, *tick, obs, prefs, scene);
    }

    world.seed_drift_for_test(
        obs.monitors[0].id,
        SurfaceKey::Window { id: win1_id },
        obs.windows_front_to_back[0].geometry.visible_frame.left as f32,
        320.0,
        180.0,
        0.0,
    );
    for _ in 0..240 {
        *tick += 1;
        let _ = step_once(world, *tick, obs, prefs, scene);
    }
    assert_eq!(
        progress(world),
        Some(Progress::GatheringBalls),
        "after losing a ball over the edge with no snow left, snowman MUST wait for a 3rd ball instead of stacking 2"
    );

    world.seed_drift_for_test(
        obs.monitors[0].id,
        SurfaceKey::Window { id: win1_id },
        obs.windows_front_to_back[0].geometry.visible_frame.left as f32,
        320.0,
        180.0,
        8.0,
    );
    let is_reassembled = |p: Option<Progress>| {
        matches!(
            p,
            Some(Progress::WaitingForParts | Progress::WaitingForHat | Progress::Complete)
        )
    };
    for _ in 0..300 {
        *tick += 1;
        let _ = step_once(world, *tick, obs, prefs, scene);
        if is_reassembled(progress(world)) {
            break;
        }
    }
    assert!(
        is_reassembled(progress(world)),
        "once snow returns, snowman must roll the replacement 3rd ball and reassemble (phase={:?})",
        progress(world)
    );
}

#[test]
fn snowman_rolls_3_balls_receives_bird_parts_misses_and_catches_hat_and_waits_for_3rd_ball_after_edge_fall()
 {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 3;
    scene.layers.taskbar_cleaner = false;

    let mut world = SimulationWorld::new(1515);
    let win1_id = WindowInstanceId {
        token: 1,
        generation: 1,
    };
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: win1_id },
        300.0,
        320.0,
        400.0,
        10.0,
    );

    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(300, 320, 700, 620), true)],
        cursor: None,
    };

    let mut tick = 0u64;
    let mut saw_hat_falling = false;
    for _ in 0..900 {
        tick += 1;
        let f = step_once(&mut world, tick, &obs, &prefs, &scene);
        if progress(&world) == Some(Progress::WaitingForHat)
            && visuals(&f[0], "prop.falling-hat").next().is_some()
        {
            saw_hat_falling = true;
            break;
        }
    }
    assert!(
        saw_hat_falling,
        "snowman must roll 3 balls, get bird-delivered parts, and spawn a falling hat (phase={:?})",
        progress(&world)
    );

    shift_window_for_missed_hat_and_wait_complete(&mut world, &mut tick, &mut obs, &prefs, &scene);
    shake_off_edge_ball_and_verify_snow_wait_and_reassembly(
        &mut world, &mut tick, &mut obs, win1_id, &prefs, &scene,
    );
}

fn step_and_count_snowflakes(
    world: &mut SimulationWorld,
    ticks: std::ops::RangeInclusive<u64>,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> usize {
    let mut count = 0usize;
    for t in ticks {
        let f = step_once(world, t, obs, prefs, scene);
        count = f[0]
            .particles
            .iter()
            .filter(|p| p.appearance.id == "builtin.snowflake")
            .count();
    }
    count
}

#[test]
fn v04_intensity_slider_drop_fades_excess_snowflakes_within_one_second() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 90;
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let mut world = SimulationWorld::new(401);

    let count_high = step_and_count_snowflakes(&mut world, 1..=10, &obs, &prefs, &scene);
    assert!(
        count_high >= 200,
        "90% intensity should spawn >= 200 flakes, got {count_high}"
    );

    scene.intensity_pct = 10;
    let count_low = step_and_count_snowflakes(&mut world, 11..=75, &obs, &prefs, &scene);
    assert!(
        count_low <= 45,
        "dropping intensity to 10% must quickly fade excess flakes to <=45 in ~1s, got {count_low}"
    );

    scene.intensity_pct = 0;
    let count_zero = step_and_count_snowflakes(&mut world, 76..=140, &obs, &prefs, &scene);
    assert_eq!(
        count_zero, 0,
        "dropping intensity to 0% must fade all snowflakes out cleanly"
    );
}

fn observe_single_global_plow(
    world: &mut SimulationWorld,
    mon_left: &MonitorState,
    mon_right: &MonitorState,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> (bool, bool, bool) {
    let (mut saw_left, mut saw_right, mut saw_bird_evade) = (false, false, false);
    for t in 1..=1600u64 {
        let f = step_once(world, t, obs, prefs, scene);
        let left_plow = f[0]
            .entities
            .iter()
            .find(|e| e.entity_id.as_ref() == "vehicle.winter-snowplow");
        let right_plow = f[1]
            .entities
            .iter()
            .find(|e| e.entity_id.as_ref() == "vehicle.winter-snowplow");
        if let (Some(lp), Some(rp)) = (left_plow, right_plow) {
            let left_world_x = mon_left.bounds.left as f32 + lp.pos.x;
            let right_world_x = mon_right.bounds.left as f32 + rp.pos.x;
            assert!(
                (left_world_x - right_world_x).abs() < 0.01,
                "both monitors must show the SAME single truck straddling the seam (left={left_world_x}, right={right_world_x})"
            );
        }
        if left_plow.is_some() {
            saw_left = true;
            if f[0]
                .entities
                .iter()
                .any(|a| a.category == crate::world::EntityCategory::Bird && pose(a) == "flying")
            {
                saw_bird_evade = true;
            }
        }
        saw_right |= right_plow.is_some();
        if saw_left && saw_right && saw_bird_evade {
            break;
        }
    }
    (saw_left, saw_right, saw_bird_evade)
}

#[test]
fn v04_single_global_snowplow_crosses_two_monitors_sequentially_and_birds_evade_it() {
    let mon_left = make_monitor(2, "LEFT", -1920);
    let mon_right = make_monitor(1, "RIGHT", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 2;

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon_left.clone(), mon_right.clone()],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let mut world = SimulationWorld::new(402);
    world.seed_drift_for_test(
        mon_left.id,
        SurfaceKey::Taskbar {
            monitor: mon_left.id,
        },
        -1920.0,
        1040.0,
        1920.0,
        8.0,
    );
    world.seed_drift_for_test(
        mon_right.id,
        SurfaceKey::Taskbar {
            monitor: mon_right.id,
        },
        0.0,
        1040.0,
        1920.0,
        8.0,
    );

    let (saw_left, saw_right, saw_bird_evade) =
        observe_single_global_plow(&mut world, &mon_left, &mon_right, &obs, &prefs, &scene);
    assert!(
        saw_left && saw_right,
        "single global snowplow must traverse left monitor then seamlessly cross to right monitor (left={saw_left}, right={saw_right})"
    );
    assert!(
        saw_bird_evade,
        "birds perched on the taskbar must fly away when the snowplow approaches"
    );
}
