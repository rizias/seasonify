use crate::config::{
    AppPreferences, EditablePreset, HolidayPolicy, PresetDefinition, WeatherStyle,
};
use crate::geometry::{CursorSample, DesktopObservation, DesktopPointPx};
use crate::simulation::SimulationWorld;

use super::probe::{
    FrameProbe, REGRESSION_SEEDS, dual_4k_125_and_left_1080p_100, mon_1080p_96dpi,
    seed_window_snow, step_dt, step_n, win_fullscreen, win_minimized, win_rect,
};

#[test]
fn r_45_snowman_rolls_and_stacks_three_balls_progressively() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 300, 320, 760, 620, true);
        seed_window_snow(&mut world, &mon, &win, 10.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = snowman_scene(0);

        let mut prev_stage = 0u8;
        let mut saw_rolling = false;
        let mut saw_stages = [false; 3];
        let mut saw_climbing_arc = false;
        for _ in 0..900 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let probe = FrameProbe::new(&f[0]);
            let balls = probe.entities_of("prop.snowball");
            saw_rolling |= !balls.is_empty();
            if let Some(sm) = probe.entities_of("prop.snowman").first() {
                let tier = sm.stage.min(3);
                assert!(tier <= prev_stage + 1);
                prev_stage = tier;
                if (1..=3).contains(&tier) {
                    saw_stages[(tier - 1) as usize] = true;
                }
                if (1..=2).contains(&tier) {
                    saw_climbing_arc |= balls.iter().any(|b| b.pos.y < 320.0 - 16.0);
                }
                if tier == 3 {
                    break;
                }
            }
        }
        assert!(saw_rolling);
        assert!(saw_stages == [true, true, true]);
        assert!(saw_climbing_arc);

        scene.layers.snowman_builder = false;
        let off = step_n(&mut world, 2, &obs, &prefs, &scene);
        let off_probe = FrameProbe::new(&off[0]);
        assert_eq!(off_probe.entity_count("prop.snowman"), 0);
        assert_eq!(off_probe.entity_count("prop.snowball"), 0);
    }
}

#[test]
fn r_46_birds_deliver_parts_snowman_misses_then_catches_hat_and_waits_for_lost_ball() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 300, 320, 700, 620, true);
        seed_window_snow(&mut world, &mon, &win, 10.0);

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = snowman_scene(3);

        let (saw_branch_carry, saw_carrot_carry, saw_hat_drop) =
            advance_until_first_hat_drop(&mut world, &obs, &prefs, &scene);
        assert!(saw_branch_carry && saw_carrot_carry && saw_hat_drop);

        shift_window_to_miss_hat_then_complete(&mut world, &mut obs, &prefs, &scene);
        verify_lost_edge_ball_waits_for_snow_and_rebuilds(
            &mut world, &mon, &mut obs, &prefs, &scene,
        );
    }
}

fn advance_until_first_hat_drop(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> (bool, bool, bool) {
    let mut saw_branch = false;
    let mut saw_carrot = false;
    let mut saw_hat = false;
    for _ in 0..950 {
        let f = step_n(world, 1, obs, prefs, scene);
        let p = FrameProbe::new(&f[0]);
        for b in p.birds() {
            saw_branch |= b.carrying_kind == Some("branch");
            saw_carrot |= b.carrying_kind == Some("carrot");
        }
        if p.entities_of("prop.falling-hat").iter().any(|h| h.airborne) {
            saw_hat = true;
            break;
        }
    }
    (saw_branch, saw_carrot, saw_hat)
}

fn shift_window_to_miss_hat_then_complete(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    for step_idx in 1..=18 {
        obs.seq += 1;
        let left = 300 + step_idx * 8;
        obs.windows_front_to_back = vec![win_rect(1, left, 320, left + 400, 620, true)];
        let _ = step_n(world, 1, obs, prefs, scene);
    }
    let mut saw_resting_hat = false;
    let mut completed = false;
    for _ in 0..1200 {
        let f = step_n(world, 1, obs, prefs, scene);
        let p = FrameProbe::new(&f[0]);
        saw_resting_hat |= p
            .entities_of("prop.falling-hat")
            .iter()
            .any(|h| !h.airborne && h.pose_tag == "resting");
        if p.entities_of("prop.snowman").iter().any(|s| s.stage == 4) {
            completed = true;
            break;
        }
    }
    assert!(saw_resting_hat && completed);
}

fn verify_lost_edge_ball_waits_for_snow_and_rebuilds(
    world: &mut SimulationWorld,
    mon: &crate::geometry::MonitorState,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) {
    obs.seq += 1;
    obs.windows_front_to_back = vec![win_rect(1, 560, 320, 740, 620, true)];
    let f_shake = step_n(world, 1, obs, prefs, scene);
    assert_eq!(FrameProbe::new(&f_shake[0]).entity_count("prop.snowman"), 0);

    for step_idx in 1..=4 {
        obs.seq += 1;
        let left = 560 + step_idx * 24;
        obs.windows_front_to_back = vec![win_rect(1, left, 320, left + 180, 620, true)];
        let _ = step_n(world, 1, obs, prefs, scene);
    }

    let dry_win = obs.windows_front_to_back[0].clone();
    seed_window_snow(world, mon, &dry_win, 0.0);
    let f_dry = step_n(world, 240, obs, prefs, scene);
    let max_stage_dry = FrameProbe::new(&f_dry[0])
        .entities_of("prop.snowman")
        .into_iter()
        .map(|s| s.stage)
        .max()
        .unwrap_or(0);
    assert!(max_stage_dry < 3);

    seed_window_snow(world, mon, &dry_win, 8.0);
    let mut rebuilt_three = false;
    for _ in 0..360 {
        let f = step_n(world, 1, obs, prefs, scene);
        if FrameProbe::new(&f[0])
            .entities_of("prop.snowman")
            .iter()
            .any(|s| s.stage >= 3)
        {
            rebuilt_three = true;
            break;
        }
    }
    assert!(rebuilt_three);
}

#[test]
fn r_47_snowman_catches_falling_sky_branch_and_bird_digs_carrot() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 200, 320, 760, 680, true);
        seed_window_snow(&mut world, &mon, &win, 10.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = snowman_scene(2);

        let mut saw_falling_branch = false;
        let mut saw_digging_bird = false;
        let mut saw_carrot_carry = false;
        let mut got_all_body_parts = false;
        for _ in 0..1150 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            saw_falling_branch |= p.entity_count("prop.falling-branch") > 0;
            for b in p.birds() {
                saw_digging_bird |= b.pose_tag == "digging";
                saw_carrot_carry |= b.carrying_kind == Some("carrot");
            }
            if p.entities_of("prop.snowman")
                .iter()
                .any(|s| s.part_count >= 6)
            {
                got_all_body_parts = true;
                if saw_falling_branch && saw_digging_bird && saw_carrot_carry {
                    break;
                }
            }
        }
        assert!(saw_falling_branch);
        assert!(saw_digging_bird);
        assert!(saw_carrot_carry);
        assert!(got_all_body_parts);
    }
}

#[test]
fn r_48_completed_snowman_waves_rolls_collapses_on_minimize_with_cooldown() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win1 = win_rect(1, 260, 260, 720, 560, true);
        let win2 = win_rect(2, 900, 320, 1400, 620, false);
        seed_window_snow(&mut world, &mon, &win1, 10.0);
        seed_window_snow(&mut world, &mon, &win2, 10.0);

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win1, win2.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = snowman_scene(3);

        let start_x = wait_for_completed_snowman(&mut world, &obs, &prefs, &scene);
        assert_snowman_waves_and_rolls(&mut world, &obs, &prefs, &scene, start_x);

        obs.seq = 2;
        obs.windows_front_to_back = vec![win_minimized(1, 260, 260, 720, 560), win2];
        let f_drop = step_n(&mut world, 1, &obs, &prefs, &scene);
        let pd = FrameProbe::new(&f_drop[0]);
        assert_eq!(pd.entity_count("prop.snowman"), 0);
        assert_eq!(pd.entity_count("prop.snowball"), 3);
        assert!(pd.entity_count("prop.falling-hat") >= 1);
        assert!(pd.entity_count("prop.falling-branch") >= 1);

        let f_cd = step_n(&mut world, 300, &obs, &prefs, &scene);
        let p_cd = FrameProbe::new(&f_cd[0]);
        assert_eq!(p_cd.entity_count("prop.snowman"), 0);
        assert_eq!(p_cd.entity_count("prop.snowball"), 0);

        let f_respawn = step_n(&mut world, 700, &obs, &prefs, &scene);
        let p_re = FrameProbe::new(&f_respawn[0]);
        assert!(p_re.entity_count("prop.snowman") > 0 || p_re.entity_count("prop.snowball") > 0);
    }
}

fn wait_for_completed_snowman(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
) -> f32 {
    for _ in 0..1500 {
        let f = step_n(world, 1, obs, prefs, scene);
        if let Some(sm) = FrameProbe::new(&f[0])
            .entities_of("prop.snowman")
            .into_iter()
            .find(|s| s.stage == 4)
        {
            return sm.pos.x;
        }
    }
    panic!("snowman did not complete within 1500 ticks");
}

fn assert_snowman_waves_and_rolls(
    world: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    start_x: f32,
) {
    let mut saw_wave = false;
    let mut saw_roll = false;
    for _ in 0..1300 {
        let f = step_n(world, 1, obs, prefs, scene);
        if let Some(sm) = FrameProbe::new(&f[0]).entities_of("prop.snowman").first() {
            saw_wave |= sm.pose_tag == "waving";
            saw_roll |= sm.rotation_rad.abs() > 0.05 && (sm.pos.x - start_x).abs() > 1.5;
        }
        if saw_wave && saw_roll {
            break;
        }
    }
    assert!(saw_wave && saw_roll);
}

#[test]
fn r_49_mid_assembly_minimize_and_shake_preserve_exact_ball_count() {
    for seed in REGRESSION_SEEDS {
        verify_shake_partial_two_ball_snowman(seed);
        verify_minimize_mid_climb_three_ball_snowman(seed);
    }
}

fn verify_shake_partial_two_ball_snowman(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let mon = mon_1080p_96dpi();
    let win = win_rect(1, 200, 320, 760, 680, true);
    seed_window_snow(&mut world, &mon, &win, 10.0);

    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![win.clone()],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let scene = snowman_scene(0);

    let mut reached_two = false;
    for _ in 0..240 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        let stacked = p
            .entities_of("prop.snowman")
            .first()
            .map_or(0, |s| usize::from(s.stage.min(3)));
        if stacked == 1 && p.entity_count("prop.snowball") == 1 {
            reached_two = true;
            break;
        }
    }
    assert!(reached_two);

    seed_window_snow(&mut world, &mon, &win, 0.0);
    obs.seq = 2;
    obs.windows_front_to_back = vec![win_rect(1, 232, 320, 792, 680, true)];
    let shaken = step_n(&mut world, 1, &obs, &prefs, &scene);
    let ps = FrameProbe::new(&shaken[0]);
    assert_eq!(ps.entity_count("prop.snowman"), 0);
    assert_eq!(ps.entity_count("prop.snowball"), 2);
}

fn verify_minimize_mid_climb_three_ball_snowman(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let mon = mon_1080p_96dpi();
    let win = win_rect(1, 200, 320, 760, 680, true);
    seed_window_snow(&mut world, &mon, &win, 10.0);

    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win],
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let scene = snowman_scene(0);

    let mut reached_mid_climb = false;
    for _ in 0..320 {
        let f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p = FrameProbe::new(&f[0]);
        let stacked = p
            .entities_of("prop.snowman")
            .first()
            .map_or(0, |s| usize::from(s.stage.min(3)));
        let balls = p.entities_of("prop.snowball");
        if stacked == 1 && balls.len() == 2 && balls.iter().any(|b| b.pos.y < 320.0 - 14.0) {
            reached_mid_climb = true;
            break;
        }
    }
    assert!(reached_mid_climb);

    obs.seq = 2;
    obs.windows_front_to_back = vec![win_minimized(1, 200, 320, 760, 680)];
    let dropped = step_n(&mut world, 1, &obs, &prefs, &scene);
    let pd = FrameProbe::new(&dropped[0]);
    assert_eq!(pd.entity_count("prop.snowman"), 0);
    assert_eq!(pd.entity_count("prop.snowball"), 3);
}

#[test]
fn r_50_normal_window_drag_keeps_snowman_intact_and_loose_balls_stay_capped() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let mut win_x = 220i32;
        let init_win = win_rect(1, win_x, 320, win_x + 560, 760, true);
        seed_window_snow(&mut world, &mon, &init_win, 10.0);

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![init_win],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = snowman_scene(0);
        let _ = wait_for_completed_snowman(&mut world, &obs, &prefs, &scene);

        for tick_idx in 0..10 {
            let battery_tick = tick_idx >= 6;
            win_x += if battery_tick { 26 } else { 14 };
            obs.seq += 1;
            obs.windows_front_to_back = vec![win_rect(1, win_x, 320, win_x + 560, 760, true)];
            let f = if battery_tick {
                step_dt(&mut world, 1.0 / 30.0, &obs, &prefs, &scene)
            } else {
                step_n(&mut world, 1, &obs, &prefs, &scene)
            };
            let p = FrameProbe::new(&f[0]);
            assert_eq!(p.entities_of("prop.snowman")[0].stage, 4);
            assert_eq!(p.entity_count("prop.snowball"), 0);
        }

        verify_shake_loose_ball_cap_and_damping(&mut world, &mut obs, &prefs, &scene, win_x);
    }
}

fn verify_shake_loose_ball_cap_and_damping(
    world: &mut SimulationWorld,
    obs: &mut DesktopObservation,
    prefs: &AppPreferences,
    scene: &EditablePreset,
    mut win_x: i32,
) {
    win_x += 32;
    obs.seq += 1;
    obs.windows_front_to_back = vec![win_rect(1, win_x, 320, win_x + 560, 760, true)];
    let f0 = step_n(world, 1, obs, prefs, scene);
    let p0 = FrameProbe::new(&f0[0]);
    assert_eq!(p0.entity_count("prop.snowman"), 0);
    let xs0: Vec<f32> = p0
        .entities_of("prop.snowball")
        .into_iter()
        .map(|b| b.pos.x - win_x as f32)
        .collect();
    assert!(xs0.len() == 3);

    let f1 = step_n(world, 1, obs, prefs, scene);
    let xs1: Vec<f32> = FrameProbe::new(&f1[0])
        .entities_of("prop.snowball")
        .into_iter()
        .map(|b| b.pos.x - win_x as f32)
        .collect();
    let peak_v0 = max_paired_ball_speed_px_s(&xs0, &xs1);
    assert!(peak_v0 > 20.0 && peak_v0 <= 85.0);

    let mut prev_xs = xs1;
    let mut final_v = peak_v0;
    for _ in 0..35 {
        let f = step_n(world, 1, obs, prefs, scene);
        let p = FrameProbe::new(&f[0]);
        assert!(p.entity_count("prop.snowball") <= 3);
        let curr_xs: Vec<f32> = p
            .entities_of("prop.snowball")
            .into_iter()
            .map(|b| b.pos.x - win_x as f32)
            .collect();
        if curr_xs.len() == prev_xs.len() && !curr_xs.is_empty() {
            final_v = max_paired_ball_speed_px_s(&prev_xs, &curr_xs);
        }
        prev_xs = curr_xs;
    }
    assert!(final_v < peak_v0 * 0.5);
}

fn max_paired_ball_speed_px_s(prev_xs: &[f32], curr_xs: &[f32]) -> f32 {
    prev_xs
        .iter()
        .zip(curr_xs.iter())
        .map(|(a, b)| (b - a).abs() * 60.0)
        .fold(0.0_f32, f32::max)
}

#[test]
fn r_51_cursor_preempting_digging_bird_never_deadlocks_snowman() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 200, 320, 760, 680, true);
        seed_window_snow(&mut world, &mon, &win, 10.0);

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = snowman_scene(2);

        let mut digger_x: Option<i32> = None;
        for _ in 0..700 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            if let Some(digger) = p.birds().into_iter().find(|b| b.pose_tag == "digging") {
                digger_x = Some(digger.pos.x as i32);
                break;
            }
        }
        let Some(cx) = digger_x else {
            panic!("expected a bird to begin digging for snowman parts");
        };

        obs.seq = 2;
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x: cx, y: 320 },
            observed_ms: 50,
        });
        let mut completed = false;
        for _ in 0..900 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            if FrameProbe::new(&f[0])
                .entities_of("prop.snowman")
                .iter()
                .any(|s| s.stage == 4)
            {
                completed = true;
                break;
            }
        }
        assert!(completed);
    }
}

#[test]
fn r_52_blizzard_hat_drop_compensates_wind_and_stationary_snowman_catches_it() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 360, 560, 860, 860, true);
        seed_window_snow(&mut world, &mon, &win, 10.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = snowman_scene(0);
        scene.weather_style = WeatherStyle::Blizzard;
        scene.layers.blizzard_wind = true;

        let mut saw_upwind_spawn = false;
        let mut completed = false;
        for _ in 0..1500 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            if let (Some(sm), Some(hat)) = (
                p.entities_of("prop.snowman").first(),
                p.entities_of("prop.falling-hat").first(),
            ) && hat.airborne
                && hat.pos.y < 120.0
            {
                saw_upwind_spawn |= hat.pos.x < sm.pos.x - 20.0;
            }
            if p.entities_of("prop.snowman").iter().any(|s| s.stage == 4) {
                completed = true;
                break;
            }
        }
        assert!(saw_upwind_spawn && completed);
    }
}

#[test]
fn r_53_resting_hat_and_branch_persist_past_twenty_seconds_until_snowplow_sweeps() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 300, 320, 760, 620, true);
        seed_window_snow(&mut world, &mon, &win, 10.0);

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = snowman_scene(0);
        scene.layers.slab_sliding = false;
        scene.layers.taskbar_accumulation = false;
        let _ = wait_for_completed_snowman(&mut world, &obs, &prefs, &scene);

        obs.seq = 2;
        obs.windows_front_to_back.clear();
        let waited = step_n(&mut world, 1300, &obs, &prefs, &scene);
        let pw = FrameProbe::new(&waited[0]);
        let hats = pw.entities_of("prop.falling-hat");
        assert!(!hats.is_empty() && hats.iter().all(|h| !h.airborne && h.pose_tag == "resting"));
        assert!(pw.entity_count("prop.falling-branch") >= 1);

        scene.layers.taskbar_accumulation = true;
        scene.layers.taskbar_cleaner = true;
        let mut saw_plow = false;
        let mut saw_hat_flung = false;
        let mut saw_branch_flung = false;
        for _ in 0..800 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            saw_plow |= p.entity_count("vehicle.winter-snowplow") > 0;
            saw_hat_flung |= p
                .entities_of("prop.falling-hat")
                .iter()
                .any(|h| h.airborne && h.pos.y > 1042.0);
            saw_branch_flung |= p
                .entities_of("prop.falling-branch")
                .iter()
                .any(|b| b.pos.y > 1042.0);
        }
        let after = step_n(&mut world, 1, &obs, &prefs, &scene);
        let pa = FrameProbe::new(&after[0]);
        assert!(saw_plow && saw_hat_flung && saw_branch_flung);
        assert_eq!(pa.entity_count("prop.falling-hat"), 0);
        assert_eq!(pa.entity_count("prop.falling-branch"), 0);
    }
}

#[test]
fn r_54_paused_monitor_freezes_snowman_without_destroying_it() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mons = dual_4k_125_and_left_1080p_100();
        let win = win_rect(1, 400, 420, 1300, 960, true);
        seed_window_snow(&mut world, &mons[0], &win, 12.0);

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: mons.clone(),
            windows_front_to_back: vec![win.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let scene = snowman_scene(0);

        let mut frozen_x = 0.0_f32;
        let mut reached_stage_one = false;
        for _ in 0..240 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            if let Some(sm) = FrameProbe::new(&f[0]).entities_of("prop.snowman").first()
                && sm.stage == 1
            {
                frozen_x = sm.pos.x;
                reached_stage_one = true;
                break;
            }
        }
        assert!(reached_stage_one);

        obs.seq = 2;
        obs.windows_front_to_back = vec![win_fullscreen(&mons[0], 99), win.clone()];
        let paused = step_n(&mut world, 600, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&paused[0]).clear_surface());
        assert!(!FrameProbe::new(&paused[1]).clear_surface());

        obs.seq = 3;
        obs.windows_front_to_back = vec![win];
        let resumed_one = step_n(&mut world, 1, &obs, &prefs, &scene);
        let sm_resumed = &FrameProbe::new(&resumed_one[0]).entities_of("prop.snowman")[0];
        assert_eq!(sm_resumed.stage, 1);
        assert!((sm_resumed.pos.x - frozen_x).abs() < 1.0);

        let progressed = step_n(&mut world, 300, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&progressed[0]).entities_of("prop.snowman")[0].stage >= 2);
    }
}

fn snowman_scene(bird_count: u8) -> EditablePreset {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.intensity_pct = 0;
    scene.bird_count = bird_count;
    scene.holiday_policy = HolidayPolicy::Off;
    scene.layers.snowman_builder = true;
    scene.layers.taskbar_cleaner = false;
    scene.layers.storm_cloud = false;
    scene.layers.flora_growth = false;
    scene
}
