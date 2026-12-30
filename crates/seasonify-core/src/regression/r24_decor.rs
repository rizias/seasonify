use crate::config::{AppPreferences, HolidayPolicy, PresetDefinition};
use crate::geometry::{CursorSample, DesktopObservation, DesktopPointPx};
use crate::simulation::SimulationWorld;

use super::probe::{
    FrameProbe, REGRESSION_SEEDS, mon_1080p_96dpi, step_n, win_minimized, win_rect,
};

#[test]
fn r_24_icicles_grow_on_window_edges_and_respect_toggle() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win1 = win_rect(1, 120, 220, 620, 560, true);
        let win2 = win_rect(2, 760, 280, 1280, 640, false);
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.icicles_and_shards = true;

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win1.clone(), win2],
            cursor: None,
        };
        let f_two = step_n(&mut world, 5, &obs, &prefs, &scene);
        let p_two = FrameProbe::new(&f_two[0]);
        assert_eq!(p_two.attached_icicle_count(), 6);
        assert_eq!(p_two.falling_icicle_count(), 0);
        assert!(p_two.max_icicle_length() > 12.0);

        obs.seq = 2;
        obs.windows_front_to_back = vec![win1, win_minimized(2, 760, 280, 1280, 640)];
        let f_one = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&f_one[0]).attached_icicle_count(), 3);

        scene.layers.icicles_and_shards = false;
        let f_off = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&f_off[0]).icicle_count(), 0);
    }
}

#[test]
fn r_25_cursor_slices_icicle_and_shatters_into_ice_shards() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let win = win_rect(5, 100, 100, 500, 400, true);
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.icicles_and_shards = true;

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win],
            cursor: Some(CursorSample {
                pos: DesktopPointPx { x: 420, y: 112 },
                observed_ms: 0,
            }),
        };
        let f1 = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p1 = FrameProbe::new(&f1[0]);
        assert_eq!(p1.attached_icicle_count(), 3);
        assert_eq!(p1.falling_icicle_count(), 0);

        obs.seq = 2;
        obs.cursor = Some(CursorSample {
            pos: DesktopPointPx { x: 480, y: 112 },
            observed_ms: 16,
        });
        let sliced = step_n(&mut world, 1, &obs, &prefs, &scene);
        let ps = FrameProbe::new(&sliced[0]);
        assert!(ps.falling_icicle_count() >= 1);

        let mut saw_shards = false;
        for _ in 0..160 {
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            if p.particle_count("ice_shard") > 0 {
                saw_shards = true;
                break;
            }
        }
        assert!(saw_shards);
    }
}

#[test]
fn r_26_garland_sways_on_window_drag_and_settles_back_to_rest() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let mon = mon_1080p_96dpi();
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::new_year().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.layers.holiday_garlands = true;

        let mut obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon],
            windows_front_to_back: vec![win_rect(1, 300, 260, 800, 560, true)],
            cursor: None,
        };
        let f0 = step_n(&mut world, 1, &obs, &prefs, &scene);
        let p0 = FrameProbe::new(&f0[0]);
        assert_eq!(p0.garland_count(), 1);
        assert!(p0.garland_max_horizontal_deflection() < 0.05);

        let mut max_sway = 0.0_f32;
        for step_idx in 1..=11 {
            obs.seq += 1;
            let left = 300 + step_idx * 12;
            obs.windows_front_to_back = vec![win_rect(1, left, 260, left + 500, 560, true)];
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let sw = FrameProbe::new(&f[0]).garland_max_horizontal_deflection();
            assert!(sw <= 16.0);
            max_sway = max_sway.max(sw);
        }
        assert!(max_sway >= 3.0);

        let settled = step_n(&mut world, 190, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&settled[0]).garland_max_horizontal_deflection() < 0.35);

        scene.layers.holiday_garlands = false;
        let off = step_n(&mut world, 1, &obs, &prefs, &scene);
        assert_eq!(FrameProbe::new(&off[0]).garland_count(), 0);
    }
}

#[test]
fn r_27_holiday_garlands_and_spruce_follow_calendar_and_policy() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![win_rect(1, 200, 260, 920, 680, true)],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.holiday_policy = HolidayPolicy::AutoNewYear;
        scene.layers.holiday_garlands = true;
        scene.layers.spruce_tree = true;

        for non_holiday_day in [15u16, 182, 353] {
            world.set_wall_clock(non_holiday_day, 14);
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            assert_eq!(p.garland_count(), 0);
            assert_eq!(p.entity_count("flora.spruce-tree"), 0);
        }

        for holiday_day in [354u16, 360, 1, 14] {
            world.set_wall_clock(holiday_day, 14);
            let f = step_n(&mut world, 1, &obs, &prefs, &scene);
            let p = FrameProbe::new(&f[0]);
            assert_eq!(p.garland_count(), 1);
            assert_eq!(p.entity_count("flora.spruce-tree"), 1);
        }

        world.set_wall_clock(182, 14);
        scene.holiday_policy = HolidayPolicy::AlwaysOn;
        let always_f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let always_p = FrameProbe::new(&always_f[0]);
        assert_eq!(always_p.garland_count(), 1);
        assert_eq!(always_p.entity_count("flora.spruce-tree"), 1);

        world.set_wall_clock(360, 14);
        scene.holiday_policy = HolidayPolicy::Off;
        let off_f = step_n(&mut world, 1, &obs, &prefs, &scene);
        let off_p = FrameProbe::new(&off_f[0]);
        assert_eq!(off_p.garland_count(), 0);
        assert_eq!(off_p.entity_count("flora.spruce-tree"), 0);
    }
}

#[test]
fn r_28_cornice_lights_appear_under_window_eaves_in_holidays() {
    for seed in REGRESSION_SEEDS {
        let mut world = SimulationWorld::new(seed);
        let obs = DesktopObservation {
            seq: 1,
            topology_epoch: 1,
            monitors: vec![mon_1080p_96dpi()],
            windows_front_to_back: vec![win_rect(1, 220, 260, 1020, 720, true)],
            cursor: None,
        };
        let prefs = AppPreferences::default();
        let mut scene = PresetDefinition::cozy_winter().spec;
        scene.intensity_pct = 0;
        scene.bird_count = 0;
        scene.holiday_policy = HolidayPolicy::AutoNewYear;
        scene.layers.holiday_garlands = true;

        world.set_wall_clock(182, 14);
        let summer_f = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert_eq!(
            FrameProbe::new(&summer_f[0]).entity_count("holiday.cornice-lights"),
            0
        );

        world.set_wall_clock(360, 14);
        let dec_f = step_n(&mut world, 2, &obs, &prefs, &scene);
        let dec_p = FrameProbe::new(&dec_f[0]);
        let lights = dec_p.entities_of("holiday.cornice-lights");
        assert!(lights.len() >= 2);
        assert!(lights.iter().all(|l| (l.pos.y - 262.0).abs() <= 12.0));

        scene.holiday_policy = HolidayPolicy::Off;
        let off_f = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert_eq!(
            FrameProbe::new(&off_f[0]).entity_count("holiday.cornice-lights"),
            0
        );

        scene.holiday_policy = HolidayPolicy::AlwaysOn;
        world.set_wall_clock(182, 14);
        let forced_f = step_n(&mut world, 2, &obs, &prefs, &scene);
        assert!(FrameProbe::new(&forced_f[0]).entity_count("holiday.cornice-lights") >= 2);
    }
}
