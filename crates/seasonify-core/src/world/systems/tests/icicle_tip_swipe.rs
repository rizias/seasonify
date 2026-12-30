use super::*;

#[test]
fn icicle_tip_swipe_breaks_clean_chunk_and_stub_can_be_snapped_off() {
    let mon = percher_motion(1, 0, 1280, 720);
    let mut world = SimulationWorld::new(5);
    world.set_wall_clock(15, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.icicles_and_shards = true;
    let prefs = AppPreferences::default();
    let win = make_window(5, DesktopRectPx::new(100, 100, 500, 400));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win],
        cursor: Some(crate::geometry::CursorSample {
            pos: crate::geometry::DesktopPointPx { x: 420, y: 118 },
            observed_ms: 0,
        }),
    };
    let _ = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    obs.seq = 2;
    obs.cursor = Some(crate::geometry::CursorSample {
        pos: crate::geometry::DesktopPointPx { x: 480, y: 118 },
        observed_ms: 16,
    });
    let f1 = step_world(&mut world, 2, FixedTick::HZ_60, &obs, &prefs, &scene);
    assert!(
        f1[0]
            .entities
            .iter()
            .any(|e| e.entity_id.as_ref() == "prop.cut-hanger"),
        "tip swipe must detach a falling icicle piece"
    );
    obs.seq = 3;
    obs.cursor = Some(crate::geometry::CursorSample {
        pos: crate::geometry::DesktopPointPx { x: 420, y: 105 },
        observed_ms: 32,
    });
    let _ = step_world(&mut world, 3, FixedTick::HZ_60, &obs, &prefs, &scene);
    obs.seq = 4;
    obs.cursor = Some(crate::geometry::CursorSample {
        pos: crate::geometry::DesktopPointPx { x: 480, y: 105 },
        observed_ms: 48,
    });
    let f2 = step_world(&mut world, 4, FixedTick::HZ_60, &obs, &prefs, &scene);
    let max_remaining = f2[0]
        .decor
        .iter()
        .filter(|d| d.kind == crate::world::DecorKind::Hanger)
        .map(crate::render::DecorVisual::length_px)
        .fold(0.0_f32, f32::max);
    assert!(
        max_remaining <= 3.0,
        "second swipe near base must snap remaining icicle stubs cleanly down to <= 3px, got {max_remaining}"
    );
}

#[test]
fn flying_bird_flies_past_moved_window_and_loops_without_tethering() {
    let mon = percher_motion(1, 0, 1920, 1080);
    let mut world = SimulationWorld::new(19);
    world.set_wall_clock(15, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    let prefs = AppPreferences::default();
    let mut w1 = make_window(1, DesktopRectPx::new(100, 300, 440, 620));
    let mut w2 = make_window(2, DesktopRectPx::new(980, 300, 1340, 620));
    w2.is_foreground = false;
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![w1.clone(), w2.clone()],
        cursor: None,
    };
    let _ = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    w1.is_foreground = false;
    w2.is_foreground = true;
    obs.seq = 2;
    obs.windows_front_to_back = vec![w2, w1.clone()];
    let mut tick = 2u64;
    for _ in 0..30 {
        let _ = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        tick += 1;
    }
    let mut moved_w2 = make_window(2, DesktopRectPx::new(980, 440, 1340, 760));
    moved_w2.is_foreground = true;
    obs.seq += 1;
    obs.windows_front_to_back = vec![moved_w2.clone(), w1.clone()];
    let mut prev_pos: Option<crate::geometry::LocalPointPx> = None;
    let mut saw_airborne_past_old_spot = false;
    let mut landed_calmly = false;
    for _ in 0..540 {
        let f = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        tick += 1;
        if let Some(b) = f[0]
            .entities
            .iter()
            .find(|e| e.category == EntityCategory::Bird)
        {
            if let Some(prev) = prev_pos {
                let step = (b.pos.x - prev.x).hypot(b.pos.y - prev.y);
                assert!(
                    step < 20.0,
                    "bird teleported onto moved window instead of go-around: step={step:.1}"
                );
            }
            prev_pos = Some(b.pos);
            if b.state.airborne && b.pos.x > 960.0 && b.pos.y < 340.0 {
                saw_airborne_past_old_spot = true;
            }
            if saw_airborne_past_old_spot && !b.state.airborne {
                landed_calmly = true;
                break;
            }
        }
    }
    assert!(
        saw_airborne_past_old_spot && landed_calmly,
        "bird should fly smoothly to old spot, loop around when ledge moved, and land calmly"
    );
}

#[test]
fn detached_accessories_scatter_independently_never_clumped() {
    let mon = percher_motion(1, 0, 1280, 720);
    let mut world = SimulationWorld::new(42);
    world.set_wall_clock(15, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 85;
    scene.bird_count = 0;
    scene.layers.snowman_builder = true;
    scene.layers.taskbar_cleaner = false;
    let prefs = AppPreferences::default();
    let mut w1 = make_window(1, DesktopRectPx::new(100, 230, 580, 580));
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![w1.clone()],
        cursor: None,
    };
    let mut tick = 1u64;
    for _ in 0..1200 {
        let f = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        tick += 1;
        if f[0]
            .entities
            .iter()
            .any(|e| e.entity_id.as_ref() == "prop.snowman" && e.state.part_count == Some(7))
        {
            break;
        }
    }
    for offset in [34, -34, 28, -28] {
        w1 = make_window(1, DesktopRectPx::new(100 + offset, 230, 580 + offset, 580));
        obs.seq += 1;
        obs.windows_front_to_back = vec![w1.clone()];
        let _ = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        tick += 1;
    }
    let mut last = Vec::new();
    for _ in 0..18 {
        obs.seq += 1;
        last = step_world(&mut world, tick, FixedTick::HZ_60, &obs, &prefs, &scene);
        tick += 1;
    }
    let twigs: Vec<f32> = last[0]
        .entities
        .iter()
        .filter(|e| e.entity_id.as_ref() == "prop.falling-branch")
        .map(|e| e.pos.x)
        .collect();
    let hat_x = last[0]
        .entities
        .iter()
        .find(|e| e.entity_id.as_ref() == "prop.falling-hat")
        .map(|e| e.pos.x);
    assert_eq!(twigs.len(), 2, "both branches must be visible in flight");
    let hat_x = hat_x.unwrap_or_default();
    let twig_spread = (twigs[0] - twigs[1]).abs();
    assert!(
        twig_spread >= 35.0,
        "left and right branches must scatter apart, not clump (xs={twigs:?})"
    );
    assert!(
        twigs.iter().all(|&tx| (tx - hat_x).abs() >= 14.0),
        "hat must separate cleanly from both branches (hat_x={hat_x}, twigs={twigs:?})"
    );
}

#[test]
fn landing_snowflakes_fade_smoothly_above_window_edge_without_popping() {
    let mon = percher_motion(1, 0, 1280, 720);
    let mut world = SimulationWorld::new(23);
    world.set_wall_clock(15, 12);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 100;
    scene.bird_count = 0;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.flora_growth = false;
    let prefs = AppPreferences::default();
    let w1 = make_window(1, DesktopRectPx::new(100, 260, 1180, 620));
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![w1],
        cursor: None,
    };
    let mut saw_soft_melting = false;
    for t in 1..=220u64 {
        let f = step_world(&mut world, t, FixedTick::HZ_60, &obs, &prefs, &scene);
        for p in &f[0].particles {
            if p.appearance.id == "builtin.snowflake"
                && p.pos.x >= 120.0
                && p.pos.x <= 1160.0
                && (240.0..=260.0).contains(&p.pos.y)
                && p.color_rgba[3] > 5
                && p.color_rgba[3] < 160
            {
                assert!(
                    p.pos.y + p.radius * 1.4 <= 260.5,
                    "melting snowflake bottom tip must stay above window top edge (y={}, r={})",
                    p.pos.y,
                    p.radius
                );
                saw_soft_melting = true;
            }
        }
    }
    assert!(
        saw_soft_melting,
        "landing snowflakes must smoothly fade out above the window top edge instead of popping in 1 frame"
    );
}

#[test]
fn retarget_across_wide_desktop_never_compresses_into_rocket_flight() {
    use crate::geometry::WorldPointPx;
    use crate::world::entity::perch::FlightArc;

    let start = WorldPointPx { x: 100.0, y: 240.0 };
    let far_target = WorldPointPx {
        x: 1900.0,
        y: 260.0,
    };
    for vel in [[420.0, 0.0], [-420.0, -40.0]] {
        let arc = FlightArc::retarget(start, vel, far_target, 260.0);
        assert!(
            arc.duration_sec >= 5.5,
            "1800px retarget must never compress to a 1s rocket (got {}s for vel={vel:?})",
            arc.duration_sec
        );
        let mut max_speed = 0.0_f32;
        for step in 0..=60 {
            let t = step as f32 / 60.0;
            let (_, vx, vy) = arc.eval(t);
            max_speed = max_speed.max(vx.hypot(vy));
        }
        assert!(
            max_speed < 850.0,
            "retarget speed must stay natural (got {max_speed:.1} px/s for vel={vel:?})"
        );
    }
}

#[test]
fn birds_with_per_monitor_override_never_vanish_when_crossing_monitors() {
    let mon1 = percher_motion(1, 0, 1280, 720);
    let mon2 = percher_motion(2, 1280, 1280, 720);
    let mut world = SimulationWorld::new(77);
    world.set_wall_clock(12, 0);
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.flora_growth = false;
    scene.category_selections.insert(
        EntityCategory::Bird,
        CategorySelection::Only {
            ids: vec!["eurasia.bullfinch".to_string()],
        },
    );
    scene
        .entity_counts
        .insert("eurasia.bullfinch".to_string(), 4);
    let prefs = AppPreferences::default();
    let w1 = make_window(1, DesktopRectPx::new(120, 260, 1100, 600));
    let w2 = make_window(2, DesktopRectPx::new(1400, 260, 2380, 600));
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon1, mon2],
        windows_front_to_back: vec![w1, w2],
        cursor: None,
    };
    let first = step_world(&mut world, 1, FixedTick::HZ_60, &obs, &prefs, &scene);
    let initial_ids: std::collections::BTreeSet<_> = first
        .iter()
        .flat_map(|f| &f.entities)
        .filter(|e| e.entity_id.as_ref() == "eurasia.bullfinch")
        .map(|e| e.id)
        .collect();
    assert_eq!(initial_ids.len(), 8, "expected 4 birds per monitor = 8");

    let mut crossed_monitors = false;
    let mut w1_bg = make_window(1, DesktopRectPx::new(120, 260, 1100, 600));
    w1_bg.is_foreground = false;
    let w2_fg = make_window(2, DesktopRectPx::new(1400, 260, 2380, 600));
    let obs_fg2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: obs.monitors.clone(),
        windows_front_to_back: vec![w2_fg, w1_bg],
        cursor: None,
    };
    for t in 2..=600u64 {
        let cur_obs = if t >= 5 { &obs_fg2 } else { &obs };
        let frames = step_world(&mut world, t, FixedTick::HZ_60, cur_obs, &prefs, &scene);
        let live_ids: std::collections::BTreeSet<_> = frames
            .iter()
            .flat_map(|f| &f.entities)
            .filter(|e| e.entity_id.as_ref() == "eurasia.bullfinch")
            .map(|e| e.id)
            .collect();
        assert_eq!(
            live_ids, initial_ids,
            "tick {t}: birds must never be deleted and respawned when crossing monitors"
        );
        let mon2_count = frames[1]
            .entities
            .iter()
            .filter(|e| e.entity_id.as_ref() == "eurasia.bullfinch")
            .count();
        if mon2_count != 4 {
            crossed_monitors = true;
        }
    }
    assert!(
        crossed_monitors,
        "at least one bird should fly across monitors during 7s"
    );
}
