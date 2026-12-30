use super::*;

#[test]
fn v05_minimize_and_shake_mid_climb_preserve_exact_balls_without_fabrication() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.snowman_builder = true;
    scene.layers.taskbar_cleaner = false;

    let win_rect = DesktopRectPx::new(200, 320, 760, 680);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![make_win(1, win_rect, true)],
        cursor: None,
    };

    let mut world = SimulationWorld::new(505);
    let _ = step_once(&mut world, 1, &obs, &prefs, &scene);
    let host = seed_assembly(&mut world, 420.0, 220.0, 1);
    seed_rolling(&mut world, host, 1, 240.0, 0.45, 0.3);
    seed_rolling(&mut world, host, 2, 200.0, 0.0, 0.1);

    let empty_obs = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![],
        cursor: None,
    };
    let dropped = step_once(&mut world, 2, &empty_obs, &prefs, &scene);
    assert_eq!(
        visuals(&dropped[0], "prop.snowball-").count(),
        3,
        "minimizing mid-climb must drop stacked(1) + climbing(1) + loose(1) = exactly 3 falling balls"
    );

    let mut world2 = SimulationWorld::new(506);
    let _ = step_once(&mut world2, 1, &obs, &prefs, &scene);
    let host = seed_assembly(&mut world2, 420.0, 220.0, 1);
    seed_rolling(&mut world2, host, 1, 245.0, 0.0, 0.0);

    let shaken_obs = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(1, DesktopRectPx::new(225, 320, 785, 680), true)],
        cursor: None,
    };
    let shaken = step_once(&mut world2, 2, &shaken_obs, &prefs, &scene);
    let sm2 = world2
        .world_arena
        .entities()
        .get(host)
        .unwrap_or_else(|| panic!("assembly must survive the shake"));
    assert_eq!(sm2.assembly.filled.count(), 0);
    assert_eq!(
        visuals(&shaken[0], "prop.snowball-").count(),
        2,
        "shaking partial snowman (1 stacked + 1 loose) must scatter ONLY those 2 balls without fabricating a 3rd"
    );
}

#[test]
fn v05_birds_preserve_spacing_across_flights_and_wide_ledges() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 5;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;

    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            make_win(1, DesktopRectPx::new(60, 260, 1260, 620), true),
            make_win(2, DesktopRectPx::new(100, 660, 1100, 920), false),
        ],
        cursor: None,
    };
    let mut world = SimulationWorld::new(507);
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
        let perched: Vec<&EntityVisual> = f[0]
            .entities
            .iter()
            .filter(|a| a.category == crate::world::EntityCategory::Bird && pose(a) == "perched")
            .collect();
        for i in 0..perched.len() {
            for j in (i + 1)..perched.len() {
                if (perched[i].pos.y - perched[j].pos.y).abs() < 4.0 {
                    let dx = (perched[i].pos.x - perched[j].pos.x).abs();
                    assert!(
                        dx >= 12.0,
                        "tick {t}: two perched birds stacked at x={} and x={} (dx={dx:.1})",
                        perched[i].pos.x,
                        perched[j].pos.x
                    );
                }
            }
        }
    }
}

#[test]
fn v06_snowman_receives_falling_sky_branch_and_bird_digs_carrot_from_drift() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 2;
    scene.layers.snowman_builder = true;
    scene.layers.taskbar_cleaner = false;

    let win_rect = DesktopRectPx::new(200, 320, 760, 680);
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(1, win_rect, true)],
        cursor: None,
    };
    let mut world = SimulationWorld::new(601);
    world.step(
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
    seed_assembly(&mut world, 440.0, 240.0, 3);

    let mut saw_falling_branch = false;
    let mut saw_digging_bird = false;
    let mut reached_waiting_hat = false;

    for t in 2..=600u64 {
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
        if visuals(&f[0], "prop.falling-branch").next().is_some() {
            saw_falling_branch = true;
        }
        if f[0]
            .entities
            .iter()
            .any(|a| a.category == crate::world::EntityCategory::Bird && pose(a) == "digging")
        {
            saw_digging_bird = true;
        }
        if progress(&world) == Some(Progress::WaitingForHat)
            || progress(&world) == Some(Progress::Complete)
        {
            reached_waiting_hat = true;
            break;
        }
    }

    assert!(
        saw_falling_branch,
        "left branch must visibly fall from the sky onto the snowman"
    );
    assert!(
        saw_digging_bird,
        "birds must visibly dig in snowdrifts before carrying branch/carrot"
    );
    assert!(
        reached_waiting_hat,
        "snowman must receive sky branch + excavated right branch & carrot and advance to WaitingForHat/Complete"
    );
}

#[test]
fn v06_cursor_hover_preempting_digging_bird_never_deadlocks_snowman() {
    let mon = make_monitor(1, "M1", 0);
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = 2;
    scene.layers.snowman_builder = true;
    scene.layers.taskbar_cleaner = false;

    let win_rect = DesktopRectPx::new(200, 320, 760, 680);
    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![make_win(1, win_rect, true)],
        cursor: None,
    };
    let mut world = SimulationWorld::new(602);
    world.step(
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
    seed_assembly(&mut world, 440.0, 240.0, 4);

    world.step(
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
    let digger_x = super::super::first_percher(&world).kin.pos[0] as i32;
    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx {
            x: digger_x,
            y: 320,
        },
        observed_ms: 50,
    });

    let mut completed = false;
    for t in 3..=450u64 {
        world.step(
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
        if progress(&world) == Some(Progress::WaitingForHat)
            || progress(&world) == Some(Progress::Complete)
        {
            completed = true;
            break;
        }
    }
    assert!(
        completed,
        "preempting a digging bird with cursor must clear digging_for so snowman never deadlocks"
    );
}

fn max_loose_ball_speed(world: &SimulationWorld) -> f32 {
    assert!(instances(world, "prop.snowman").next().is_some());
    instances(world, "prop.snowball-")
        .filter(|e| e.assembly.motion != ConstructionMotion::Attached)
        .map(|p| p.kin.vel[0].abs())
        .fold(0.0_f32, f32::max)
}

#[test]
fn v061_normal_window_drag_never_explodes_snowman_and_loose_balls_stay_capped() {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.layers.snowman_builder = true;
    scene.layers.window_accumulation = true;
    scene.layers.titmouse_at_cursor = false;
    let prefs = AppPreferences::default();

    let mon = make_monitor(1, "M1", 0);
    let mut win_x = 220i32;
    let make_obs = |wx: i32, seq: u64| DesktopObservation {
        seq,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![make_win(
            1,
            DesktopRectPx::new(wx, 320, wx + 560, 760),
            true,
        )],
        cursor: None,
    };

    let mut world = SimulationWorld::new(611);
    let _ = step_once(&mut world, 1, &make_obs(win_x, 1), &prefs, &scene);
    seed_assembly(&mut world, (win_x + 280) as f32, 280.0, 7);

    for t in 2..=11u64 {
        let is_battery_tick = t >= 8;
        win_x += if is_battery_tick { 26 } else { 14 };
        let dt_sec = if is_battery_tick {
            1.0 / 30.0
        } else {
            FixedTick::HZ_60
        };
        world.step(
            FixedTick {
                tick_index: t,
                dt_sec,
            },
            &SimInput {
                observation: &make_obs(win_x, t),
                preferences: &prefs,
                active_scene: &scene,
            },
        );
        assert_eq!(
            progress(&world),
            Some(Progress::Complete),
            "normal smooth drag (60Hz or 30Hz battery) must never shatter the snowman"
        );
    }

    win_x += 28;
    let _ = step_once(&mut world, 12, &make_obs(win_x, 12), &prefs, &scene);
    assert_eq!(progress(&world), Some(Progress::Scattered));
    let peak_v0 = max_loose_ball_speed(&world);
    assert!(
        peak_v0 <= 78.5,
        "initial scattered snowball speed must be capped <= 78 px/s, got {peak_v0}"
    );

    for t in 13..=45u64 {
        if t == 14 {
            win_x += 40;
        }
        let _ = step_once(&mut world, t, &make_obs(win_x, t), &prefs, &scene);
        assert!(
            max_loose_ball_speed(&world) <= 78.5,
            "loose snowball speed must never exceed 78 px/s cap"
        );
    }
    let peak_v_after = max_loose_ball_speed(&world);
    assert!(
        peak_v_after < peak_v0 * 0.5,
        "snow friction must damp loose balls smoothly (v0={peak_v0}, after={peak_v_after})"
    );
}
