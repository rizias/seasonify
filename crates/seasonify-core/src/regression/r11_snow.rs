use crate::config::{AppPreferences, PresetDefinition, WeatherStyle};
use crate::geometry::{CursorSample, DesktopObservation, DesktopPointPx};
use crate::simulation::SimulationWorld;

use super::probe::{
    FrameProbe, REGRESSION_SEEDS, dual_4k_125_and_left_1080p_100, mon_1080p_96dpi,
    seed_window_snow, step_n, win_minimized, win_rect, win_with_gen,
};

#[test]
fn r_11_occluded_lower_window_segment_accumulates_zero_snow() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let front = win_rect(1, 300, 150, 600, 500, true);
        let back = win_rect(2, 100, 200, 800, 600, false);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![front.clone(), back.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 85;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;

        let frames = step_n(&mut world, 320, &obs, &prefs, &scene);
        let probe = FrameProbe::new(&frames[0]);
        let left_max = sample_max_window_snow(&probe, back.id, 112, 288);
        let right_max = sample_max_window_snow(&probe, back.id, 612, 788);
        let hidden_max = sample_max_window_snow(&probe, back.id, 308, 592);
        assert!(left_max > 0.5 && right_max > 0.5);
        assert_eq!(hidden_max, 0.0);

        scene.layers.window_accumulation = false;
        let off = step_n(&mut world, 2, &obs, &prefs, &scene);
        let off_probe = FrameProbe::new(&off[0]);
        assert_eq!(off_probe.window_snow_sum(front.id), 0.0);
        assert_eq!(off_probe.window_snow_sum(back.id), 0.0);
    }
}

fn sample_max_window_snow(
    probe: &FrameProbe<'_>,
    win_id: crate::geometry::WindowInstanceId,
    x_start: i32,
    x_end: i32,
) -> f32 {
    let mut peak = 0.0_f32;
    let mut x = x_start;
    while x <= x_end {
        peak = peak.max(probe.window_snow_height_at_x(win_id, x as f32));
        x += 4;
    }
    peak
}

#[test]
fn r_12_window_shift_sheds_slabs_cascading_to_taskbar() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win1 = win_rect(10, 200, 300, 520, 600, true);
        seed_window_snow(&mut world, &mon, &win1, 8.0);

        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.taskbar_cleaner = false;
        scene.layers.snowman_builder = false;
        scene.layers.slab_sliding = true;

        let obs1 = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win1],
            cursor: None,
        };
        let _ = step_n(&mut world, 1, &obs1, &prefs, &scene);

        let obs2 = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win_rect(10, 320, 300, 640, 600, true)],
            cursor: None,
        };
        let shifted = step_n(&mut world, 1, &obs2, &prefs, &scene);
        assert!(FrameProbe::new(&shifted[0]).particle_count("slab") > 0);

        let landed = step_n(&mut world, 180, &obs2, &prefs, &scene);
        assert!(FrameProbe::new(&landed[0]).taskbar_cover_max_height("snow") > 0.5);

        let mut world_no_slide = SimulationWorld::new(seed);
        let win_b = win_rect(10, 200, 300, 520, 600, true);
        seed_window_snow(&mut world_no_slide, &mon, &win_b, 8.0);
        scene.layers.slab_sliding = false;
        let _ = step_n(&mut world_no_slide, 1, &obs1, &prefs, &scene);
        let no_slabs = step_n(&mut world_no_slide, 1, &obs2, &prefs, &scene);
        assert_eq!(FrameProbe::new(&no_slabs[0]).particle_count("slab"), 0);
    }
}

#[test]
fn r_13_active_window_sweep_scrapes_lower_window_snow_into_slabs() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let lower = win_rect(2, 200, 300, 600, 600, false);
        seed_window_snow(&mut world, &mon, &lower, 8.0);

        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.taskbar_cleaner = false;
        scene.layers.snowman_builder = false;

        let obs1 = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win_rect(1, 40, 220, 190, 480, true), lower.clone()],
            cursor: None,
        };
        let _ = step_n(&mut world, 1, &obs1, &prefs, &scene);

        let obs2 = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win_rect(1, 210, 220, 420, 480, true), lower.clone()],
            cursor: None,
        };
        let scraped = step_n(&mut world, 1, &obs2, &prefs, &scene);
        let sp = FrameProbe::new(&scraped[0]);
        assert!(sp.particle_count("slab") > 0);
        assert_eq!(sp.window_snow_height_at_x(lower.id, 300.0), 0.0);
        assert!(sp.window_snow_height_at_x(lower.id, 520.0) > 4.0);

        let landed = step_n(&mut world, 160, &obs2, &prefs, &scene);
        assert!(FrameProbe::new(&landed[0]).taskbar_cover_max_height("snow") > 0.5);
    }
}

#[test]
fn r_14_overhanging_window_edge_snow_spills_into_slabs() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 120, 240, 480, 520, true);
        seed_window_snow(&mut world, &mon, &win, 9.0);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;
        scene.layers.taskbar_cleaner = false;

        let f1 = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p1 = FrameProbe::new(&f1[0]);
        assert!(p1.particle_count("slab") >= 2);
        let left_edge_h = p1.window_snow_height_at_x(win.id, 122.0);
        let center_h = p1.window_snow_height_at_x(win.id, 300.0);
        assert!(left_edge_h < center_h);

        let landed = step_n(&mut world, 160, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&landed[0]).taskbar_cover_max_height("snow") > 0.2);
    }
}

#[test]
fn r_15_stationary_occluder_never_leaks_slabs_and_respects_budget() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon_4k = dual_4k_125_and_left_1080p_100()[0].clone();
        let lower = win_rect(2, 0, 400, 3840, 1400, false);
        seed_window_snow(&mut world, &mon_4k, &lower, 24.0);

        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.drift_height_px = 16;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;
        scene.layers.taskbar_cleaner = false;

        let obs_before = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_4k.clone()],
            windows_front_to_back: vec![lower.clone()],
            cursor: None,
        };
        let _ = step_n(&mut world, 1, &obs_before, &prefs, &scene);

        let obs_covered = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon_4k],
            windows_front_to_back: vec![win_rect(1, 900, 200, 2900, 900, true), lower],
            cursor: None,
        };
        let mut max_live_slabs = 0usize;
        for t in 2..=300 {
            let f = step_n(&mut world, 1, &obs_covered, &prefs, &scene);
            let live = FrameProbe::new(&f[0]).particle_count("slab");
            max_live_slabs = max_live_slabs.max(live);
            if t >= 260 {
                assert_eq!(live, 0);
            }
        }
        assert!(max_live_slabs > 0 && max_live_slabs <= 160);
    }
}

#[test]
fn r_16_minimizing_window_drops_snow_as_falling_slabs() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 200, 260, 600, 520, true);
        seed_window_snow(&mut world, &mon, &win, 8.0);

        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;
        scene.layers.taskbar_cleaner = false;

        let obs1 = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win.clone()],
            cursor: None,
        };
        let f1 = step_n(&mut world, 1, &obs1, &prefs, &scene);
        assert!(FrameProbe::new(&f1[0]).window_snow_max_height(win.id) > 6.0);

        let obs2 = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win_minimized(1, 200, 260, 600, 520)],
            cursor: None,
        };
        let f2 = step_n(&mut world, 1, &obs2, &prefs, &scene);
        let p2 = FrameProbe::new(&f2[0]);
        assert_eq!(p2.window_snow_max_height(win.id), 0.0);
        assert!(p2.particle_count("slab") > 0);

        let landed = step_n(&mut world, 200, &obs2, &prefs, &scene);
        assert!(FrameProbe::new(&landed[0]).taskbar_cover_max_height("snow") > 1.0);
    }
}

#[test]
fn r_17_one_pixel_lower_window_catches_shed_snow() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let upper = win_rect(1, 200, 260, 600, 520, true);
        let lower = win_rect(2, 200, 261, 600, 560, false);
        seed_window_snow(&mut world, &mon, &upper, 6.0);

        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;
        scene.layers.taskbar_cleaner = false;

        let obs1 = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![upper, lower.clone()],
            cursor: None,
        };
        let f1 = step_n(&mut world, 1, &obs1, &prefs, &scene);
        assert_eq!(
            FrameProbe::new(&f1[0]).window_snow_max_height(lower.id),
            0.0
        );

        let obs2 = DesktopObservation {
            seq: 2,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![
                win_minimized(1, 200, 260, 600, 520),
                win_rect(2, 200, 261, 600, 560, true),
            ],
            cursor: None,
        };
        let caught = step_n(&mut world, 40, &obs2, &prefs, &scene);
        assert!(FrameProbe::new(&caught[0]).window_snow_max_height(lower.id) > 1.0);
    }
}

#[test]
fn r_18_window_dragged_past_monitor_edge_clips_without_waterfalls() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 1500, 300, 1920, 620, true);
        seed_window_snow(&mut world, &mon, &win, 9.0);

        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win],
            cursor: None,
        };
        let _ = step_n(&mut world, 1, &obs, &prefs, &scene);

        obs.seq = 2;
        obs.windows_front_to_back = vec![win_rect(1, 1620, 300, 2040, 620, true)];
        let f_partial = step_n(&mut world, 1, &obs, &prefs, &scene);
        let border_partial = FrameProbe::new(&f_partial[0])
            .particles_of("slab")
            .iter()
            .filter(|p| p.pos.x >= 1916.0)
            .count();
        assert_eq!(border_partial, 0);

        obs.seq = 3;
        obs.windows_front_to_back = vec![win_rect(1, 1924, 300, 2344, 620, true)];
        let f_off = step_n(&mut world, 1, &obs, &prefs, &scene);
        let border_off = FrameProbe::new(&f_off[0])
            .particles_of("slab")
            .iter()
            .filter(|p| p.pos.x >= 1916.0)
            .count();
        assert_eq!(border_off, 0);
    }
}

#[test]
fn r_19_cursor_stroke_brushes_snowdrift_with_toggle() {
    for seed in REGRESSION_SEEDS {
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 300, 300, 700, 600, true);
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;
        scene.layers.cursor_snow_brush = true;

        let mut world = SimulationWorld::new(seed);
        seed_window_snow(&mut world, &mon, &win, 4.8);
        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon.clone()],
            windows_front_to_back: vec![win.clone()],
            cursor: Some(CursorSample {
                pos: DesktopPointPx { x: 410, y: 298 },
                observed_ms: 1,
            }),
        };
        let f_before = step_n(&mut world, 1, &obs, &prefs, &scene);
        let sum_before = FrameProbe::new(&f_before[0]).window_snow_sum(win.id);

        obs.seq = 2;
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x: 540, y: 296 },
            observed_ms: 17,
        });
        let f_after = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p_after = FrameProbe::new(&f_after[0]);
        assert!(p_after.window_snow_sum(win.id) < sum_before - 15.0);
        assert!(p_after.window_snow_height_at_x(win.id, 475.0) < 2.5);
        assert!(p_after.particle_count("slab") > 0);

        let mut world_off = SimulationWorld::new(seed);
        seed_window_snow(&mut world_off, &mon, &win, 4.8);
        scene.layers.cursor_snow_brush = false;
        obs.seq = 1;
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x: 410, y: 298 },
            observed_ms: 1,
        });
        let _ = step_n(&mut world_off, 1, &obs, &prefs, &scene);
        obs.seq = 2;
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x: 540, y: 296 },
            observed_ms: 17,
        });
        let f_off = step_n(&mut world_off, 1, &obs, &prefs, &scene);
        let p_off = FrameProbe::new(&f_off[0]);
        assert!(p_off.window_snow_height_at_x(win.id, 475.0) > 4.4);
        assert_eq!(p_off.particle_count("slab"), 0);
    }
}

#[test]
fn r_20_diagonal_cursor_stroke_brushes_only_touched_columns() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 100, 200, 900, 500, true);
        seed_window_snow(&mut world, &mon, &win, 9.0);

        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;
        scene.layers.cursor_snow_brush = true;

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win.clone()],
            cursor: Some(CursorSample {
                pos: DesktopPointPx { x: 100, y: 100 },
                observed_ms: 1,
            }),
        };
        let _ = step_n(&mut world, 1, &obs, &prefs, &scene);

        obs.seq = 2;
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x: 900, y: 900 },
            observed_ms: 17,
        });
        let f2 = step_n(&mut world, 1, &obs, &prefs, &scene);
        let probe = FrameProbe::new(&f2[0]);
        assert!(probe.window_snow_height_at_x(win.id, 200.0) < 4.5);
        assert!(probe.window_snow_height_at_x(win.id, 700.0) > 7.5);
    }
}

#[test]
fn r_21_cursor_melts_corner_frost_and_corner_snowbanks_grow_without_plow() {
    for seed in REGRESSION_SEEDS {
        verify_corner_frost_melt_and_toggle(seed);
        verify_corner_snowbanks_without_plow(seed);
    }
}

fn verify_corner_frost_melt_and_toggle(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let mon = mon_1080p_96dpi();
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.weather_style = WeatherStyle::Blizzard;
    scene.intensity_pct = 0;
    scene.bird_count = 0;
    scene.layers.corner_frost = true;

    let mut obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: 960, y: 540 },
            observed_ms: 1,
        }),
    };
    let frosted = step_n(&mut world, 180, &obs, &prefs, &scene);
    let fp = FrameProbe::new(&frosted[0]);
    assert!(fp.corner_frost_at(0) > 0.4 && fp.corner_frost_at(3) > 0.4);

    obs.seq = 2;
    obs.cursor = Some(CursorSample {
        pos: DesktopPointPx { x: 24, y: 24 },
        observed_ms: 2,
    });
    let melted = step_n(&mut world, 75, &obs, &prefs, &scene);
    let mp = FrameProbe::new(&melted[0]);
    assert!(mp.corner_frost_at(0) < 0.05);
    assert!(mp.corner_frost_at(3) > 0.5);

    scene.layers.corner_frost = false;
    let disabled = step_n(&mut world, 120, &obs, &prefs, &scene);
    assert!(FrameProbe::new(&disabled[0]).corner_frost_total() < 0.05);
}

fn verify_corner_snowbanks_without_plow(seed: u64) {
    let mut world = SimulationWorld::new(seed);
    let mon = mon_1080p_96dpi();
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: Vec::new(),
        cursor: None,
    };
    let prefs = AppPreferences::default();
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.drift_height_px = 4;
    scene.intensity_pct = 100;
    scene.bird_count = 0;
    scene.layers.taskbar_cleaner = false;

    let frames = step_n(&mut world, 1100, &obs, &prefs, &scene);
    let probe = FrameProbe::new(&frames[0]);
    let mut corner_peak = 0.0_f32;
    for x in (16..248).step_by(8) {
        corner_peak = corner_peak.max(probe.taskbar_cover_height_at_x("snow", x as f32));
    }
    for x in (1672..1904).step_by(8) {
        corner_peak = corner_peak.max(probe.taskbar_cover_height_at_x("snow", x as f32));
    }
    let mut center_peak = 0.0_f32;
    for x in (600..1320).step_by(8) {
        center_peak = center_peak.max(probe.taskbar_cover_height_at_x("snow", x as f32));
    }
    assert!(center_peak <= 4.05);
    assert!(corner_peak > 4.6 && corner_peak > center_peak + 0.5);
}

#[test]
fn r_22_drift_height_capped_by_setting() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 200, 300, 1200, 700, true);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 100;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;
        scene.layers.taskbar_cleaner = true;
        scene.drift_height_px = 4;

        let low_frames = step_n(&mut world, 900, &obs, &prefs, &scene);
        let low_peak = FrameProbe::new(&low_frames[0]).window_snow_max_height(win.id);
        assert!((3.2..=4.05).contains(&low_peak));

        scene.drift_height_px = 14;
        let high_frames = step_n(&mut world, 1500, &obs, &prefs, &scene);
        let high_peak = FrameProbe::new(&high_frames[0]).window_snow_max_height(win.id);
        assert!(high_peak > 7.0 && high_peak <= 14.05);

        scene.drift_height_px = 5;
        let clamped = step_n(&mut world, 2, &obs, &prefs, &scene);
        let clamped_peak = FrameProbe::new(&clamped[0]).window_snow_max_height(win.id);
        assert!(clamped_peak <= 5.05);
    }
}

#[test]
fn r_23_new_window_generation_never_inherits_drift_and_layers_stay_independent() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let old_win = win_rect(7, 100, 240, 520, 560, true);
        seed_window_snow(&mut world, &mon, &old_win, 8.0);

        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::new_year().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.snowman_builder = false;

        let new_win = win_with_gen(win_rect(7, 600, 300, 1100, 640, true), 2);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![new_win.clone()],
            cursor: None,
        };
        let f1 = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p1 = FrameProbe::new(&f1[0]);
        assert_eq!(p1.window_snow_max_height(new_win.id), 0.0);

        scene.layers.window_accumulation = false;
        let f2 = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p2 = FrameProbe::new(&f2[0]);
        assert!(p2.icicle_count() >= 3);
        assert_eq!(p2.garland_count(), 1);
        assert_eq!(p2.entity_count("flora.spruce-tree"), 1);

        scene.layers.spruce_tree = false;
        let f3 = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p3 = FrameProbe::new(&f3[0]);
        assert_eq!(p3.entity_count("flora.spruce-tree"), 0);
        assert_eq!(p3.garland_count(), 1);
    }
}
