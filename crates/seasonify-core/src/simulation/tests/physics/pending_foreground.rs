use super::*;

fn pending_fg_switch_observations(mon: &MonitorState) -> [DesktopObservation; 3] {
    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(200, 260, 600, 520), true),
            make_win(2, DesktopRectPx::new(200, 261, 600, 560), false),
            make_win(3, DesktopRectPx::new(900, 320, 1300, 620), false),
        ],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 320, y: 260 },
            observed_ms: 10,
        }),
    };
    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            make_win(3, DesktopRectPx::new(900, 320, 1300, 620), true),
            make_win(1, DesktopRectPx::new(200, 260, 600, 520), false),
            make_win(2, DesktopRectPx::new(200, 261, 600, 560), false),
        ],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 320, y: 260 },
            observed_ms: 26,
        }),
    };
    let obs3 = DesktopObservation {
        seq: 3,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            make_win(3, DesktopRectPx::new(900, 320, 1300, 620), true),
            make_win(2, DesktopRectPx::new(200, 261, 600, 560), false),
        ],
        cursor: None,
    };
    [obs1, obs2, obs3]
}

#[test]
fn v02_pending_fg_switch_survives_cursor_peck_and_1px_lower_window_catches_shed_snow() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;

    let mut world = SimulationWorld::new(1010);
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
        6.0,
    );

    let [obs1, obs2, obs3] = pending_fg_switch_observations(&mon);
    let _ = step_once(&mut world, 1, &obs1, &prefs, &scene);
    let _ = step_once(&mut world, 2, &obs2, &prefs, &scene);
    let mut last = Vec::new();
    let mut saw_flying_to_3 = false;
    for t in 3..=40 {
        last = step_once(&mut world, t, &obs3, &prefs, &scene);
        if last[0]
            .entities
            .iter()
            .any(|a| a.category == crate::world::EntityCategory::Bird && pose(a) == "flying")
        {
            saw_flying_to_3 = true;
        }
    }
    assert!(
        saw_flying_to_3,
        "pending foreground switch must trigger flight once cursor leaves"
    );
    let win2_id = WindowInstanceId {
        token: 2,
        generation: 1,
    };
    let win2_peak = frame_surface_peak(&last[0], |s| s == SurfaceKey::Window { id: win2_id });
    assert!(
        win2_peak > 1.0,
        "newly exposed lower window just 1px below must catch snow shed from minimized upper window (win2_peak={win2_peak})"
    );

    assert_top_docked_taskbar_ground_bird(mon, &prefs, &scene);
}
