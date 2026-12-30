use super::*;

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

#[test]
fn v05_birds_never_stack_on_same_point_after_window_minimize_or_fallback() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 4;
    scene.layers.taskbar_cleaner = false;
    scene.layers.snowman_builder = false;

    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(200, 260, 700, 560), true),
            make_win(2, DesktopRectPx::new(820, 300, 1420, 620), false),
        ],
        cursor: None,
    };
    let mut world = SimulationWorld::new(501);

    for t in 1..=10u64 {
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
    obs.seq += 1;
    obs.windows_front_to_back.clear();
    let mut last_frame = None;
    for t in 11..=360u64 {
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
        last_frame = Some(f[0].clone());
    }
    let frame = last_frame.expect("frame produced");
    let perched_xs: Vec<f32> = frame
        .entities
        .iter()
        .filter(|a| a.category == crate::world::EntityCategory::Bird && pose(a) != "flying")
        .map(|a| a.pos.x)
        .collect();
    assert!(
        perched_xs.len() >= 3,
        "expected at least 3 landed birds, got {}",
        perched_xs.len()
    );
    for i in 0..perched_xs.len() {
        for j in (i + 1)..perched_xs.len() {
            assert!(
                (perched_xs[i] - perched_xs[j]).abs() >= 28.0,
                "birds must stay spaced apart (>= 28px), found overlap: {perched_xs:?}"
            );
        }
    }
}

fn strand_sway(frame: &MonitorFrame) -> f32 {
    let mut strands = frame
        .decor
        .iter()
        .filter(|item| item.kind == DecorKind::Strand);
    let Some(strand) = strands.next() else {
        panic!("expected a visible strand");
    };
    assert!(strands.next().is_none(), "expected just one strand");
    strand.sway_x_px.abs()
}

fn drag_window_and_measure_max_sway(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> f32 {
    let mut max_sway = 0.0_f32;
    for t in 2..=12u64 {
        obs.seq += 1;
        obs.windows_front_to_back[0].geometry.visible_frame.left += 12;
        obs.windows_front_to_back[0].geometry.visible_frame.right += 12;
        let f = step_once(world, t, obs, prefs, scene);
        let sw = strand_sway(&f[0]);
        assert!(
            sw <= 16.0,
            "garland sway must remain bounded (<=16px), got {sw}"
        );
        max_sway = max_sway.max(sw);
    }
    max_sway
}

#[test]
fn v05_garland_sways_smoothly_when_window_dragged_and_settles_back_to_rest() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::new_year().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.holiday_garlands = true;

    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(300, 260, 800, 560), true)],
        cursor: None,
    };
    let mut world = SimulationWorld::new(502);

    let f0 = step_once(&mut world, 1, &obs, &prefs, &scene);
    assert!(strand_sway(&f0[0]) < 0.01);

    let max_sway = drag_window_and_measure_max_sway(&mut world, &mut obs, &prefs, &scene);
    assert!(
        max_sway >= 3.0,
        "dragging a window must visibly sway its garland (>= 3px), got {max_sway}"
    );

    let mut final_sway = max_sway;
    for t in 13..=200u64 {
        let f = step_once(&mut world, t, &obs, &prefs, &scene);
        final_sway = strand_sway(&f[0]);
    }
    assert!(
        final_sway < 0.35,
        "garland sway must damp smoothly back to rest (< 0.35px), got {final_sway}"
    );
}

#[test]
fn v05_snowman_stacks_progressively_1_then_2_then_3_with_visible_climbing_ball() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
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
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(300, 320, 760, 620), true)],
        cursor: None,
    };
    let mut world = SimulationWorld::new(503);
    world.seed_drift_for_test(
        mon.id,
        SurfaceKey::Window { id: win_id },
        300.0,
        320.0,
        460.0,
        10.0,
    );

    let mut saw_tier_1 = false;
    let mut saw_tier_2 = false;
    let mut saw_tier_3 = false;
    let mut saw_climbing_above_ledge = false;
    let mut prev_stacked = 0u8;

    for t in 1..=900u64 {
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
        if let Some(sm) = visuals(&f[0], "prop.snowman").next()
            && matches!(sm.visual, EntityVisualKind::Rig { .. })
        {
            let stacked = sm.stage.min(3);
            assert!(
                stacked <= prev_stacked + 1,
                "snowman must NEVER jump straight from {prev_stacked} to {stacked} in one tick!"
            );
            prev_stacked = stacked;
            if stacked == 1 {
                saw_tier_1 = true;
            } else if stacked == 2 {
                saw_tier_2 = true;
            } else if stacked == 3 {
                saw_tier_3 = true;
            }
            if (1..=2).contains(&stacked)
                && visuals(&f[0], "prop.snowball-").any(|b| b.pos.y < 320.0 - 16.0)
            {
                saw_climbing_above_ledge = true;
            }
        }
        if saw_tier_3 {
            break;
        }
    }
    assert!(
        saw_tier_1 && saw_tier_2 && saw_tier_3,
        "snowman must visibly progress stacked_balls 1 -> 2 -> 3 (t1={saw_tier_1}, t2={saw_tier_2}, t3={saw_tier_3})"
    );
    assert!(
        saw_climbing_above_ledge,
        "next snowball must visibly hop in an arc above the ledge onto the previous tier"
    );
}

#[test]
fn v05_bird_natural_hop_pauses_on_crouch_and_moves_only_while_airborne() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 1;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(200, 260, 900, 620), true)],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 750, y: 260 },
            observed_ms: 1,
        }),
    };
    let mut world = SimulationWorld::new(504);

    let mut stationary_crouch_ticks = 0usize;
    let mut airborne_moving_ticks = 0usize;
    let mut prev_x: Option<f32> = None;

    for t in 1..=90u64 {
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
        if let Some(b) = f[0]
            .entities
            .iter()
            .find(|a| a.category == crate::world::EntityCategory::Bird)
        {
            if let Some(px) = prev_x
                && matches!(pose(b), "walking" | "hopping" | "crouching")
            {
                let dx = (b.pos.x - px).abs();
                if dx < 0.01 {
                    stationary_crouch_ticks += 1;
                } else {
                    airborne_moving_ticks += 1;
                }
            }
            prev_x = Some(b.pos.x);
        }
    }
    assert!(
        stationary_crouch_ticks >= 8 && airborne_moving_ticks >= 15,
        "natural 3-beat bird hop must pause during crouch/landing (stationary={stationary_crouch_ticks}) and move smoothly while airborne (moving={airborne_moving_ticks})"
    );
}
