use crate::config::{
    AppPreferences, ClimateMode, EditablePreset, PrecipitationMode, PresetDefinition,
    SolarRhythmMode, WeatherStyle,
};
use crate::geometry::{
    CursorSample, DesktopObservation, DesktopPointPx, LocalPointPx, MonitorState,
};
use crate::packs::SeasonId;
use crate::simulation::SimulationWorld;

use super::probe::{
    FrameProbe, REGRESSION_SEEDS, dual_4k_125_and_left_1080p_100, mon_1080p_96dpi,
    seed_window_snow, step_n, win_maximized, win_rect,
};

#[test]
fn r_01_snowfall_reaches_windows_and_taskbar_on_4k_125_and_left_100() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mons = dual_4k_125_and_left_1080p_100();
        let win_4k = win_rect(10, 800, 360, 2200, 1200, true);
        let bg_4k = win_maximized(&mons[0], 11, false);
        let win_left = win_rect(12, -1600, 300, -500, 820, false);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: mons,
            windows_front_to_back: vec![win_4k.clone(), bg_4k, win_left.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 85;
        scene.layers.taskbar_cleaner = false;
        scene.layers.snowman_builder = false;

        let first = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p0_first = FrameProbe::new(&first[0]);
        let p1_first = FrameProbe::new(&first[1]);
        let deep_4k = p0_first
            .particles_of("snow")
            .iter()
            .filter(|p| p.pos.y > 600.0)
            .count();
        assert!(deep_4k > 30);
        assert!(p1_first.particle_count("snow") > 20);

        let frames = step_n(&mut world, 900, &obs, &prefs, &scene);
        let p0 = FrameProbe::new(&frames[0]);
        let p1 = FrameProbe::new(&frames[1]);
        assert!(!p0.clear_surface() && !p1.clear_surface());
        assert!(p0.window_snow_max_height(win_4k.id) >= 2.0);
        assert!(p0.taskbar_cover_max_height("snow") >= 1.5);
        assert!(p1.window_snow_max_height(win_left.id) >= 2.0);
        assert!(p1.taskbar_cover_max_height("snow") >= 1.5);
    }
}

#[test]
fn r_02_intensity_drop_fades_excess_snowflakes_within_one_second() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = empty_1080p_obs(1, None);
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 90;

        let high_frames = step_n(&mut world, 15, &obs, &prefs, &scene);
        let count_high = FrameProbe::new(&high_frames[0]).particle_count("snow");
        assert!(count_high >= 200);

        scene.intensity_pct = 10;
        let low_1s = step_n(&mut world, 60, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&low_1s[0]).particle_count("snow") < count_high / 3);
        let low_settled = step_n(&mut world, 6, &obs, &prefs, &scene);
        let count_low = FrameProbe::new(&low_settled[0]).particle_count("snow");
        assert!(count_low <= 45);

        scene.intensity_pct = 0;
        let zero_frames = step_n(&mut world, 65, &obs, &prefs, &scene);
        let count_zero = FrameProbe::new(&zero_frames[0]).particle_count("snow");
        assert_eq!(count_zero, 0);
    }
}

#[test]
fn r_03_intensity_raise_restores_dimmed_snowflakes_to_full_alpha() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = empty_1080p_obs(1, None);
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 80;

        let f_init = step_n(&mut world, 8, &obs, &prefs, &scene);
        let init_mean = FrameProbe::new(&f_init[0]).mean_particle_alpha("snow");
        assert!(init_mean >= 0.80);

        scene.intensity_pct = 10;
        let f_dim = step_n(&mut world, 15, &obs, &prefs, &scene);
        let dim_probe = FrameProbe::new(&f_dim[0]);
        let min_dim = dim_probe
            .particles_of("snow")
            .iter()
            .map(|p| p.alpha)
            .fold(1.0_f32, f32::min);
        assert!(min_dim < 0.70);

        scene.intensity_pct = 80;
        let f_restored = step_n(&mut world, 45, &obs, &prefs, &scene);
        let restored_probe = FrameProbe::new(&f_restored[0]);
        let min_restored = restored_probe
            .particles_of("snow")
            .iter()
            .map(|p| p.alpha)
            .fold(1.0_f32, f32::min);
        assert!(min_restored >= 0.74);
        assert!(restored_probe.mean_particle_alpha("snow") >= 0.80);
    }
}

#[test]
fn r_04_blizzard_wind_streaks_angled_snow_and_bird_drift_with_toggle() {
    for seed in REGRESSION_SEEDS {
        verify_blizzard_angled_snow(seed);
        verify_blizzard_streaks_birds_and_toggle(seed);
    }
}

fn verify_blizzard_angled_snow(seed: u64) {
    let obs = empty_1080p_obs(1, None);
    let prefs = AppPreferences::default();
    let mut calm_scene = PresetDefinition::cozy_winter().spec;
    calm_scene.weather_style = WeatherStyle::Calm;
    calm_scene.intensity_pct = 12;
    calm_scene.bird_count = 0;

    let mut bliz_scene = calm_scene.clone();
    bliz_scene.weather_style = WeatherStyle::Blizzard;
    bliz_scene.layers.blizzard_wind = true;

    let mut calm_world = SimulationWorld::new(seed);
    let mut bliz_world = SimulationWorld::new(seed);
    let cf1 = step_n(&mut calm_world, 1, &obs, &prefs, &calm_scene);
    let bf1 = step_n(&mut bliz_world, 1, &obs, &prefs, &bliz_scene);

    calm_scene.intensity_pct = 8;
    bliz_scene.intensity_pct = 8;
    let cf2 = step_n(&mut calm_world, 1, &obs, &prefs, &calm_scene);
    let bf2 = step_n(&mut bliz_world, 1, &obs, &prefs, &bliz_scene);

    let calm_dx = mean_nearest_flake_dx(&FrameProbe::new(&cf1[0]), &FrameProbe::new(&cf2[0]));
    let bliz_dx = mean_nearest_flake_dx(&FrameProbe::new(&bf1[0]), &FrameProbe::new(&bf2[0]));
    assert!(bliz_dx > 4.0);
    assert!(bliz_dx > calm_dx + 3.0);
}

fn mean_nearest_flake_dx(p1: &FrameProbe<'_>, p2: &FrameProbe<'_>) -> f32 {
    let next = p2.particles_of("snow");
    let mut sum_dx = 0.0_f32;
    let mut matched = 0usize;
    for prev in p1.particles_of("snow") {
        if !(250.0..=1500.0).contains(&prev.pos.x) || !(120.0..=850.0).contains(&prev.pos.y) {
            continue;
        }
        let best = next
            .iter()
            .filter(|cand| {
                let dy = cand.pos.y - prev.pos.y;
                (0.5..=6.0).contains(&dy) && (cand.pos.x - prev.pos.x).abs() <= 16.0
            })
            .min_by(|a, b| {
                let da = (a.pos.x - prev.pos.x).hypot(a.pos.y - prev.pos.y);
                let db = (b.pos.x - prev.pos.x).hypot(b.pos.y - prev.pos.y);
                da.total_cmp(&db)
            });
        if let Some(hit) = best {
            sum_dx += hit.pos.x - prev.pos.x;
            matched += 1;
        }
    }
    if matched == 0 {
        0.0
    } else {
        sum_dx / matched as f32
    }
}

fn verify_blizzard_streaks_birds_and_toggle(seed: u64) {
    let mon = mon_1080p_96dpi();
    let prefs = AppPreferences::default();
    let obs1 = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![
            win_rect(1, 150, 240, 520, 500, true),
            win_rect(2, 900, 320, 1300, 580, false),
        ],
        cursor: None,
    };
    let obs2 = DesktopObservation {
        seq: 2,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![
            win_rect(2, 900, 320, 1300, 580, true),
            win_rect(1, 150, 240, 520, 500, false),
        ],
        cursor: None,
    };

    let mut calm = PresetDefinition::cozy_winter().spec;
    calm.weather_style = WeatherStyle::Calm;
    calm.bird_count = 1;
    calm.layers.snowman_builder = false;
    let mut bliz = calm.clone();
    bliz.weather_style = WeatherStyle::Blizzard;
    bliz.layers.blizzard_wind = true;
    let mut bliz_off = bliz.clone();
    bliz_off.layers.blizzard_wind = false;

    let mut w_calm = SimulationWorld::new(seed);
    let mut w_bliz = SimulationWorld::new(seed);
    let mut w_off = SimulationWorld::new(seed);
    let _ = step_n(&mut w_calm, 1, &obs1, &prefs, &calm);
    let _ = step_n(&mut w_bliz, 1, &obs1, &prefs, &bliz);
    let _ = step_n(&mut w_off, 1, &obs1, &prefs, &bliz_off);

    let (saw_streaks, max_shift) = measure_blizzard_flight_shift(
        &mut w_calm,
        &mut w_bliz,
        &mut w_off,
        &obs2,
        &prefs,
        (&calm, &bliz, &bliz_off),
    );
    assert!(saw_streaks);
    assert!(max_shift > 30.0);

    bliz.layers.blizzard_wind = false;
    let disabled = step_n(&mut w_bliz, 1, &obs2, &prefs, &bliz);
    assert_eq!(FrameProbe::new(&disabled[0]).wind_streak_count(), 0);
}

fn measure_blizzard_flight_shift(
    w_calm: &mut SimulationWorld,
    w_bliz: &mut SimulationWorld,
    w_off: &mut SimulationWorld,
    obs: &DesktopObservation,
    prefs: &AppPreferences,
    scenes: (&EditablePreset, &EditablePreset, &EditablePreset),
) -> (bool, f32) {
    let (calm, bliz, bliz_off) = scenes;
    let mut saw_streaks = false;
    let mut max_shift = 0.0_f32;
    for _ in 0..60 {
        let cf = step_n(w_calm, 1, obs, prefs, calm);
        let bf = step_n(w_bliz, 1, obs, prefs, bliz);
        let of = step_n(w_off, 1, obs, prefs, bliz_off);
        let cp = FrameProbe::new(&cf[0]);
        let bp = FrameProbe::new(&bf[0]);
        let op = FrameProbe::new(&of[0]);
        assert_eq!(cp.wind_streak_count(), 0);
        assert_eq!(op.wind_streak_count(), 0);
        if bp.wind_streak_count() > 0 {
            saw_streaks = true;
        }
        let cb = cp.birds();
        let bb = bp.birds();
        let ob = op.birds();
        if let (Some(c0), Some(b0), Some(o0)) = (cb.first(), bb.first(), ob.first())
            && c0.airborne
            && b0.airborne
        {
            max_shift = max_shift.max(b0.pos.x - c0.pos.x);
            assert!((o0.pos.x - c0.pos.x).abs() < 1.0);
        }
    }
    (saw_streaks, max_shift)
}

#[test]
fn r_05_thaw_icicle_drips_and_splashes_preserve_window_snow_with_toggle() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(1, 150, 240, 650, 520, true);
        seed_window_snow(&mut world, &mon, &win, 6.5);

        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win.clone()],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.weather_style = WeatherStyle::Thaw;
        scene.intensity_pct = 0;
        scene.layers.icicle_drips = true;
        scene.layers.snowman_builder = false;
        scene.layers.taskbar_cleaner = false;

        let mut saw_rain = false;
        let mut saw_splash = false;
        let mut snow_after = 0.0_f32;
        for _ in 0..260 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            saw_rain |= p.particle_count("rain") > 0;
            saw_splash |= p.particle_count("splash") > 0;
            snow_after = p.window_snow_max_height(win.id);
        }
        assert!(saw_rain);
        assert!(saw_splash);
        assert!(snow_after > 3.0);

        scene.layers.icicle_drips = false;
        let _ = step_n(&mut world, 200, &obs, &prefs, &scene);
        for _ in 0..90 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            assert_eq!(p.particle_count("rain"), 0);
            assert_eq!(p.particle_count("splash"), 0);
        }
    }
}

#[test]
fn r_06_cursor_wake_swirls_snow_petals_leaves_and_seeds() {
    for seed in REGRESSION_SEEDS {
        for kind in ["snow", "petal", "leaf", "seed"] {
            verify_cursor_wake_for_particle_kind(seed, kind);
        }
    }
}

fn verify_cursor_wake_for_particle_kind(seed: u64, kind: &str) {
    let mon = mon_1080p_96dpi();
    let prefs = AppPreferences::default();
    let (mut scene_on, warmup_ticks, puff_first) = make_wake_scene_for_kind(kind);
    let mut scene_off = scene_on.clone();
    scene_off.layers.cursor_wind_wake = false;

    let mut w_on = SimulationWorld::new(seed);
    let mut w_off = SimulationWorld::new(seed);
    let mut w_idle = SimulationWorld::new(seed);
    let base_obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![win_rect(1, 100, 260, 900, 700, true)],
        cursor: None,
    };

    if puff_first {
        let mut puff_obs = base_obs.clone();
        puff_obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x: 500, y: 1026 },
            observed_ms: 1,
        });
        let _ = step_n(&mut w_on, 1, &puff_obs, &prefs, &scene_on);
        let _ = step_n(&mut w_off, 1, &puff_obs, &prefs, &scene_off);
        let _ = step_n(&mut w_idle, 1, &puff_obs, &prefs, &scene_off);
    }

    let warm_on = step_n(&mut w_on, warmup_ticks, &base_obs, &prefs, &scene_on);
    let _ = step_n(&mut w_off, warmup_ticks, &base_obs, &prefs, &scene_off);
    let _ = step_n(&mut w_idle, warmup_ticks, &base_obs, &prefs, &scene_off);

    let target_pos = pick_wake_target_particle(&FrameProbe::new(&warm_on[0]), kind);
    if kind == "snow" {
        scene_on.intensity_pct = 5;
        scene_off.intensity_pct = 5;
    }

    let (x_on, x_off, x_idle) = sweep_cursor_past_particle(
        (&mut w_on, &mut w_off, &mut w_idle),
        &mon,
        &prefs,
        (&scene_on, &scene_off),
        kind,
        target_pos,
    );
    assert!(x_on > x_off + 0.35);
    assert!((x_off - x_idle).abs() < 0.01);
}

fn make_wake_scene_for_kind(kind: &str) -> (EditablePreset, u64, bool) {
    let mut scene = PresetDefinition::cozy_winter().spec;
    scene.bird_count = 0;
    scene.layers.snowman_builder = false;
    scene.layers.taskbar_cleaner = false;
    scene.layers.storm_cloud = false;
    scene.layers.cursor_snow_brush = false;
    scene.layers.cursor_wind_wake = true;
    match kind {
        "snow" => {
            scene.climate_mode = ClimateMode::Fixed {
                season: SeasonId::Winter,
            };
            scene.precipitation = PrecipitationMode::Snow;
            scene.intensity_pct = 25;
            scene.layers.flora_growth = false;
            (scene, 8, false)
        }
        "petal" => {
            scene.climate_mode = ClimateMode::Fixed {
                season: SeasonId::Spring,
            };
            scene.precipitation = PrecipitationMode::Off;
            scene.intensity_pct = 0;
            scene.layers.flora_growth = true;
            (scene, 96, false)
        }
        "leaf" => {
            scene.climate_mode = ClimateMode::Fixed {
                season: SeasonId::Autumn,
            };
            scene.precipitation = PrecipitationMode::Off;
            scene.intensity_pct = 0;
            scene.layers.flora_growth = true;
            (scene, 126, false)
        }
        _ => {
            scene.climate_mode = ClimateMode::Fixed {
                season: SeasonId::Spring,
            };
            scene.precipitation = PrecipitationMode::Off;
            scene.intensity_pct = 0;
            scene.layers.flora_growth = true;
            scene.layers.seed_dispersal = true;
            (scene, 12, true)
        }
    }
}

fn pick_wake_target_particle(probe: &FrameProbe<'_>, kind: &str) -> LocalPointPx {
    let list = probe.particles_of(kind);
    assert!(!list.is_empty());
    list.iter()
        .find(|p| (120.0..=1750.0).contains(&p.pos.x) && (80.0..=1030.0).contains(&p.pos.y))
        .map_or(list[0].pos, |p| p.pos)
}

fn sweep_cursor_past_particle(
    worlds: (
        &mut SimulationWorld,
        &mut SimulationWorld,
        &mut SimulationWorld,
    ),
    mon: &MonitorState,
    prefs: &AppPreferences,
    scenes: (&EditablePreset, &EditablePreset),
    kind: &str,
    target: LocalPointPx,
) -> (f32, f32, f32) {
    let (w_on, w_off, w_idle) = worlds;
    let (scene_on, scene_off) = scenes;
    let win = win_rect(1, 100, 260, 900, 700, true);
    let cy = (target.y as i32).clamp(40, 980);
    let cx0 = (target.x as i32 - 20).clamp(20, 1860);

    let obs_start = DesktopObservation {
        seq: 10,
        topology_epoch: 1,
        monitors: vec![mon.clone()],
        windows_front_to_back: vec![win.clone()],
        cursor: Some(CursorSample {
            pos: DesktopPointPx { x: cx0, y: cy },
            observed_ms: 100,
        }),
    };
    let obs_idle = DesktopObservation {
        cursor: None,
        ..obs_start.clone()
    };
    let _ = step_n(w_on, 1, &obs_start, prefs, scene_on);
    let _ = step_n(w_off, 1, &obs_start, prefs, scene_off);
    let _ = step_n(w_idle, 1, &obs_idle, prefs, scene_off);

    let mut obs_sweep = obs_start;
    for step_idx in 1..=3 {
        obs_sweep.seq += 1;
        obs_sweep.cursor = Some(CursorSample {
            pos: DesktopPointPx {
                x: cx0 + step_idx * 18,
                y: cy,
            },
            observed_ms: 100 + (step_idx as u64) * 16,
        });
        let _ = step_n(w_on, 1, &obs_sweep, prefs, scene_on);
        let _ = step_n(w_off, 1, &obs_sweep, prefs, scene_off);
        let _ = step_n(w_idle, 1, &obs_idle, prefs, scene_off);
    }

    let f_on = step_n(w_on, 4, &obs_idle, prefs, scene_on);
    let f_off = step_n(w_off, 4, &obs_idle, prefs, scene_off);
    let f_idle = step_n(w_idle, 4, &obs_idle, prefs, scene_off);
    (
        mean_particle_x_near(&FrameProbe::new(&f_on[0]), kind, target),
        mean_particle_x_near(&FrameProbe::new(&f_off[0]), kind, target),
        mean_particle_x_near(&FrameProbe::new(&f_idle[0]), kind, target),
    )
}

fn mean_particle_x_near(probe: &FrameProbe<'_>, kind: &str, center: LocalPointPx) -> f32 {
    let all = probe.particles_of(kind);
    assert!(!all.is_empty());
    if all.len() <= 6 {
        return all.iter().map(|p| p.pos.x).sum::<f32>() / all.len() as f32;
    }
    let nearby: Vec<f32> = all
        .iter()
        .filter(|p| (p.pos.x - center.x).abs() <= 90.0 && (p.pos.y - center.y).abs() <= 90.0)
        .map(|p| p.pos.x)
        .collect();
    assert!(!nearby.is_empty());
    nearby.iter().sum::<f32>() / nearby.len() as f32
}

#[test]
fn r_07_storm_cloud_pours_localized_rain_curtain() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = empty_1080p_obs(1, None);
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Summer,
        };
        scene.precipitation = PrecipitationMode::Off;
        scene.bird_count = 0;
        scene.layers.storm_cloud = true;

        let frames = step_n(&mut world, 1200, &obs, &prefs, &scene);
        let probe = FrameProbe::new(&frames[0]);
        assert!(probe.storm_cloud_count() >= 1);

        let rain = probe.particles_of("rain");
        assert!(rain.len() >= 15);
        let min_x = rain.iter().map(|p| p.pos.x).fold(f32::INFINITY, f32::min);
        let max_x = rain
            .iter()
            .map(|p| p.pos.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let curtain_span = max_x - min_x;
        assert!(curtain_span > 20.0 && curtain_span < probe.width_px() as f32 * 0.55);

        scene.layers.storm_cloud = false;
        let off_frames = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&off_frames[0]).storm_cloud_count(), 0);
    }
}

#[test]
fn r_08_soft_lightning_glow_inside_storm_cloud_respects_toggle() {
    for seed in REGRESSION_SEEDS {
        let obs = empty_1080p_obs(1, None);
        let prefs = AppPreferences::default();
        let mut scene_on = PresetDefinition::cozy_winter().spec;
        scene_on.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Summer,
        };
        scene_on.precipitation = PrecipitationMode::Off;
        scene_on.bird_count = 0;
        scene_on.layers.storm_cloud = true;
        scene_on.layers.soft_lightning = true;

        let mut scene_off = scene_on.clone();
        scene_off.layers.soft_lightning = false;

        let mut w_on = SimulationWorld::new(seed);
        let mut w_off = SimulationWorld::new(seed);
        let mut peak_on = 0.0_f32;
        let mut saw_cloud_off = false;
        for _ in 0..1150 {
            let f_on = step_n(&mut w_on, 1, &obs, &prefs, &scene_on);
            let f_off = step_n(&mut w_off, 1, &obs, &prefs, &scene_off);
            let p_on = FrameProbe::new(&f_on[0]);
            let p_off = FrameProbe::new(&f_off[0]);
            let a_on = p_on.max_storm_lightning_alpha();
            assert!(a_on <= 0.121);
            peak_on = peak_on.max(a_on);
            saw_cloud_off |= p_off.storm_cloud_count() > 0;
            assert_eq!(p_off.max_storm_lightning_alpha(), 0.0);
        }
        assert!(peak_on > 0.05);
        assert!(saw_cloud_off);
    }
}

#[test]
fn r_09_post_rain_daytime_rainbow_appears_in_top_band() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = empty_1080p_obs(1, None);
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.climate_mode = ClimateMode::Fixed {
            season: SeasonId::Summer,
        };
        scene.solar_rhythm = SolarRhythmMode::AlwaysDay;
        scene.precipitation = PrecipitationMode::Off;
        scene.bird_count = 0;
        scene.layers.storm_cloud = true;
        scene.layers.post_rain_rainbow = true;

        let initial = step_n(&mut world, 10, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&initial[0]).rainbow_count(), 0);

        let mid = step_n(&mut world, 600, &obs, &prefs, &scene);
        let mid_probe = FrameProbe::new(&mid[0]);
        assert!(mid_probe.storm_cloud_count() >= 1);
        assert!(mid_probe.particle_count("rain") > 0);

        let after_rain = step_n(&mut world, 3350, &obs, &prefs, &scene);
        let rb_probe = FrameProbe::new(&after_rain[0]);
        assert!(rb_probe.rainbow_count() >= 1);
        assert!(rb_probe.max_rainbow_center_y().is_some_and(|y| y <= 220.0));

        scene.solar_rhythm = SolarRhythmMode::AlwaysEvening;
        let night = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&night[0]).rainbow_count(), 0);
    }
}

#[test]
fn r_10_precipitation_follows_season_and_weather_mode() {
    for seed in REGRESSION_SEEDS {
        verify_winter_and_summer_precipitation(seed);
        verify_spring_petals_and_autumn_leaves(seed);
    }
}

fn verify_winter_and_summer_precipitation(seed: u64) {
    let obs = empty_1080p_obs(1, None);
    let prefs = AppPreferences::default();

    let mut winter = PresetDefinition::cozy_winter().spec;
    winter.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Winter,
    };
    winter.precipitation = PrecipitationMode::Snow;
    winter.intensity_pct = 80;
    winter.bird_count = 0;
    let mut w_winter = SimulationWorld::new(seed);
    let wf = step_n(&mut w_winter, 30, &obs, &prefs, &winter);
    let wp = FrameProbe::new(&wf[0]);
    assert_eq!(w_winter.climate_field().effective_season, SeasonId::Winter);
    assert!(wp.particle_count("snow") > 50);
    assert_eq!(wp.particle_count("rain"), 0);

    winter.precipitation = PrecipitationMode::Off;
    let wf_off = step_n(&mut w_winter, 65, &obs, &prefs, &winter);
    assert_eq!(FrameProbe::new(&wf_off[0]).particle_count("snow"), 0);

    let mut summer = PresetDefinition::cozy_winter().spec;
    summer.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Summer,
    };
    summer.precipitation = PrecipitationMode::Rain;
    summer.layers.storm_cloud = true;
    summer.intensity_pct = 80;
    summer.bird_count = 0;
    let mut w_summer = SimulationWorld::new(seed);
    let sf = step_n(&mut w_summer, 240, &obs, &prefs, &summer);
    let sp = FrameProbe::new(&sf[0]);
    assert_eq!(w_summer.climate_field().effective_season, SeasonId::Summer);
    assert_eq!(sp.particle_count("snow"), 0);
    assert!(sp.particle_count("rain") > 0);
}

fn verify_spring_petals_and_autumn_leaves(seed: u64) {
    let mon = mon_1080p_96dpi();
    let obs = DesktopObservation {
        seq: 1,
        topology_epoch: 1,
        monitors: vec![mon],
        windows_front_to_back: vec![win_rect(1, 140, 260, 960, 720, true)],
        cursor: None,
    };
    let prefs = AppPreferences::default();

    let mut spring = PresetDefinition::cozy_winter().spec;
    spring.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Spring,
    };
    spring.precipitation = PrecipitationMode::Off;
    spring.layers.storm_cloud = false;
    spring.layers.flora_growth = true;
    spring.bird_count = 0;
    let mut w_spring = SimulationWorld::new(seed);
    let mut saw_petal = false;
    for _ in 0..130 {
        let f = step_n(&mut w_spring, 1, &obs, &prefs, &spring);
        let p = FrameProbe::new(&f[0]);
        assert_eq!(p.particle_count("snow"), 0);
        saw_petal |= p.particle_count("petal") > 0;
    }
    assert_eq!(w_spring.climate_field().effective_season, SeasonId::Spring);
    assert!(saw_petal);

    let mut autumn = spring;
    autumn.climate_mode = ClimateMode::Fixed {
        season: SeasonId::Autumn,
    };
    autumn.precipitation = PrecipitationMode::Leaves;
    let mut w_autumn = SimulationWorld::new(seed);
    let mut saw_leaf = false;
    for _ in 0..160 {
        let f = step_n(&mut w_autumn, 1, &obs, &prefs, &autumn);
        let p = FrameProbe::new(&f[0]);
        assert_eq!(p.particle_count("snow"), 0);
        saw_leaf |= p.particle_count("leaf") > 0;
    }
    assert_eq!(w_autumn.climate_field().effective_season, SeasonId::Autumn);
    assert!(saw_leaf);
}

fn empty_1080p_obs(seq: u64, cursor: Option<CursorSample>) -> DesktopObservation {
    DesktopObservation {
        seq,
        topology_epoch: 1,
        monitors: vec![mon_1080p_96dpi()],
        windows_front_to_back: Vec::new(),
        cursor,
    }
}
