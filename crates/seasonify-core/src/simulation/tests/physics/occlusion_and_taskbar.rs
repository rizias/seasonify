use super::*;

#[test]
fn req_core_c_occlude_zero_snow_on_hidden_lower_window_segment() {
    let mon = make_monitor(1, "M1", 0);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(300, 150, 600, 500), true),
            make_win(2, DesktopRectPx::new(100, 200, 800, 600), false),
        ],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let scene = PresetDefinition::cozy_winter().spec;
    let mut world = SimulationWorld::new(777);

    let mut last = Vec::new();
    for t in 1..=260 {
        let tick = FixedTick::new(t, FixedTick::HZ_60).unwrap_or(FixedTick {
            tick_index: t,
            dt_sec: FixedTick::HZ_60,
        });
        last = world.step(
            tick,
            &SimInput {
                observation: &obs,
                preferences: &prefs,
                active_scene: &scene,
            },
        );
    }

    let back_drift = last[0]
        .cover
        .iter()
        .filter(|d| d.medium_id == "builtin.snow")
        .find(|d| matches!(d.surface, SurfaceKey::Window { id } if id.token == 2));
    if let Some(d) = back_drift {
        for (idx, &h) in d.heights.iter().enumerate() {
            let wx = d.origin_x + (idx as f32 + 0.5) * d.segment_px;
            if (304.0..596.0).contains(&wx) {
                assert_eq!(h, 0.0, "occluded segment at x={wx} must have zero snow");
            }
        }
    }
}

fn taskbar_peak_after_ticks(
    world: &mut SimulationWorld,
    initial_frames: Vec<MonitorFrame>,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    end_tick: u64,
) -> f32 {
    let mut final_frames = initial_frames;
    for t in 3..=end_tick {
        final_frames = step_once(world, t, obs, prefs, scene);
    }
    final_frames[0]
        .cover
        .iter()
        .filter(|d| d.medium_id == "builtin.snow")
        .find(|d| matches!(d.surface, SurfaceKey::Taskbar { .. }))
        .map_or(0.0, |d| d.heights.iter().copied().fold(0.0_f32, f32::max))
}

#[test]
fn req_core_c_slab_window_shift_sheds_slabs_and_cascades_to_taskbar() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.layers.taskbar_cleaner = false;

    let mut world = SimulationWorld::new(99);
    let win_id = WindowInstanceId {
        token: 10,
        generation: 1,
    };
    world.seed_drift_for_test(
        MonitorInstanceId(1),
        SurfaceKey::Window { id: win_id },
        200.0,
        300.0,
        320.0,
        8.0,
    );

    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![make_win(10, DesktopRectPx::new(200, 300, 520, 600), true)],
        cursor: None,
    };
    let _ = step_once(&mut world, 1, &obs1, &prefs, &scene);

    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(10, DesktopRectPx::new(320, 300, 640, 600), true)],
        cursor: None,
    };
    let frame_after_shift = step_once(&mut world, 2, &obs2, &prefs, &scene);
    let slabs = frame_after_shift[0]
        .particles
        .iter()
        .filter(|p| p.appearance.id == "builtin.snow-slab")
        .count();
    assert!(
        slabs > 0,
        "shifting window must shed cohesive SnowSlab chunks"
    );

    let tb_peak =
        taskbar_peak_after_ticks(&mut world, frame_after_shift, &obs2, &prefs, &scene, 180);
    assert!(
        tb_peak > 0.5,
        "falling snow slabs must cascade onto taskbar snowbank (peak={tb_peak})"
    );
}

fn assert_piece_geometry(world: &SimulationWorld, intact: &MonitorFrame, sliced: &MonitorFrame) {
    let stubs = sliced
        .decor
        .iter()
        .filter(|item| item.kind == DecorKind::Hanger && item.is_stub);
    for stub in stubs {
        let Some(full) = intact
            .decor
            .iter()
            .find(|item| item.decor_id == stub.decor_id && item.points[0] == stub.points[0])
        else {
            panic!("stub must remain at the original anchor");
        };
        let cut_length = full.length_px() - stub.length_px();
        assert!(
            sliced.entities.iter().any(|piece| {
                let Some(ent) = world.world_arena().entities().get(piece.id) else {
                    return false;
                };
                let crate::render::EntityVisualKind::Rig { pose, .. } = &piece.visual else {
                    return false;
                };
                let Some(root) = pose.bones.iter().find(|bone| bone.bone_index == 0) else {
                    return false;
                };
                piece.entity_id.as_ref() == "prop.cut-hanger"
                    && piece.state.airborne
                    && ent.is_evictable()
                    && matches!(
                        ent.loco,
                        crate::world::LocomotionState::Ballistic { resting: false, .. }
                    )
                    && matches!(ent.anchor, crate::world::Anchor::Free)
                    && (piece.pos.x - stub.points[0].x).abs() < 1.0
                    && (4.0 * root.scale[0] * piece.scale - stub.width_px * 0.85).abs() <= 0.08
                    && (6.0 * root.scale[1] * piece.scale - cut_length).abs() <= 0.15
                    && piece.pos.y - cut_length >= stub.points[0].y + 1.0
            }),
            "each stub must have a matching ballistic entity with the severed geometry"
        );
    }
}

fn assert_cut_icicle_shatters_into_shards(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    let mut saw_shards = false;
    for t in 3..=160 {
        let f = step_once(world, t, obs, prefs, scene);
        if f[0]
            .particles
            .iter()
            .any(|p| p.appearance.id == "builtin.ice-shard")
        {
            saw_shards = true;
            break;
        }
    }
    assert!(
        saw_shards,
        "falling cut icicle must shatter into IceShards at impact"
    );
}

#[test]
fn req_core_c_icicle_cursor_slices_icicle_and_shatters_into_shards() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;

    let mut world = SimulationWorld::new(123);
    let win = make_win(5, DesktopRectPx::new(100, 100, 500, 400), true);
    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![win.clone()],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 420, y: 112 },
            observed_ms: 0,
        }),
    };
    let _ = step_once(&mut world, 1, &obs1, &prefs, &scene);

    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 480, y: 112 },
            observed_ms: 16,
        }),
    };
    let intact = step_once(&mut world.clone(), 2, &obs1, &prefs, &scene);
    let sliced_frame = step_once(&mut world, 2, &obs2, &prefs, &scene);
    assert!(
        sliced_frame[0]
            .decor
            .iter()
            .any(|item| item.kind == DecorKind::Hanger && item.is_stub),
        "cursor sweep must slice hanging icicles leaving stubs"
    );
    assert_piece_geometry(&world, &intact[0], &sliced_frame[0]);
    assert_cut_icicle_shatters_into_shards(&mut world, &obs2, &prefs, &scene);
}

pub(super) fn shard_heights(frame: &MonitorFrame) -> impl Iterator<Item = f32> + '_ {
    frame
        .particles
        .iter()
        .filter(|p| p.appearance.id == "builtin.ice-shard")
        .map(|p| p.pos.y)
}
